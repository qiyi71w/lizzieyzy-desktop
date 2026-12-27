//! Native I/O adapter: all network, filesystem discovery and helper processes run off-lock.
use crate::State;
use lizzie_core::{
    api::{ApiError, CommandResult, ErrorKind, ResourceCommand, ResourceEngineChoice, ResourceResult},
    resources as r,
    settings::{NetworkSettings, ProxyMode},
    workbench::{
        fetch_remote_weights, prepare_resource_setup, run_resource_job_adaptive, ResourceJob, ResourceRun, SpeedTestJob,
    },
};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex, Weak,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

fn error(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ErrorKind::Io, lizzie_core::sanitize::sanitize(&e.to_string()))
}
fn response(result: ResourceResult) -> CommandResult {
    CommandResult::Resource { result }
}
fn refused(key: &str) -> ResourceResult {
    ResourceResult::Refused {
        message_key: key.into(),
    }
}
static TOKENS: LazyLock<Mutex<Vec<Weak<AtomicBool>>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static CHILDREN: LazyLock<Mutex<Vec<Weak<Mutex<std::process::Child>>>>> = LazyLock::new(|| Mutex::new(Vec::new()));
fn register(cancel: &Arc<AtomicBool>) {
    let mut tokens = TOKENS.lock().unwrap();
    tokens.retain(|t| t.strong_count() > 0);
    tokens.push(Arc::downgrade(cancel));
}
/// Every helper process polls these tokens, kills and reaps its own child on exit.
pub fn shutdown() {
    for token in TOKENS.lock().unwrap().iter().filter_map(Weak::upgrade) {
        token.store(true, Ordering::Release);
    }
    for child in CHILDREN.lock().unwrap().iter().filter_map(Weak::upgrade) {
        let mut child = child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Java `NetworkProxy` for a blocking client: no proxy, the system's, or the manual HTTP proxy;
/// `Err` for an unusable manual proxy.
pub fn with_proxy(
    b: reqwest::blocking::ClientBuilder,
    settings: &NetworkSettings,
) -> Result<reqwest::blocking::ClientBuilder, String> {
    match settings.proxy_mode {
        ProxyMode::Direct => Ok(b.no_proxy()),
        ProxyMode::System => Ok(b),
        ProxyMode::Manual => {
            let host = settings.proxy_host.trim();
            if host.is_empty() || settings.proxy_port == 0 {
                return Err("Invalid manual proxy".into());
            }
            let host = if host.contains(':') && !host.starts_with('[') {
                format!("[{host}]")
            } else {
                host.into()
            };
            let proxy = format!("http://{host}:{}", settings.proxy_port);
            let text = |e: reqwest::Error| e.without_url().to_string();
            Ok(b
                .no_proxy()
                .proxy(reqwest::Proxy::http(&proxy).map_err(text)?)
                .proxy(reqwest::Proxy::https(&proxy).map_err(text)?))
        }
    }
}

/// Java `NetworkProxy` for an async client: mirrors [`with_proxy`] so speed tests honour the exact
/// same proxy rules and never fall back to direct when manual proxy is invalid.
fn with_proxy_async(
    b: reqwest::ClientBuilder,
    settings: &NetworkSettings,
) -> Result<reqwest::ClientBuilder, String> {
    match settings.proxy_mode {
        ProxyMode::Direct => Ok(b.no_proxy()),
        ProxyMode::System => Ok(b),
        ProxyMode::Manual => {
            let host = settings.proxy_host.trim();
            if host.is_empty() || settings.proxy_port == 0 {
                return Err("Invalid manual proxy".into());
            }
            let host = if host.contains(':') && !host.starts_with('[') {
                format!("[{host}]")
            } else {
                host.into()
            };
            let proxy = format!("http://{host}:{}", settings.proxy_port);
            let text = |e: reqwest::Error| e.without_url().to_string();
            Ok(b
                .no_proxy()
                .proxy(reqwest::Proxy::http(&proxy).map_err(text)?)
                .proxy(reqwest::Proxy::https(&proxy).map_err(text)?))
        }
    }
}

fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let allowed = attempt
            .previous()
            .first()
            .is_none_or(|first| r::redirect_allowed(first.as_str(), attempt.url().as_str()));
        if attempt.previous().len() > 10 {
            attempt.error("Too many redirects")
        } else if allowed {
            attempt.follow()
        } else {
            attempt.error("Redirect to another site refused")
        }
    })
}

/// HTTP client with one captured proxy setting for the whole task. It follows up to ten
/// redirects, those of an accelerator only where [`r::redirect_allowed`] lets them lead. A request
/// that gets no answer, or a read of its body that gets no data, fails after [`r::STALL_TIMEOUT`],
/// so a download gives that address up for the next one. In an acceptance build,
/// `LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS` shortens that wait, and the certificate in the PEM file
/// `LIZZIEYZY_TAURI_TEST_CA` is trusted too (local HTTPS servers).
pub struct HttpFetch {
    client: reqwest::blocking::Client,
}
impl HttpFetch {
    pub fn new(settings: &NetworkSettings) -> r::ResourceResult<Self> {
        Self::build(settings, stall_timeout(), test_roots()?)
    }
    pub(crate) fn build(
        settings: &NetworkSettings,
        stall: Duration,
        roots: Vec<reqwest::Certificate>,
    ) -> r::ResourceResult<Self> {
        let mut b = reqwest::blocking::Client::builder()
            .user_agent(concat!("LizzieYzy-Next/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(stall)
            .redirect(redirect_policy());
        for root in roots {
            b = b.add_root_certificate(root);
        }
        let b = with_proxy(b, settings).map_err(r::ResourceError::InvalidProxy)?;
        Ok(Self {
            client: b.build().map_err(http_error)?,
        })
    }
    fn fetch_range(&self, url: &str, range: Option<(u64, Option<u64>)>) -> r::ResourceResult<r::FetchResponse> {
        let url = download_url(url);
        let mut request = self.client.get(url);
        if let Some((start, end)) = range {
            let header = match end {
                Some(last) => format!("bytes={start}-{last}"),
                None => format!("bytes={start}-"),
            };
            request = request.header(reqwest::header::RANGE, header);
        }
        let result = request.send().map_err(http_error)?;
        let status = result.status().as_u16();
        let content_type = header_content_type(result.headers());
        let mut total = result.content_length();
        let mut content_range = None;
        if status == 206 {
            let expected_start = range.map_or(0, |(s, _)| s);
            let cr = parse_content_range(result.headers(), total, expected_start)?;
            total = Some(cr.total);
            content_range = Some(cr);
        }
        Ok(r::FetchResponse {
            status,
            total_length: total,
            content_type,
            content_range,
            body: Box::new(result),
        })
    }
}

/// Async-backed HTTP fetch that aborts an in-flight request or body read within milliseconds when
/// either the task's `cancel` token or a per-request cancel token is set, closing the underlying
/// socket immediately. Supports concurrent primary downloads and background speed probes through
/// a shared multi-threaded Tokio runtime.
pub struct CancelHttpFetch {
    client: reqwest::Client,
    cancel: Arc<AtomicBool>,
    rt: Arc<tokio::runtime::Runtime>,
    /// When `Some`, `CancelBody::read` yields `WouldBlock` after waiting this long for a chunk so
    /// [`r::download_adaptive`] can track slow/no-data windows without a total-request timeout
    /// cutting off large legitimate downloads.
    chunk_poll: Option<Duration>,
    /// Upper bound on waiting for HTTP response headers (`request.send()`) when no global
    /// total-request `.timeout(...)` is set on the client.
    header_timeout: Option<Duration>,
}
impl CancelHttpFetch {
    pub fn new(settings: &NetworkSettings, cancel: Arc<AtomicBool>) -> r::ResourceResult<Self> {
        Self::build(settings, probe_timeout(), test_roots()?, cancel)
    }
    /// Client for adaptive downloads: no total-request timeout (so large files on slow links are
    /// not cut off at 30 s), with 200 ms read-poll ticks for 5 s no-data switching and instant
    /// cancellation of both transfers and probes.
    pub fn for_download(settings: &NetworkSettings, cancel: Arc<AtomicBool>) -> r::ResourceResult<Self> {
        Self::build_adaptive(settings, test_roots()?, cancel)
    }
    pub(crate) fn build(
        settings: &NetworkSettings,
        timeout: Duration,
        roots: Vec<reqwest::Certificate>,
        cancel: Arc<AtomicBool>,
    ) -> r::ResourceResult<Self> {
        Self::build_inner(
            settings,
            timeout.min(Duration::from_secs(10)),
            Some(timeout),
            None,
            None,
            roots,
            cancel,
        )
    }
    pub(crate) fn build_adaptive(
        settings: &NetworkSettings,
        roots: Vec<reqwest::Certificate>,
        cancel: Arc<AtomicBool>,
    ) -> r::ResourceResult<Self> {
        Self::build_inner(
            settings,
            Duration::from_secs(15),
            None,
            Some(Duration::from_millis(200)),
            Some(stall_timeout()),
            roots,
            cancel,
        )
    }
    fn build_inner(
        settings: &NetworkSettings,
        connect_timeout: Duration,
        total_timeout: Option<Duration>,
        chunk_poll: Option<Duration>,
        header_timeout: Option<Duration>,
        roots: Vec<reqwest::Certificate>,
        cancel: Arc<AtomicBool>,
    ) -> r::ResourceResult<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| r::ResourceError::Invalid(e.to_string()))?;
        let mut b = reqwest::Client::builder()
            .user_agent(concat!("LizzieYzy-Next/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(connect_timeout)
            .redirect(redirect_policy());
        if let Some(timeout) = total_timeout {
            b = b.timeout(timeout);
        }
        for root in roots {
            b = b.add_root_certificate(root);
        }
        let b = with_proxy_async(b, settings).map_err(r::ResourceError::InvalidProxy)?;
        let client = {
            let _guard = rt.enter();
            b.build().map_err(http_error)?
        };
        Ok(Self {
            client,
            cancel,
            rt: Arc::new(rt),
            chunk_poll,
            header_timeout,
        })
    }
    fn fetch_range_cancellable(
        &self,
        url: &str,
        range: Option<(u64, Option<u64>)>,
        req_cancel: Option<Arc<AtomicBool>>,
    ) -> r::ResourceResult<r::FetchResponse> {
        if is_either_cancelled(&self.cancel, req_cancel.as_deref()) {
            return Err(r::ResourceError::Cancelled);
        }
        let url = download_url(url);
        let mut request = self.client.get(url);
        if let Some((start, end)) = range {
            let header = match end {
                Some(last) => format!("bytes={start}-{last}"),
                None => format!("bytes={start}-"),
            };
            request = request.header(reqwest::header::RANGE, header);
        }
        let result = self.rt.block_on(async {
            let send_fut = async {
                match self.header_timeout {
                    Some(limit) => match tokio::time::timeout(limit, request.send()).await {
                        Ok(res) => res.map_err(http_error),
                        Err(_) => Err(r::ResourceError::TimedOut(
                            "Timed out waiting for response headers".into(),
                        )),
                    },
                    None => request.send().await.map_err(http_error),
                }
            };
            tokio::select! {
                biased;
                _ = wait_either_cancelled(&self.cancel, req_cancel.as_deref()) => Err(r::ResourceError::Cancelled),
                res = send_fut => res,
            }
        })?;
        let status = result.status().as_u16();
        let content_type = header_content_type(result.headers());
        let mut total = result.content_length();
        let mut content_range = None;
        if status == 206 {
            let expected_start = range.map_or(0, |(s, _)| s);
            let cr = parse_content_range(result.headers(), total, expected_start)?;
            total = Some(cr.total);
            content_range = Some(cr);
        }
        Ok(r::FetchResponse {
            status,
            total_length: total,
            content_type,
            content_range,
            body: Box::new(CancelBody {
                resp: Some(result),
                buf: bytes::Bytes::new(),
                pos: 0,
                cancel: self.cancel.clone(),
                req_cancel,
                chunk_poll: self.chunk_poll,
                rt: self.rt.clone(),
            }),
        })
    }
}
impl r::Fetch for CancelHttpFetch {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range_cancellable(url, start.map(|s| (s, None)), None)
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range_cancellable(url, Some((start, Some(end_inclusive))), None)
    }
    fn get_cancellable(
        &self,
        url: &str,
        range: Option<(u64, Option<u64>)>,
        cancel: &Arc<AtomicBool>,
    ) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range_cancellable(url, range, Some(cancel.clone()))
    }
}

fn is_either_cancelled(a: &AtomicBool, b: Option<&AtomicBool>) -> bool {
    a.load(Ordering::Acquire) || b.is_some_and(|c| c.load(Ordering::Acquire))
}

async fn wait_either_cancelled(a: &AtomicBool, b: Option<&AtomicBool>) {
    while !is_either_cancelled(a, b) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct CancelBody {
    resp: Option<reqwest::Response>,
    buf: bytes::Bytes,
    pos: usize,
    cancel: Arc<AtomicBool>,
    req_cancel: Option<Arc<AtomicBool>>,
    chunk_poll: Option<Duration>,
    rt: Arc<tokio::runtime::Runtime>,
}
impl Read for CancelBody {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if is_either_cancelled(&self.cancel, self.req_cancel.as_deref()) {
                let _guard = self.rt.enter();
                self.resp = None;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
            }
            if self.pos < self.buf.len() {
                let avail = &self.buf[self.pos..];
                let n = out.len().min(avail.len());
                out[..n].copy_from_slice(&avail[..n]);
                self.pos += n;
                return Ok(n);
            }
            let Some(resp) = self.resp.as_mut() else {
                return Ok(0);
            };
            let cancel = &self.cancel;
            let req_cancel = self.req_cancel.as_deref();
            let poll = self.chunk_poll;
            let next = self.rt.block_on(async {
                if let Some(tick) = poll {
                    tokio::select! {
                        biased;
                        _ = wait_either_cancelled(cancel, req_cancel) => Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled")),
                        _ = tokio::time::sleep(tick) => Err(io::Error::new(io::ErrorKind::WouldBlock, "No data in poll interval")),
                        chunk = resp.chunk() => match chunk {
                            Ok(Some(bytes)) => Ok(Some(bytes)),
                            Ok(None) => Ok(None),
                            Err(e) => {
                                let kind = if e.is_timeout() { io::ErrorKind::TimedOut } else { io::ErrorKind::Other };
                                Err(io::Error::new(kind, e.without_url().to_string()))
                            }
                        }
                    }
                } else {
                    tokio::select! {
                        biased;
                        _ = wait_either_cancelled(cancel, req_cancel) => Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled")),
                        chunk = resp.chunk() => match chunk {
                            Ok(Some(bytes)) => Ok(Some(bytes)),
                            Ok(None) => Ok(None),
                            Err(e) => {
                                let kind = if e.is_timeout() { io::ErrorKind::TimedOut } else { io::ErrorKind::Other };
                                Err(io::Error::new(kind, e.without_url().to_string()))
                            }
                        }
                    }
                }
            });
            match next {
                Ok(Some(bytes)) if bytes.is_empty() => continue,
                Ok(Some(bytes)) => {
                    self.buf = bytes;
                    self.pos = 0;
                }
                Ok(None) => {
                    let _guard = self.rt.enter();
                    self.resp = None;
                    return Ok(0);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    return Err(e);
                }
                Err(e) => {
                    let _guard = self.rt.enter();
                    self.resp = None;
                    return Err(e);
                }
            }
        }
    }
}
impl Drop for CancelBody {
    fn drop(&mut self) {
        let _guard = self.rt.enter();
        self.resp = None;
    }
}

#[cfg(feature = "acceptance")]
fn probe_timeout() -> Duration {
    std::env::var("LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS")
        .ok()
        .and_then(|ms| ms.trim().parse().ok())
        .map_or(r::PROBE_TIMEOUT, Duration::from_millis)
}
#[cfg(not(feature = "acceptance"))]
fn probe_timeout() -> Duration {
    r::PROBE_TIMEOUT
}

fn header_content_type(headers: &reqwest::header::HeaderMap) -> Option<String> {
    headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
}

fn parse_content_range(
    headers: &reqwest::header::HeaderMap,
    body_len: Option<u64>,
    expected_start: u64,
) -> r::ResourceResult<r::ContentRange> {
    let range = headers
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("bytes "))
        .and_then(|s| s.split_once('/'));
    let (span, length) = range.ok_or_else(|| r::ResourceError::InvalidRange("Missing Content-Range".into()))?;
    let (first, last) = span
        .split_once('-')
        .ok_or_else(|| r::ResourceError::InvalidRange("Invalid Content-Range".into()))?;
    let first = first
        .parse::<u64>()
        .map_err(|_| r::ResourceError::InvalidRange("Invalid range start".into()))?;
    let last = last
        .parse::<u64>()
        .map_err(|_| r::ResourceError::InvalidRange("Invalid range end".into()))?;
    let length = length
        .parse::<u64>()
        .map_err(|_| r::ResourceError::InvalidRange("Invalid range total".into()))?;
    if first != expected_start
        || last < first
        || last >= length
        || body_len.is_some_and(|n| n != last - first + 1)
    {
        return Err(r::ResourceError::InvalidRange("Mismatched Content-Range".into()));
    }
    Ok(r::ContentRange {
        start: first,
        end: last,
        total: length,
    })
}
#[cfg(feature = "acceptance")]
pub fn adaptive_policy() -> r::AdaptivePolicy {
    std::env::var("LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS")
        .ok()
        .and_then(|ms| ms.trim().parse().ok())
        .map_or_else(r::AdaptivePolicy::default, |ms| {
            r::AdaptivePolicy::with_stall_timeout(Duration::from_millis(ms))
        })
}
#[cfg(not(feature = "acceptance"))]
pub fn adaptive_policy() -> r::AdaptivePolicy {
    r::AdaptivePolicy::default()
}
#[cfg(feature = "acceptance")]
fn stall_timeout() -> Duration {
    std::env::var("LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS")
        .ok()
        .and_then(|ms| ms.trim().parse().ok())
        .map_or(r::STALL_TIMEOUT, Duration::from_millis)
}
#[cfg(not(feature = "acceptance"))]
fn stall_timeout() -> Duration {
    r::STALL_TIMEOUT
}
#[cfg(feature = "acceptance")]
fn test_roots() -> r::ResourceResult<Vec<reqwest::Certificate>> {
    let Some(path) = std::env::var_os("LIZZIEYZY_TAURI_TEST_CA") else {
        return Ok(Vec::new());
    };
    let pem = std::fs::read(path)?;
    Ok(vec![reqwest::Certificate::from_pem(&pem).map_err(http_error)?])
}
#[cfg(not(feature = "acceptance"))]
fn test_roots() -> r::ResourceResult<Vec<reqwest::Certificate>> {
    Ok(Vec::new())
}
/// An acceptance build's stand-ins for 下载源's built-in accelerators: `LIZZIEYZY_TAURI_TEST_DOWNLOAD_SITES`
/// lists `id=prefix` items separated by commas, each named by its id; an item whose prefix the
/// custom address check refuses is left out. When it is unset but `LIZZIEYZY_TAURI_RESOURCE_BASE`
/// or `LIZZIEYZY_TAURI_UPDATE_BASE` isolates requests to local servers, the built-in list is
/// cleared so local acceptance runs never fall back to live public accelerators. Otherwise the
/// shipped built-in list stays.
#[cfg(feature = "acceptance")]
pub fn test_download_sites() -> Option<Vec<r::DownloadSite>> {
    let list = std::env::var("LIZZIEYZY_TAURI_TEST_DOWNLOAD_SITES").ok();
    resolve_test_download_sites(
        list.as_deref(),
        std::env::var_os("LIZZIEYZY_TAURI_RESOURCE_BASE").is_some(),
        std::env::var_os("LIZZIEYZY_TAURI_UPDATE_BASE").is_some(),
    )
}
#[cfg(feature = "acceptance")]
fn resolve_test_download_sites(
    sites_var: Option<&str>,
    resource_base_set: bool,
    update_base_set: bool,
) -> Option<Vec<r::DownloadSite>> {
    if let Some(list) = sites_var {
        return Some(
            list.split(',')
                .filter_map(|item| {
                    let (id, prefix) = item.trim().split_once('=')?;
                    let prefix = r::github_accelerator(prefix).ok().filter(|p| !p.is_empty())?;
                    Some(r::DownloadSite { id: id.into(), name: id.into(), prefix })
                })
                .collect(),
        );
    }
    if resource_base_set || update_base_set {
        return Some(Vec::new());
    }
    None
}
/// An acceptance build's stand-in for the website mirror: `LIZZIEYZY_TAURI_TEST_R2_BASE` is the
/// local server put in place of its root (an address the custom accelerator check accepts; the
/// paths under it stay the same), and `LIZZIEYZY_TAURI_TEST_R2` lists the parts approved there,
/// `releases` and `humansl`, separated by commas. Without a usable base no part of the mirror is
/// read when `LIZZIEYZY_TAURI_TEST_R2`, `LIZZIEYZY_TAURI_RESOURCE_BASE` or
/// `LIZZIEYZY_TAURI_UPDATE_BASE` is set, so an acceptance run on local servers never reaches the
/// real one. With none of them the shipped mirror stays.
#[cfg(feature = "acceptance")]
pub fn test_project_mirror() -> Option<r::ProjectMirror> {
    let isolated = ["LIZZIEYZY_TAURI_RESOURCE_BASE", "LIZZIEYZY_TAURI_UPDATE_BASE", "LIZZIEYZY_TAURI_TEST_R2"]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    let base = std::env::var("LIZZIEYZY_TAURI_TEST_R2_BASE").ok();
    let parts = std::env::var("LIZZIEYZY_TAURI_TEST_R2").unwrap_or_default();
    let closed = || r::ProjectMirror { releases: false, human_sl: false, ..r::ProjectMirror::builtin() };
    let Some(base) = base else {
        return isolated.then(closed);
    };
    let Some(root) = r::github_accelerator(&base).ok().filter(|root| !root.is_empty()) else {
        return Some(closed());
    };
    let approved = |part: &str| parts.split(',').any(|item| item.trim() == part);
    Some(r::ProjectMirror { root, releases: approved("releases"), human_sl: approved("humansl") })
}
/// The error with its causes (a connection failure says why), without the URL: a connection that
/// could not be made is unreachable or, answered with data that is not TLS, intercepted. A TLS
/// failure of an answering server (such as its certificate) and a timeout are neither: another
/// attempt would meet the same answer or wait as long again.
fn http_error(e: reqwest::Error) -> r::ResourceError {
    let e = e.without_url();
    let mut text = e.to_string();
    let mut tls = None;
    let mut cause = std::error::Error::source(&e);
    while let Some(c) = cause {
        text.push_str(": ");
        text.push_str(&c.to_string());
        tls = tls.or_else(|| rustls_error(c));
        cause = c.source();
    }
    match tls {
        Some(rustls::Error::InvalidMessage(rustls::InvalidMessage::InvalidContentType)) => {
            r::ResourceError::Intercepted(text)
        }
        Some(_) => r::ResourceError::Tls(text),
        None if e.is_redirect() && text.contains("Redirect to another site refused") => {
            r::ResourceError::RedirectRefused(text)
        }
        None if e.is_timeout() => r::ResourceError::TimedOut(text),
        None if e.is_connect() => r::ResourceError::Unreachable(text),
        _ => r::ResourceError::Invalid(text),
    }
}
/// The rustls error a cause is or wraps. The connector wraps it in `io::Error`s, which hide what
/// they wrap from `source`.
fn rustls_error<'a>(cause: &'a (dyn std::error::Error + 'static)) -> Option<&'a rustls::Error> {
    let mut error = cause;
    loop {
        if let Some(tls) = error.downcast_ref::<rustls::Error>() {
            return Some(tls);
        }
        error = error.downcast_ref::<io::Error>().and_then(io::Error::get_ref)?;
    }
}
impl r::Fetch for HttpFetch {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range(url, start.map(|s| (s, None)))
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range(url, Some((start, Some(end_inclusive))))
    }
}
#[cfg(feature = "acceptance")]
fn download_url(url: &str) -> String {
    if let Ok(base) = std::env::var("LIZZIEYZY_TAURI_RESOURCE_BASE") {
        // Preserve filenames for local fault/slow-download fixtures; never changes pinned digests.
        if (url.starts_with("https://github.com/") && url.contains("/releases/download/"))
            || url.starts_with(r::OFFICIAL_MODEL_PREFIX)
            || url.starts_with("https://media.katagotraining.org/uploaded/networks/models_extra/")
        {
            if let Some(name) = url.rsplit('/').next() {
                return format!("{}/{name}", base.trim_end_matches('/'));
            }
        }
    }
    url.into()
}
#[cfg(not(feature = "acceptance"))]
fn download_url(url: &str) -> String {
    url.into()
}

struct CancelProbe {
    base: r::StdProbe,
    cancel: Arc<AtomicBool>,
}
impl r::Probe for CancelProbe {
    fn run(&self, program: &str, args: &[String], timeout: Duration) -> io::Result<r::ProbeOutput> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        let path = Path::new(program);
        let executable = if path.components().count() > 1 {
            std::fs::canonicalize(path)?
        } else {
            path.into()
        };
        let mut command = Command::new(&executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(parent) = executable.parent().filter(|p| !p.as_os_str().is_empty()) {
            command.current_dir(parent);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
            let mut paths = self.base.library_dirs.clone();
            if let Some(p) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&p));
            }
            command.env("PATH", std::env::join_paths(paths).map_err(io::Error::other)?);
        }
        let mut children = CHILDREN.lock().unwrap();
        if self.cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        let mut child = command.spawn()?;
        let readers = [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|mut stream| {
            thread::spawn(move || {
                let mut saved = Vec::new();
                let mut buffer = [0; 8192];
                while let Ok(n) = stream.read(&mut buffer) {
                    if n == 0 {
                        break;
                    }
                    let keep = n.min((4 * 1024 * 1024usize).saturating_sub(saved.len()));
                    saved.extend_from_slice(&buffer[..keep]);
                }
                String::from_utf8_lossy(&saved).into_owned()
            })
        })
        .collect::<Vec<_>>();
        let child = Arc::new(Mutex::new(child));
        children.retain(|p| p.strong_count() > 0);
        children.push(Arc::downgrade(&child));
        drop(children);
        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            let mut process = child.lock().unwrap();
            if let Some(status) = process.try_wait()? {
                break status;
            }
            if self.cancel.load(Ordering::Acquire) || started.elapsed() >= timeout {
                timed_out = started.elapsed() >= timeout;
                let _ = process.kill();
                break process.wait()?;
            }
            drop(process);
            thread::sleep(Duration::from_millis(25));
        };
        let mut texts = readers.into_iter().map(|h| h.join().unwrap_or_default());
        Ok(r::ProbeOutput {
            exit_code: status.code(),
            stdout: texts.next().unwrap_or_default(),
            stderr: texts.next().unwrap_or_default(),
            timed_out,
        })
    }
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        r::Probe::read_file(&self.base, path)
    }
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        r::Probe::list_dir(&self.base, path)
    }
    fn env_var(&self, key: &str) -> Option<String> {
        r::Probe::env_var(&self.base, key)
    }
    fn logical_cpus(&self) -> Option<u32> {
        r::Probe::logical_cpus(&self.base)
    }
    fn cpu_avx2_fma(&self) -> Option<bool> {
        r::Probe::cpu_avx2_fma(&self.base)
    }
    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        r::Probe::read_link(&self.base, path)
    }
}
async fn choose(app: &AppHandle, kind: &str, start: Option<PathBuf>) -> Result<Option<String>, ApiError> {
    let dialog = app.dialog().clone();
    let kind = kind.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let mut b = dialog.file();
        b = match kind.as_str() {
            // KataGo's ONNX Runtime and TensorRT builds and KataGomo also read .onnx; HumanSL models stay gzip.
            "import-weight" => b.add_filter("*.bin.gz / *.txt.gz / *.onnx", &["gz", "onnx"]),
            "weight" => b.add_filter("*.bin.gz / *.txt.gz", &["gz"]),
            "package" => b.add_filter("*.zip", &["zip"]),
            "config" => b.add_filter("*.cfg", &["cfg"]),
            _ => {
                #[cfg(windows)]
                {
                    b = b.add_filter("KataGo executable", &["exe", "bat"]);
                }
                b
            }
        };
        if let Some(start) = start {
            b = b.set_directory(start);
        }
        b.blocking_pick_file()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(error)
}
async fn complete_local_choice(
    app: &AppHandle,
    mut c: lizzie_core::api::LocalEngineChoice,
) -> Result<Option<lizzie_core::api::LocalEngineChoice>, ApiError> {
    if c.executable.is_none() {
        c.executable = choose(app, "executable", None).await?;
    }
    let Some(executable) = &c.executable else {
        return Ok(None);
    };
    let parent = Path::new(executable).parent().map(Path::to_path_buf);
    let directory = parent.clone();
    let found = tauri::async_runtime::spawn_blocking(move || {
        let mut config = None;
        let mut weight = None;
        if let Some(dir) = directory {
            for name in ["gtp.cfg", "default_gtp.cfg"] {
                let p = dir.join(name);
                if p.is_file() {
                    config = Some(p.to_string_lossy().into_owned());
                    break;
                }
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                weight = entries
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .find(|p| {
                        let s = p.to_string_lossy();
                        s.ends_with(".bin.gz") || s.ends_with(".txt.gz")
                    })
                    .map(|p| p.to_string_lossy().into_owned());
            }
        }
        (config, weight)
    })
    .await
    .map_err(error)?;
    c.config = c.config.or(found.0);
    c.weight = c.weight.or(found.1);
    if c.config.is_none() {
        c.config = choose(app, "config", parent.clone()).await?;
    }
    if c.config.is_none() {
        return Ok(None);
    }
    if c.weight.is_none() {
        c.weight = choose(app, "import-weight", parent).await?;
    }
    if c.weight.is_none() {
        return Ok(None);
    }
    Ok(Some(c))
}
fn launch_speed_test(app: AppHandle, shared: State, job: SpeedTestJob) {
    register(&job.cancel);
    thread::spawn(move || {
        let fetch = match CancelHttpFetch::new(&job.network, job.cancel.clone()) {
            Ok(fetch) => fetch,
            Err(e) => {
                shared.log.warn(&format!(
                    "download speed test: client setup failed: {}",
                    lizzie_core::sanitize::sanitize(&e.to_string())
                ));
                let failure = match e {
                    r::ResourceError::InvalidProxy(_) => r::SpeedTestFailure::InvalidProxy,
                    _ => r::SpeedTestFailure::Other,
                };
                if shared
                    .workbench
                    .lock()
                    .unwrap()
                    .complete_download_speed_test(job.id, Some(failure))
                {
                    crate::publish(&app, &shared);
                }
                return;
            }
        };
        let clock = shared.workbench.lock().unwrap().route_clock();
        r::run_speed_test(
            &job.candidates,
            &job.target,
            job.max_bytes,
            &fetch,
            clock.as_ref(),
            &job.cancel,
            |index, entry, detail| {
                if entry.status == r::SpeedTestEntryStatus::Done {
                    let current_network = shared.workbench.lock().unwrap().resource_network();
                    let env = crate::network_env::capture(&current_network);
                    let mut wb = shared.workbench.lock().unwrap();
                    if wb.resource_network() == current_network {
                        wb.sync_network_environment(env);
                    }
                }
                let changed = shared
                    .workbench
                    .lock()
                    .unwrap()
                    .update_download_speed_test(job.id, index, entry, detail.as_deref());
                if changed {
                    crate::publish(&app, &shared);
                }
            },
        );
        if shared
            .workbench
            .lock()
            .unwrap()
            .complete_download_speed_test(job.id, None)
        {
            crate::publish(&app, &shared);
        }
    });
}

#[cfg_attr(not(feature = "acceptance"), allow(unused_mut))]
fn launch(app: AppHandle, shared: State, mut job: ResourceJob, network: NetworkSettings) {
    #[cfg(feature = "acceptance")]
    if let Ok(path) = std::env::var("LIZZIEYZY_TAURI_RESOURCE_CATALOG") {
        if let Ok(json) = std::fs::read_to_string(&path) {
            if let Ok(catalog) = r::Catalog::from_json(&json) {
                job.catalog = catalog;
            }
        }
    }
    register(&job.cancel);
    thread::spawn(move || {
        let probe = CancelProbe {
            base: r::StdProbe::with_library_dirs(vec![job.store.runtime_dir()]),
            cancel: job.cancel.clone(),
        };
        let mut last = Instant::now() - Duration::from_secs(1);
        let clock = job.route_clock.clone();
        let policy = adaptive_policy();
        let mut run = match CancelHttpFetch::for_download(&network, job.cancel.clone()) {
            Ok(fetch) => run_resource_job_adaptive(&job, &fetch, clock.as_ref(), &policy, &probe, |phase, p| {
                let terminal_or_switched = p.total == Some(p.bytes) || p.switched.is_some();
                if last.elapsed() >= Duration::from_millis(120) || terminal_or_switched || phase != "downloading" {
                    let changed = shared
                        .workbench
                        .lock()
                        .unwrap()
                        .resource_download_progress(job.id, phase, &p);
                    if changed {
                        crate::publish(&app, &shared);
                    }
                    last = Instant::now();
                }
            }),
            Err(e) => ResourceRun::from(Err(e)),
        };
        // A late stop must not replace the install result carrying the rollback report.
        if job.cancel.load(Ordering::Acquire) && matches!(&run.result, Err(e) if !matches!(e, r::ResourceError::KeptConfigs { .. })) {
            run.result = Err(r::ResourceError::Cancelled);
        }
        let current_network = shared.workbench.lock().unwrap().resource_network();
        let current_env = crate::network_env::capture(&current_network);
        let changed = {
            let mut wb = shared.workbench.lock().unwrap();
            if wb.resource_network() == current_network {
                wb.sync_network_environment(current_env);
            }
            wb.complete_resource_task(job.id, run)
        };
        if changed {
            crate::publish(&app, &shared);
        }
    });
}
/// Startup detection only: no download, verification, benchmark or profile mutation.
pub fn startup(app: AppHandle, shared: State) {
    let started = {
        let mut wb = shared.workbench.lock().unwrap();
        let network = wb.resource_network();
        wb.begin_resource_task(ResourceCommand::Inspect { refresh: false })
            .map(|job| (job, network))
    };
    if let Ok((job, network)) = started {
        launch(app, shared, job, network);
    }
}

/// 引擎列表 › 从已下载资源新建: the profile 确认引擎配置 would add for an installed package, a
/// downloaded weight and the shared GTP config (`resources::new_profile`), for the list to hold as an
/// unsaved entry. Nothing is saved and the engine is not checked; an error is the message key of
/// why the files cannot make one.
#[tauri::command]
pub async fn engine_from_resources(
    state: tauri::State<'_, State>,
    engine: ResourceEngineChoice,
    weight: String,
) -> Result<lizzie_core::engine::profile::EngineProfile, String> {
    let store = state.workbench.lock().unwrap().resource_store();
    let invalid = || r::SetupRefusal::Invalid.message_key().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let choice = prepare_resource_setup(engine, weight, None, r::SetupScope::Engine).map_err(|_| invalid())?;
        r::new_profile(&choice, store.root()).map_err(|refusal| refusal.message_key().to_string())
    })
    .await
    .map_err(|_| invalid())?
}

pub async fn dispatch(app: AppHandle, shared: State, mut op: ResourceCommand) -> Result<CommandResult, ApiError> {
    match op {
        ResourceCommand::CancelTask { task } => {
            let result = shared.workbench.lock().unwrap().cancel_resource_task(task);
            crate::publish(&app, &shared);
            return Ok(response(result));
        }
        ResourceCommand::RefreshRemoteWeights => {
            let started = {
                let mut wb = shared.workbench.lock().unwrap();
                wb.begin_remote_weights().map(|id| (id, wb.resource_network()))
            };
            if let Some((id, network)) = started {
                crate::publish(&app, &shared);
                thread::spawn(move || {
                    let result = HttpFetch::new(&network).and_then(|fetch| fetch_remote_weights(&fetch));
                    if shared.workbench.lock().unwrap().complete_remote_weights(id, result) {
                        crate::publish(&app, &shared);
                    }
                });
            }
            return Ok(response(ResourceResult::Done));
        }
        ResourceCommand::SetNetworkProxy { settings } => {
            let result = shared.workbench.lock().unwrap().set_resource_proxy(settings)?;
            crate::publish(&app, &shared);
            return Ok(response(result));
        }
        ResourceCommand::SetDownloadSource { settings, expected } => {
            let result = shared.workbench.lock().unwrap().set_download_source(settings, &expected)?;
            crate::publish(&app, &shared);
            return Ok(response(result));
        }
        ResourceCommand::StartDownloadSpeedTest { settings } => {
            let network = shared.workbench.lock().unwrap().resource_network();
            let env = crate::network_env::capture(&network);
            let started = {
                let mut wb = shared.workbench.lock().unwrap();
                if wb.resource_network() == network {
                    wb.sync_network_environment(env);
                }
                wb.start_download_speed_test(settings)
            };
            match started {
                Err(result) => return Ok(response(result)),
                Ok(job) => {
                    let task = job.id;
                    crate::publish(&app, &shared);
                    launch_speed_test(app, shared, job);
                    return Ok(response(ResourceResult::Started { task }));
                }
            }
        }
        ResourceCommand::CancelDownloadSpeedTest { run } => {
            let result = shared.workbench.lock().unwrap().cancel_download_speed_test(run);
            crate::publish(&app, &shared);
            return Ok(response(result));
        }
        ResourceCommand::ApplySetup {
            plan,
            make_default,
            switch_now,
            name,
        } => {
            let result = shared
                .workbench
                .lock()
                .unwrap()
                .apply_resource_setup(plan, make_default, switch_now, name.as_deref())?;
            crate::publish(&app, &shared);
            return Ok(response(result));
        }
        ResourceCommand::PlanSetup { engine, weight, scope } => {
            let version = shared
                .workbench
                .lock()
                .unwrap()
                .resource_verified_version(&engine.executable);
            let choice = tauri::async_runtime::spawn_blocking(move || prepare_resource_setup(engine, weight, version, scope))
                .await
                .map_err(error)?
                .map_err(error)?;
            let result = shared.workbench.lock().unwrap().plan_resource_setup(choice);
            return Ok(response(result));
        }
        ResourceCommand::OpenResourceFolder => {
            let root = shared.workbench.lock().unwrap().resource_store().root().to_path_buf();
            let path = tauri::async_runtime::spawn_blocking(move || {
                std::fs::create_dir_all(&root)?;
                Ok::<_, io::Error>(root.to_string_lossy().into_owned())
            })
            .await
            .map_err(error)?
            .map_err(error)?;
            app.opener().open_path(path, None::<&str>).map_err(error)?;
            return Ok(response(ResourceResult::Done));
        }
        ResourceCommand::OpenWeightSource { ref name } => {
            // The address comes from the loaded list, bound to the name; none is taken from the caller.
            let Some(url) = shared.workbench.lock().unwrap().official_weight_source(name) else {
                return Ok(response(refused("AutoSetup.downloadFailed")));
            };
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|_| ApiError::new(ErrorKind::Unavailable, "AutoSetup.openBrowserUnsupported"))?;
            return Ok(response(ResourceResult::Done));
        }
        ResourceCommand::CleanNvidiaCache { confirmed: false } => {
            let store = shared.workbench.lock().unwrap().resource_store();
            let bytes = tauri::async_runtime::spawn_blocking(move || store.runtime_cache_size())
                .await
                .map_err(error)?
                .map_err(error)?;
            return Ok(response(ResourceResult::CacheSize { bytes }));
        }
        ResourceCommand::ChooseLocalEngine { choice } => {
            let Some(choice) = complete_local_choice(&app, choice).await? else {
                return Ok(response(ResourceResult::Cancelled));
            };
            op = ResourceCommand::ChooseLocalEngine { choice };
        }
        ResourceCommand::ImportPackage {
            path,
            backend,
            confirmed,
        } => {
            let path = match path {
                Some(p) => Some(p),
                None => choose(&app, "package", None).await?,
            };
            let Some(path) = path else {
                return Ok(response(ResourceResult::Cancelled));
            };
            op = ResourceCommand::ImportPackage {
                path: Some(path),
                backend,
                confirmed,
            };
        }
        ResourceCommand::ImportWeight { path } => {
            let path = match path {
                Some(p) => Some(p),
                None => choose(&app, "import-weight", None).await?,
            };
            let Some(path) = path else {
                return Ok(response(ResourceResult::Cancelled));
            };
            op = ResourceCommand::ImportWeight { path: Some(path) };
        }
        ResourceCommand::ImportHumanSlModel { path } => {
            let path = match path {
                Some(p) => Some(p),
                None => choose(&app, "weight", None).await?,
            };
            let Some(path) = path else { return Ok(response(ResourceResult::Cancelled)); };
            op = ResourceCommand::ImportHumanSlModel { path: Some(path) };
        }
        ResourceCommand::EnableTensorRt | ResourceCommand::SwitchBackToCuda => {
            if !cfg!(windows) {
                return Ok(response(refused("AutoSetup.tensorRtNotApplicable")));
            }
            let (engine, weight, version) = {
                let tensor = matches!(op, ResourceCommand::EnableTensorRt);
                let wb = shared.workbench.lock().unwrap();
                let v = wb.resource_snapshot();
                let asset = if tensor { "windows-tensorrt" } else { "windows-nvidia" };
                let Some(package) = v
                    .inventory
                    .packages
                    .iter()
                    .find(|p| v.packages.iter().any(|a| a.id == asset && p.is_current(a)))
                else {
                    return Ok(response(refused("AutoSetup.tensorRtEngineMissing")));
                };
                let Some(weight) = v.current_setup.weight.clone() else {
                    return Ok(response(refused("AutoSetup.tensorRtMissingWeight")));
                };
                let engine = ResourceEngineChoice {
                    asset_id: asset.into(),
                    executable: package.executable.to_string_lossy().into_owned(),
                    config: v
                        .inventory
                        .gtp_config
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    backend: None,
                    update_profile_id: if v.current_setup.managed {
                        v.current_setup.profile_id
                    } else {
                        None
                    },
                };
                let version = wb.resource_verified_version(&engine.executable);
                (engine, weight, version)
            };
            let choice = tauri::async_runtime::spawn_blocking(move || prepare_resource_setup(engine, weight, version, r::SetupScope::Engine))
                .await
                .map_err(error)?
                .map_err(error)?;
            return Ok(response(shared.workbench.lock().unwrap().plan_resource_setup(choice)));
        }
        _ => {}
    }
    let current_network = shared.workbench.lock().unwrap().resource_network();
    let current_env = crate::network_env::capture(&current_network);
    let started = {
        let mut wb = shared.workbench.lock().unwrap();
        if wb.resource_network() == current_network {
            wb.sync_network_environment(current_env);
        }
        let network = wb.resource_network();
        wb.begin_resource_task(op).map(|job| (job, network))
    };
    match started {
        Err(result) => Ok(response(*result)),
        Ok((job, network)) => {
            let task = job.id;
            crate::publish(&app, &shared);
            launch(app, shared, job, network);
            Ok(response(ResourceResult::Started { task }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};

    fn failure(url: &str) -> r::ResourceError {
        let fetch = HttpFetch::new(&NetworkSettings::default()).unwrap();
        match r::Fetch::get(&fetch, url, None) {
            Ok(response) => panic!("HTTP {}", response.status),
            Err(e) => e,
        }
    }

    /// An HTTPS filter that intercepts the connection answers the TLS hello with a plain HTTP page.
    #[test]
    fn https_answered_without_tls_is_intercepted() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let filter = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut hello = [0; 2048];
            let _ = stream.read(&mut hello).unwrap();
            stream
                .write_all(b"HTTP/1.1 400 Bad request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });
        let error = failure(&format!("https://127.0.0.1:{port}/katago.zip"));
        filter.join().unwrap();
        assert!(matches!(error, r::ResourceError::Intercepted(_)), "{error:?}");
    }

    #[test]
    fn refused_connection_is_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let error = failure(&format!("http://127.0.0.1:{port}/katago.zip"));
        assert!(matches!(error, r::ResourceError::Unreachable(_)), "{error:?}");
    }

    mod failover {
        use super::super::*;
        use crate::test_https::{authority, closed_port_url, Answer, Server, PATIENCE};
        use sha2::{Digest, Sha256};

        /// Waits [`PATIENCE`] for data before it gives an address up (the product waits
        /// [`r::STALL_TIMEOUT`]).
        fn client() -> HttpFetch {
            HttpFetch::build(&NetworkSettings::default(), PATIENCE, vec![authority()]).unwrap()
        }
        fn package() -> Arc<Vec<u8>> {
            Arc::new((0..300_000u32).map(|i| (i * 7 % 251) as u8).collect())
        }
        fn spec(urls: Vec<String>, data: &[u8]) -> r::DownloadSpec {
            r::DownloadSpec {
                urls,
                file_name: "katago.zip".into(),
                size: Some(data.len() as u64),
                sha256: Some(format!("{:x}", Sha256::digest(data))),
            }
        }
        /// Each address tried, with the kind of failure it was given up for ([`kind`]).
        type Sources = Vec<(String, Option<String>)>;
        /// A failure's kind, with the HTTP status where there is one.
        fn kind(e: &r::ResourceError) -> String {
            match e {
                r::ResourceError::Unreachable(_) => "Unreachable".into(),
                r::ResourceError::TimedOut(_) => "TimedOut".into(),
                r::ResourceError::Interrupted(_) => "Interrupted".into(),
                r::ResourceError::Http(status) => format!("Http({status})"),
                r::ResourceError::Integrity { .. } => "Integrity".into(),
                r::ResourceError::Cancelled => "Cancelled".into(),
                other => format!("{other:?}"),
            }
        }
        /// One download through the client under test, with what became of each address.
        fn run(dir: &Path, spec: &r::DownloadSpec, cancel: &AtomicBool) -> (r::ResourceResult<r::Downloaded>, Sources) {
            let mut sources = Vec::new();
            let result = r::download(&client(), dir, spec, cancel, |_| {}, |url, e| {
                sources.push((url.to_string(), e.map(kind)))
            });
            (result, sources)
        }

        #[test]
        fn ignored_range_requires_a_valid_first_chunk_before_replacing_the_prefix() {
            let data = package();
            let binary = |body| Answer::Raw200 { content_type: "application/octet-stream".into(), body };
            let page = |header: &[u8]| {
                let mut bytes = header.to_vec();
                bytes.resize(data.len(), b' ');
                binary(Arc::new(bytes))
            };
            let server = Server::start(vec![
                ("/html", page(b"<!DOCTYPE html><html>Login</html>")),
                ("/json", page(br#"{"error":"not found"}"#)),
                ("/drop", Answer::Drop200(data.len())),
                ("/empty", Answer::Status(200)),
                ("/good", binary(data.clone())),
            ]);
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("katago.zip.part");
            let target = dir.path().join("katago.zip");
            std::fs::write(&part, &data[..80_000]).unwrap();
            std::fs::write(&target, b"previous").unwrap();
            let mut requests = Vec::new();
            for path in ["/html", "/json", "/drop", "/empty", "/good"] {
                let mut spec = spec(vec![server.url(path)], &data);
                if path == "/empty" {
                    spec.size = None;
                }
                let (result, _) = run(dir.path(), &spec, &AtomicBool::new(false));
                requests.push((path.to_owned(), Some(80_000)));
                assert_eq!(server.requests(), requests, "{path}: {result:?}, part exists: {}", part.exists());
                if path == "/good" {
                    result.unwrap();
                    assert_eq!(std::fs::read(&target).unwrap(), *data);
                    assert!(!part.exists());
                } else {
                    let err = result.unwrap_err();
                    if matches!(path, "/drop" | "/empty") {
                        assert!(matches!(err, r::ResourceError::Interrupted(_)), "{err:?}");
                    } else {
                        assert!(matches!(err, r::ResourceError::UnexpectedContent(_)), "{err:?}");
                    }
                    assert_eq!(std::fs::read(&part).unwrap(), data[..80_000]);
                    assert_eq!(std::fs::read(&target).unwrap(), b"previous");
                }
            }
        }

        #[test]
        fn ignored_range_bad_digest_discards_only_the_replacement() {
            let data = package();
            let mut corrupt = data.to_vec();
            corrupt[150_000] ^= 0xff;
            let server = Server::start(vec![(
                "/corrupt",
                Answer::Raw200 {
                    content_type: "application/octet-stream".into(),
                    body: Arc::new(corrupt),
                },
            )]);
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("katago.zip.part");
            let target = dir.path().join("katago.zip");
            std::fs::write(&part, &data[..80_000]).unwrap();
            std::fs::write(&target, b"previous").unwrap();
            let spec = spec(vec![server.url("/corrupt")], &data);
            let (result, _) = run(dir.path(), &spec, &AtomicBool::new(false));
            assert!(matches!(result, Err(r::ResourceError::Integrity { .. })));
            assert_eq!(server.requests(), [("/corrupt".into(), Some(80_000))]);
            assert!(!part.exists());
            assert_eq!(std::fs::read(target).unwrap(), b"previous");
        }

        #[test]
        fn ignored_range_cancelled_during_first_read_preserves_the_prefix() {
            struct CancelOnRead(Box<dyn Read + Send>, Arc<AtomicBool>);
            impl Read for CancelOnRead {
                fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                    assert!(!self.1.load(Ordering::Acquire), "read again after cancellation");
                    let n = self.0.read(&mut buf[..1])?;
                    assert!(n > 0);
                    self.1.store(true, Ordering::Release);
                    Ok(n)
                }
            }
            struct CancellingFetch(Arc<AtomicBool>);
            impl r::Fetch for CancellingFetch {
                fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
                    let mut response = client().get(url, start)?;
                    response.body = Box::new(CancelOnRead(response.body, self.0.clone()));
                    Ok(response)
                }
            }
            let data = package();
            let server = Server::start(vec![(
                "/full",
                Answer::Raw200 {
                    content_type: "application/octet-stream".into(),
                    body: data.clone(),
                },
            )]);
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("katago.zip.part");
            let target = dir.path().join("katago.zip");
            std::fs::write(&part, &data[..80_000]).unwrap();
            std::fs::write(&target, b"previous").unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = CancellingFetch(cancel.clone());
            let spec = spec(vec![server.url("/full"), server.url("/unused")], &data);
            let err = r::download(&fetch, dir.path(), &spec, &cancel, |_| {}, |_, _| {}).unwrap_err();
            assert!(matches!(err, r::ResourceError::Cancelled));
            assert_eq!(std::fs::read(target).unwrap(), b"previous");
            assert_eq!(std::fs::metadata(&part).unwrap().len(), 80_000);
            assert_eq!(std::fs::read(part).unwrap(), data[..80_000]);
            assert_eq!(server.requests(), [("/full".into(), Some(80_000))]);
        }

        /// The first address fails in each way that gives it up; the second delivers the file,
        /// continuing what arrived from the first when there is any, and the file is verified.
        #[test]
        fn each_failure_moves_to_the_next_address_which_continues_the_partial_file() {
            let data = package();
            let mut short = data[..data.len() - 1000].to_vec();
            short.extend_from_slice(&[0; 10]);
            let mut corrupt = data.to_vec();
            corrupt[150_000] ^= 0xff;
            let server = Server::start(vec![
                ("/silent", Answer::Silent),
                ("/stall", Answer::StallAfter(data.clone(), 100_000)),
                ("/missing", Answer::Status(404)),
                ("/short", Answer::File(Arc::new(short))),
                ("/corrupt", Answer::File(Arc::new(corrupt))),
                ("/good", Answer::File(data.clone())),
            ]);
            let cases: [(&str, String, &str, Option<u64>); 6] = [
                ("connect failure", closed_port_url("/refused"), "Unreachable", None),
                ("no answer", server.url("/silent"), "TimedOut", None),
                ("stall", server.url("/stall"), "Interrupted", Some(100_000)),
                ("HTTP 404", server.url("/missing"), "Http(404)", None),
                ("size", server.url("/short"), "Integrity", None),
                ("digest", server.url("/corrupt"), "Integrity", None),
            ];
            for (name, first, failed, resumed_at) in cases {
                let dir = tempfile::tempdir().unwrap();
                let before = server.requests().len();
                let (result, sources) = run(dir.path(), &spec(vec![first.clone(), server.url("/good")], &data), &AtomicBool::new(false));
                let done = result.unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(std::fs::read(&done.path).unwrap(), *data, "{name}");
                assert!(!dir.path().join("katago.zip.part").exists(), "{name}");
                assert_eq!(sources.len(), 2, "{name}: {sources:?}");
                assert_eq!(sources[0].0, first, "{name}");
                assert_eq!(sources[0].1.as_deref(), Some(failed), "{name}: {sources:?}");
                assert_eq!(sources[1], (server.url("/good"), None), "{name}");
                let good = server.requests()[before..].iter().filter(|(p, _)| p == "/good").cloned().collect::<Vec<_>>();
                assert_eq!(good, [("/good".to_string(), resumed_at)], "{name}");
            }
        }

        /// An accelerator's redirect to another site gives its address up before anything reaches
        /// that site, and the GitHub address delivers the file; a redirect within the
        /// accelerator's own site is followed.
        #[test]
        fn an_accelerator_redirects_only_within_its_own_site() {
            let data = package();
            let file = "https://github.com/o/r/releases/download/v1/katago.zip";
            let elsewhere = Server::start(vec![("/katago.zip", Answer::File(data.clone()))]);
            let github = Server::start(vec![("/katago.zip", Answer::File(data.clone()))]);
            let accelerator = Server::start(vec![
                (&format!("/away/{file}"), Answer::Redirect(elsewhere.url("/katago.zip"))),
                (&format!("/home/{file}"), Answer::Redirect("/cache/katago.zip".into())),
                ("/cache/katago.zip", Answer::File(data.clone())),
            ]);

            let away = accelerator.url(&format!("/away/{file}"));
            let dir = tempfile::tempdir().unwrap();
            let (result, sources) = run(dir.path(), &spec(vec![away.clone(), github.url("/katago.zip")], &data), &AtomicBool::new(false));
            assert_eq!(std::fs::read(result.unwrap().path).unwrap(), *data);
            assert_eq!(sources.len(), 2, "{sources:?}");
            assert_eq!(sources[0].0, away);
            assert!(sources[0].1.as_deref().is_some_and(|why| why.contains("Redirect to another site refused")), "{sources:?}");
            assert_eq!(sources[1], (github.url("/katago.zip"), None));
            assert!(elsewhere.requests().is_empty(), "{:?}", elsewhere.requests());

            let home = accelerator.url(&format!("/home/{file}"));
            let dir = tempfile::tempdir().unwrap();
            let (result, sources) = run(dir.path(), &spec(vec![home.clone(), github.url("/katago.zip")], &data), &AtomicBool::new(false));
            assert_eq!(std::fs::read(result.unwrap().path).unwrap(), *data);
            assert_eq!(sources, [(home, None)]);
            assert!(accelerator.requests().iter().any(|(path, _)| path == "/cache/katago.zip"));
            assert_eq!(github.requests(), [("/katago.zip".to_string(), None)]);
        }

        /// Every address failing fails the download with the last address's reason.
        #[test]
        fn when_every_address_fails_the_last_ones_reason_is_reported() {
            let data = package();
            let server = Server::start(vec![("/missing", Answer::Status(404)), ("/silent", Answer::Silent)]);
            let dir = tempfile::tempdir().unwrap();
            let urls = vec![server.url("/missing"), server.url("/silent")];
            let (result, sources) = run(dir.path(), &spec(urls.clone(), &data), &AtomicBool::new(false));
            let error = result.unwrap_err();
            assert!(error.to_string().contains("timed out"), "{error:?}");
            assert_eq!(sources.iter().map(|(u, _)| u.clone()).collect::<Vec<_>>(), urls);
            assert_eq!(sources[0].1.as_deref(), Some("Http(404)"));
            assert_eq!(sources[1].1, Some(kind(&error)));
        }

        /// Cancelling (as 暂停 and 取消 do) stops at the address under way, which is reported with
        /// the cancellation, keeps the partial file and tries no other address; the next download
        /// continues it from that address.
        #[test]
        fn cancelling_keeps_the_partial_file_and_the_next_download_continues_it() {
            let data = package();
            let server = Server::start(vec![("/a", Answer::File(data.clone())), ("/b", Answer::File(data.clone()))]);
            let dir = tempfile::tempdir().unwrap();
            let spec = spec(vec![server.url("/a"), server.url("/b")], &data);
            let cancel = AtomicBool::new(false);
            let mut sources = Vec::new();
            let result = r::download(
                &client(),
                dir.path(),
                &spec,
                &cancel,
                |p| {
                    if p.bytes > 0 {
                        cancel.store(true, Ordering::Relaxed)
                    }
                },
                |url, e| sources.push((url.to_string(), e.map(kind))),
            );
            assert!(matches!(result, Err(r::ResourceError::Cancelled)), "{result:?}");
            assert_eq!(sources, [(server.url("/a"), Some("Cancelled".to_string()))]);
            let kept = std::fs::metadata(dir.path().join("katago.zip.part")).unwrap().len();
            assert!(kept > 0 && kept < data.len() as u64, "{kept}");
            assert_eq!(server.requests(), [("/a".to_string(), None)]);

            let (result, sources) = run(dir.path(), &spec, &AtomicBool::new(false));
            assert_eq!(std::fs::read(result.unwrap().path).unwrap(), *data);
            assert_eq!(sources, [(server.url("/a"), None)]);
            assert_eq!(server.requests(), [("/a".to_string(), None), ("/a".to_string(), Some(kept))]);
        }

        /// The requests made from `before` on, each with the offset its `Range` asked for.
        fn since(server: &Server, before: usize) -> Vec<(String, Option<u64>)> {
            server.requests()[before..].to_vec()
        }

        /// An address that continues the partial file an earlier address of the same download
        /// left, and whose file then fails its check, downloads it once more from the start
        /// (without `Range`); only when that fails too does the next address get it. When every
        /// address fails, nothing is kept.
        #[test]
        fn a_file_continued_from_another_address_that_fails_its_check_is_downloaded_again_from_the_start() {
            let data = package();
            let other = Arc::new(data.iter().map(|b| b ^ 0x55).collect::<Vec<u8>>());
            let mut corrupt = data.to_vec();
            corrupt[250_000] ^= 0xff;
            let server = Server::start(vec![
                ("/other", Answer::StallAfter(other, 100_000)),
                ("/good", Answer::File(data.clone())),
                ("/corrupt", Answer::File(Arc::new(corrupt))),
                ("/also-good", Answer::File(data.clone())),
            ]);

            let dir = tempfile::tempdir().unwrap();
            let before = server.requests().len();
            let (result, sources) = run(dir.path(), &spec(vec![server.url("/other"), server.url("/good")], &data), &AtomicBool::new(false));
            assert_eq!(std::fs::read(result.unwrap().path).unwrap(), *data);
            assert!(!dir.path().join("katago.zip.part").exists());
            assert_eq!(
                since(&server, before),
                [("/other".to_string(), None), ("/good".to_string(), Some(100_000)), ("/good".to_string(), None)]
            );
            assert_eq!(sources.len(), 2, "{sources:?}");
            assert_eq!(sources[0].1.as_deref(), Some("Interrupted"), "{sources:?}");
            assert_eq!(sources[1], (server.url("/good"), None));

            // From the start the address fails again: the next one delivers.
            let dir = tempfile::tempdir().unwrap();
            let before = server.requests().len();
            let urls = vec![server.url("/other"), server.url("/corrupt"), server.url("/also-good")];
            let (result, sources) = run(dir.path(), &spec(urls, &data), &AtomicBool::new(false));
            assert_eq!(std::fs::read(result.unwrap().path).unwrap(), *data);
            assert_eq!(
                since(&server, before),
                [
                    ("/other".to_string(), None),
                    ("/corrupt".to_string(), Some(100_000)),
                    ("/corrupt".to_string(), None),
                    ("/also-good".to_string(), None),
                ]
            );
            assert_eq!(sources[1].1.as_deref(), Some("Integrity"), "{sources:?}");
            assert_eq!(sources[2], (server.url("/also-good"), None));

            // No address delivers: the download fails and keeps nothing.
            let dir = tempfile::tempdir().unwrap();
            let before = server.requests().len();
            let urls = vec![server.url("/other"), server.url("/corrupt")];
            let (result, _) = run(dir.path(), &spec(urls, &data), &AtomicBool::new(false));
            assert!(matches!(result, Err(r::ResourceError::Integrity { .. })), "{result:?}");
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
            assert_eq!(
                since(&server, before),
                [("/other".to_string(), None), ("/corrupt".to_string(), Some(100_000)), ("/corrupt".to_string(), None)]
            );
        }

        /// A partial file this download did not write (left by an earlier run) is continued once:
        /// when the result fails its check, the address is not asked again from the start.
        #[test]
        fn a_partial_file_of_unknown_origin_that_fails_its_check_is_not_downloaded_again() {
            let data = package();
            let server = Server::start(vec![("/good", Answer::File(data.clone()))]);
            let dir = tempfile::tempdir().unwrap();
            let left: Vec<u8> = data[..100_000].iter().map(|b| b ^ 0x55).collect();
            std::fs::write(dir.path().join("katago.zip.part"), left).unwrap();
            let (result, sources) = run(dir.path(), &spec(vec![server.url("/good")], &data), &AtomicBool::new(false));
            assert!(matches!(result, Err(r::ResourceError::Integrity { .. })), "{result:?}");
            assert_eq!(server.requests(), [("/good".to_string(), Some(100_000))]);
            assert_eq!(sources.len(), 1, "{sources:?}");
            assert!(!dir.path().join("katago.zip.part").exists());
            assert!(!dir.path().join("katago.zip").exists());
        }
    }

    mod speed_test_https {
        use super::super::*;
        use crate::test_https::{authority, Answer, Server};
        use std::net::TcpListener;

        fn gzip_file(len: usize) -> Arc<Vec<u8>> {
            let mut data = vec![0x42u8; len];
            data[0] = 0x1f;
            data[1] = 0x8b;
            Arc::new(data)
        }

        fn target_for(url: String, size: u64) -> r::ProbeTarget {
            r::ProbeTarget {
                url,
                file_name: "b10c384h6nbttflrs.bin.gz".into(),
                expected_size: Some(size),
                expected_magic: Some(&[0x1f, 0x8b]),
            }
        }

        fn fetch_with(settings: &NetworkSettings, timeout: Duration, roots: Vec<reqwest::Certificate>, cancel: Arc<AtomicBool>) -> CancelHttpFetch {
            CancelHttpFetch::build(settings, timeout, roots, cancel).unwrap()
        }

        #[test]
        fn bounded_range_and_ignored_range_200_both_stop_at_one_mib() {
            let data = gzip_file(3 * 1024 * 1024);
            let server = Server::start(vec![
                ("/release.bin.gz", Answer::File(data.clone())),
                (
                    "/ignore-range.bin.gz",
                    Answer::Raw200 {
                        content_type: "application/octet-stream".into(),
                        body: data.clone(),
                    },
                ),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = fetch_with(&NetworkSettings::default(), Duration::from_secs(5), vec![authority()], cancel.clone());
            let clock = r::MonotonicClock::new();

            // 1. Standard 206 Partial Content bounded to 1 MiB.
            let t1 = target_for(server.url("/release.bin.gz"), data.len() as u64);
            let s1 = r::probe_url(&fetch, &clock, &t1.url, &t1, 0, r::MANUAL_PROBE_BYTES, &cancel).unwrap();
            assert_eq!(s1.bytes_read, r::MANUAL_PROBE_BYTES);
            assert!(s1.bytes_per_sec > 0);
            assert_eq!(server.requests()[0], ("/release.bin.gz".to_string(), Some(0)));

            // 2. Server ignores Range and answers 200 OK with 3 MiB: probe stops at 1 MiB.
            let t2 = target_for(server.url("/ignore-range.bin.gz"), data.len() as u64);
            let s2 = r::probe_url(&fetch, &clock, &t2.url, &t2, 0, r::MANUAL_PROBE_BYTES, &cancel).unwrap();
            assert_eq!(s2.bytes_read, r::MANUAL_PROBE_BYTES);
            assert!(s2.bytes_per_sec > 0);
        }

        #[test]
        fn rejects_html_login_fake_binary_bad_range_http_error_and_untrusted_tls() {
            let data = gzip_file(2 * 1024 * 1024);
            let html = Arc::new(b"<!DOCTYPE html><html><body>Login</body></html>".to_vec());
            let mut fake_bin = b"<!DOCTYPE html><html><body>Login</body></html>".to_vec();
            fake_bin.resize(data.len(), b' ');
            let server = Server::start(vec![
                ("/login", Answer::Raw200 { content_type: "text/html; charset=utf-8".into(), body: html }),
                ("/fake-bin", Answer::Raw200 { content_type: "application/octet-stream".into(), body: Arc::new(fake_bin) }),
                ("/bad-range", Answer::Bad206 { content_range: Some(format!("bytes 0-511/{}", data.len())), body: Arc::new(data[..512].to_vec()) }),
                ("/no-range", Answer::Bad206 { content_range: None, body: Arc::new(data[..1024].to_vec()) }),
                ("/err502", Answer::Status(502)),
                ("/good", Answer::File(data.clone())),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = fetch_with(&NetworkSettings::default(), Duration::from_secs(5), vec![authority()], cancel.clone());
            let clock = r::MonotonicClock::new();

            let check_err = |path: &str| {
                let t = target_for(server.url(path), data.len() as u64);
                r::probe_url(&fetch, &clock, &t.url, &t, 0, r::MANUAL_PROBE_BYTES, &cancel).unwrap_err()
            };
            assert!(matches!(check_err("/login"), r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::UnexpectedContent, .. }));
            assert!(matches!(check_err("/fake-bin"), r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::UnexpectedContent, .. }));
            assert!(matches!(check_err("/bad-range"), r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::InvalidRange, .. }));
            assert!(matches!(check_err("/no-range"), r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::InvalidRange, .. }));
            assert!(matches!(check_err("/err502"), r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::Http { status: 502 }, .. }));

            // Untrusted certificate (without test CA) fails with Tls.
            let untrusted = fetch_with(&NetworkSettings::default(), Duration::from_secs(5), Vec::new(), cancel.clone());
            let t = target_for(server.url("/good"), data.len() as u64);
            assert!(matches!(
                r::probe_url(&untrusted, &clock, &t.url, &t, 0, r::MANUAL_PROBE_BYTES, &cancel),
                Err(r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::Tls, .. })
            ));
        }

        #[test]
        fn accelerator_redirect_refused_and_manual_proxy_not_bypassed() {
            let data = gzip_file(2 * 1024 * 1024);
            let file = "https://github.com/lightvector/KataGo/releases/download/v1.17.1/b10c384h6nbttflrs.bin.gz";
            let elsewhere = Server::start(vec![("/file.bin.gz", Answer::File(data.clone()))]);
            let accel = Server::start(vec![
                (&format!("/away/{file}"), Answer::Redirect(elsewhere.url("/file.bin.gz"))),
                (&format!("/home/{file}"), Answer::Redirect("/cached.bin.gz".into())),
                ("/cached.bin.gz", Answer::File(data.clone())),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = fetch_with(&NetworkSettings::default(), Duration::from_secs(5), vec![authority()], cancel.clone());
            let clock = r::MonotonicClock::new();

            // Redirect to another third-party host is refused before contacting it.
            let t_away = target_for(accel.url(&format!("/away/{file}")), data.len() as u64);
            assert!(matches!(
                r::probe_url(&fetch, &clock, &t_away.url, &t_away, 0, r::MANUAL_PROBE_BYTES, &cancel),
                Err(r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::RedirectRefused, .. })
            ));
            assert!(elsewhere.requests().is_empty(), "third-party redirect target must receive zero requests");

            // Redirect within the same accelerator origin is followed and measured.
            let t_home = target_for(accel.url(&format!("/home/{file}")), data.len() as u64);
            let sample = r::probe_url(&fetch, &clock, &t_home.url, &t_home, 0, r::MANUAL_PROBE_BYTES, &cancel).unwrap();
            assert_eq!(sample.bytes_read, r::MANUAL_PROBE_BYTES);

            // Unreachable manual proxy fails without sending a direct request to the target server.
            let closed_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let bad_proxy = NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_host: "127.0.0.1".into(),
                proxy_port: closed_port,
            };
            let proxy_fetch = fetch_with(&bad_proxy, Duration::from_secs(5), vec![authority()], cancel.clone());
            let before = elsewhere.requests().len();
            let t_direct = target_for(elsewhere.url("/file.bin.gz"), data.len() as u64);
            assert!(matches!(
                r::probe_url(&proxy_fetch, &clock, &t_direct.url, &t_direct, 0, r::MANUAL_PROBE_BYTES, &cancel),
                Err(r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::Unreachable, .. })
            ));
            assert_eq!(elsewhere.requests().len(), before, "unreachable manual proxy must never fall back to direct");
        }

        #[test]
        fn cancel_aborts_silent_server_immediately() {
            let server = Server::start(vec![("/silent", Answer::Silent)]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = fetch_with(&NetworkSettings::default(), Duration::from_secs(10), vec![authority()], cancel.clone());
            let cancel_soon = cancel.clone();
            let stopper = thread::spawn(move || {
                thread::sleep(Duration::from_millis(80));
                cancel_soon.store(true, Ordering::Release);
            });
            let started = Instant::now();
            let t = target_for(server.url("/silent"), 2 * 1024 * 1024);
            let err = r::probe_url(&fetch, &r::MonotonicClock::new(), &t.url, &t, 0, r::MANUAL_PROBE_BYTES, &cancel).unwrap_err();
            stopper.join().unwrap();
            assert_eq!(err, r::ProbeOutcomeError::Cancelled);
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "cancel should abort silent probe quickly, took {:?}",
                started.elapsed()
            );
        }
    }

    mod adaptive_https {
        use super::super::*;
        use crate::test_https::{authority, Answer, Server, REFUSAL};
        use lizzie_core::settings::{DownloadSettings, DownloadSource};
        use sha2::{Digest, Sha256};
        use std::io::Write;
        use std::net::TcpListener;

        fn package() -> Arc<Vec<u8>> {
            Arc::new((0..300_000u32).map(|i| ((i * 13 + 7) % 251) as u8).collect())
        }

        fn spec_for(urls: Vec<String>, data: &[u8]) -> r::DownloadSpec {
            r::DownloadSpec {
                urls,
                file_name: "katago.zip".into(),
                size: Some(data.len() as u64),
                sha256: Some(format!("{:x}", Sha256::digest(data))),
            }
        }

        /// The product's waits, without retries: an address is given up only for what it answers or
        /// for closing the connection, however long a busy computer takes to connect.
        fn patient_policy() -> r::AdaptivePolicy {
            r::AdaptivePolicy {
                connect_retries: 0,
                retry_delay: Duration::ZERO,
                ..r::AdaptivePolicy::default()
            }
        }

        /// Short waits, for tests in which a wait running out is what happens.
        fn short_policy() -> r::AdaptivePolicy {
            r::AdaptivePolicy {
                connect_slow_threshold: Duration::from_millis(300),
                no_data_switch_timeout: Duration::from_millis(500),
                stall_timeout: Duration::from_millis(1200),
                probe_timeout: Duration::from_millis(800),
                connect_retries: 0,
                retry_delay: Duration::ZERO,
                ..r::AdaptivePolicy::default()
            }
        }

        /// [`short_policy`] with only a transfer without data starting a probe wave and only the
        /// wave's end changing the source: neither a slow connection nor the transfer's own stall
        /// limit, which in [`short_policy`] comes before a wave with a silent source has ended.
        fn wave_only_policy() -> r::AdaptivePolicy {
            r::AdaptivePolicy {
                connect_slow_threshold: Duration::from_secs(60),
                stall_timeout: Duration::from_secs(60),
                ..short_policy()
            }
        }

        /// A wait that nothing ends lasts until the test server gives the silent connection up after
        /// 10 s. Less than that, and more than the steps below take on a busy computer that is slow
        /// to flush the partial file to its disk.
        const HUNG: Duration = Duration::from_secs(8);

        fn client(settings: &NetworkSettings, roots: Vec<reqwest::Certificate>, cancel: Arc<AtomicBool>) -> CancelHttpFetch {
            CancelHttpFetch::build_adaptive(settings, roots, cancel).unwrap()
        }

        fn short_resume_server(data: &Arc<Vec<u8>>) -> Server {
            Server::start(vec![
                (
                    "/short",
                    Answer::Bad206 {
                        content_range: Some(format!("bytes 80000-89999/{}", data.len())),
                        body: Arc::new(data[80_000..90_000].to_vec()),
                    },
                ),
                ("/good", Answer::File(data.clone())),
            ])
        }

        #[test]
        fn short_resume_keeps_the_original_offset_for_the_next_source() {
            let data = package();
            let server = short_resume_server(&data);
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("katago.zip.part");
            let target = dir.path().join("katago.zip");
            std::fs::write(&part, &data[..80_000]).unwrap();
            std::fs::write(&target, b"previous").unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());
            let urls = vec![server.url("/short"), server.url("/good")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(
                server.requests(),
                [("/short".into(), Some(80_000)), ("/good".into(), Some(80_000))]
            );
            assert_eq!(std::fs::read(target).unwrap(), *data);
            assert!(!part.exists());
        }

        #[test]
        fn short_resume_leaves_the_prefix_and_target_intact_in_download() {
            let data = package();
            let server = short_resume_server(&data);
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("katago.zip.part");
            let target = dir.path().join("katago.zip");
            std::fs::write(&part, &data[..80_000]).unwrap();
            std::fs::write(&target, b"previous").unwrap();
            let fetch = HttpFetch::build(&NetworkSettings::default(), HUNG, vec![authority()]).unwrap();
            let spec = spec_for(vec![server.url("/short")], &data);
            let err = r::download(&fetch, dir.path(), &spec, &AtomicBool::new(false), |_| {}, |_, _| {}).unwrap_err();
            assert_eq!(server.requests(), [("/short".into(), Some(80_000))]);
            assert_eq!(std::fs::read(target).unwrap(), b"previous");
            assert!(matches!(err, r::ResourceError::InvalidRange(_)), "{err:?}, part exists: {}", part.exists());
            assert_eq!(std::fs::read(part).unwrap(), data[..80_000]);
        }

        #[test]
        fn real_https_resume_ignored_range_200_bad_206_error_pages_404_tls_and_disconnect() {
            let data = package();
            let html = Arc::new(b"<!DOCTYPE html><html><body>Error 500</body></html>".to_vec());
            let mut fake_bin_html = b"<!DOCTYPE html><html><body>Login</body></html>".to_vec();
            fake_bin_html.resize(data.len(), b' ');
            let server = Server::start(vec![
                ("/drop", Answer::DropAfter(data.clone(), 100_000)),
                ("/ignore-range", Answer::Raw200 { content_type: "application/octet-stream".into(), body: data.clone() }),
                ("/bad-206", Answer::Bad206 { content_range: Some(format!("bytes 0-1023/{}", data.len())), body: Arc::new(data[..1024].to_vec()) }),
                ("/html-err", Answer::Raw200 { content_type: "text/html; charset=utf-8".into(), body: html }),
                ("/fake-bin-html", Answer::Raw200 { content_type: "application/octet-stream".into(), body: Arc::new(fake_bin_html) }),
                ("/missing", Answer::Status(404)),
                ("/good", Answer::File(data.clone())),
            ]);

            // 1. Mid-stream disconnect -> Bad206 -> HTML error -> fake-binary HTML -> 404 -> good resumes at 100_000!
            let dir = tempfile::tempdir().unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());
            let urls = vec![
                server.url("/drop"),
                server.url("/bad-206"),
                server.url("/html-err"),
                server.url("/fake-bin-html"),
                server.url("/missing"),
                server.url("/good"),
            ];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert!(
                server.requests().iter().any(|(p, r)| p == "/good" && *r == Some(100_000)),
                "good must resume from 100_000 after error pages/404/bad-206 left .part intact: {:?}",
                server.requests()
            );

            // 2. Ignored Range (200 OK) when .part already exists restarts cleanly from 0 with no duplicate bytes!
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("katago.zip.part"), &data[..80_000]).unwrap();
            let urls = vec![server.url("/ignore-range")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);

            // 3. Untrusted TLS certificate fails with Tls (preserving existing old target file), and
            // when a plain local HTTP fallback follows, resumes/delivers cleanly over HTTP too.
            let dir = tempfile::tempdir().unwrap();
            let old_target = dir.path().join("katago.zip");
            std::fs::write(&old_target, b"previous valid version").unwrap();
            let untrusted = client(&NetworkSettings::default(), Vec::new(), cancel.clone());
            let urls = vec![server.url("/good")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let err = r::download_adaptive(
                &untrusted,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap_err();
            assert!(matches!(err, r::ResourceError::Tls(_)), "{err:?}");
            assert_eq!(std::fs::read(&old_target).unwrap(), b"previous valid version");

            // Plain HTTP local server Range resume check.
            let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let http_port = http_listener.local_addr().unwrap().port();
            let http_data = data.clone();
            let http_seen = Arc::new(Mutex::new(None::<u64>));
            let http_seen_c = http_seen.clone();
            let http_srv = thread::spawn(move || {
                let (mut stream, _) = http_listener.accept().unwrap();
                let mut req = Vec::new();
                let mut b = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") && stream.read(&mut b).unwrap_or(0) == 1 {
                    req.push(b[0]);
                }
                let head = String::from_utf8_lossy(&req);
                let start = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("range")
                            .then(|| v.trim().strip_prefix("bytes=")?.split_once('-')?.0.parse::<u64>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                *http_seen_c.lock().unwrap() = Some(start);
                let body = &http_data[start as usize..];
                let total = http_data.len();
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{total}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    total - 1
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            });
            let dir_http = tempfile::tempdir().unwrap();
            std::fs::write(dir_http.path().join("katago.zip.part"), &data[..50_000]).unwrap();
            let urls = vec![server.url("/good"), format!("http://127.0.0.1:{http_port}/katago.zip")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &untrusted,
                &r::MonotonicClock::new(),
                dir_http.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            http_srv.join().unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert_eq!(*http_seen.lock().unwrap(), Some(50_000));
        }

        #[test]
        fn mixed_source_integrity_retries_current_once_then_falls_back_and_keeps_old_target() {
            let data = package();
            let wrong_prefix: Arc<Vec<u8>> = Arc::new(data.iter().map(|b| b ^ 0x55).collect());
            let mut corrupt = data.to_vec();
            corrupt[220_000] ^= 0xff;
            let server = Server::start(vec![
                ("/bad-prefix", Answer::DropAfter(wrong_prefix, 100_000)),
                ("/good", Answer::File(data.clone())),
                ("/corrupt", Answer::File(Arc::new(corrupt))),
                ("/fallback-good", Answer::File(data.clone())),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());

            // 1. Mixed source: bad-prefix drops at 100k -> good resumes at 100k -> integrity fails -> good retries ONCE from 0 -> succeeds!
            let dir = tempfile::tempdir().unwrap();
            let before = server.requests().len();
            let urls = vec![server.url("/bad-prefix"), server.url("/good")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert_eq!(
                server.requests()[before..],
                [
                    ("/bad-prefix".to_string(), None),
                    ("/good".to_string(), Some(100_000)),
                    ("/good".to_string(), None),
                ]
            );

            // 2. Mixed source where second is ALSO corrupt -> retries second once from 0 -> moves to third!
            let dir = tempfile::tempdir().unwrap();
            let before = server.requests().len();
            let urls = vec![server.url("/bad-prefix"), server.url("/corrupt"), server.url("/fallback-good")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert_eq!(
                server.requests()[before..],
                [
                    ("/bad-prefix".to_string(), None),
                    ("/corrupt".to_string(), Some(100_000)),
                    ("/corrupt".to_string(), None),
                    ("/fallback-good".to_string(), None),
                ]
            );

            // 3. Exhausted with corruption keeps existing old target untouched!
            let dir = tempfile::tempdir().unwrap();
            let old = dir.path().join("katago.zip");
            std::fs::write(&old, b"old intact file").unwrap();
            let urls = vec![server.url("/bad-prefix"), server.url("/corrupt")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let err = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap_err();
            assert!(matches!(err, r::ResourceError::Integrity { .. }), "{err:?}");
            assert_eq!(std::fs::read(&old).unwrap(), b"old intact file");
            assert!(!dir.path().join("katago.zip.part").exists());
        }

        #[test]
        fn pause_cancel_stops_transfer_and_probe_and_local_write_or_proxy_errors_do_not_fail_over() {
            let data = package();
            let server = Server::start(vec![
                ("/stall", Answer::StallAfter(data.clone(), 90_000)),
                ("/silent", Answer::Silent),
                ("/good", Answer::File(data.clone())),
            ]);

            // 1. Pause/Cancel stops BOTH stalled transfer and silent background probe promptly, retains .part, and resume continues from .part!
            let dir = tempfile::tempdir().unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());
            let urls = vec![server.url("/stall"), server.url("/silent")];
            let plan = r::DownloadPlan {
                candidates: vec![
                    r::DownloadCandidate {
                        url: urls[0].clone(),
                        tier: r::CandidateTier::Official,
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Github,
                            label: "GitHub".into(),
                            destination: "github.com".into(),
                        },
                    },
                    r::DownloadCandidate {
                        url: urls[1].clone(),
                        tier: r::CandidateTier::ThirdParty,
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Site { id: "silent".into() },
                            label: "Silent".into(),
                            destination: "silent.test".into(),
                        },
                    },
                ],
                adaptive: true,
            };
            // Cancels once the transfer has stalled and the probe waits for /silent. Neither wait would
            // end by itself before the server gives the connections up.
            let policy = r::AdaptivePolicy { probe_timeout: Duration::from_secs(60), ..wave_only_policy() };
            let (err, cancelled_at) = thread::scope(|scope| {
                let stopper = scope.spawn(|| {
                    let started = Instant::now();
                    while !server.requests().iter().any(|(path, _)| path == "/silent") && started.elapsed() < HUNG {
                        thread::sleep(Duration::from_millis(10));
                    }
                    cancel.store(true, Ordering::Release);
                    Instant::now()
                });
                let err = r::download_adaptive(
                    &fetch,
                    &r::MonotonicClock::new(),
                    dir.path(),
                    &spec_for(urls, &data),
                    &plan,
                    &policy,
                    &cancel,
                    |_| {},
                    |_| {},
                )
                .unwrap_err();
                (err, stopper.join().unwrap())
            });
            let took = cancelled_at.elapsed();
            assert!(matches!(err, r::ResourceError::Cancelled), "{err:?}");
            assert!(
                server.requests().iter().any(|(path, _)| path == "/silent"),
                "the background probe must be waiting when the download is cancelled"
            );
            assert!(took < HUNG, "took {took:?} to stop");
            assert_eq!(std::fs::metadata(dir.path().join("katago.zip.part")).unwrap().len(), 90_000);

            // Resume continues from retained 90_000 bytes!
            let cancel2 = Arc::new(AtomicBool::new(false));
            let fetch2 = client(&NetworkSettings::default(), vec![authority()], cancel2.clone());
            let before = server.requests().len();
            let urls2 = vec![server.url("/good")];
            let plan2 = r::DownloadPlan::from_urls(&urls2, false);
            let done = r::download_adaptive(
                &fetch2,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls2, &data),
                &plan2,
                &patient_policy(),
                &cancel2,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert_eq!(server.requests()[before..], [("/good".to_string(), Some(90_000))]);

            // 2. Local filesystem write error (directory blocking `.part`) aborts immediately with Io, NEVER tries second candidate!
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join("katago.zip.part")).unwrap();
            let before = server.requests().len();
            let urls = vec![server.url("/good"), server.url("/stall")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let err = r::download_adaptive(
                &fetch2,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel2,
                |_| {},
                |_| {},
            )
            .unwrap_err();
            assert!(matches!(err, r::ResourceError::Io(_)), "{err:?}");
            assert_eq!(
                server.requests()[before..],
                [("/good".to_string(), None)],
                "local Io error must not fail over to next candidate"
            );

            // 3. Invalid manual proxy (including malformed host characters — follow-up R05-5) produces InvalidProxy!
            for bad_proxy in [
                NetworkSettings {
                    proxy_mode: ProxyMode::Manual,
                    proxy_host: String::new(),
                    proxy_port: 8080,
                },
                NetworkSettings {
                    proxy_mode: ProxyMode::Manual,
                    proxy_host: "bad host with spaces".into(),
                    proxy_port: 8080,
                },
            ] {
                let err = CancelHttpFetch::build_adaptive(&bad_proxy, vec![authority()], cancel2.clone())
                    .err()
                    .expect("invalid manual proxy must fail client build");
                assert!(matches!(err, r::ResourceError::InvalidProxy(_)), "{err:?}");
            }
        }

        #[test]
        fn t6_adaptive_redirect_refused_and_manual_proxy_not_bypassed() {
            let data = package();
            let gh_file = "https://github.com/lightvector/KataGo/releases/download/v1.18.1/katago.zip";
            let elsewhere = Server::start(vec![("/evil.zip", Answer::File(data.clone()))]);
            let accel = Server::start(vec![
                (&format!("/away/{gh_file}"), Answer::Redirect(elsewhere.url("/evil.zip"))),
            ]);
            let good_fallback = Server::start(vec![("/katago.zip", Answer::File(data.clone()))]);

            let dir = tempfile::tempdir().unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());
            let urls = vec![accel.url(&format!("/away/{gh_file}")), good_fallback.url("/katago.zip")];
            let plan = r::DownloadPlan::from_urls(&urls, false);
            let done = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                &patient_policy(),
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap();
            assert_eq!(std::fs::read(&done.path).unwrap(), *data);
            assert!(elsewhere.requests().is_empty(), "disallowed redirect target must get zero requests");

            // Unreachable manual proxy fails without sending a direct request!
            let closed_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let unreachable_proxy = NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_host: "127.0.0.1".into(),
                proxy_port: closed_port,
            };
            let proxy_fetch = client(&unreachable_proxy, vec![authority()], cancel.clone());
            let before = good_fallback.requests().len();
            let dir = tempfile::tempdir().unwrap();
            let urls = vec![good_fallback.url("/katago.zip")];
            let plan = r::DownloadPlan::build(
                &urls[0],
                &[],
                &DownloadSettings { source: DownloadSource::Auto, custom_prefix: String::new() },
                &[],
            );
            let err = r::download_adaptive(
                &proxy_fetch,
                &r::MonotonicClock::new(),
                dir.path(),
                &spec_for(urls, &data),
                &plan,
                // The proxy's refusal comes before the wait for an answer ends.
                &r::AdaptivePolicy { stall_timeout: short_policy().stall_timeout + REFUSAL, ..short_policy() },
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap_err();
            assert!(matches!(err, r::ResourceError::Unreachable(_)), "{err:?}");
            assert_eq!(good_fallback.requests().len(), before, "unreachable manual proxy must never fall back to direct");
        }

        #[test]
        fn repro_r06_1_silent_probe_header_times_out_within_probe_timeout() {
            let data = package();
            let server = Server::start(vec![
                ("/silent", Answer::Silent),
                ("/good", Answer::File(data.clone())),
                ("/stalled", Answer::StallAfter(data.clone(), 64 * 1024)),
                ("/fail", Answer::Status(502)),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = client(&NetworkSettings::default(), vec![authority()], cancel.clone());
            let policy = short_policy();

            // (a) Multi-official parallel_probe with [Silent, Good] must finish quickly via Good, not hang!
            let dir_a = tempfile::tempdir().unwrap();
            let urls_a = vec![server.url("/silent"), server.url("/good")];
            let plan_a = r::DownloadPlan {
                candidates: vec![
                    r::DownloadCandidate {
                        url: urls_a[0].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Github,
                            label: "GitHub".into(),
                            destination: "github.com".into(),
                        },
                        tier: r::CandidateTier::Official,
                    },
                    r::DownloadCandidate {
                        url: urls_a[1].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::OfficialMirror,
                            label: "R2".into(),
                            destination: "r2.test".into(),
                        },
                        tier: r::CandidateTier::Official,
                    },
                ],
                adaptive: true,
            };
            let t0 = Instant::now();
            let done_a = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir_a.path(),
                &spec_for(urls_a, &data),
                &plan_a,
                &policy,
                &cancel,
                |_| {},
                |_| {},
            )
            .expect("parallel_probe must time out Silent candidate and download from Good");
            assert_eq!(std::fs::read(&done_a.path).unwrap(), *data);
            assert!(
                t0.elapsed() < HUNG,
                "parallel_probe hung on Silent candidate: {:?}",
                t0.elapsed()
            );

            // (b) Background ProbeWave during stalled primary with [Good, Silent] third-party sites
            //     must time out Silent and switch to Good quickly!
            let dir_b = tempfile::tempdir().unwrap();
            let urls_b = vec![server.url("/stalled"), server.url("/good"), server.url("/silent")];
            let plan_b = r::DownloadPlan {
                candidates: vec![
                    r::DownloadCandidate {
                        url: urls_b[0].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Github,
                            label: "GitHub".into(),
                            destination: "github.com".into(),
                        },
                        tier: r::CandidateTier::Official,
                    },
                    r::DownloadCandidate {
                        url: urls_b[1].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Site { id: "alpha".into() },
                            label: "alpha".into(),
                            destination: "alpha.test".into(),
                        },
                        tier: r::CandidateTier::ThirdParty,
                    },
                    r::DownloadCandidate {
                        url: urls_b[2].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Site { id: "beta".into() },
                            label: "beta".into(),
                            destination: "beta.test".into(),
                        },
                        tier: r::CandidateTier::ThirdParty,
                    },
                ],
                adaptive: true,
            };
            let mut silent_timed_out = false;
            let mut switches = Vec::new();
            let t1 = Instant::now();
            let done_b = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir_b.path(),
                &spec_for(urls_b, &data),
                &plan_b,
                &wave_only_policy(),
                &cancel,
                |_| {},
                |event| match event {
                    r::DownloadEvent::ProbeFailed { source, failure, .. } if source.label == "beta" => {
                        silent_timed_out = failure == r::SpeedTestFailure::TimedOut;
                    }
                    r::DownloadEvent::Switched { notice, .. } => switches.push((notice.to.label, notice.reason)),
                    _ => {}
                },
            )
            .expect("background ProbeWave must time out Silent sibling and switch to Good");
            assert_eq!(std::fs::read(&done_b.path).unwrap(), *data);
            assert!(silent_timed_out, "the wave must report the Silent sibling as timed out");
            assert_eq!(switches, [("alpha".to_string(), r::DownloadSwitchReason::Stalled)]);
            assert!(
                t1.elapsed() < HUNG,
                "background ProbeWave hung on Silent sibling: {:?}",
                t1.elapsed()
            );

            // (c) [Failed, Silent] terminates boundedly within probe_timeout instead of hanging!
            let dir_c = tempfile::tempdir().unwrap();
            let urls_c = vec![server.url("/fail"), server.url("/silent")];
            let plan_c = r::DownloadPlan {
                candidates: vec![
                    r::DownloadCandidate {
                        url: urls_c[0].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Github,
                            label: "GitHub".into(),
                            destination: "github.com".into(),
                        },
                        tier: r::CandidateTier::Official,
                    },
                    r::DownloadCandidate {
                        url: urls_c[1].clone(),
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Site { id: "beta".into() },
                            label: "beta".into(),
                            destination: "beta.test".into(),
                        },
                        tier: r::CandidateTier::ThirdParty,
                    },
                ],
                adaptive: true,
            };
            let t2 = Instant::now();
            let err_c = r::download_adaptive(
                &fetch,
                &r::MonotonicClock::new(),
                dir_c.path(),
                &spec_for(urls_c, &data),
                &plan_c,
                &policy,
                &cancel,
                |_| {},
                |_| {},
            )
            .unwrap_err();
            assert!(
                t2.elapsed() < HUNG,
                "exhausted [Failed, Silent] hung instead of timing out boundedly: {:?} ({err_c:?})",
                t2.elapsed()
            );

            // (d) Direct Fetch::get (used by fetch_text / NVIDIA manifests) against a Silent server
            //     enforces header_timeout and returns TimedOut instead of hanging indefinitely.
            let header_bounded = CancelHttpFetch::build_inner(
                &NetworkSettings::default(),
                Duration::from_secs(5),
                None,
                Some(Duration::from_millis(50)),
                Some(Duration::from_millis(300)),
                vec![authority()],
                cancel.clone(),
            )
            .unwrap();
            let t3 = Instant::now();
            let err_d = r::Fetch::get(&header_bounded, &server.url("/silent"), None)
                .err()
                .expect("silent header must time out");
            assert!(matches!(err_d, r::ResourceError::TimedOut(_)), "{err_d:?}");
            assert!(
                t3.elapsed() < HUNG,
                "direct get hung on Silent headers: {:?}",
                t3.elapsed()
            );
        }

        #[test]
        fn route_cache_reuses_fast_third_party_over_https_and_github_only_never_touches_cached_site() {
            use r::ProbeClock;
            let data = Arc::new((0..300_000u32).map(|i| ((i * 19 + 5) % 251) as u8).collect::<Vec<u8>>());
            let server = Server::start(vec![
                ("/gh/file1.zip", Answer::StallAfter(data.clone(), 16_384)),
                ("/gh/file2.zip", Answer::File(data.clone())),
                ("/gh/file3.zip", Answer::File(data.clone())),
                ("/alpha/file1.zip", Answer::File(data.clone())),
                ("/alpha/file2.zip", Answer::File(data.clone())),
                ("/alpha/file3.zip", Answer::File(data.clone())),
            ]);
            let cancel = Arc::new(AtomicBool::new(false));
            let fetch = CancelHttpFetch::build_adaptive(&NetworkSettings::default(), vec![authority()], cancel.clone()).unwrap();
            let clock = r::MonotonicClock::new();
            let policy = r::AdaptivePolicy {
                no_data_switch_timeout: Duration::from_millis(350),
                stall_timeout: Duration::from_millis(1200),
                connect_retries: 0,
                retry_delay: Duration::ZERO,
                ..r::AdaptivePolicy::default()
            };

            let make_auto_plan = |name: &str| r::DownloadPlan {
                candidates: vec![
                    r::DownloadCandidate {
                        url: server.url(&format!("/gh/{name}")),
                        tier: r::CandidateTier::Official,
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Github,
                            label: "GitHub".into(),
                            destination: "github.com".into(),
                        },
                    },
                    r::DownloadCandidate {
                        url: server.url(&format!("/alpha/{name}")),
                        tier: r::CandidateTier::ThirdParty,
                        source: r::DownloadSourceInfo {
                            kind: r::DownloadSourceKind::Site { id: "alpha".into() },
                            label: "alpha".into(),
                            destination: server.url("/alpha"),
                        },
                    },
                ],
                adaptive: true,
            };

            let mut mem = r::RouteMemory::new(r::NetworkEnvironment::default());
            let epoch = mem.epoch();
            let env = mem.environment().clone();

            // 1. Download 1: /gh/file1.zip stalls -> probes & switches to /alpha/file1.zip -> alpha cached.
            let plan1 = make_auto_plan("file1.zip");
            let (eff1, hints1) = mem.prepare_plan(&plan1, clock.now());
            let dir1 = tempfile::tempdir().unwrap();
            let (res1, obs1) = r::download_adaptive_with_route(
                &fetch,
                &clock,
                dir1.path(),
                &spec_for(eff1.urls(), &data),
                &eff1,
                &hints1,
                &policy,
                &cancel,
                |_| {},
                |_| {},
            );
            assert!(res1.is_ok(), "{res1:?}");
            assert!(mem.record_download(&obs1, epoch, &env, clock.now()));

            // 2. Download 2 (Auto): reuses cached alpha directly -> ZERO server requests to /gh/file2.zip!
            let before2 = server.requests().len();
            let plan2 = make_auto_plan("file2.zip");
            let (eff2, hints2) = mem.prepare_plan(&plan2, clock.now());
            assert_eq!(hints2.start_index, Some(1));
            let dir2 = tempfile::tempdir().unwrap();
            let (res2, obs2) = r::download_adaptive_with_route(
                &fetch,
                &clock,
                dir2.path(),
                &spec_for(eff2.urls(), &data),
                &eff2,
                &hints2,
                &policy,
                &cancel,
                |_| {},
                |_| {},
            );
            assert!(res2.is_ok(), "{res2:?}");
            assert!(mem.record_download(&obs2, epoch, &env, clock.now()));
            let reqs2 = &server.requests()[before2..];
            assert!(
                reqs2.iter().all(|(p, _)| p == "/alpha/file2.zip"),
                "Auto reuse must contact cached alpha alone without hitting GitHub: {reqs2:?}"
            );

            // 3. Download 3 (GithubOnly): server proves ZERO requests to /alpha/file3.zip!
            let before3 = server.requests().len();
            let gh_only_plan = r::DownloadPlan {
                candidates: vec![r::DownloadCandidate {
                    url: server.url("/gh/file3.zip"),
                    tier: r::CandidateTier::Official,
                    source: r::DownloadSourceInfo {
                        kind: r::DownloadSourceKind::Github,
                        label: "GitHub".into(),
                        destination: "github.com".into(),
                    },
                }],
                adaptive: false,
            };
            let (eff3, hints3) = mem.prepare_plan(&gh_only_plan, clock.now());
            assert_eq!(hints3.start_index, None);
            let dir3 = tempfile::tempdir().unwrap();
            let (res3, _) = r::download_adaptive_with_route(
                &fetch,
                &clock,
                dir3.path(),
                &spec_for(eff3.urls(), &data),
                &eff3,
                &hints3,
                &policy,
                &cancel,
                |_| {},
                |_| {},
            );
            assert!(res3.is_ok(), "{res3:?}");
            let reqs3 = &server.requests()[before3..];
            assert_eq!(
                reqs3,
                [("/gh/file3.zip".to_string(), None)],
                "GithubOnly must never contact cached third-party site: {reqs3:?}"
            );
        }
    }

    #[cfg(feature = "acceptance")]
    #[test]
    fn local_base_overrides_disable_builtin_sites_unless_test_sites_are_explicitly_set() {
        // No overrides: keeps shipped built-in sites (None -> Workbench keeps builtin_download_sites).
        assert_eq!(resolve_test_download_sites(None, false, false), None);
        // Local resource or update base without explicit test sites: clears built-in sites so isolated
        // acceptance tests never fall back to live public accelerators.
        assert_eq!(resolve_test_download_sites(None, true, false), Some(Vec::new()));
        assert_eq!(resolve_test_download_sites(None, false, true), Some(Vec::new()));
        assert_eq!(resolve_test_download_sites(None, true, true), Some(Vec::new()));
        // Explicit test sites win even when local bases are set; empty string yields empty list.
        assert_eq!(resolve_test_download_sites(Some(""), true, true), Some(Vec::new()));
        assert_eq!(
            resolve_test_download_sites(Some("gh-proxy=https://127.0.0.1:8443/"), true, true),
            Some(vec![r::DownloadSite {
                id: "gh-proxy".into(),
                name: "gh-proxy".into(),
                prefix: "https://127.0.0.1:8443/".into(),
            }])
        );
    }
}

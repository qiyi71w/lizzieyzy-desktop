//! Native I/O adapter: all network, filesystem discovery and helper processes run off-lock.
use crate::State;
use lizzie_core::{
    api::{ApiError, CommandResult, ErrorKind, ResourceCommand, ResourceEngineChoice, ResourceResult},
    resources as r,
    settings::{NetworkSettings, ProxyMode},
    workbench::{fetch_remote_weights, prepare_resource_setup, run_resource_job, ResourceJob, ResourceRun, SpeedTestJob},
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
        let b = with_proxy(b, settings).map_err(r::ResourceError::Invalid)?;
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
/// `cancel` is set, closing the underlying socket immediately. Used by manual speed tests so
/// clicking Stop on a slow or silent server responds in place without waiting for timeout.
pub struct CancelHttpFetch {
    client: reqwest::Client,
    cancel: Arc<AtomicBool>,
    rt: Arc<tokio::runtime::Runtime>,
}
impl CancelHttpFetch {
    pub fn new(settings: &NetworkSettings, cancel: Arc<AtomicBool>) -> r::ResourceResult<Self> {
        Self::build(settings, probe_timeout(), test_roots()?, cancel)
    }
    pub(crate) fn build(
        settings: &NetworkSettings,
        timeout: Duration,
        roots: Vec<reqwest::Certificate>,
        cancel: Arc<AtomicBool>,
    ) -> r::ResourceResult<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| r::ResourceError::Invalid(e.to_string()))?;
        let mut b = reqwest::Client::builder()
            .user_agent(concat!("LizzieYzy-Next/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(timeout.min(Duration::from_secs(10)))
            .timeout(timeout)
            .redirect(redirect_policy());
        for root in roots {
            b = b.add_root_certificate(root);
        }
        let b = with_proxy_async(b, settings).map_err(r::ResourceError::Invalid)?;
        let client = {
            let _guard = rt.enter();
            b.build().map_err(http_error)?
        };
        Ok(Self {
            client,
            cancel,
            rt: Arc::new(rt),
        })
    }
    fn fetch_range(&self, url: &str, range: Option<(u64, Option<u64>)>) -> r::ResourceResult<r::FetchResponse> {
        if self.cancel.load(Ordering::Acquire) {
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
            tokio::select! {
                biased;
                _ = wait_cancelled(&self.cancel) => Err(r::ResourceError::Cancelled),
                res = request.send() => res.map_err(http_error),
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
                rt: self.rt.clone(),
            }),
        })
    }
}
impl r::Fetch for CancelHttpFetch {
    fn get(&self, url: &str, start: Option<u64>) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range(url, start.map(|s| (s, None)))
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> r::ResourceResult<r::FetchResponse> {
        self.fetch_range(url, Some((start, Some(end_inclusive))))
    }
}

async fn wait_cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct CancelBody {
    resp: Option<reqwest::Response>,
    buf: bytes::Bytes,
    pos: usize,
    cancel: Arc<AtomicBool>,
    rt: Arc<tokio::runtime::Runtime>,
}
impl Read for CancelBody {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.cancel.load(Ordering::Acquire) {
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
            let next = self.rt.block_on(async {
                tokio::select! {
                    biased;
                    _ = wait_cancelled(&self.cancel) => Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled")),
                    chunk = resp.chunk() => match chunk {
                        Ok(Some(bytes)) => Ok(Some(bytes)),
                        Ok(None) => Ok(None),
                        Err(e) => {
                            let kind = if e.is_timeout() { io::ErrorKind::TimedOut } else { io::ErrorKind::Other };
                            Err(io::Error::new(kind, e.without_url().to_string()))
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
/// custom address check refuses is left out. Without the variable the built-in list stays.
#[cfg(feature = "acceptance")]
pub fn test_download_sites() -> Option<Vec<r::DownloadSite>> {
    let list = std::env::var("LIZZIEYZY_TAURI_TEST_DOWNLOAD_SITES").ok()?;
    Some(
        list.split(',')
            .filter_map(|item| {
                let (id, prefix) = item.trim().split_once('=')?;
                let prefix = r::github_accelerator(prefix).ok().filter(|p| !p.is_empty())?;
                Some(r::DownloadSite { id: id.into(), name: id.into(), prefix })
            })
            .collect(),
    )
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
            // Weight import also takes KataGomo's .onnx; HumanSL models and a local KataGo's weight stay gzip.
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
        c.weight = choose(app, "weight", parent).await?;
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
                let failure = match e {
                    r::ResourceError::Invalid(ref s) if s == "Invalid manual proxy" => r::SpeedTestFailure::InvalidProxy,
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
        let clock = r::MonotonicClock::new();
        r::run_speed_test(
            &job.candidates,
            &job.target,
            job.max_bytes,
            &fetch,
            &clock,
            &job.cancel,
            |index, entry, detail| {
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
        let mut run = match HttpFetch::new(&network) {
            Ok(fetch) => run_resource_job(&job, &fetch, &probe, |phase, bytes, total| {
                if last.elapsed() >= Duration::from_millis(120) || total == Some(bytes) {
                    let changed = shared
                        .workbench
                        .lock()
                        .unwrap()
                        .resource_progress(job.id, phase, bytes, total);
                    if changed {
                        crate::publish(&app, &shared);
                    }
                    last = Instant::now();
                }
            }),
            Err(e) => ResourceRun::from(Err(e)),
        };
        if job.cancel.load(Ordering::Acquire) && run.result.is_err() {
            run.result = Err(r::ResourceError::Cancelled);
        }
        let changed = shared.workbench.lock().unwrap().complete_resource_task(job.id, run);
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
            let started = shared.workbench.lock().unwrap().start_download_speed_test(settings);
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
    let started = {
        let mut wb = shared.workbench.lock().unwrap();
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
        use crate::test_https::{authority, closed_port_url, Answer, Server};
        use sha2::{Digest, Sha256};

        /// How long the client under test waits for data before it gives an address up (the
        /// product waits [`r::STALL_TIMEOUT`]).
        const STALL: Duration = Duration::from_millis(400);

        fn client() -> HttpFetch {
            HttpFetch::build(&NetworkSettings::default(), STALL, vec![authority()]).unwrap()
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
}

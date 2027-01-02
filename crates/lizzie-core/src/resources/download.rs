//! Java `downloadRemoteWeight` / `downloadAsset`: resume, integrity, cancellation and progress,
//! from the first of a download's candidate addresses that delivers the file.
use super::{
    check_cancel, invalid, is_non_binary_content_type, looks_like_text_page, validate_sha256, ResourceError,
    ResourceResult,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// How long an address may send nothing before a download gives it up for the next one. The
/// [`Fetch`] adapter fails a request, or a read of its body, that waits this long.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Parsed `Content-Range: bytes start-end/total` of a `206 Partial Content` response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentRange {
    pub start: u64,
    pub end: u64,
    pub total: u64,
}

/// `total_length` is the entire resource length, not the length of a Range response body.
pub struct FetchResponse {
    pub status: u16,
    pub total_length: Option<u64>,
    /// Value of the `Content-Type` header when present.
    pub content_type: Option<String>,
    /// Parsed `Content-Range` when `status == 206`.
    pub content_range: Option<ContentRange>,
    pub body: Box<dyn Read + Send>,
}
/// Adapter must honour the caller's proxy configuration, bound the connection time and fail a
/// request or read that receives nothing for [`STALL_TIMEOUT`].
/// Range responses must start at the requested offset (validate Content-Range in the adapter).
pub trait Fetch {
    fn get(&self, url: &str, start: Option<u64>) -> ResourceResult<FetchResponse>;
    /// Bounded byte range `bytes={start}-{end_inclusive}` (`Range` header). Default delegates to
    /// `get(url, Some(start))` for simple test doubles that do not distinguish bounded ranges.
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> ResourceResult<FetchResponse> {
        let _ = end_inclusive;
        self.get(url, Some(start))
    }
    /// Request with a per-request cancellation token (checked alongside any task-wide cancel token).
    /// Default delegates to [`Self::get`] / [`Self::get_range`].
    fn get_cancellable(
        &self,
        url: &str,
        range: Option<(u64, Option<u64>)>,
        cancel: &Arc<AtomicBool>,
    ) -> ResourceResult<FetchResponse> {
        if cancel.load(Ordering::Acquire) {
            return Err(ResourceError::Cancelled);
        }
        match range {
            Some((start, Some(end))) => self.get_range(url, start, end),
            Some((start, None)) => self.get(url, Some(start)),
            None => self.get(url, None),
        }
    }
}
#[derive(Clone, Debug)]
pub struct DownloadSpec {
    /// The addresses the file may come from, tried in this order (see [`DownloadRoute`]).
    pub urls: Vec<String>,
    pub file_name: String,
    pub size: Option<u64>,
    pub sha256: Option<String>,
}

/// What the addresses of a GitHub download start with.
const GITHUB: &str = "https://github.com/";

/// Which addresses a download tries, and in which order: 下载源 ([`crate::settings::DownloadSource`])
/// as it was when the download started. Engine packages, the catalog's weights, update manifests
/// and update packages go this way. A file with no GitHub address (katagotraining weights, the
/// NVIDIA runtime) keeps its own addresses whatever the route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DownloadRoute {
    /// 自动: the file's own addresses in their order, GitHub's and the project's own mirrors.
    #[default]
    Official,
    /// 仅 GitHub, and a chosen accelerator that cannot be used (a site this version does not
    /// offer, a custom address in another format): only the file's GitHub addresses.
    Github,
    /// A chosen accelerator, a prefix [`github_accelerator`] accepted (ending in `/`): each GitHub
    /// address through it, then directly. No other address, and no other accelerator.
    Accelerated(String),
}
impl DownloadRoute {
    /// The candidates of a file at `url` with its `mirrors`, in the order given within each kind.
    pub fn candidates(&self, url: &str, mirrors: &[String]) -> Vec<String> {
        let all: Vec<&str> = std::iter::once(url).chain(mirrors.iter().map(String::as_str)).collect();
        let github = || all.iter().copied().filter(|a| a.starts_with(GITHUB));
        if github().next().is_none() {
            return all.iter().map(|a| a.to_string()).collect();
        }
        match self {
            DownloadRoute::Official => all.iter().map(|a| a.to_string()).collect(),
            DownloadRoute::Github => github().map(String::from).collect(),
            DownloadRoute::Accelerated(prefix) => github().flat_map(|a| [format!("{prefix}{a}"), a.to_string()]).collect(),
        }
    }
}

/// Whether an answer to `first` may redirect the request to `next`. An address through an
/// accelerator (its prefix before a whole GitHub address) is handed on only over HTTPS, within
/// that site or to GitHub (`github.com` and its `githubusercontent.com` file hosts), so a chosen
/// site cannot pass the download to one nobody chose: the address is then given up for the next.
/// Other addresses (GitHub's own, katagotraining's, NVIDIA's) follow their redirects.
pub fn redirect_allowed(first: &str, next: &str) -> bool {
    if first.starts_with(GITHUB) || !first.contains(GITHUB) {
        return true;
    }
    let (Ok(first), Ok(next)) = (url::Url::parse(first), url::Url::parse(next)) else {
        return false;
    };
    next.scheme() == "https"
        && (next.origin() == first.origin()
            || next.host_str().is_some_and(|host| host == "github.com" || host.ends_with(".githubusercontent.com")))
}

/// A public GitHub accelerator this version offers by name (下载源's 加速站). The saved choice is
/// its `id`, which stays with this one service whatever the order of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSite {
    /// Saved in the settings; never given to another service.
    pub id: String,
    /// How the settings name it.
    pub name: String,
    /// Put before a whole GitHub address, ending in `/` ([`github_accelerator`]).
    pub prefix: String,
}

/// The accelerators built into this version: each site is listed only after admission checks
/// (terms of use, HTTPS, Range resume and whole-file SHA-256). Its `id` stays with this one
/// service whatever the order of the list.
pub fn builtin_download_sites() -> Vec<DownloadSite> {
    vec![DownloadSite {
        id: "gh-proxy".into(),
        name: "GH-Proxy".into(),
        prefix: "https://gh-proxy.org/".into(),
    }]
}

/// A custom accelerator address as entered: the prefix to save (empty for none, otherwise the
/// address ending in `/`), or the message key of why it is refused. Leading and trailing spaces,
/// tabs and line breaks are dropped; the rest must start with `https://`, name a host right after
/// it with no user name or password (no `@` before the first `/` after it), and hold only visible
/// ASCII characters with no `\`, `?` or `#`. The interface checks the same
/// (`ui/src/engine/accelerator.ts`). A saved value it refuses (one taken before this format) is
/// not used.
pub fn github_accelerator(input: &str) -> Result<String, &'static str> {
    const REFUSED: &str = "Network.githubAcceleratorInvalid";
    let text = input.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.is_empty() {
        return Ok(String::new());
    }
    let usable = text.strip_prefix("https://").is_some_and(|rest| {
        !rest.is_empty() && !rest.starts_with('/') && !rest.split('/').next().is_some_and(|host| host.contains('@'))
    }) && text.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '\\' | '?' | '#'))
        && url::Url::parse(text).is_ok_and(|u| u.host_str().is_some_and(|h| !h.is_empty()));
    if !usable {
        return Err(REFUSED);
    }
    Ok(if text.ends_with('/') { text.into() } else { format!("{text}/") })
}
/// Safe identity of a download source (never holds credentials or query strings).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DownloadSourceKind {
    /// Official GitHub Release address.
    Github,
    /// Project-owned official mirror (e.g. R2).
    OfficialMirror,
    /// An admitted built-in accelerator site.
    Site { id: String },
    /// User-configured custom HTTPS accelerator prefix.
    Custom,
    /// Non-GitHub official source (e.g. katagotraining.org, NVIDIA).
    Official,
}

/// Safe display metadata for an active or previous download source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSourceInfo {
    pub kind: DownloadSourceKind,
    /// Display name ("GitHub", site name, or safe host); empty for Custom (UI localizes).
    pub label: String,
    /// Safe host or origin without credentials, query or fragment.
    pub destination: String,
}

/// Why an adaptive download changed source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DownloadSwitchReason {
    /// Multi-official parallel probe picked the faster source (or fell back to third-party).
    Selected,
    /// Connecting exceeded 3 seconds and another source proved faster.
    SlowConnect,
    /// Sustained throughput stayed below 1 MB/s for 5 seconds and another source was >= 50% faster.
    SlowSpeed,
    /// No payload bytes arrived for 5 seconds.
    Stalled,
    /// Previous source failed (network, HTTP, TLS, redirect, error page or integrity).
    Failed,
}

/// Latest source switch observed during a download task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSwitchNotice {
    pub from: Option<DownloadSourceInfo>,
    pub to: DownloadSourceInfo,
    pub reason: DownloadSwitchReason,
    /// Monotonic switch sequence within the task.
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadProgress {
    pub bytes: u64,
    pub total: Option<u64>,
    pub source: Option<DownloadSourceInfo>,
    pub bytes_per_sec: Option<u64>,
    pub eta_secs: Option<u64>,
    pub switched: Option<DownloadSwitchNotice>,
}
impl DownloadProgress {
    pub fn bytes_only(bytes: u64, total: Option<u64>) -> Self {
        Self {
            bytes,
            total,
            source: None,
            bytes_per_sec: None,
            eta_secs: None,
            switched: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downloaded {
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub reused: bool,
}

pub fn sha256_file(path: &Path) -> ResourceResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
/// A missing size means Java's remote-network rule: strictly greater than one MiB.
pub fn verify_file(path: &Path, size: Option<u64>, sha: Option<&str>) -> ResourceResult<String> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(invalid("Resource is not a regular file"));
    }
    if let Some(size) = size {
        if meta.len() != size {
            return Err(ResourceError::Integrity {
                expected: format!("{size} bytes"),
                actual: format!("{} bytes", meta.len()),
            });
        }
    } else if meta.len() <= 1024 * 1024 {
        return Err(ResourceError::Integrity {
            expected: "> 1048576 bytes".into(),
            actual: format!("{} bytes", meta.len()),
        });
    }
    let actual = sha256_file(path)?;
    if let Some(expected) = sha {
        if !expected.eq_ignore_ascii_case(&actual) {
            return Err(ResourceError::Integrity {
                expected: expected.into(),
                actual,
            });
        }
    }
    Ok(actual)
}
pub(crate) fn valid_existing(path: &Path, spec: &DownloadSpec) -> Option<Downloaded> {
    if !path.is_file() {
        return None;
    }
    verify_file(path, spec.size, spec.sha256.as_deref())
        .ok()
        .and_then(|sha256| {
            fs::metadata(path).ok().map(|m| Downloaded {
                path: path.into(),
                sha256,
                size: m.len(),
                reused: true,
            })
        })
}
/// How often [`RetryingFetch`] makes a request again after it failed before any response, each
/// time after [`RETRY_DELAY`].
pub const CONNECT_RETRIES: u32 = 2;
pub const RETRY_DELAY: Duration = Duration::from_millis(500);
/// A fetch that makes a request again when it failed before any response (the connection could
/// not be made, or an HTTPS connection was answered without TLS), up to [`CONNECT_RETRIES`]
/// times; cancellation ends the wait between attempts. Engine resource tasks and update package
/// downloads fetch through it, so each candidate address gets these attempts before the next.
pub struct RetryingFetch<'a> {
    fetch: &'a dyn Fetch,
    cancel: &'a AtomicBool,
}
impl<'a> RetryingFetch<'a> {
    pub fn new(fetch: &'a dyn Fetch, cancel: &'a AtomicBool) -> Self {
        Self { fetch, cancel }
    }
}
impl Fetch for RetryingFetch<'_> {
    fn get(&self, url: &str, start: Option<u64>) -> ResourceResult<FetchResponse> {
        self.retry(None, || self.fetch.get(url, start))
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> ResourceResult<FetchResponse> {
        self.retry(None, || self.fetch.get_range(url, start, end_inclusive))
    }
    fn get_cancellable(
        &self,
        url: &str,
        range: Option<(u64, Option<u64>)>,
        cancel: &Arc<AtomicBool>,
    ) -> ResourceResult<FetchResponse> {
        self.retry(Some(cancel), || self.fetch.get_cancellable(url, range, cancel))
    }
}
impl RetryingFetch<'_> {
    fn retry(
        &self,
        extra_cancel: Option<&Arc<AtomicBool>>,
        mut call: impl FnMut() -> ResourceResult<FetchResponse>,
    ) -> ResourceResult<FetchResponse> {
        let mut retries = 0;
        loop {
            check_cancel(self.cancel)?;
            if extra_cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
                return Err(ResourceError::Cancelled);
            }
            match call() {
                Err(e) if e.before_response() && retries < CONNECT_RETRIES => {
                    retries += 1;
                    let until = Instant::now() + RETRY_DELAY;
                    while let Some(left) = until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                        check_cancel(self.cancel)?;
                        if extra_cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
                            return Err(ResourceError::Cancelled);
                        }
                        std::thread::sleep(left.min(Duration::from_millis(50)));
                    }
                    check_cancel(self.cancel)?;
                    if extra_cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
                        return Err(ResourceError::Cancelled);
                    }
                }
                result => return result,
            }
        }
    }
}
/// Downloads `spec` from the first of its addresses that delivers it, continuing the partial
/// file. An address is given up for the next when no connection can be made, a request or read
/// waits past [`STALL_TIMEOUT`] or otherwise fails, it answers with an HTTP error, or the file it
/// delivered has the wrong size or SHA-256 (the partial file is then discarded); the next address
/// continues from what arrived (from the start when it ignores the range). An address that
/// continued what an earlier address of this download wrote, and whose file then failed its size
/// or SHA-256, is asked once more from the start before it is given up; a partial file from
/// before this download is not. `source` hears every address tried: `None` for the one that
/// delivered, else why it was given up ([`ResourceError::Cancelled`] for the one under way when
/// the download was stopped). The result is the last address's failure when none delivered.
///
/// Makes `directory` when it is missing, but not its parents: one on a drive that is gone stays so.
///
/// Never removes an old target before its replacement is fully downloaded and verified.
/// Cancellation retains `.part` and tries no further address; integrity failures discard it.
/// Errors writing the file here end the download, retaining `.part`.
pub fn download(
    fetch: &dyn Fetch,
    directory: &Path,
    spec: &DownloadSpec,
    cancel: &AtomicBool,
    mut progress: impl FnMut(DownloadProgress),
    mut source: impl FnMut(&str, Option<&ResourceError>),
) -> ResourceResult<Downloaded> {
    if !super::matches_pattern(r"^[A-Za-z0-9][A-Za-z0-9._-]*$", &spec.file_name) || spec.file_name.ends_with(".part") {
        return Err(invalid("Unsafe download file name"));
    }
    if let Some(sha) = &spec.sha256 {
        validate_sha256(sha)?;
    }
    if spec.urls.is_empty() {
        return Err(invalid("No download address"));
    }
    check_cancel(cancel)?;
    crate::storage::location::make_one(directory)?;
    let target = directory.join(&spec.file_name);
    let part = directory.join(format!("{}.part", spec.file_name));
    if let Some(existing) = valid_existing(&target, spec) {
        progress(DownloadProgress::bytes_only(existing.size, Some(existing.size)));
        return Ok(existing);
    }
    // Do not treat an unknown-size unhashed partial as complete: it needs a server response.
    if spec.size.is_some() || spec.sha256.is_some() {
        if let Some(mut complete) = valid_existing(&part, spec) {
            check_cancel(cancel)?;
            replace_file(&part, &target)?;
            complete.path = target;
            progress(DownloadProgress::bytes_only(complete.size, Some(complete.size)));
            return Ok(complete);
        }
    }
    let mut failure = None;
    // Whether the partial file was started from nothing by an address of this download.
    let mut written_here = false;
    for url in &spec.urls {
        match from_address(fetch, url, spec, &target, &part, cancel, &mut progress, &mut written_here) {
            Ok(done) => {
                source(url, None);
                return Ok(done);
            }
            Err(ResourceError::Cancelled) => {
                source(url, Some(&ResourceError::Cancelled));
                return Err(ResourceError::Cancelled);
            }
            Err(e @ (ResourceError::Io(_) | ResourceError::InvalidProxy(_))) => {
                source(url, Some(&e));
                return Err(e);
            }
            Err(e) => {
                source(url, Some(&e));
                // A transfer cancelled while it waited fails as it stops: no other address.
                check_cancel(cancel)?;
                failure = Some(e);
            }
        }
    }
    Err(failure.expect("at least one address was tried"))
}

/// Validates response status, content-type, range alignment and expected length BEFORE touching `.part`.
pub(crate) fn validate_download_response(
    response: &FetchResponse,
    offset: u64,
    spec: &DownloadSpec,
) -> ResourceResult<()> {
    if response.status != 200 && response.status != 206 {
        return Err(ResourceError::Http(response.status));
    }
    if response.content_type.as_deref().is_some_and(is_non_binary_content_type) {
        return Err(ResourceError::UnexpectedContent(format!(
            "Unexpected Content-Type: {}",
            response.content_type.as_deref().unwrap_or("")
        )));
    }
    if response.status == 206 {
        let cr = response
            .content_range
            .ok_or_else(|| ResourceError::InvalidRange("Missing Content-Range".into()))?;
        // Download requests are open-ended; bounded speed probes use their own validator.
        if cr.total == 0
            || cr.start != offset
            || cr.end < cr.start
            || cr.end != cr.total - 1
            || response.total_length.is_some_and(|tl| tl != cr.total)
            || spec.size.is_some_and(|exp| cr.total != exp)
        {
            return Err(ResourceError::InvalidRange(format!(
                "Abnormal Content-Range: {}-{}/{}",
                cr.start, cr.end, cr.total
            )));
        }
    }
    if let (Some(exp), Some(tl)) = (spec.size, response.total_length) {
        if tl != exp {
            return Err(ResourceError::Integrity {
                expected: format!("{exp} bytes"),
                actual: format!("{tl} bytes"),
            });
        }
    }
    Ok(())
}

const CONTENT_CHECK_BYTES: usize = 512;

/// Rejects an initial payload chunk that looks like an HTML/XML/JSON error page before overwriting `.part`.
pub(crate) fn validate_first_chunk(chunk: &[u8]) -> ResourceResult<()> {
    if looks_like_text_page(&chunk[..chunk.len().min(CONTENT_CHECK_BYTES)]) {
        return Err(ResourceError::UnexpectedContent(
            "Response looks like an HTML, XML or JSON page".into(),
        ));
    }
    Ok(())
}

/// One address of [`download`]: its `Io` errors are this computer's (writing the file), the
/// response's own read failures are [`ResourceError::Interrupted`]. `written_here` says whether
/// the partial file on disk was started from nothing by an address of this download (this one
/// sets it when it starts the file); continuing such a file, which another address wrote, and
/// failing the check starts this address once more from nothing.
#[allow(clippy::too_many_arguments)]
fn from_address(
    fetch: &dyn Fetch,
    url: &str,
    spec: &DownloadSpec,
    target: &Path,
    part: &Path,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(DownloadProgress),
    written_here: &mut bool,
) -> ResourceResult<Downloaded> {
    if spec
        .size
        .is_some_and(|n| fs::metadata(part).is_ok_and(|m| m.is_file() && m.len() > n))
    {
        fs::remove_file(part)?;
    }
    let mut offset = fs::metadata(part)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .unwrap_or(0);
    // Another address of this download wrote the partial file this one continues.
    let mut continues_another = offset > 0 && *written_here;
    loop {
        check_cancel(cancel)?;
        let mut response = fetch.get(url, (offset > 0).then_some(offset))?;
        if offset > 0 && response.status == 416 {
            if let Some(mut complete) = valid_existing(part, spec) {
                check_cancel(cancel)?;
                replace_file(part, target)?;
                complete.path = target.into();
                progress(DownloadProgress::bytes_only(complete.size, Some(complete.size)));
                return Ok(complete);
            }
            fs::remove_file(part)?;
            offset = 0;
            continue;
        }
        validate_download_response(&response, offset, spec)?;
        let resumed = offset > 0 && response.status == 206;
        let mut buffer = [0; 64 * 1024];
        let mut first_n = response
            .body
            .read(&mut buffer)
            .map_err(|e| ResourceError::Interrupted(e.to_string()))?;
        let total = spec.size.or(response.total_length);
        if !resumed {
            // A 200 that ignored Range already contains the replacement. Keep the prefix
            // until this response has delivered usable bytes and cancellation is checked.
            if first_n == 0 && spec.size != Some(0) {
                return Err(ResourceError::Interrupted("Empty response body".into()));
            }
            // A short read can split an error-page marker. Collect the same bounded
            // prefix regardless of how the server fragments a full response.
            if response.status == 200 && first_n > 0 {
                let limit = total.unwrap_or(u64::MAX).min(CONTENT_CHECK_BYTES as u64) as usize;
                while first_n < limit {
                    check_cancel(cancel)?;
                    let n = response
                        .body
                        .read(&mut buffer[first_n..limit])
                        .map_err(|e| ResourceError::Interrupted(e.to_string()))?;
                    if n == 0 {
                        break;
                    }
                    first_n += n;
                }
            }
            validate_first_chunk(&buffer[..first_n])?;
            offset = 0;
        }
        check_cancel(cancel)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create(true)
            .append(resumed)
            .truncate(!resumed)
            .open(part)?;
        let mut bytes = offset;
        let mut last = None;
        if first_n > 0 {
            check_cancel(cancel)?;
            output.write_all(&buffer[..first_n])?;
            bytes += first_n as u64;
            *written_here = true;
            if last.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(120)) || total == Some(bytes) {
                progress(DownloadProgress::bytes_only(bytes, total));
                last = Some(Instant::now());
            }
            check_cancel(cancel)?;
        }
        if first_n > 0 {
            loop {
                check_cancel(cancel)?;
                let n = response
                    .body
                    .read(&mut buffer)
                    .map_err(|e| ResourceError::Interrupted(e.to_string()))?;
                if n == 0 {
                    break;
                }
                check_cancel(cancel)?;
                output.write_all(&buffer[..n])?;
                bytes += n as u64;
                if last.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(120)) || total == Some(bytes) {
                    progress(DownloadProgress::bytes_only(bytes, total));
                    last = Some(Instant::now());
                }
                check_cancel(cancel)?;
            }
        }
        output.sync_all()?;
        drop(output);
        check_cancel(cancel)?;
        let digest = match verify_file(part, spec.size.or(response.total_length), spec.sha256.as_deref()) {
            Ok(digest) => digest,
            Err(e @ ResourceError::Integrity { .. }) => {
                fs::remove_file(part)?;
                if resumed && continues_another {
                    // What the other address wrote may be what spoilt the file: once from nothing.
                    continues_another = false;
                    offset = 0;
                    continue;
                }
                return Err(e);
            }
            Err(e) => return Err(e),
        };
        // Unknown-size remote weights must still meet the Java >1MiB floor.
        if spec.size.is_none() && spec.sha256.is_none() && bytes <= 1024 * 1024 {
            fs::remove_file(part)?;
            return Err(ResourceError::Integrity {
                expected: "> 1048576 bytes".into(),
                actual: format!("{bytes} bytes"),
            });
        }
        check_cancel(cancel)?;
        replace_file(part, target)?;
        progress(DownloadProgress::bytes_only(bytes, Some(bytes)));
        return Ok(Downloaded {
            path: target.into(),
            sha256: digest,
            size: bytes,
            reused: false,
        });
    }
}
/// Windows rename does not replace an existing file. The backup is restored if replacement fails.
pub(crate) fn replace_file(staged: &Path, target: &Path) -> ResourceResult<()> {
    if !target.exists() {
        fs::rename(staged, target)?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        fs::rename(staged, target)?;
    }
    #[cfg(windows)]
    {
        let backup = super::store::sibling_path(target, "backup");
        fs::rename(target, &backup)?;
        if let Err(error) = fs::rename(staged, target) {
            fs::rename(&backup, target)?;
            return Err(error.into());
        }
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

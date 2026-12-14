//! Bounded Release-file speed probing for manual speed test (高级选项) and adaptive downloads.
//!
//! Every probe issues a real HTTP `GET` with a bounded `Range` against an actual catalog Release
//! file (never ICMP ping, HEAD or connect-only timing), rejects HTTP errors, login/error pages
//! (by `Content-Type`, length mismatch, magic header or HTML/XML/JSON body), invalid or
//! mismatched `Content-Range`, and disallowed redirects, and stops reading at `max_bytes` even
//! when a server ignores `Range` with `200 OK`. Bytes are discarded in memory — nothing is
//! written to disk and download progress is never touched.
use super::{check_cancel, github_accelerator, invalid, Catalog, DownloadSite, Fetch, ResourceError, ResourceResult};
use crate::settings::{DownloadSettings, DownloadSource};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use ts_rs::TS;

/// Maximum bytes read per source in a manual speed test (1 MiB).
pub const MANUAL_PROBE_BYTES: u64 = 1024 * 1024;

/// Maximum bytes read per candidate in an automatic download probe (256 KiB).
pub const AUTO_PROBE_BYTES: u64 = 256 * 1024;

/// Per-source timeout for a bounded speed-test probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Monotonic clock seam for deterministic timing tests.
pub trait ProbeClock {
    fn now(&self) -> Duration;
}

/// Real wall-clock monotonic source backed by [`Instant`].
pub struct MonotonicClock {
    origin: Instant,
}
impl MonotonicClock {
    pub fn new() -> Self {
        Self { origin: Instant::now() }
    }
}
impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}
impl ProbeClock for MonotonicClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// An actual GitHub Release file targeted by a bounded probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeTarget {
    pub url: String,
    pub file_name: String,
    pub expected_size: Option<u64>,
    /// Expected leading bytes when reading from offset 0 (e.g. gzip magic `1f 8b` for `.bin.gz`).
    pub expected_magic: Option<&'static [u8]>,
}

const GZIP_MAGIC: &[u8] = &[0x1f, 0x8b];
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

impl Catalog {
    /// The actual GitHub Release file used for manual download speed tests: the catalog's
    /// lightweight GitHub weight (`b10-lightweight`, ~36.5 MiB, gzip, present on every platform),
    /// falling back to any GitHub-hosted catalog model or asset.
    pub fn speed_test_target(&self) -> ResourceResult<ProbeTarget> {
        const PREFERRED: &str = "b10-lightweight";
        let model = self
            .models
            .get(PREFERRED)
            .filter(|m| m.download_url.is_empty())
            .or_else(|| self.models.values().find(|m| m.download_url.is_empty()));
        if let Some(m) = model {
            return Ok(ProbeTarget {
                url: self.model_url(m),
                file_name: m.file_name.clone(),
                expected_size: Some(m.size_bytes),
                expected_magic: Some(GZIP_MAGIC),
            });
        }
        if let Some(a) = self.assets.values().next() {
            return Ok(ProbeTarget {
                url: self.asset_url(a)?,
                file_name: a.asset_name.clone(),
                expected_size: Some(a.size_bytes),
                expected_magic: Some(ZIP_MAGIC),
            });
        }
        Err(invalid("No GitHub Release file in catalog"))
    }
}

/// One source tested by a manual speed test, and the choice selecting it applies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum SpeedTestTarget {
    /// Official GitHub (`DownloadSource::GithubOnly` when chosen directly).
    Github,
    /// A built-in admitted accelerator site (`DownloadSource::Site { id }`).
    Site { id: String },
    /// The custom HTTPS accelerator address (`DownloadSource::Custom`).
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum SpeedTestEntryStatus {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SpeedTestFailure {
    /// Server answered with a non-200/206 HTTP status.
    Http { status: u16 },
    /// Connection could not be made (refused, DNS failure, proxy unreachable).
    Unreachable,
    /// Request or read timed out without completing.
    TimedOut,
    /// Connection closed before the bounded sample finished.
    Interrupted,
    /// HTTPS connection was answered with non-TLS data.
    Intercepted,
    /// TLS handshake or certificate verification failed.
    Tls,
    /// An accelerator redirected to an address refused by [`super::redirect_allowed`].
    RedirectRefused,
    /// Response was not the expected Release file (login/error page, wrong type, size or header).
    UnexpectedContent,
    /// Server returned a missing, malformed, mismatched or abnormal `Content-Range`.
    InvalidRange,
    /// Saved manual proxy configuration is invalid.
    InvalidProxy,
    /// Other failure; sanitized details are recorded in the log only.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeedTestEntry {
    pub target: SpeedTestTarget,
    /// Display name: "GitHub", the site's name, or empty for Custom (localized by the UI).
    pub label: String,
    /// Safe destination shown to the user before and after testing (never contains credentials).
    pub destination: String,
    pub status: SpeedTestEntryStatus,
    /// Time from request start to first body byte in milliseconds.
    pub ttfb_ms: Option<u64>,
    /// Measured transfer speed in bytes per second.
    pub bytes_per_sec: Option<u64>,
    /// Bytes actually read for this probe (at most `max_bytes`).
    pub bytes_read: u64,
    pub failure: Option<SpeedTestFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpeedTestView {
    /// Workbench-assigned run identity; stale updates from earlier runs are ignored.
    pub run: u64,
    pub running: bool,
    pub cancelling: bool,
    /// The catalog Release file name probed.
    pub sample_file: String,
    /// Maximum bytes read per source (`MANUAL_PROBE_BYTES`).
    pub max_bytes: u64,
    pub entries: Vec<SpeedTestEntry>,
}

/// Resolved candidate for a manual speed test run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeedTestCandidate {
    pub target: SpeedTestTarget,
    pub label: String,
    pub destination: String,
    pub url: String,
}
impl SpeedTestCandidate {
    pub fn pending_entry(&self) -> SpeedTestEntry {
        SpeedTestEntry {
            target: self.target.clone(),
            label: self.label.clone(),
            destination: self.destination.clone(),
            status: SpeedTestEntryStatus::Pending,
            ttfb_ms: None,
            bytes_per_sec: None,
            bytes_read: 0,
            failure: None,
        }
    }
}

/// Resolves the exact sources a manual speed test may contact under `settings`, enforcing the
/// same mode limits and prefix validation as actual downloads:
/// - `Auto`: GitHub + all admitted built-in sites (never `custom_prefix`).
/// - `GithubOnly`: GitHub alone (zero third-party requests).
/// - `Site { id }`: that admitted site (refused if unavailable) + GitHub (never other sites or custom).
/// - `Custom`: the validated HTTPS custom prefix (refused if empty/invalid) + GitHub (never built-in sites).
pub fn speed_test_candidates(
    settings: &DownloadSettings,
    sites: &[DownloadSite],
    target: &ProbeTarget,
) -> Result<Vec<SpeedTestCandidate>, &'static str> {
    let github = || SpeedTestCandidate {
        target: SpeedTestTarget::Github,
        label: "GitHub".into(),
        destination: "github.com".into(),
        url: target.url.clone(),
    };
    let site_candidate = |site: &DownloadSite| SpeedTestCandidate {
        target: SpeedTestTarget::Site { id: site.id.clone() },
        label: site.name.clone(),
        destination: site.prefix.trim_end_matches('/').to_string(),
        url: format!("{}{}", site.prefix, target.url),
    };
    match &settings.source {
        DownloadSource::Auto => {
            let mut out = Vec::with_capacity(1 + sites.len());
            out.push(github());
            out.extend(sites.iter().map(site_candidate));
            Ok(out)
        }
        DownloadSource::GithubOnly => Ok(vec![github()]),
        DownloadSource::Site { id } => {
            let Some(site) = sites.iter().find(|s| &s.id == id) else {
                return Err("Network.downloadSiteUnavailable");
            };
            Ok(vec![site_candidate(site), github()])
        }
        DownloadSource::Custom => {
            let prefix = github_accelerator(&settings.custom_prefix)?;
            if prefix.is_empty() {
                return Err("Network.githubAcceleratorInvalid");
            }
            Ok(vec![
                SpeedTestCandidate {
                    target: SpeedTestTarget::Custom,
                    label: String::new(),
                    destination: prefix.trim_end_matches('/').to_string(),
                    url: format!("{prefix}{}", target.url),
                },
                github(),
            ])
        }
    }
}

/// Successful bounded probe measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeSample {
    pub ttfb_ms: u64,
    pub bytes_per_sec: u64,
    pub bytes_read: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeOutcomeError {
    Cancelled,
    Failed {
        failure: SpeedTestFailure,
        detail: String,
    },
}

/// Probes `url` for a bounded segment `[start, start + max_bytes - 1]` of `target`.
///
/// Rejects non-200/206 status codes, HTML/text/XML/JSON responses, login/error pages masquerading
/// as binary content, invalid or abnormal `Content-Range` headers, and truncated streams. Stops
/// reading as soon as `max_bytes` bytes have been read even if the server ignores `Range` and
/// returns `200 OK`. Never writes to disk.
pub fn probe_url(
    fetch: &dyn Fetch,
    clock: &dyn ProbeClock,
    url: &str,
    target: &ProbeTarget,
    start: u64,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<ProbeSample, ProbeOutcomeError> {
    probe_url_inner(
        fetch,
        clock,
        url,
        target,
        start,
        max_bytes,
        PROBE_TIMEOUT,
        None,
        cancel,
    )
}

/// Bounded probe with both a per-wave cancel token (passed to [`Fetch::get_cancellable`]) and the
/// parent download's cancel token, bounded by `timeout` on `clock`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn probe_url_cancellable(
    fetch: &dyn Fetch,
    clock: &dyn ProbeClock,
    url: &str,
    target: &ProbeTarget,
    start: u64,
    max_bytes: u64,
    timeout: Duration,
    req_cancel: &Arc<AtomicBool>,
    parent_cancel: &AtomicBool,
) -> Result<ProbeSample, ProbeOutcomeError> {
    probe_url_inner(
        fetch,
        clock,
        url,
        target,
        start,
        max_bytes,
        timeout,
        Some(req_cancel),
        parent_cancel,
    )
}

#[allow(clippy::too_many_arguments)]
fn probe_url_inner(
    fetch: &dyn Fetch,
    clock: &dyn ProbeClock,
    url: &str,
    target: &ProbeTarget,
    start: u64,
    max_bytes: u64,
    timeout: Duration,
    req_cancel: Option<&Arc<AtomicBool>>,
    parent_cancel: &AtomicBool,
) -> Result<ProbeSample, ProbeOutcomeError> {
    let is_cancelled = || {
        parent_cancel.load(Ordering::Acquire)
            || req_cancel.is_some_and(|c| c.load(Ordering::Acquire))
    };
    if max_bytes == 0 {
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Other,
            detail: "Probe byte limit must be positive".into(),
        });
    }
    if is_cancelled() {
        return Err(ProbeOutcomeError::Cancelled);
    }
    let end_inclusive = start.saturating_add(max_bytes - 1);
    let t_start = clock.now();
    let mut response = match req_cancel {
        Some(token) => fetch.get_cancellable(url, Some((start, Some(end_inclusive))), token),
        None => fetch.get_range(url, start, end_inclusive),
    }
    .map_err(classify_error)?;
    let t_headers = clock.now();
    if is_cancelled() {
        drop(response);
        return Err(ProbeOutcomeError::Cancelled);
    }
    if response.status != 200 && response.status != 206 {
        let status = response.status;
        drop(response);
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Http { status },
            detail: format!("HTTP {status}"),
        });
    }
    if response.content_type.as_deref().is_some_and(is_non_binary_content_type) {
        let ct = response.content_type.clone().unwrap_or_default();
        drop(response);
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::UnexpectedContent,
            detail: format!("Unexpected Content-Type: {ct}"),
        });
    }
    let expected_sample = match response.status {
        206 => {
            let Some(cr) = response.content_range else {
                drop(response);
                return Err(ProbeOutcomeError::Failed {
                    failure: SpeedTestFailure::InvalidRange,
                    detail: "206 response missing Content-Range".into(),
                });
            };
            if cr.total == 0
                || cr.start != start
                || cr.end < cr.start
                || cr.end >= cr.total
                || response.total_length.is_some_and(|tl| tl != cr.total)
                || target.expected_size.is_some_and(|exp| cr.total != exp)
            {
                drop(response);
                return Err(ProbeOutcomeError::Failed {
                    failure: SpeedTestFailure::InvalidRange,
                    detail: format!("Abnormal Content-Range: {}-{}/{}", cr.start, cr.end, cr.total),
                });
            }
            let expected_end = end_inclusive.min(cr.total - 1);
            if cr.end != expected_end {
                drop(response);
                return Err(ProbeOutcomeError::Failed {
                    failure: SpeedTestFailure::InvalidRange,
                    detail: format!(
                        "Unexpected range end: got {}-{}, expected {}-{}",
                        cr.start, cr.end, start, expected_end
                    ),
                });
            }
            cr.end - cr.start + 1
        }
        200 => {
            if let Some(exp) = target.expected_size {
                if response.total_length.is_some_and(|tl| tl != exp) {
                    let tl = response.total_length.unwrap_or(0);
                    drop(response);
                    return Err(ProbeOutcomeError::Failed {
                        failure: SpeedTestFailure::UnexpectedContent,
                        detail: format!("Unexpected Content-Length: got {tl}, expected {exp}"),
                    });
                }
                max_bytes.min(exp)
            } else {
                if response.total_length == Some(0) {
                    drop(response);
                    return Err(ProbeOutcomeError::Failed {
                        failure: SpeedTestFailure::UnexpectedContent,
                        detail: "Empty response body".into(),
                    });
                }
                response.total_length.map_or(max_bytes, |tl| max_bytes.min(tl))
            }
        }
        _ => unreachable!(),
    };

    let check_magic_at_zero = start == 0 || response.status == 200;
    let mut bytes_read: u64 = 0;
    let mut t_first_byte: Option<Duration> = None;
    let mut head: Vec<u8> = Vec::with_capacity(512);
    let mut buf = [0u8; 16 * 1024];

    while bytes_read < max_bytes {
        if is_cancelled() {
            drop(response);
            return Err(ProbeOutcomeError::Cancelled);
        }
        let want = buf.len().min((max_bytes - bytes_read) as usize);
        match response.body.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                if t_first_byte.is_none() {
                    t_first_byte = Some(clock.now());
                }
                if is_cancelled() {
                    drop(response);
                    return Err(ProbeOutcomeError::Cancelled);
                }
                if head.len() < 512 {
                    let take = n.min(512 - head.len());
                    head.extend_from_slice(&buf[..take]);
                    if let Some(reason) = reject_head(&head, target.expected_magic.filter(|_| check_magic_at_zero)) {
                        drop(response);
                        return Err(ProbeOutcomeError::Failed {
                            failure: SpeedTestFailure::UnexpectedContent,
                            detail: reason,
                        });
                    }
                }
                bytes_read += n as u64;
                let elapsed = clock.now().saturating_sub(t_start);
                if (bytes_read < max_bytes && elapsed >= timeout) || elapsed > timeout {
                    drop(response);
                    return Err(ProbeOutcomeError::Failed {
                        failure: SpeedTestFailure::TimedOut,
                        detail: "Probe timed out reading data".into(),
                    });
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if is_cancelled() {
                    drop(response);
                    return Err(ProbeOutcomeError::Cancelled);
                }
                if clock.now().saturating_sub(t_start) >= timeout {
                    drop(response);
                    return Err(ProbeOutcomeError::Failed {
                        failure: SpeedTestFailure::TimedOut,
                        detail: "Probe timed out waiting for data".into(),
                    });
                }
            }
            Err(e) => {
                drop(response);
                if is_cancelled() {
                    return Err(ProbeOutcomeError::Cancelled);
                }
                let failure = if e.kind() == std::io::ErrorKind::TimedOut {
                    SpeedTestFailure::TimedOut
                } else {
                    SpeedTestFailure::Interrupted
                };
                return Err(ProbeOutcomeError::Failed {
                    failure,
                    detail: e.to_string(),
                });
            }
        }
    }
    // Drop the body before reading the end clock / returning so ignored-Range 200 streams close at once.
    drop(response);

    if is_cancelled() {
        return Err(ProbeOutcomeError::Cancelled);
    }
    if bytes_read == 0 {
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::UnexpectedContent,
            detail: "Empty response body".into(),
        });
    }
    if let Some(magic) = target.expected_magic.filter(|_| check_magic_at_zero) {
        if head.len() < magic.len() || !head.starts_with(magic) {
            return Err(ProbeOutcomeError::Failed {
                failure: SpeedTestFailure::UnexpectedContent,
                detail: "Response header does not match expected Release file".into(),
            });
        }
    }
    if looks_like_text_page(&head) {
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::UnexpectedContent,
            detail: "Response looks like an HTML, XML or JSON page".into(),
        });
    }
    if bytes_read < expected_sample {
        return Err(ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Interrupted,
            detail: format!("Response ended after {bytes_read} bytes (expected {expected_sample})"),
        });
    }

    let t_end = clock.now();
    let ttfb_ms = t_first_byte
        .unwrap_or(t_end)
        .saturating_sub(t_start)
        .as_millis()
        .min(u64::MAX as u128) as u64;
    let transfer = t_end.saturating_sub(t_headers);
    let elapsed = if transfer.is_zero() {
        t_end.saturating_sub(t_start).max(Duration::from_micros(1))
    } else {
        transfer
    };
    let bytes_per_sec = ((bytes_read as u128 * 1_000_000) / elapsed.as_micros().max(1)).min(u64::MAX as u128) as u64;
    Ok(ProbeSample {
        ttfb_ms,
        bytes_per_sec,
        bytes_read,
    })
}

/// Runs a sequential manual speed test over `candidates`, reporting each entry as it starts and
/// finishes. Stopping `cancel` halts immediately without starting remaining sources.
pub fn run_speed_test(
    candidates: &[SpeedTestCandidate],
    target: &ProbeTarget,
    max_bytes: u64,
    fetch: &dyn Fetch,
    clock: &dyn ProbeClock,
    cancel: &AtomicBool,
    mut on_update: impl FnMut(usize, SpeedTestEntry, Option<String>),
) {
    for (index, candidate) in candidates.iter().enumerate() {
        if check_cancel(cancel).is_err() {
            let mut cancelled = candidate.pending_entry();
            cancelled.status = SpeedTestEntryStatus::Cancelled;
            on_update(index, cancelled, None);
            continue;
        }
        let mut running = candidate.pending_entry();
        running.status = SpeedTestEntryStatus::Running;
        on_update(index, running, None);

        match probe_url(fetch, clock, &candidate.url, target, 0, max_bytes, cancel) {
            Ok(sample) => {
                let mut done = candidate.pending_entry();
                done.status = SpeedTestEntryStatus::Done;
                done.ttfb_ms = Some(sample.ttfb_ms);
                done.bytes_per_sec = Some(sample.bytes_per_sec);
                done.bytes_read = sample.bytes_read;
                on_update(index, done, None);
            }
            Err(ProbeOutcomeError::Cancelled) => {
                let mut cancelled = candidate.pending_entry();
                cancelled.status = SpeedTestEntryStatus::Cancelled;
                on_update(index, cancelled, None);
            }
            Err(ProbeOutcomeError::Failed { failure, detail }) => {
                let mut failed = candidate.pending_entry();
                failed.status = SpeedTestEntryStatus::Failed;
                failed.failure = Some(failure);
                on_update(index, failed, Some(detail));
            }
        }
    }
}

pub(crate) fn is_non_binary_content_type(header: &str) -> bool {
    let media = header.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    media.starts_with("text/")
        || matches!(
            media.as_str(),
            "application/xhtml+xml"
                | "application/json"
                | "application/problem+json"
                | "application/xml"
                | "application/javascript"
                | "application/x-javascript"
        )
}

fn reject_head(head: &[u8], expected_magic: Option<&[u8]>) -> Option<String> {
    if let Some(magic) = expected_magic {
        if head.len() >= magic.len() && !head.starts_with(magic) {
            return Some("Response header does not match expected Release file".into());
        }
    }
    if looks_like_text_page(head) {
        return Some("Response looks like an HTML, XML or JSON page".into());
    }
    None
}

pub(crate) fn looks_like_text_page(head: &[u8]) -> bool {
    let bytes = head.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(head);
    let trimmed = match bytes.iter().position(|b| !b.is_ascii_whitespace()) {
        Some(i) => &bytes[i..],
        None => return false,
    };
    let prefix: Vec<u8> = trimmed.iter().take(16).map(|b| b.to_ascii_lowercase()).collect();
    prefix.starts_with(b"<!doctype")
        || prefix.starts_with(b"<html")
        || prefix.starts_with(b"<head")
        || prefix.starts_with(b"<body")
        || prefix.starts_with(b"<script")
        || prefix.starts_with(b"<title")
        || prefix.starts_with(b"<?xml")
        || prefix.starts_with(b"{\"error\"")
        || prefix.starts_with(b"{\"message\"")
}

fn classify_error(err: ResourceError) -> ProbeOutcomeError {
    match err {
        ResourceError::Cancelled => ProbeOutcomeError::Cancelled,
        ResourceError::Http(status) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Http { status },
            detail: format!("HTTP {status}"),
        },
        ResourceError::Unreachable(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Unreachable,
            detail,
        },
        ResourceError::TimedOut(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::TimedOut,
            detail,
        },
        ResourceError::Interrupted(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Interrupted,
            detail,
        },
        ResourceError::Intercepted(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Intercepted,
            detail,
        },
        ResourceError::Tls(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Tls,
            detail,
        },
        ResourceError::RedirectRefused(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::RedirectRefused,
            detail,
        },
        ResourceError::InvalidRange(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::InvalidRange,
            detail,
        },
        ResourceError::UnexpectedContent(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::UnexpectedContent,
            detail,
        },
        ResourceError::InvalidProxy(detail) => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::InvalidProxy,
            detail,
        },
        other => ProbeOutcomeError::Failed {
            failure: SpeedTestFailure::Other,
            detail: other.to_string(),
        },
    }
}

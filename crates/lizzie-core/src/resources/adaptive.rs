//! Adaptive multi-source downloads: official-first selection, multi-official parallel probing,
//! bounded third-party fallback probing, single-writer safe resumption and bounded failover.
use super::{
    check_cancel, github_accelerator, invalid, probe_url_cancellable, replace_file, valid_existing,
    validate_download_response, validate_first_chunk, validate_sha256, verify_file, DownloadProgress,
    DownloadSite, DownloadSourceInfo, DownloadSourceKind, DownloadSpec, DownloadSwitchNotice,
    DownloadSwitchReason, Downloaded, Fetch, FetchResponse, ProbeClock, ProbeOutcomeError, ProbeSample,
    ProbeTarget, ResourceError, ResourceResult, RouteKey, RouteObservation, RoutePlanHints, SpeedTestFailure,
    AUTO_PROBE_BYTES, CONNECT_RETRIES, PROBE_TIMEOUT, RETRY_DELAY, STALL_TIMEOUT,
};
use crate::settings::{DownloadSettings, DownloadSource};
use std::{
    collections::{BTreeSet, VecDeque},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

const GITHUB_PREFIX: &str = "https://github.com/";

/// Trigger background probing when connecting / waiting for headers exceeds 3 seconds.
pub const CONNECT_SLOW_THRESHOLD: Duration = Duration::from_secs(3);
/// Continuous low-speed duration before triggering alternative probing (5 seconds).
pub const SLOW_SUSTAIN_WINDOW: Duration = Duration::from_secs(5);
/// Throughput floor below which alternatives are probed (1 MB/s).
pub const SLOW_SPEED_BYTES_PER_SEC: u64 = 1_000_000;
/// No-data duration before attempting to switch sources without requiring a speed advantage (5 seconds).
pub const NO_DATA_SWITCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Minimum speed advantage required to switch away from a progressing connection (+50% = 3/2).
pub const SWITCH_GAIN_NUMERATOR: u128 = 3;
pub const SWITCH_GAIN_DENOMINATOR: u128 = 2;

/// Tuning parameters for [`download_adaptive`]. Production uses [`AdaptivePolicy::default`];
/// deterministic tests may supply controlled intervals without sleeping real wall-clock time.
#[derive(Clone, Debug)]
pub struct AdaptivePolicy {
    pub connect_slow_threshold: Duration,
    pub slow_sustain_window: Duration,
    pub slow_speed_bytes_per_sec: u64,
    pub no_data_switch_timeout: Duration,
    pub stall_timeout: Duration,
    pub probe_max_bytes: u64,
    pub probe_timeout: Duration,
    pub connect_retries: u32,
    pub retry_delay: Duration,
    pub poll_interval: Duration,
    pub progress_interval: Duration,
}
impl Default for AdaptivePolicy {
    fn default() -> Self {
        Self {
            connect_slow_threshold: CONNECT_SLOW_THRESHOLD,
            slow_sustain_window: SLOW_SUSTAIN_WINDOW,
            slow_speed_bytes_per_sec: SLOW_SPEED_BYTES_PER_SEC,
            no_data_switch_timeout: NO_DATA_SWITCH_TIMEOUT,
            stall_timeout: STALL_TIMEOUT,
            probe_max_bytes: AUTO_PROBE_BYTES,
            probe_timeout: PROBE_TIMEOUT,
            connect_retries: CONNECT_RETRIES,
            retry_delay: RETRY_DELAY,
            poll_interval: Duration::from_millis(20),
            progress_interval: Duration::from_millis(120),
        }
    }
}
impl AdaptivePolicy {
    /// Scales stall/switch timers down when an acceptance harness explicitly overrides the stall
    /// budget (e.g. `LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS`), leaving production defaults untouched.
    pub fn with_stall_timeout(stall_timeout: Duration) -> Self {
        let mut p = Self::default();
        p.stall_timeout = stall_timeout;
        p.no_data_switch_timeout = p.no_data_switch_timeout.min(stall_timeout);
        p.connect_slow_threshold = p.connect_slow_threshold.min(stall_timeout);
        p.probe_timeout = p.probe_timeout.min(stall_timeout.max(Duration::from_secs(2)));
        p
    }
}

/// Trust tier of a download candidate: official addresses are always preferred and tried/probed
/// before any third-party accelerator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateTier {
    Official,
    ThirdParty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadCandidate {
    pub url: String,
    pub tier: CandidateTier,
    pub source: DownloadSourceInfo,
}

/// Ordered candidate list and selection mode resolved from a file's addresses and `DownloadSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadPlan {
    pub candidates: Vec<DownloadCandidate>,
    /// True in Automatic mode (and multi-official non-GitHub resources): enables multi-official
    /// parallel probing and slow-connect / sustained-low-speed probing.
    /// False in manual modes (`GithubOnly`, `Site`, `Custom`): stays on the chosen source while
    /// making progress and only switches on failure or 5s no-data stall.
    pub adaptive: bool,
}

impl DownloadPlan {
    /// Builds the exact permitted candidates for `url` and its `mirrors` under `settings` and
    /// admitted `sites`, strictly enforcing mode limits and prefix validation.
    pub fn build(
        url: &str,
        mirrors: &[String],
        settings: &DownloadSettings,
        sites: &[DownloadSite],
    ) -> Self {
        let all: Vec<&str> = std::iter::once(url)
            .chain(mirrors.iter().map(String::as_str))
            .collect();
        let github_urls: Vec<&str> = all
            .iter()
            .copied()
            .filter(|u| u.starts_with(GITHUB_PREFIX))
            .collect();

        if github_urls.is_empty() {
            // Non-GitHub resource (katagotraining.org weights, NVIDIA runtime, HumanSL): never
            // prepend GitHub accelerators and never drop official addresses in GithubOnly mode.
            let candidates: Vec<DownloadCandidate> = all
                .iter()
                .enumerate()
                .map(|(i, u)| {
                    let host = safe_host(u);
                    DownloadCandidate {
                        url: (*u).to_string(),
                        tier: CandidateTier::Official,
                        source: DownloadSourceInfo {
                            kind: if i == 0 {
                                DownloadSourceKind::Official
                            } else {
                                DownloadSourceKind::OfficialMirror
                            },
                            label: host.clone(),
                            destination: host,
                        },
                    }
                })
                .collect();
            let adaptive = candidates.len() > 1;
            return Self { candidates, adaptive };
        }

        let make_github = |u: &str| DownloadCandidate {
            url: u.to_string(),
            tier: CandidateTier::Official,
            source: DownloadSourceInfo {
                kind: DownloadSourceKind::Github,
                label: "GitHub".into(),
                destination: "github.com".into(),
            },
        };
        let make_site = |site: &DownloadSite, gh_url: &str| DownloadCandidate {
            url: format!("{}{}", site.prefix, gh_url),
            tier: CandidateTier::ThirdParty,
            source: DownloadSourceInfo {
                kind: DownloadSourceKind::Site { id: site.id.clone() },
                label: site.name.clone(),
                destination: site.prefix.trim_end_matches('/').to_string(),
            },
        };

        match &settings.source {
            DownloadSource::Auto => {
                let mut candidates = Vec::with_capacity(all.len() + github_urls.len() * sites.len());
                for u in &all {
                    if u.starts_with(GITHUB_PREFIX) {
                        candidates.push(make_github(u));
                    } else {
                        let host = safe_host(u);
                        candidates.push(DownloadCandidate {
                            url: (*u).to_string(),
                            tier: CandidateTier::Official,
                            source: DownloadSourceInfo {
                                kind: DownloadSourceKind::OfficialMirror,
                                label: host.clone(),
                                destination: host,
                            },
                        });
                    }
                }
                for u in &github_urls {
                    for site in sites {
                        candidates.push(make_site(site, u));
                    }
                }
                Self {
                    candidates,
                    adaptive: true,
                }
            }
            DownloadSource::GithubOnly => Self {
                candidates: github_urls.into_iter().map(make_github).collect(),
                adaptive: false,
            },
            DownloadSource::Site { id } => {
                if let Some(site) = sites.iter().find(|s| &s.id == id) {
                    let mut candidates = Vec::with_capacity(github_urls.len() * 2);
                    for u in &github_urls {
                        candidates.push(make_site(site, u));
                        candidates.push(make_github(u));
                    }
                    Self {
                        candidates,
                        adaptive: false,
                    }
                } else {
                    Self {
                        candidates: github_urls.into_iter().map(make_github).collect(),
                        adaptive: false,
                    }
                }
            }
            DownloadSource::Custom => {
                if let Ok(prefix) = github_accelerator(&settings.custom_prefix) {
                    if !prefix.is_empty() {
                        let dest = prefix.trim_end_matches('/').to_string();
                        let mut candidates = Vec::with_capacity(github_urls.len() * 2);
                        for u in &github_urls {
                            candidates.push(DownloadCandidate {
                                url: format!("{prefix}{u}"),
                                tier: CandidateTier::ThirdParty,
                                source: DownloadSourceInfo {
                                    kind: DownloadSourceKind::Custom,
                                    label: String::new(),
                                    destination: dest.clone(),
                                },
                            });
                            candidates.push(make_github(u));
                        }
                        return Self {
                            candidates,
                            adaptive: false,
                        };
                    }
                }
                Self {
                    candidates: github_urls.into_iter().map(make_github).collect(),
                    adaptive: false,
                }
            }
        }
    }

    /// Plain sequential plan from raw URLs (for callers without `DownloadSettings`).
    pub fn from_urls(urls: &[String], adaptive: bool) -> Self {
        let candidates = urls
            .iter()
            .map(|u| {
                let (kind, label, destination) = if u.starts_with(GITHUB_PREFIX) {
                    (DownloadSourceKind::Github, "GitHub".into(), "github.com".into())
                } else {
                    let host = safe_host(u);
                    (DownloadSourceKind::Official, host.clone(), host)
                };
                DownloadCandidate {
                    url: u.clone(),
                    tier: CandidateTier::Official,
                    source: DownloadSourceInfo {
                        kind,
                        label,
                        destination,
                    },
                }
            })
            .collect();
        Self { candidates, adaptive }
    }

    pub fn urls(&self) -> Vec<String> {
        self.candidates.iter().map(|c| c.url.clone()).collect()
    }
}

/// Safe host (and port when non-default) for logs and display; strips credentials, paths and queries.
pub fn safe_host(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(u) => match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            _ => "unknown".into(),
        },
        Err(_) => "unknown".into(),
    }
}

/// Safe URL for diagnostic logs: removes any embedded userinfo, query or fragment.
pub fn safe_log_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_query(None);
            u.set_fragment(None);
            u.into()
        }
        Err(_) => crate::sanitize::sanitize(raw),
    }
}

/// Diagnostic and lifecycle events emitted by [`download_adaptive`] for logging and route tracking.
#[derive(Clone, Debug)]
pub enum DownloadEvent {
    CacheReused {
        source: DownloadSourceInfo,
        url: String,
        age_secs: u64,
    },
    SourceSkippedCooldown {
        source: DownloadSourceInfo,
        url: String,
    },
    ProbeSucceeded {
        source: DownloadSourceInfo,
        url: String,
        sample: ProbeSample,
    },
    ProbeFailed {
        source: DownloadSourceInfo,
        url: String,
        failure: SpeedTestFailure,
        detail: String,
    },
    Switched {
        notice: DownloadSwitchNotice,
        from_bps: Option<u64>,
        to_bps: Option<u64>,
    },
    SourceAttemptEnded {
        source: DownloadSourceInfo,
        url: String,
        error: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CandidateState {
    Untried,
    Active,
    ProbedGood {
        bytes_per_sec: u64,
        ttfb_ms: u64,
    },
    SwitchedOut {
        last_speed_bps: u64,
        fallback_used: bool,
    },
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeTrigger {
    SlowConnect,
    SlowSpeed,
    NoData,
}

struct ProbeWave {
    gen: u64,
    tier: CandidateTier,
    trigger: ProbeTrigger,
    cancel: Arc<AtomicBool>,
    pending: usize,
    best: Option<(usize, ProbeSample)>,
    started_at: Duration,
    timed_out: bool,
}

/// Rolling transfer throughput and stall tracker driven purely by [`ProbeClock`].
struct TransferTracker {
    started_at: Duration,
    last_data_at: Duration,
    last_sample_at: Duration,
    samples: VecDeque<(Duration, u64)>,
    slow_since: Option<Duration>,
    attempt_bytes: u64,
    window: Duration,
}
impl TransferTracker {
    fn new(now: Duration, window: Duration) -> Self {
        Self {
            started_at: now,
            last_data_at: now,
            last_sample_at: now,
            samples: VecDeque::new(),
            slow_since: None,
            attempt_bytes: 0,
            window,
        }
    }

    fn on_bytes(&mut self, now: Duration, n: u64, threshold_bps: u64) {
        let prev_time = self.last_sample_at;
        self.samples.push_back((now, n));
        self.attempt_bytes = self.attempt_bytes.saturating_add(n);
        self.last_data_at = now;
        self.last_sample_at = now;

        let keep_after = now.saturating_sub(self.window);
        while self.samples.front().is_some_and(|(t, _)| *t < keep_after) {
            self.samples.pop_front();
        }

        let total_elapsed = now.saturating_sub(self.started_at);
        if total_elapsed.is_zero() {
            return;
        }
        let step = now.saturating_sub(prev_time);
        let span = Duration::from_secs(1).max(step).min(total_elapsed);
        let cutoff = now.saturating_sub(span);
        let bytes_in_span: u64 = self
            .samples
            .iter()
            .filter(|(t, _)| *t > cutoff)
            .map(|(_, b)| *b)
            .sum();
        let rate = bytes_per_sec(bytes_in_span, span);
        if rate < threshold_bps {
            if self.slow_since.is_none() {
                self.slow_since = Some(prev_time);
            }
        } else {
            self.slow_since = None;
        }
    }

    fn is_sustained_slow(&self, now: Duration, policy: &AdaptivePolicy) -> bool {
        let Some(since) = self.slow_since else {
            return false;
        };
        if now.saturating_sub(since) < policy.slow_sustain_window {
            return false;
        }
        self.comparison_speed(now)
            .is_some_and(|bps| bps < policy.slow_speed_bytes_per_sec)
    }

    /// Throughput over the recent rolling window for display and +50% comparison.
    /// Returns `None` until enough time/data has accumulated (avoids fabricated numbers).
    fn display_speed(&self, now: Duration, no_data_timeout: Duration) -> Option<u64> {
        if self.attempt_bytes == 0 {
            return None;
        }
        if now.saturating_sub(self.last_data_at) >= no_data_timeout {
            return None;
        }
        let elapsed = now.saturating_sub(self.started_at);
        if elapsed < Duration::from_millis(200) {
            return None;
        }
        self.comparison_speed(now)
    }

    /// Sustained speed over the recent window (up to `self.window`), available as soon as any
    /// positive time has elapsed since `started_at`. When data arrived within the last second,
    /// anchors the window at `last_data_at` so brief inter-chunk gaps do not artificially depress
    /// the measured rate; longer silences (`>= 1s`) extend the window to `now`.
    fn comparison_speed(&self, now: Duration) -> Option<u64> {
        if self.attempt_bytes == 0 {
            return None;
        }
        let end = if now.saturating_sub(self.last_data_at) < Duration::from_secs(1) {
            self.last_data_at
        } else {
            now
        };
        let elapsed = end.saturating_sub(self.started_at);
        if elapsed.is_zero() {
            return None;
        }
        let span = elapsed.min(self.window);
        let cutoff = end.saturating_sub(span);
        let bytes: u64 = self
            .samples
            .iter()
            .filter(|(t, _)| *t > cutoff || (cutoff == self.started_at && *t >= cutoff))
            .map(|(_, b)| *b)
            .sum();
        Some(bytes_per_sec(bytes, span))
    }

    fn eta_secs(&self, now: Duration, bytes: u64, total: Option<u64>, no_data_timeout: Duration) -> Option<u64> {
        let total = total?;
        let bps = self.display_speed(now, no_data_timeout)?;
        if bps == 0 {
            return None;
        }
        let remaining = total.saturating_sub(bytes);
        if remaining == 0 {
            Some(0)
        } else {
            Some(remaining.div_ceil(bps))
        }
    }

    fn no_data_elapsed(&self, now: Duration) -> Duration {
        now.saturating_sub(self.last_data_at)
    }

    /// What the transfer shows at `now`: its bytes from `source`, the speed and time left only
    /// while they can be measured.
    fn progress(
        &self,
        now: Duration,
        bytes: u64,
        total: Option<u64>,
        source: &DownloadSourceInfo,
        switched: Option<&DownloadSwitchNotice>,
        no_data_timeout: Duration,
    ) -> DownloadProgress {
        DownloadProgress {
            bytes,
            total,
            source: Some(source.clone()),
            bytes_per_sec: self.display_speed(now, no_data_timeout),
            eta_secs: self.eta_secs(now, bytes, total, no_data_timeout),
            switched: switched.cloned(),
        }
    }
}

fn bytes_per_sec(bytes: u64, elapsed: Duration) -> u64 {
    let micros = elapsed.as_micros().max(1);
    ((bytes as u128 * 1_000_000) / micros).min(u64::MAX as u128) as u64
}

fn is_probe_slow(sample: ProbeSample, policy: &AdaptivePolicy) -> bool {
    Duration::from_millis(sample.ttfb_ms) > policy.connect_slow_threshold
        || sample.bytes_per_sec < policy.slow_speed_bytes_per_sec
}

/// True iff `candidate_bps` is at least 50% faster than `current_bps`.
pub(crate) fn is_significantly_faster(candidate_bps: u64, current_bps: u64) -> bool {
    if current_bps == 0 {
        return candidate_bps > 0;
    }
    (candidate_bps as u128) * SWITCH_GAIN_DENOMINATOR >= (current_bps as u128) * SWITCH_GAIN_NUMERATOR
}

fn better_sample(a: ProbeSample, b: ProbeSample) -> bool {
    a.bytes_per_sec > b.bytes_per_sec || (a.bytes_per_sec == b.bytes_per_sec && a.ttfb_ms < b.ttfb_ms)
}

fn probe_error_to_resource(failure: SpeedTestFailure, detail: String) -> ResourceError {
    match failure {
        SpeedTestFailure::Http { status } => ResourceError::Http(status),
        SpeedTestFailure::Unreachable => ResourceError::Unreachable(detail),
        SpeedTestFailure::TimedOut => ResourceError::TimedOut(detail),
        SpeedTestFailure::Interrupted => ResourceError::Interrupted(detail),
        SpeedTestFailure::Intercepted => ResourceError::Intercepted(detail),
        SpeedTestFailure::Tls => ResourceError::Tls(detail),
        SpeedTestFailure::RedirectRefused => ResourceError::RedirectRefused(detail),
        SpeedTestFailure::UnexpectedContent => ResourceError::UnexpectedContent(detail),
        SpeedTestFailure::InvalidRange => ResourceError::InvalidRange(detail),
        SpeedTestFailure::InvalidProxy => ResourceError::InvalidProxy(detail),
        SpeedTestFailure::Other => ResourceError::Invalid(detail),
    }
}

fn is_local_fatal(e: &ResourceError) -> bool {
    matches!(
        e,
        ResourceError::Cancelled | ResourceError::Io(_) | ResourceError::InvalidProxy(_)
    )
}

enum AttemptOutcome {
    Done(Downloaded),
    Switch {
        to: usize,
        reason: DownloadSwitchReason,
        from_bps: Option<u64>,
        to_bps: Option<u64>,
    },
    Failed(ResourceError),
    Fatal(ResourceError),
}

/// Downloads `spec` using `plan`, `clock` and `policy`:
/// - Single official source starts directly; multiple official sources are probed in parallel first.
/// - Third-party sites are probed only in `Auto` mode when all official sources are slow or failed.
/// - Every auto-probe reads at most `policy.probe_max_bytes` (256 KiB) in memory without writing
///   to disk or counting toward download progress.
/// - Only the coordinator writes `.part` and promotes to `target` (single writer invariant).
/// - Cancellation stops both active transfer and in-flight probes immediately, retains `.part`,
///   and tries no further source.
/// - Local filesystem I/O and invalid-proxy errors abort immediately without failing over.
/// - Cross-source integrity failure discards `.part`, allows the current source one clean retry
///   from byte 0, and then moves to remaining sources; an existing valid target is never replaced
///   by an unverified file.
#[allow(clippy::too_many_arguments)]
pub fn download_adaptive(
    fetch: &(dyn Fetch + Sync),
    clock: &(dyn ProbeClock + Sync),
    directory: &Path,
    spec: &DownloadSpec,
    plan: &DownloadPlan,
    policy: &AdaptivePolicy,
    cancel: &AtomicBool,
    progress: impl FnMut(DownloadProgress),
    on_event: impl FnMut(DownloadEvent),
) -> ResourceResult<Downloaded> {
    download_adaptive_with_route(
        fetch,
        clock,
        directory,
        spec,
        plan,
        &RoutePlanHints::default(),
        policy,
        cancel,
        progress,
        on_event,
    )
    .0
}

/// Like [`download_adaptive`], applying pre-resolved [`RoutePlanHints`] (cached preferred route and
/// Automatic cooldown exclusions) and returning a pure [`RouteObservation`] that callers commit to
/// [`super::RouteMemory`] once any post-download checks (such as update signature verification)
/// complete under an unchanged network environment.
#[allow(clippy::too_many_arguments)]
pub fn download_adaptive_with_route(
    fetch: &(dyn Fetch + Sync),
    clock: &(dyn ProbeClock + Sync),
    directory: &Path,
    spec: &DownloadSpec,
    plan: &DownloadPlan,
    hints: &RoutePlanHints,
    policy: &AdaptivePolicy,
    cancel: &AtomicBool,
    mut progress: impl FnMut(DownloadProgress),
    mut on_event: impl FnMut(DownloadEvent),
) -> (ResourceResult<Downloaded>, RouteObservation) {
    for (source, url) in &hints.skipped_cooldown {
        on_event(DownloadEvent::SourceSkippedCooldown {
            source: source.clone(),
            url: url.clone(),
        });
    }
    if !super::matches_pattern(r"^[A-Za-z0-9][A-Za-z0-9._-]*$", &spec.file_name) || spec.file_name.ends_with(".part") {
        return (Err(invalid("Unsafe download file name")), RouteObservation::default());
    }
    if let Some(sha) = &spec.sha256 {
        if let Err(e) = validate_sha256(sha) {
            return (Err(e), RouteObservation::default());
        }
    }
    if plan.candidates.is_empty() {
        return (Err(invalid("No download address")), RouteObservation::default());
    }
    if let Err(e) = check_cancel(cancel) {
        return (Err(e), RouteObservation::default());
    }
    if let Err(e) = fs::create_dir_all(directory) {
        return (Err(e.into()), RouteObservation::default());
    }
    let target = directory.join(&spec.file_name);
    let part = directory.join(format!("{}.part", spec.file_name));

    if let Some(existing) = valid_existing(&target, spec) {
        progress(DownloadProgress::bytes_only(existing.size, Some(existing.size)));
        return (Ok(existing), RouteObservation::default());
    }
    if spec.size.is_some() || spec.sha256.is_some() {
        if let Some(mut complete) = valid_existing(&part, spec) {
            if let Err(e) = check_cancel(cancel) {
                return (Err(e), RouteObservation::default());
            }
            if let Err(e) = replace_file(&part, &target) {
                return (Err(e), RouteObservation::default());
            }
            complete.path = target;
            progress(DownloadProgress::bytes_only(complete.size, Some(complete.size)));
            return (Ok(complete), RouteObservation::default());
        }
    }

    let probe_target = ProbeTarget {
        url: plan.candidates[0].url.clone(),
        file_name: spec.file_name.clone(),
        expected_size: spec.size,
        expected_magic: None,
    };

    let mut states = vec![CandidateState::Untried; plan.candidates.len()];
    let mut last_failure: Option<ResourceError> = None;
    let mut switch_seq: u64 = 0;
    let mut current_switch: Option<DownloadSwitchNotice> = None;

    let mut evicted_keys: BTreeSet<RouteKey> = BTreeSet::new();
    let mut failed_keys: BTreeSet<RouteKey> = BTreeSet::new();
    let mut winner_selected = false;

    let finish_obs = |winner: Option<RouteKey>,
                      winner_selected: bool,
                      evicted: &BTreeSet<RouteKey>,
                      failed: &BTreeSet<RouteKey>|
     -> RouteObservation {
        let evicted_vec = evicted
            .iter()
            .filter(|k| winner.as_ref() != Some(*k))
            .cloned()
            .collect();
        let failed_vec = failed
            .iter()
            .filter(|k| winner.as_ref() != Some(*k))
            .cloned()
            .collect();
        RouteObservation {
            adaptive: plan.adaptive,
            winner,
            winner_selected,
            evicted: evicted_vec,
            failed: failed_vec,
        }
    };

    // Step 1: Initial candidate selection.
    let official_indices: Vec<usize> = plan
        .candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == CandidateTier::Official)
        .map(|(i, _)| i)
        .collect();
    let third_party_indices: Vec<usize> = plan
        .candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == CandidateTier::ThirdParty)
        .map(|(i, _)| i)
        .collect();

    let mut started_from_cache = false;
    let mut current_idx = if plan.adaptive
        && hints.start_index.is_some_and(|idx| idx < plan.candidates.len())
    {
        let idx = hints.start_index.expect("checked start_index");
        started_from_cache = true;
        let cand = &plan.candidates[idx];
        on_event(DownloadEvent::CacheReused {
            source: cand.source.clone(),
            url: cand.url.clone(),
            age_secs: hints.cache_age_secs.unwrap_or(0),
        });
        idx
    } else if plan.adaptive && official_indices.len() >= 2 {
        winner_selected = true;
        let probed = {
            let mut emit = |ev: DownloadEvent| {
                observe_probe_failure(&ev, &mut failed_keys, &mut evicted_keys);
                on_event(ev);
            };
            parallel_probe(
                fetch,
                clock,
                plan,
                &probe_target,
                &official_indices,
                policy,
                cancel,
                &mut states,
                &mut last_failure,
                &mut emit,
            )
        };
        let probed = match probed {
            Ok(p) => p,
            Err(e) => {
                let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                return (Err(e), obs);
            }
        };
        let best_fast_official = probed
            .iter()
            .copied()
            .filter(|(_, s)| !is_probe_slow(*s, policy))
            .max_by(|(_, a), (_, b)| a.bytes_per_sec.cmp(&b.bytes_per_sec).then_with(|| b.ttfb_ms.cmp(&a.ttfb_ms)));
        let best_any_official = probed
            .iter()
            .copied()
            .max_by(|(_, a), (_, b)| a.bytes_per_sec.cmp(&b.bytes_per_sec).then_with(|| b.ttfb_ms.cmp(&a.ttfb_ms)));

        let chosen = if let Some((idx, _)) = best_fast_official {
            idx
        } else if !third_party_indices.is_empty() {
            // All official sources failed or were slow: probe permitted third-party sites.
            let tp_probed = {
                let mut emit = |ev: DownloadEvent| {
                    observe_probe_failure(&ev, &mut failed_keys, &mut evicted_keys);
                    on_event(ev);
                };
                parallel_probe(
                    fetch,
                    clock,
                    plan,
                    &probe_target,
                    &third_party_indices,
                    policy,
                    cancel,
                    &mut states,
                    &mut last_failure,
                    &mut emit,
                )
            };
            let tp_probed = match tp_probed {
                Ok(p) => p,
                Err(e) => {
                    let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                    return (Err(e), obs);
                }
            };
            let best_tp = tp_probed
                .iter()
                .copied()
                .max_by(|(_, a), (_, b)| a.bytes_per_sec.cmp(&b.bytes_per_sec).then_with(|| b.ttfb_ms.cmp(&a.ttfb_ms)));
            match (best_any_official, best_tp) {
                (None, Some((tp_idx, _))) => tp_idx,
                (Some((_off_idx, off_s)), Some((tp_idx, tp_s)))
                    if is_significantly_faster(tp_s.bytes_per_sec, off_s.bytes_per_sec) =>
                {
                    tp_idx
                }
                (Some((off_idx, _)), _) => off_idx,
                (None, None) => {
                    let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                    return (
                        Err(last_failure.unwrap_or_else(|| invalid("No download source succeeded"))),
                        obs,
                    );
                }
            }
        } else if let Some((off_idx, _)) = best_any_official {
            off_idx
        } else {
            let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
            return (
                Err(last_failure.unwrap_or_else(|| invalid("No download source succeeded"))),
                obs,
            );
        };
        for &idx in &official_indices {
            if idx != chosen {
                evicted_keys.insert(RouteKey::from_source_info(&plan.candidates[idx].source));
            }
        }
        chosen
    } else {
        0
    };

    if current_idx != 0 && !started_from_cache {
        switch_seq += 1;
        let notice = DownloadSwitchNotice {
            from: None,
            to: plan.candidates[current_idx].source.clone(),
            reason: DownloadSwitchReason::Selected,
            seq: switch_seq,
        };
        on_event(DownloadEvent::Switched {
            notice: notice.clone(),
            from_bps: None,
            to_bps: match states[current_idx] {
                CandidateState::ProbedGood { bytes_per_sec, .. } => Some(bytes_per_sec),
                _ => None,
            },
        });
        current_switch = Some(notice);
    }

    let mut written_here = false;
    // The total the transfer last showed, kept for a switch's own report.
    let mut total = spec.size;
    let mut probe_gen: u64 = 0;

    // Step 2: Bounded transfer loop (at most one active transfer + single writer at any time).
    loop {
        if let Err(e) = check_cancel(cancel) {
            let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
            return (Err(e), obs);
        }
        let prev_fallback_used = matches!(
            states[current_idx],
            CandidateState::SwitchedOut { fallback_used: true, .. }
        );
        states[current_idx] = CandidateState::Active;
        let candidate = &plan.candidates[current_idx];

        let outcome = {
            let mut emit = |ev: DownloadEvent| {
                observe_probe_failure(&ev, &mut failed_keys, &mut evicted_keys);
                on_event(ev);
            };
            let mut report = |p: DownloadProgress| {
                total = p.total;
                progress(p);
            };
            run_attempt(
                fetch,
                clock,
                spec,
                plan,
                &probe_target,
                policy,
                &target,
                &part,
                cancel,
                current_idx,
                prev_fallback_used,
                &mut states,
                &mut written_here,
                &mut probe_gen,
                current_switch.as_ref(),
                &mut report,
                &mut emit,
            )
        };

        match outcome {
            AttemptOutcome::Done(done) => {
                on_event(DownloadEvent::SourceAttemptEnded {
                    source: candidate.source.clone(),
                    url: candidate.url.clone(),
                    error: None,
                });
                let winner = RouteKey::from_source_info(&candidate.source);
                let obs = finish_obs(Some(winner), winner_selected, &evicted_keys, &failed_keys);
                return (Ok(done), obs);
            }
            AttemptOutcome::Fatal(err) => {
                on_event(DownloadEvent::SourceAttemptEnded {
                    source: candidate.source.clone(),
                    url: candidate.url.clone(),
                    error: Some(err.to_string()),
                });
                let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                return (Err(err), obs);
            }
            AttemptOutcome::Switch {
                to,
                reason,
                from_bps,
                to_bps,
            } => {
                let from_info = candidate.source.clone();
                let from_key = RouteKey::from_source_info(&from_info);
                evicted_keys.insert(from_key.clone());
                if reason == DownloadSwitchReason::Stalled {
                    failed_keys.insert(from_key);
                }
                winner_selected = true;
                states[current_idx] = CandidateState::SwitchedOut {
                    last_speed_bps: from_bps.unwrap_or(0),
                    fallback_used: prev_fallback_used,
                };
                let reason_text = match reason {
                    DownloadSwitchReason::Stalled => "Download interrupted (stalled)".to_string(),
                    _ => format!("switched ({reason:?})"),
                };
                on_event(DownloadEvent::SourceAttemptEnded {
                    source: from_info.clone(),
                    url: candidate.url.clone(),
                    error: Some(reason_text),
                });
                switch_seq += 1;
                let notice = DownloadSwitchNotice {
                    from: Some(from_info),
                    to: plan.candidates[to].source.clone(),
                    reason,
                    seq: switch_seq,
                };
                on_event(DownloadEvent::Switched {
                    notice: notice.clone(),
                    from_bps,
                    to_bps,
                });
                current_switch = Some(notice);
                current_idx = to;
                progress(switched_progress((kept_bytes(&part), total), &plan.candidates[current_idx].source, current_switch.as_ref()));
            }
            AttemptOutcome::Failed(err) => {
                // A stop that came with the failure: the source is not blamed for it.
                if let Err(cancel_err) = check_cancel(cancel) {
                    let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                    return (Err(cancel_err), obs);
                }
                states[current_idx] = CandidateState::Failed;
                let failed_key = RouteKey::from_source_info(&candidate.source);
                failed_keys.insert(failed_key.clone());
                evicted_keys.insert(failed_key);
                on_event(DownloadEvent::SourceAttemptEnded {
                    source: candidate.source.clone(),
                    url: candidate.url.clone(),
                    error: Some(err.to_string()),
                });
                last_failure = Some(err);

                let next_res = {
                    let mut emit = |ev: DownloadEvent| {
                        observe_probe_failure(&ev, &mut failed_keys, &mut evicted_keys);
                        on_event(ev);
                    };
                    select_next_after_failure(
                        fetch,
                        clock,
                        plan,
                        &probe_target,
                        policy,
                        cancel,
                        &mut states,
                        &mut last_failure,
                        &mut emit,
                    )
                };
                let next_idx = match next_res {
                    Ok(Some(idx)) => idx,
                    Ok(None) => {
                        let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                        return (Err(last_failure.expect("at least one candidate failed")), obs);
                    }
                    Err(e) => {
                        let obs = finish_obs(None, false, &evicted_keys, &failed_keys);
                        return (Err(e), obs);
                    }
                };

                winner_selected = true;
                switch_seq += 1;
                let notice = DownloadSwitchNotice {
                    from: Some(candidate.source.clone()),
                    to: plan.candidates[next_idx].source.clone(),
                    reason: DownloadSwitchReason::Failed,
                    seq: switch_seq,
                };
                let to_bps = match states[next_idx] {
                    CandidateState::ProbedGood { bytes_per_sec, .. } => Some(bytes_per_sec),
                    _ => None,
                };
                on_event(DownloadEvent::Switched {
                    notice: notice.clone(),
                    from_bps: None,
                    to_bps,
                });
                current_switch = Some(notice);
                current_idx = next_idx;
                progress(switched_progress((kept_bytes(&part), total), &plan.candidates[current_idx].source, current_switch.as_ref()));
            }
        }
    }
}

/// A switch told at once, before the new source sends anything: the bytes the partial file still
/// holds (none once a failure discarded it), the new source and why, and no speed or time left
/// until that source is measured.
fn switched_progress(
    (bytes, total): (u64, Option<u64>),
    source: &DownloadSourceInfo,
    switched: Option<&DownloadSwitchNotice>,
) -> DownloadProgress {
    DownloadProgress { bytes, total, source: Some(source.clone()), bytes_per_sec: None, eta_secs: None, switched: switched.cloned() }
}

/// The bytes the partial download file holds; none when there is none.
fn kept_bytes(part: &Path) -> u64 {
    fs::metadata(part).ok().filter(|m| m.is_file()).map_or(0, |m| m.len())
}

fn observe_probe_failure(
    ev: &DownloadEvent,
    failed_keys: &mut BTreeSet<RouteKey>,
    evicted_keys: &mut BTreeSet<RouteKey>,
) {
    if let DownloadEvent::ProbeFailed {
        source,
        failure,
        ..
    } = ev
    {
        if *failure != SpeedTestFailure::InvalidProxy {
            let key = RouteKey::from_source_info(source);
            failed_keys.insert(key.clone());
            evicted_keys.insert(key);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn parallel_probe(
    fetch: &(dyn Fetch + Sync),
    clock: &(dyn ProbeClock + Sync),
    plan: &DownloadPlan,
    probe_target: &ProbeTarget,
    indices: &[usize],
    policy: &AdaptivePolicy,
    cancel: &AtomicBool,
    states: &mut [CandidateState],
    last_failure: &mut Option<ResourceError>,
    on_event: &mut impl FnMut(DownloadEvent),
) -> ResourceResult<Vec<(usize, ProbeSample)>> {
    check_cancel(cancel)?;
    let wave_cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<(usize, Result<ProbeSample, ProbeOutcomeError>)>();
    let mut raw: Vec<Option<Result<ProbeSample, ProbeOutcomeError>>> = vec![None; plan.candidates.len()];
    let mut results = Vec::new();
    let mut fatal: Option<ResourceError> = None;

    let wave_start = clock.now();
    let mut timed_out = false;
    let mut received = 0usize;

    std::thread::scope(|scope| {
        for &idx in indices {
            let tx = tx.clone();
            let wc = wave_cancel.clone();
            let url = &plan.candidates[idx].url;
            scope.spawn(move || {
                let res = probe_url_cancellable(
                    fetch,
                    clock,
                    url,
                    probe_target,
                    0,
                    policy.probe_max_bytes,
                    policy.probe_timeout,
                    &wc,
                    cancel,
                );
                let _ = tx.send((idx, res));
            });
        }
        drop(tx);

        while received < indices.len() {
            match rx.recv_timeout(policy.poll_interval) {
                Ok((idx, res)) => {
                    received += 1;
                    if cancel.load(Ordering::Acquire) {
                        wave_cancel.store(true, Ordering::Release);
                        fatal = Some(ResourceError::Cancelled);
                        continue;
                    }
                    if matches!(
                        res,
                        Err(ProbeOutcomeError::Failed {
                            failure: SpeedTestFailure::InvalidProxy,
                            ..
                        })
                    ) {
                        wave_cancel.store(true, Ordering::Release);
                    } else if matches!(res, Err(ProbeOutcomeError::Cancelled)) && !timed_out {
                        wave_cancel.store(true, Ordering::Release);
                    }
                    raw[idx] = Some(res);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if cancel.load(Ordering::Acquire) {
                        wave_cancel.store(true, Ordering::Release);
                        fatal = Some(ResourceError::Cancelled);
                    } else if !timed_out && clock.now().saturating_sub(wave_start) >= policy.probe_timeout {
                        timed_out = true;
                        wave_cancel.store(true, Ordering::Release);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    // Process outcomes in deterministic candidate order so logs and `last_failure` never depend on thread scheduling.
    for &idx in indices {
        let res = match raw[idx].take() {
            Some(r) => r,
            None if timed_out && !cancel.load(Ordering::Acquire) => Err(ProbeOutcomeError::Failed {
                failure: SpeedTestFailure::TimedOut,
                detail: "Probe timed out".into(),
            }),
            None => continue,
        };
        let res = match res {
            Err(ProbeOutcomeError::Cancelled) if timed_out && !cancel.load(Ordering::Acquire) => {
                Err(ProbeOutcomeError::Failed {
                    failure: SpeedTestFailure::TimedOut,
                    detail: "Probe timed out".into(),
                })
            }
            other => other,
        };
        let cand = &plan.candidates[idx];
        match res {
            Ok(sample) => {
                states[idx] = CandidateState::ProbedGood {
                    bytes_per_sec: sample.bytes_per_sec,
                    ttfb_ms: sample.ttfb_ms,
                };
                on_event(DownloadEvent::ProbeSucceeded {
                    source: cand.source.clone(),
                    url: cand.url.clone(),
                    sample,
                });
                results.push((idx, sample));
            }
            Err(ProbeOutcomeError::Cancelled) => {
                fatal.get_or_insert(ResourceError::Cancelled);
            }
            Err(ProbeOutcomeError::Failed { failure, detail }) => {
                on_event(DownloadEvent::ProbeFailed {
                    source: cand.source.clone(),
                    url: cand.url.clone(),
                    failure: failure.clone(),
                    detail: detail.clone(),
                });
                if failure == SpeedTestFailure::InvalidProxy {
                    fatal = Some(ResourceError::InvalidProxy(detail));
                } else {
                    states[idx] = CandidateState::Failed;
                    let err = probe_error_to_resource(failure, detail);
                    on_event(DownloadEvent::SourceAttemptEnded {
                        source: cand.source.clone(),
                        url: cand.url.clone(),
                        error: Some(err.to_string()),
                    });
                    *last_failure = Some(err);
                }
            }
        }
    }

    if let Some(err) = fatal {
        return Err(err);
    }
    check_cancel(cancel)?;
    Ok(results)
}

#[allow(clippy::too_many_arguments)]
fn select_next_after_failure(
    fetch: &(dyn Fetch + Sync),
    clock: &(dyn ProbeClock + Sync),
    plan: &DownloadPlan,
    probe_target: &ProbeTarget,
    policy: &AdaptivePolicy,
    cancel: &AtomicBool,
    states: &mut [CandidateState],
    last_failure: &mut Option<ResourceError>,
    on_event: &mut impl FnMut(DownloadEvent),
) -> ResourceResult<Option<usize>> {
    check_cancel(cancel)?;
    if !plan.adaptive {
        return Ok(states.iter().position(|s| matches!(s, CandidateState::Untried)));
    }

    for tier in [CandidateTier::Official, CandidateTier::ThirdParty] {
        let untried: Vec<usize> = plan
            .candidates
            .iter()
            .enumerate()
            .filter(|(i, c)| c.tier == tier && matches!(states[*i], CandidateState::Untried))
            .map(|(i, _)| i)
            .collect();
        let existing_good = best_probed_in_tier(plan, states, tier);

        if untried.is_empty() {
            if let Some((idx, _)) = existing_good {
                return Ok(Some(idx));
            }
            continue;
        }
        if untried.len() == 1 && existing_good.is_none() {
            // Only one candidate left in this tier after a hard failure: switch directly without
            // spending an extra probe round-trip.
            return Ok(Some(untried[0]));
        }
        let _ = parallel_probe(
            fetch,
            clock,
            plan,
            probe_target,
            &untried,
            policy,
            cancel,
            states,
            last_failure,
            on_event,
        )?;
        if let Some((idx, _)) = best_probed_in_tier(plan, states, tier) {
            return Ok(Some(idx));
        }
    }

    // Bounded last resort: return at most once to the best candidate that was previously making
    // progress (switched out only because slow, never failed).
    let fallback = states
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match *s {
            CandidateState::SwitchedOut {
                last_speed_bps,
                fallback_used: false,
            } => Some((i, last_speed_bps)),
            _ => None,
        })
        .max_by_key(|(_, bps)| *bps)
        .map(|(i, _)| i);
    if let Some(idx) = fallback {
        if let CandidateState::SwitchedOut { last_speed_bps, .. } = states[idx] {
            states[idx] = CandidateState::SwitchedOut {
                last_speed_bps,
                fallback_used: true,
            };
        }
        return Ok(Some(idx));
    }
    Ok(None)
}

fn best_probed_in_tier(
    plan: &DownloadPlan,
    states: &[CandidateState],
    tier: CandidateTier,
) -> Option<(usize, ProbeSample)> {
    plan.candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == tier)
        .filter_map(|(i, _)| match states[i] {
            CandidateState::ProbedGood { bytes_per_sec, ttfb_ms } => Some((
                i,
                ProbeSample {
                    ttfb_ms,
                    bytes_per_sec,
                    bytes_read: 0,
                },
            )),
            _ => None,
        })
        .max_by(|(_, a), (_, b)| a.bytes_per_sec.cmp(&b.bytes_per_sec).then_with(|| b.ttfb_ms.cmp(&a.ttfb_ms)))
}

fn next_probe_tier(
    plan: &DownloadPlan,
    states: &[CandidateState],
    current_idx: usize,
    tried_tiers: (bool, bool),
) -> Option<(CandidateTier, Vec<usize>)> {
    if !tried_tiers.0 {
        let off: Vec<usize> = plan
            .candidates
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                *i != current_idx
                    && c.tier == CandidateTier::Official
                    && matches!(states[*i], CandidateState::Untried | CandidateState::ProbedGood { .. })
            })
            .map(|(i, _)| i)
            .collect();
        if !off.is_empty() {
            return Some((CandidateTier::Official, off));
        }
    }
    if !tried_tiers.1 {
        let tp: Vec<usize> = plan
            .candidates
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                *i != current_idx
                    && c.tier == CandidateTier::ThirdParty
                    && matches!(states[*i], CandidateState::Untried | CandidateState::ProbedGood { .. })
            })
            .map(|(i, _)| i)
            .collect();
        if !tp.is_empty() {
            return Some((CandidateTier::ThirdParty, tp));
        }
    }
    None
}

fn connect_with_retries(
    fetch: &(dyn Fetch + Sync),
    url: &str,
    offset: u64,
    policy: &AdaptivePolicy,
    attempt_cancel: &Arc<AtomicBool>,
    parent_cancel: &AtomicBool,
) -> ResourceResult<FetchResponse> {
    let mut retries = 0u32;
    let range = (offset > 0).then_some((offset, None));
    loop {
        if parent_cancel.load(Ordering::Acquire) || attempt_cancel.load(Ordering::Acquire) {
            return Err(ResourceError::Cancelled);
        }
        match fetch.get_cancellable(url, range, attempt_cancel) {
            Err(e) if e.before_response() && retries < policy.connect_retries => {
                retries += 1;
                if !policy.retry_delay.is_zero() {
                    let mut slept = Duration::ZERO;
                    while slept < policy.retry_delay {
                        if parent_cancel.load(Ordering::Acquire) || attempt_cancel.load(Ordering::Acquire) {
                            return Err(ResourceError::Cancelled);
                        }
                        let step = (policy.retry_delay - slept).min(Duration::from_millis(25));
                        std::thread::sleep(step);
                        slept += step;
                    }
                }
            }
            other => return other,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_attempt(
    fetch: &(dyn Fetch + Sync),
    clock: &(dyn ProbeClock + Sync),
    spec: &DownloadSpec,
    plan: &DownloadPlan,
    probe_target: &ProbeTarget,
    policy: &AdaptivePolicy,
    target: &Path,
    part: &Path,
    cancel: &AtomicBool,
    current_idx: usize,
    is_last_resort: bool,
    states: &mut [CandidateState],
    written_here: &mut bool,
    probe_gen: &mut u64,
    current_switch: Option<&DownloadSwitchNotice>,
    progress: &mut impl FnMut(DownloadProgress),
    on_event: &mut impl FnMut(DownloadEvent),
) -> AttemptOutcome {
    if spec
        .size
        .is_some_and(|n| fs::metadata(part).is_ok_and(|m| m.is_file() && m.len() > n))
    {
        if let Err(e) = fs::remove_file(part) {
            return AttemptOutcome::Fatal(e.into());
        }
    }
    let mut offset = fs::metadata(part)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .unwrap_or(0);
    let mut continues_another = offset > 0 && *written_here;
    let mut restarted = false;

    loop {
        if cancel.load(Ordering::Acquire) {
            return AttemptOutcome::Fatal(ResourceError::Cancelled);
        }
        let candidate = &plan.candidates[current_idx];
        let mut active_wave: Option<ProbeWave> = None;
        let mut tried_tiers = (false, false);
        let mut slow_probe_done = is_last_resort;

        let outcome = std::thread::scope(|scope| {
            let (probe_tx, probe_rx) =
                mpsc::channel::<(u64, usize, Result<ProbeSample, ProbeOutcomeError>)>();
            let attempt_cancel = Arc::new(AtomicBool::new(false));

            let spawn_wave = |wave_slot: &mut Option<ProbeWave>,
                              tried: &mut (bool, bool),
                              pgen: &mut u64,
                              states_ref: &[CandidateState],
                              trigger: ProbeTrigger|
             -> bool {
                let Some((tier, indices)) = next_probe_tier(plan, states_ref, current_idx, *tried) else {
                    return false;
                };
                match tier {
                    CandidateTier::Official => tried.0 = true,
                    CandidateTier::ThirdParty => tried.1 = true,
                }
                *pgen += 1;
                let gen = *pgen;
                let wc = Arc::new(AtomicBool::new(false));
                let pending = indices.len();
                for idx in indices {
                    let tx = probe_tx.clone();
                    let wc_c = wc.clone();
                    let url = &plan.candidates[idx].url;
                    scope.spawn(move || {
                        let res = probe_url_cancellable(
                            fetch,
                            clock,
                            url,
                            probe_target,
                            0,
                            policy.probe_max_bytes,
                            policy.probe_timeout,
                            &wc_c,
                            cancel,
                        );
                        let _ = tx.send((gen, idx, res));
                    });
                }
                *wave_slot = Some(ProbeWave {
                    gen,
                    tier,
                    trigger,
                    cancel: wc,
                    pending,
                    best: None,
                    started_at: clock.now(),
                    timed_out: false,
                });
                true
            };

            let cancel_wave = |wave_slot: &mut Option<ProbeWave>, pgen: &mut u64| {
                if let Some(w) = wave_slot.take() {
                    w.cancel.store(true, Ordering::Release);
                    *pgen += 1;
                }
            };

            // Phase 2a: Connect on a scoped thread so slow connect (>3s) can launch probes
            // concurrently and cancellation/stall aborts immediately.
            let (conn_tx, conn_rx) = mpsc::channel::<ResourceResult<FetchResponse>>();
            let conn_cancel = attempt_cancel.clone();
            let url_ref = candidate.url.as_str();
            let connect_started = clock.now();
            scope.spawn(move || {
                let res = connect_with_retries(fetch, url_ref, offset, policy, &conn_cancel, cancel);
                let _ = conn_tx.send(res);
            });

            let mut response = loop {
                if cancel.load(Ordering::Acquire) {
                    attempt_cancel.store(true, Ordering::Release);
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                }

                // Drain probe wave results while connecting.
                if let Some(decision) = drain_probes(
                    &probe_rx,
                    &mut active_wave,
                    *probe_gen,
                    plan,
                    states,
                    cancel,
                    clock.now(),
                    policy.probe_timeout,
                    None, // still connecting (0 bytes)
                    true, // no progress yet: any valid probed candidate wins
                    on_event,
                ) {
                    match decision {
                        ProbeDecision::Fatal(err) => {
                            attempt_cancel.store(true, Ordering::Release);
                            cancel_wave(&mut active_wave, probe_gen);
                            return Ok(AttemptOutcome::Fatal(err));
                        }
                        ProbeDecision::Switch { to, to_bps, trigger } => {
                            attempt_cancel.store(true, Ordering::Release);
                            cancel_wave(&mut active_wave, probe_gen);
                            let reason = match trigger {
                                ProbeTrigger::SlowConnect => DownloadSwitchReason::SlowConnect,
                                ProbeTrigger::SlowSpeed => DownloadSwitchReason::SlowSpeed,
                                ProbeTrigger::NoData => DownloadSwitchReason::Stalled,
                            };
                            return Ok(AttemptOutcome::Switch {
                                to,
                                reason,
                                from_bps: None,
                                to_bps: Some(to_bps),
                            });
                        }
                        ProbeDecision::TryNextTier(trigger) => {
                            if !spawn_wave(&mut active_wave, &mut tried_tiers, probe_gen, states, trigger) {
                                slow_probe_done = true;
                            }
                        }
                        ProbeDecision::KeepCurrent => {}
                    }
                }

                match conn_rx.recv_timeout(policy.poll_interval) {
                    Ok(Ok(resp)) => {
                        let elapsed = clock.now().saturating_sub(connect_started);
                        if plan.adaptive
                            && !slow_probe_done
                            && active_wave.is_none()
                            && elapsed > policy.connect_slow_threshold
                        {
                            let _ = spawn_wave(
                                &mut active_wave,
                                &mut tried_tiers,
                                probe_gen,
                                states,
                                ProbeTrigger::SlowConnect,
                            );
                        }
                        break resp;
                    }
                    Ok(Err(e)) => {
                        cancel_wave(&mut active_wave, probe_gen);
                        return Ok(if is_local_fatal(&e) {
                            AttemptOutcome::Fatal(e)
                        } else {
                            AttemptOutcome::Failed(e)
                        });
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        cancel_wave(&mut active_wave, probe_gen);
                        return Ok(AttemptOutcome::Failed(ResourceError::Interrupted(
                            "Connection worker terminated".into(),
                        )));
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let elapsed = clock.now().saturating_sub(connect_started);
                        if plan.adaptive
                            && !slow_probe_done
                            && active_wave.is_none()
                            && elapsed > policy.connect_slow_threshold
                        {
                            let _ = spawn_wave(
                                &mut active_wave,
                                &mut tried_tiers,
                                probe_gen,
                                states,
                                ProbeTrigger::SlowConnect,
                            );
                        }
                        if elapsed >= policy.no_data_switch_timeout && !plan.adaptive && !is_last_resort {
                            if let Some(next_idx) = states
                                .iter()
                                .enumerate()
                                .position(|(i, s)| i != current_idx && matches!(s, CandidateState::Untried))
                            {
                                attempt_cancel.store(true, Ordering::Release);
                                cancel_wave(&mut active_wave, probe_gen);
                                return Ok(AttemptOutcome::Switch {
                                    to: next_idx,
                                    reason: DownloadSwitchReason::Stalled,
                                    from_bps: None,
                                    to_bps: None,
                                });
                            }
                        }
                        if elapsed >= policy.stall_timeout {
                            attempt_cancel.store(true, Ordering::Release);
                            cancel_wave(&mut active_wave, probe_gen);
                            return Ok(AttemptOutcome::Failed(ResourceError::TimedOut(
                                "Connection timed out".into(),
                            )));
                        }
                    }
                }
            };

            // Phase 2b: Validate response headers BEFORE modifying `.part`.
            if offset > 0 && response.status == 416 {
                cancel_wave(&mut active_wave, probe_gen);
                if let Some(mut complete) = valid_existing(part, spec) {
                    if let Err(e) = check_cancel(cancel) {
                        return Ok(AttemptOutcome::Fatal(e));
                    }
                    if let Err(e) = replace_file(part, target) {
                        return Ok(AttemptOutcome::Fatal(e));
                    }
                    complete.path = target.into();
                    progress(DownloadProgress {
                        bytes: complete.size,
                        total: Some(complete.size),
                        source: Some(candidate.source.clone()),
                        bytes_per_sec: None,
                        eta_secs: Some(0),
                        switched: current_switch.cloned(),
                    });
                    return Ok(AttemptOutcome::Done(complete));
                }
                if let Err(e) = fs::remove_file(part) {
                    return Ok(AttemptOutcome::Fatal(e.into()));
                }
                if restarted {
                    return Ok(AttemptOutcome::Failed(invalid(
                        "Server rejected a restarted download",
                    )));
                }
                return Err(RetryFromZero::Range416);
            }

            if let Err(e) = validate_download_response(&response, offset, spec) {
                cancel_wave(&mut active_wave, probe_gen);
                return Ok(AttemptOutcome::Failed(e));
            }

            let resumed = offset > 0 && response.status == 206;
            let total = spec.size.or(response.total_length);
            let mut tracker = TransferTracker::new(clock.now(), policy.slow_sustain_window);
            let mut buffer = [0u8; 64 * 1024];

            // Read the first payload chunk before opening/truncating `.part` so an HTML/JSON
            // error page disguised as 200 OK never destroys a good partial file.
            let first_n = loop {
                if cancel.load(Ordering::Acquire) {
                    drop(response);
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                }
                let now = clock.now();
                let stalled = tracker.no_data_elapsed(now) >= policy.no_data_switch_timeout;
                if let Some(decision) = drain_probes(
                    &probe_rx,
                    &mut active_wave,
                    *probe_gen,
                    plan,
                    states,
                    cancel,
                    now,
                    policy.probe_timeout,
                    None,
                    true, // still 0 payload bytes in this attempt
                    on_event,
                ) {
                    match decision {
                        ProbeDecision::Fatal(err) => {
                            drop(response);
                            cancel_wave(&mut active_wave, probe_gen);
                            return Ok(AttemptOutcome::Fatal(err));
                        }
                        ProbeDecision::Switch { to, to_bps, trigger } => {
                            drop(response);
                            cancel_wave(&mut active_wave, probe_gen);
                            let reason = match trigger {
                                ProbeTrigger::SlowConnect => DownloadSwitchReason::SlowConnect,
                                ProbeTrigger::SlowSpeed => DownloadSwitchReason::SlowSpeed,
                                ProbeTrigger::NoData => DownloadSwitchReason::Stalled,
                            };
                            return Ok(AttemptOutcome::Switch {
                                to,
                                reason,
                                from_bps: None,
                                to_bps: Some(to_bps),
                            });
                        }
                        ProbeDecision::TryNextTier(trigger) => {
                            if !spawn_wave(&mut active_wave, &mut tried_tiers, probe_gen, states, trigger) && !stalled {
                                slow_probe_done = true;
                            }
                        }
                        ProbeDecision::KeepCurrent => {
                            if !stalled {
                                slow_probe_done = true;
                            }
                        }
                    }
                }

                match response.body.read(&mut buffer) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        let now = clock.now();
                        let no_data = tracker.no_data_elapsed(now);
                        if no_data >= policy.no_data_switch_timeout && !is_last_resort {
                            if !plan.adaptive {
                                if let Some(next_idx) = states
                                    .iter()
                                    .enumerate()
                                    .position(|(i, s)| i != current_idx && matches!(s, CandidateState::Untried))
                                {
                                    drop(response);
                                    cancel_wave(&mut active_wave, probe_gen);
                                    return Ok(AttemptOutcome::Switch {
                                        to: next_idx,
                                        reason: DownloadSwitchReason::Stalled,
                                        from_bps: None,
                                        to_bps: None,
                                    });
                                }
                            } else if active_wave.is_none() {
                                if !spawn_wave(
                                    &mut active_wave,
                                    &mut tried_tiers,
                                    probe_gen,
                                    states,
                                    ProbeTrigger::NoData,
                                ) {
                                    if let Some((idx, sample)) = best_probed_any(plan, states, current_idx) {
                                        drop(response);
                                        cancel_wave(&mut active_wave, probe_gen);
                                        return Ok(AttemptOutcome::Switch {
                                            to: idx,
                                            reason: DownloadSwitchReason::Stalled,
                                            from_bps: None,
                                            to_bps: Some(sample.bytes_per_sec),
                                        });
                                    }
                                }
                            }
                        }
                        if no_data >= policy.stall_timeout {
                            drop(response);
                            cancel_wave(&mut active_wave, probe_gen);
                            return Ok(AttemptOutcome::Failed(ResourceError::Interrupted(
                                "Download stalled waiting for first byte".into(),
                            )));
                        }
                    }
                    Err(e) => {
                        drop(response);
                        cancel_wave(&mut active_wave, probe_gen);
                        if cancel.load(Ordering::Acquire) {
                            return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                        }
                        let err = if e.kind() == io::ErrorKind::TimedOut {
                            ResourceError::TimedOut(e.to_string())
                        } else {
                            ResourceError::Interrupted(e.to_string())
                        };
                        return Ok(AttemptOutcome::Failed(err));
                    }
                }
            };

            if !resumed {
                if first_n == 0 && spec.size != Some(0) {
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Failed(ResourceError::UnexpectedContent(
                        "Empty response body".into(),
                    )));
                }
                if first_n > 0 {
                    if let Err(e) = validate_first_chunk(&buffer[..first_n]) {
                        cancel_wave(&mut active_wave, probe_gen);
                        return Ok(AttemptOutcome::Failed(e));
                    }
                }
            }

            let max_bytes = match (total, response.content_range) {
                (Some(t), Some(cr)) => Some(t.min(cr.end.saturating_add(1))),
                (Some(t), None) => Some(t),
                (None, Some(cr)) => Some(cr.end.saturating_add(1)),
                (None, None) => None,
            };
            if first_n > 0 {
                let base_offset = if resumed { offset } else { 0 };
                if let Some(limit) = max_bytes {
                    let next_total = base_offset.saturating_add(first_n as u64);
                    if next_total > limit {
                        drop(response);
                        if resumed {
                            let _ = fs::remove_file(part);
                        }
                        cancel_wave(&mut active_wave, probe_gen);
                        return Ok(AttemptOutcome::Failed(ResourceError::Integrity {
                            expected: limit.to_string(),
                            actual: next_total.to_string(),
                        }));
                    }
                }
            }

            // Single writer: open `.part` only on the coordinator thread.
            let mut output = match OpenOptions::new()
                .write(true)
                .create(true)
                .append(resumed)
                .truncate(!resumed)
                .open(part)
            {
                Ok(f) => f,
                Err(e) => {
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Fatal(e.into()));
                }
            };
            if !resumed {
                offset = 0;
                *written_here = true;
            }
            let mut bytes = offset;
            let mut last_progress_at: Option<Duration> = None;

            if first_n > 0 {
                if cancel.load(Ordering::Acquire) {
                    let _ = output.sync_all();
                    drop(output);
                    drop(response);
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                }
                if let Err(e) = output.write_all(&buffer[..first_n]) {
                    cancel_wave(&mut active_wave, probe_gen);
                    return Ok(AttemptOutcome::Fatal(e.into()));
                }
                bytes += first_n as u64;
                *written_here = true;
                let now = clock.now();
                tracker.on_bytes(now, first_n as u64, policy.slow_speed_bytes_per_sec);
                progress(tracker.progress(now, bytes, total, &candidate.source, current_switch, policy.no_data_switch_timeout));
                last_progress_at = Some(now);
            }

            // Stream remaining bytes.
            if first_n > 0 {
                loop {
                    if cancel.load(Ordering::Acquire) {
                        let _ = output.sync_all();
                        drop(output);
                        drop(response);
                        cancel_wave(&mut active_wave, probe_gen);
                        return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                    }

                    // Every byte is in: a probe result arriving now must not move the download to
                    // another source, which would only ask it for nothing past the end. The read
                    // below still sees the end of the response (or extra bytes, which fail it).
                    if total.is_some_and(|t| bytes >= t) {
                        cancel_wave(&mut active_wave, probe_gen);
                        slow_probe_done = true;
                    }

                    let now = clock.now();
                    let stalled = tracker.no_data_elapsed(now) >= policy.no_data_switch_timeout;
                    let current_bps = tracker.comparison_speed(now);
                    if let Some(decision) = drain_probes(
                        &probe_rx,
                        &mut active_wave,
                        *probe_gen,
                        plan,
                        states,
                        cancel,
                        now,
                        policy.probe_timeout,
                        current_bps,
                        stalled,
                        on_event,
                    ) {
                        match decision {
                            ProbeDecision::Fatal(err) => {
                                let _ = output.sync_all();
                                drop(output);
                                drop(response);
                                cancel_wave(&mut active_wave, probe_gen);
                                return Ok(AttemptOutcome::Fatal(err));
                            }
                            ProbeDecision::Switch { to, to_bps, trigger } => {
                                if let Err(e) = output.sync_all() {
                                    cancel_wave(&mut active_wave, probe_gen);
                                    return Ok(AttemptOutcome::Fatal(e.into()));
                                }
                                drop(output);
                                drop(response);
                                cancel_wave(&mut active_wave, probe_gen);
                                let reason = if stalled {
                                    DownloadSwitchReason::Stalled
                                } else {
                                    match trigger {
                                        ProbeTrigger::SlowConnect => DownloadSwitchReason::SlowConnect,
                                        ProbeTrigger::SlowSpeed => DownloadSwitchReason::SlowSpeed,
                                        ProbeTrigger::NoData => DownloadSwitchReason::Stalled,
                                    }
                                };
                                return Ok(AttemptOutcome::Switch {
                                    to,
                                    reason,
                                    from_bps: current_bps,
                                    to_bps: Some(to_bps),
                                });
                            }
                            ProbeDecision::TryNextTier(trigger) => {
                                let _ = spawn_wave(&mut active_wave, &mut tried_tiers, probe_gen, states, trigger);
                            }
                            ProbeDecision::KeepCurrent => {
                                if !stalled {
                                    slow_probe_done = true;
                                }
                            }
                        }
                    }

                    // Check sustained low speed trigger on progressing transfers.
                    if plan.adaptive
                        && !slow_probe_done
                        && active_wave.is_none()
                        && tracker.is_sustained_slow(now, policy)
                    {
                        if !spawn_wave(
                            &mut active_wave,
                            &mut tried_tiers,
                            probe_gen,
                            states,
                            ProbeTrigger::SlowSpeed,
                        ) {
                            slow_probe_done = true;
                        }
                    }

                    match response.body.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => {
                            if cancel.load(Ordering::Acquire) {
                                let _ = output.sync_all();
                                drop(output);
                                drop(response);
                                cancel_wave(&mut active_wave, probe_gen);
                                return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                            }
                            if let Some(limit) = max_bytes {
                                let next_total = bytes.saturating_add(n as u64);
                                if next_total > limit {
                                    drop(output);
                                    drop(response);
                                    let _ = fs::remove_file(part);
                                    cancel_wave(&mut active_wave, probe_gen);
                                    return Ok(AttemptOutcome::Failed(ResourceError::Integrity {
                                        expected: limit.to_string(),
                                        actual: next_total.to_string(),
                                    }));
                                }
                            }
                            if let Err(e) = output.write_all(&buffer[..n]) {
                                cancel_wave(&mut active_wave, probe_gen);
                                return Ok(AttemptOutcome::Fatal(e.into()));
                            }
                            bytes += n as u64;
                            let now = clock.now();
                            tracker.on_bytes(now, n as u64, policy.slow_speed_bytes_per_sec);
                            let should_emit = last_progress_at
                                .is_none_or(|t| now.saturating_sub(t) >= policy.progress_interval)
                                || total == Some(bytes);
                            if should_emit {
                                progress(tracker.progress(now, bytes, total, &candidate.source, current_switch, policy.no_data_switch_timeout));
                                last_progress_at = Some(now);
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            let now = clock.now();
                            // No data now: the bytes that came last are shown, and the speed and
                            // time left go once they cannot be measured, not kept from before.
                            if last_progress_at.is_none_or(|t| now.saturating_sub(t) >= policy.progress_interval) {
                                progress(tracker.progress(now, bytes, total, &candidate.source, current_switch, policy.no_data_switch_timeout));
                                last_progress_at = Some(now);
                            }
                            let no_data = tracker.no_data_elapsed(now);
                            if no_data >= policy.no_data_switch_timeout && !is_last_resort {
                                if !plan.adaptive {
                                    if let Some(next_idx) = states
                                        .iter()
                                        .enumerate()
                                        .position(|(i, s)| i != current_idx && matches!(s, CandidateState::Untried))
                                    {
                                        if let Err(e) = output.sync_all() {
                                            cancel_wave(&mut active_wave, probe_gen);
                                            return Ok(AttemptOutcome::Fatal(e.into()));
                                        }
                                        drop(output);
                                        drop(response);
                                        cancel_wave(&mut active_wave, probe_gen);
                                        return Ok(AttemptOutcome::Switch {
                                            to: next_idx,
                                            reason: DownloadSwitchReason::Stalled,
                                            from_bps: Some(0),
                                            to_bps: None,
                                        });
                                    }
                                } else if active_wave.is_none() {
                                    // Reset tried_tiers when transitioning from slow to stalled if
                                    // we haven't checked third-party yet, or use an already-probed source.
                                    if !spawn_wave(
                                        &mut active_wave,
                                        &mut tried_tiers,
                                        probe_gen,
                                        states,
                                        ProbeTrigger::NoData,
                                    ) {
                                        if let Some((idx, sample)) = best_probed_any(plan, states, current_idx) {
                                            if let Err(e) = output.sync_all() {
                                                cancel_wave(&mut active_wave, probe_gen);
                                                return Ok(AttemptOutcome::Fatal(e.into()));
                                            }
                                            drop(output);
                                            drop(response);
                                            cancel_wave(&mut active_wave, probe_gen);
                                            return Ok(AttemptOutcome::Switch {
                                                to: idx,
                                                reason: DownloadSwitchReason::Stalled,
                                                from_bps: Some(0),
                                                to_bps: Some(sample.bytes_per_sec),
                                            });
                                        }
                                    }
                                }
                            }
                            if no_data >= policy.stall_timeout {
                                let _ = output.sync_all();
                                drop(output);
                                drop(response);
                                cancel_wave(&mut active_wave, probe_gen);
                                return Ok(AttemptOutcome::Failed(ResourceError::Interrupted(
                                    "Download stalled".into(),
                                )));
                            }
                        }
                        Err(e) => {
                            let _ = output.sync_all();
                            drop(output);
                            drop(response);
                            cancel_wave(&mut active_wave, probe_gen);
                            if cancel.load(Ordering::Acquire) {
                                return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
                            }
                            let err = if e.kind() == io::ErrorKind::TimedOut {
                                ResourceError::TimedOut(e.to_string())
                            } else {
                                ResourceError::Interrupted(e.to_string())
                            };
                            return Ok(AttemptOutcome::Failed(err));
                        }
                    }
                }
            }

            // EOF reached: transfer won any race against background probes.
            cancel_wave(&mut active_wave, probe_gen);
            if let Err(e) = output.sync_all() {
                return Ok(AttemptOutcome::Fatal(e.into()));
            }
            drop(output);
            drop(response);
            if cancel.load(Ordering::Acquire) {
                return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
            }

            let digest = match verify_file(part, total, spec.sha256.as_deref()) {
                Ok(digest) => digest,
                Err(e @ ResourceError::Integrity { .. }) => {
                    if let Err(io_err) = fs::remove_file(part) {
                        return Ok(AttemptOutcome::Fatal(io_err.into()));
                    }
                    if resumed && continues_another {
                        return Err(RetryFromZero::MixedSourceIntegrity);
                    }
                    return Ok(AttemptOutcome::Failed(e));
                }
                Err(e) => return Ok(AttemptOutcome::Fatal(e)),
            };

            if spec.size.is_none() && spec.sha256.is_none() && bytes <= 1024 * 1024 {
                let _ = fs::remove_file(part);
                return Ok(AttemptOutcome::Failed(ResourceError::Integrity {
                    expected: "> 1048576 bytes".into(),
                    actual: format!("{bytes} bytes"),
                }));
            }
            if cancel.load(Ordering::Acquire) {
                return Ok(AttemptOutcome::Fatal(ResourceError::Cancelled));
            }
            if let Err(e) = replace_file(part, target) {
                return Ok(AttemptOutcome::Fatal(e));
            }
            let now = clock.now();
            progress(DownloadProgress {
                bytes,
                total: Some(bytes),
                source: Some(candidate.source.clone()),
                bytes_per_sec: tracker.display_speed(now, policy.no_data_switch_timeout),
                eta_secs: Some(0),
                switched: current_switch.cloned(),
            });
            Ok(AttemptOutcome::Done(Downloaded {
                path: target.into(),
                sha256: digest,
                size: bytes,
                reused: false,
            }))
        });

        match outcome {
            Ok(final_outcome) => return final_outcome,
            Err(RetryFromZero::Range416) => {
                offset = 0;
                restarted = true;
            }
            Err(RetryFromZero::MixedSourceIntegrity) => {
                continues_another = false;
                offset = 0;
            }
        }
    }
}

enum RetryFromZero {
    Range416,
    MixedSourceIntegrity,
}

enum ProbeDecision {
    Fatal(ResourceError),
    Switch {
        to: usize,
        to_bps: u64,
        trigger: ProbeTrigger,
    },
    TryNextTier(ProbeTrigger),
    KeepCurrent,
}

#[allow(clippy::too_many_arguments)]
fn drain_probes(
    rx: &mpsc::Receiver<(u64, usize, Result<ProbeSample, ProbeOutcomeError>)>,
    wave_slot: &mut Option<ProbeWave>,
    active_gen: u64,
    plan: &DownloadPlan,
    states: &mut [CandidateState],
    cancel: &AtomicBool,
    now: Duration,
    probe_timeout: Duration,
    current_bps: Option<u64>,
    no_speed_margin_required: bool,
    on_event: &mut impl FnMut(DownloadEvent),
) -> Option<ProbeDecision> {
    if let Some(wave) = wave_slot.as_mut() {
        if !wave.timed_out && now.saturating_sub(wave.started_at) >= probe_timeout {
            wave.timed_out = true;
            wave.cancel.store(true, Ordering::Release);
        }
    }
    let mut wave_finished = false;
    while let Ok((gen, idx, res)) = rx.try_recv() {
        // Ignore stale results from earlier probe waves or after cancellation.
        if cancel.load(Ordering::Acquire) {
            return Some(ProbeDecision::Fatal(ResourceError::Cancelled));
        }
        let Some(wave) = wave_slot.as_mut() else {
            continue;
        };
        if gen != active_gen || gen != wave.gen {
            continue;
        }
        wave.pending = wave.pending.saturating_sub(1);
        let cand = &plan.candidates[idx];
        match res {
            Ok(sample) => {
                states[idx] = CandidateState::ProbedGood {
                    bytes_per_sec: sample.bytes_per_sec,
                    ttfb_ms: sample.ttfb_ms,
                };
                on_event(DownloadEvent::ProbeSucceeded {
                    source: cand.source.clone(),
                    url: cand.url.clone(),
                    sample,
                });
                if wave.best.is_none_or(|(_, best)| better_sample(sample, best)) {
                    wave.best = Some((idx, sample));
                }
            }
            Err(ProbeOutcomeError::Cancelled) => {
                if wave.timed_out && !cancel.load(Ordering::Acquire) {
                    let detail = "Probe timed out".to_string();
                    on_event(DownloadEvent::ProbeFailed {
                        source: cand.source.clone(),
                        url: cand.url.clone(),
                        failure: SpeedTestFailure::TimedOut,
                        detail: detail.clone(),
                    });
                    states[idx] = CandidateState::Failed;
                    on_event(DownloadEvent::SourceAttemptEnded {
                        source: cand.source.clone(),
                        url: cand.url.clone(),
                        error: Some(probe_error_to_resource(SpeedTestFailure::TimedOut, detail).to_string()),
                    });
                }
            }
            Err(ProbeOutcomeError::Failed { failure, detail }) => {
                on_event(DownloadEvent::ProbeFailed {
                    source: cand.source.clone(),
                    url: cand.url.clone(),
                    failure: failure.clone(),
                    detail: detail.clone(),
                });
                if failure == SpeedTestFailure::InvalidProxy {
                    return Some(ProbeDecision::Fatal(ResourceError::InvalidProxy(detail)));
                }
                states[idx] = CandidateState::Failed;
            }
        }
        if wave.pending == 0 {
            wave_finished = true;
        }
    }

    if !wave_finished {
        return None;
    }
    let wave = wave_slot.take()?;
    if let Some((win_idx, win_sample)) = wave.best {
        let should_switch = if no_speed_margin_required {
            true
        } else {
            current_bps.is_some_and(|cur| is_significantly_faster(win_sample.bytes_per_sec, cur))
        };
        if should_switch {
            return Some(ProbeDecision::Switch {
                to: win_idx,
                to_bps: win_sample.bytes_per_sec,
                trigger: wave.trigger,
            });
        }
    }
    // If an Official wave produced no winning candidate, try ThirdParty tier next.
    if wave.tier == CandidateTier::Official {
        return Some(ProbeDecision::TryNextTier(wave.trigger));
    }
    Some(ProbeDecision::KeepCurrent)
}

fn best_probed_any(
    plan: &DownloadPlan,
    states: &[CandidateState],
    exclude: usize,
) -> Option<(usize, ProbeSample)> {
    // Prefer official probed-good over third-party probed-good on stall fallback.
    for tier in [CandidateTier::Official, CandidateTier::ThirdParty] {
        let best = plan
            .candidates
            .iter()
            .enumerate()
            .filter(|(i, c)| *i != exclude && c.tier == tier)
            .filter_map(|(i, _)| match states[i] {
                CandidateState::ProbedGood { bytes_per_sec, ttfb_ms } => Some((
                    i,
                    ProbeSample {
                        ttfb_ms,
                        bytes_per_sec,
                        bytes_read: 0,
                    },
                )),
                _ => None,
            })
            .max_by(|(_, a), (_, b)| a.bytes_per_sec.cmp(&b.bytes_per_sec).then_with(|| b.ttfb_ms.cmp(&a.ttfb_ms)));
        if best.is_some() {
            return best;
        }
    }
    None
}

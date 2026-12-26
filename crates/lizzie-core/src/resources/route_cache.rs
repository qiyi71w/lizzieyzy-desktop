//! Short-lived download route cache and per-source cooldown for adaptive multi-source downloads.
//!
//! Under the same network and proxy environment:
//! - A recently selected faster source (including an admitted third-party accelerator) may be
//!   reused directly for [`ROUTE_CACHE_TTL`] (24 hours), strictly limited to sources permitted by
//!   the current [`DownloadPlan`] for the target file.
//! - After [`COOLDOWN_FAILURE_THRESHOLD`] (3) consecutive real source failures, Automatic mode
//!   avoids that source for [`SOURCE_COOLDOWN_TTL`] (24 hours). Success breaks the streak;
//!   cancellation, losing probes, and local I/O or invalid-proxy errors never count as source
//!   failures. Manual modes (`GithubOnly`, `Site`, `Custom`) are never restricted by auto cooldown
//!   and never reuse cached third-party or mirror routes.
//! - Any change in network or proxy environment immediately invalidates cached routes, lifts
//!   cooldowns, and advances the environment epoch so in-flight downloads or speed tests started
//!   under an older environment cannot backfill results.
use super::{
    CandidateTier, DownloadPlan, DownloadSourceInfo, DownloadSourceKind, SpeedTestEntry, SpeedTestTarget,
};
use crate::settings::{NetworkSettings, ProxyMode};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

/// How long a recently selected best download source remains eligible for direct reuse (24 hours).
pub const ROUTE_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Consecutive real source failures before Automatic mode temporarily cools a source down.
pub const COOLDOWN_FAILURE_THRESHOLD: u32 = 3;

/// How long Automatic mode avoids a source after [`COOLDOWN_FAILURE_THRESHOLD`] consecutive failures (24 hours).
pub const SOURCE_COOLDOWN_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Safe, credential-free identity of a download source for route caching and cooldown tracking.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RouteKey {
    /// Official GitHub (`github.com`).
    Github,
    /// Project official mirror or non-GitHub official host (`host` or `host:port`).
    OfficialHost(String),
    /// Admitted built-in accelerator site bound to both its stable `id` and normalized prefix.
    Site { id: String, destination: String },
    /// Custom HTTPS accelerator prefix (normalized, without credentials or query).
    Custom { destination: String },
}

impl RouteKey {
    pub fn from_source_info(info: &DownloadSourceInfo) -> Self {
        match &info.kind {
            DownloadSourceKind::Github => Self::Github,
            DownloadSourceKind::Official | DownloadSourceKind::OfficialMirror => {
                Self::OfficialHost(info.destination.clone())
            }
            DownloadSourceKind::Site { id } => Self::Site {
                id: id.clone(),
                destination: info.destination.clone(),
            },
            DownloadSourceKind::Custom => Self::Custom {
                destination: info.destination.clone(),
            },
        }
    }

    pub fn from_speed_test_entry(entry: &SpeedTestEntry) -> Self {
        match &entry.target {
            SpeedTestTarget::Github => Self::Github,
            SpeedTestTarget::Site { id } => Self::Site {
                id: id.clone(),
                destination: entry.destination.clone(),
            },
            SpeedTestTarget::Custom => Self::Custom {
                destination: entry.destination.clone(),
            },
        }
    }
}

/// Normalized proxy configuration for environment comparison (never carries credentials).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyFingerprint {
    #[default]
    Direct,
    System,
    /// SHA-256 of the trimmed, ASCII-lowercased host and decimal port (`host:port`).
    Manual([u8; 32]),
}

impl ProxyFingerprint {
    pub fn from_settings(settings: &NetworkSettings) -> Self {
        match settings.proxy_mode {
            ProxyMode::Direct => Self::Direct,
            ProxyMode::System => Self::System,
            ProxyMode::Manual => {
                let host = settings.proxy_host.trim().to_ascii_lowercase();
                let endpoint = format!("{host}:{}", settings.proxy_port);
                Self::Manual(Sha256::digest(endpoint.as_bytes()).into())
            }
        }
    }
}

/// Network and proxy environment snapshot used to scope cached routes and cooldowns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkEnvironment {
    pub proxy: ProxyFingerprint,
    /// Safe resolved system proxy endpoint (`scheme://host:port`, never credentials) when
    /// `proxy == ProxyFingerprint::System`; always `None` for `Direct` and `Manual`.
    pub system_proxy: Option<String>,
    /// Opaque digest of active non-loopback network interfaces (supplied by the platform shell;
    /// empty when running pure core tests without a shell adapter).
    pub network_id: String,
}

impl NetworkEnvironment {
    pub fn from_settings(settings: &NetworkSettings) -> Self {
        Self {
            proxy: ProxyFingerprint::from_settings(settings),
            system_proxy: None,
            network_id: String::new(),
        }
    }

    /// Ensures `system_proxy` is only kept when `ProxyFingerprint::System` is active.
    pub fn normalized(mut self) -> Self {
        if self.proxy != ProxyFingerprint::System {
            self.system_proxy = None;
        }
        self
    }
}

/// Plan-time route guidance derived from [`RouteMemory`] for one download attempt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutePlanHints {
    /// Index inside the effective `DownloadPlan::candidates` to start from directly when a fresh
    /// cached preferred source matches a permitted, non-cooled-down candidate.
    pub start_index: Option<usize>,
    /// Age in whole seconds of the reused cached route when `start_index` is `Some`.
    pub cache_age_secs: Option<u64>,
    /// Sources omitted from the effective plan because they are currently in Automatic cooldown.
    pub skipped_cooldown: Vec<(DownloadSourceInfo, String)>,
}

/// Pure route-memory delta observed during a single download.
///
/// Callers commit this to [`RouteMemory::record_download`] only after any post-download
/// verification (such as update-package signature checks) finishes, and only under the network
/// epoch and environment captured when the download started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteObservation {
    /// True when the download ran an adaptive plan (`Auto` or multi-official). Only adaptive
    /// downloads write preferred-route cache entries; manual downloads still record recovery and
    /// real failures.
    pub adaptive: bool,
    /// Source that delivered the verified file, if the download succeeded.
    pub winner: Option<RouteKey>,
    /// True when `winner` was freshly chosen by probing or switching rather than reused from cache
    /// or taken as the unchallenged default. Stamps a fresh 24-hour TTL only when `true`.
    pub winner_selected: bool,
    /// Sources to evict from the preferred cache because they failed, stalled, lost a parallel
    /// official comparison, or were switched away from for being slow.
    pub evicted: Vec<RouteKey>,
    /// Deduplicated sources that experienced a real source failure during this download. Never
    /// includes cancelled attempts, losing probes, local I/O errors, or invalid proxy errors.
    pub failed: Vec<RouteKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedRoute {
    recorded_at: Duration,
    seq: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SourceHealth {
    consecutive_failures: u32,
    cooldown_until: Option<Duration>,
}

/// In-memory route cache and per-source cooldown tracker, driven strictly by monotonic
/// [`super::ProbeClock`] timestamps so wall-clock adjustments cannot skew expiry.
#[derive(Clone, Debug)]
pub struct RouteMemory {
    env: NetworkEnvironment,
    epoch: u64,
    next_seq: u64,
    preferred: BTreeMap<RouteKey, CachedRoute>,
    health: BTreeMap<RouteKey, SourceHealth>,
}

impl Default for RouteMemory {
    fn default() -> Self {
        Self::new(NetworkEnvironment::default())
    }
}

impl RouteMemory {
    pub fn new(env: NetworkEnvironment) -> Self {
        Self {
            env: env.normalized(),
            epoch: 1,
            next_seq: 0,
            preferred: BTreeMap::new(),
            health: BTreeMap::new(),
        }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn environment(&self) -> &NetworkEnvironment {
        &self.env
    }

    pub fn is_empty(&self) -> bool {
        self.preferred.is_empty() && self.health.is_empty()
    }

    /// Synchronizes the full network and proxy environment. Any change clears all cached preferred
    /// routes and cooldowns and advances [`Self::epoch`] so in-flight work cannot backfill.
    /// Returns `true` when the environment changed.
    pub fn sync_environment(&mut self, env: NetworkEnvironment) -> bool {
        let env = env.normalized();
        if self.env == env {
            return false;
        }
        self.env = env;
        self.epoch = self.epoch.saturating_add(1);
        self.preferred.clear();
        self.health.clear();
        true
    }

    /// Synchronizes only the app's saved proxy settings (preserving `network_id`). Any change
    /// invalidates cached preferred routes and cooldowns immediately and advances [`Self::epoch`].
    /// Returns `true` when the proxy fingerprint changed.
    pub fn sync_proxy(&mut self, settings: &NetworkSettings) -> bool {
        let proxy = ProxyFingerprint::from_settings(settings);
        if self.env.proxy == proxy {
            return false;
        }
        self.env.proxy = proxy;
        if self.env.proxy != ProxyFingerprint::System {
            self.env.system_proxy = None;
        }
        self.epoch = self.epoch.saturating_add(1);
        self.preferred.clear();
        self.health.clear();
        true
    }

    /// Applies unexpired preferred-route hints and Automatic-mode cooldown filtering to `plan`.
    ///
    /// Security and mode invariants:
    /// - Manual plans (`plan.adaptive == false`: `GithubOnly`, `Site`, `Custom`, or single-source
    ///   non-GitHub files) are returned completely unchanged with empty hints — never reusing
    ///   cached third-party or mirror routes and never skipping user-chosen sources.
    /// - Under `plan.adaptive == true`, cooled-down candidates are excluded. If every candidate is
    ///   in cooldown, only `CandidateTier::Official` candidates are retained as a last resort so
    ///   single-official users are never locked out and cooled-down third-party sites are never
    ///   contacted in Automatic mode.
    /// - A cached preferred route is reused only when it is strictly younger than
    ///   [`ROUTE_CACHE_TTL`] and matches a permitted, non-cooled-down candidate in the effective
    ///   plan.
    pub fn prepare_plan(&mut self, plan: &DownloadPlan, now: Duration) -> (DownloadPlan, RoutePlanHints) {
        self.prune_expired(now);
        if !plan.adaptive || plan.candidates.is_empty() {
            return (plan.clone(), RoutePlanHints::default());
        }

        let mut kept = Vec::with_capacity(plan.candidates.len());
        let mut skipped = Vec::new();
        for cand in &plan.candidates {
            let key = RouteKey::from_source_info(&cand.source);
            if self.is_cooled_down(&key, now) {
                skipped.push((cand.source.clone(), cand.url.clone()));
            } else {
                kept.push(cand.clone());
            }
        }

        if kept.is_empty() {
            // Every permitted candidate is in cooldown: fall back only to Official candidates so
            // cooled-down third-party accelerators still receive zero Automatic requests.
            let mut official = Vec::new();
            let mut still_skipped = Vec::new();
            for cand in &plan.candidates {
                if cand.tier == CandidateTier::Official {
                    official.push(cand.clone());
                } else {
                    still_skipped.push((cand.source.clone(), cand.url.clone()));
                }
            }
            if official.is_empty() {
                kept = plan.candidates.clone();
                skipped.clear();
            } else {
                kept = official;
                skipped = still_skipped;
            }
        }

        let mut best_match: Option<(usize, u64, Duration)> = None;
        for (idx, cand) in kept.iter().enumerate() {
            let key = RouteKey::from_source_info(&cand.source);
            if self.is_cooled_down(&key, now) {
                continue;
            }
            if let Some(cached) = self.preferred.get(&key) {
                let age = now.saturating_sub(cached.recorded_at);
                if age < ROUTE_CACHE_TTL && best_match.is_none_or(|(_, seq, _)| cached.seq > seq) {
                    best_match = Some((idx, cached.seq, age));
                }
            }
        }

        let effective = DownloadPlan {
            candidates: kept,
            adaptive: plan.adaptive,
        };
        let hints = RoutePlanHints {
            start_index: best_match.map(|(idx, _, _)| idx),
            cache_age_secs: best_match.map(|(_, _, age)| age.as_secs()),
            skipped_cooldown: skipped,
        };
        (effective, hints)
    }

    /// Commits a completed or failed download's [`RouteObservation`] if and only if the network
    /// and proxy environment has not changed since the download started. Returns `false` when the
    /// observation is stale and discarded without backfilling.
    pub fn record_download(
        &mut self,
        obs: &RouteObservation,
        started_epoch: u64,
        started_env: &NetworkEnvironment,
        now: Duration,
    ) -> bool {
        let normalized_env = started_env.clone().normalized();
        if started_epoch != self.epoch || normalized_env != self.env {
            return false;
        }
        self.prune_expired(now);

        for key in &obs.evicted {
            if obs.winner.as_ref() != Some(key) {
                self.preferred.remove(key);
            }
        }

        let mut seen_failed = BTreeSet::new();
        for key in &obs.failed {
            if obs.winner.as_ref() == Some(key) || !seen_failed.insert(key) {
                continue;
            }
            self.preferred.remove(key);
            let entry = self.health.entry(key.clone()).or_default();
            if entry.cooldown_until.is_some_and(|until| now >= until) {
                entry.consecutive_failures = 0;
                entry.cooldown_until = None;
            }
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
            if entry.consecutive_failures >= COOLDOWN_FAILURE_THRESHOLD {
                entry.cooldown_until = Some(now.saturating_add(SOURCE_COOLDOWN_TTL));
            }
        }

        if let Some(winner) = &obs.winner {
            // Any verified delivery breaks the consecutive failure sequence and lifts cooldown.
            self.health.remove(winner);
            if obs.adaptive && obs.winner_selected {
                self.next_seq = self.next_seq.saturating_add(1);
                self.preferred.insert(
                    winner.clone(),
                    CachedRoute {
                        recorded_at: now,
                        seq: self.next_seq,
                    },
                );
            }
        }
        true
    }

    /// Clears a source's failure streak and cooldown when a manual speed test succeeds under the
    /// same network and proxy environment. Stale speed-test results from an older environment are
    /// ignored. Returns `true` when an existing failure record or cooldown was cleared.
    pub fn record_manual_speed_test_success(
        &mut self,
        key: &RouteKey,
        started_epoch: u64,
        started_env: &NetworkEnvironment,
    ) -> bool {
        let normalized_env = started_env.clone().normalized();
        if started_epoch != self.epoch || normalized_env != self.env {
            return false;
        }
        self.health.remove(key).is_some()
    }

    pub fn is_cooled_down(&self, key: &RouteKey, now: Duration) -> bool {
        self.health
            .get(key)
            .and_then(|h| h.cooldown_until)
            .is_some_and(|until| now < until)
    }

    pub fn failure_count(&self, key: &RouteKey, now: Duration) -> u32 {
        match self.health.get(key) {
            Some(h) if h.cooldown_until.is_some_and(|until| now >= until) => 0,
            Some(h) => h.consecutive_failures,
            None => 0,
        }
    }

    pub fn cached_preferred(&self, now: Duration) -> Vec<RouteKey> {
        let mut items: Vec<(&RouteKey, u64)> = self
            .preferred
            .iter()
            .filter(|(_, c)| now.saturating_sub(c.recorded_at) < ROUTE_CACHE_TTL)
            .map(|(k, c)| (k, c.seq))
            .collect();
        items.sort_by_key(|(_, seq)| *seq);
        items.into_iter().map(|(k, _)| k.clone()).collect()
    }

    fn prune_expired(&mut self, now: Duration) {
        self.preferred
            .retain(|_, c| now.saturating_sub(c.recorded_at) < ROUTE_CACHE_TTL);
        self.health
            .retain(|_, h| !h.cooldown_until.is_some_and(|until| now >= until));
    }
}

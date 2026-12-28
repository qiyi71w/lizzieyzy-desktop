//! Controlled-clock (T2) and consumer-path tests for adaptive multi-source downloads.
//!
//! Verifies threshold boundaries (3s connect, 5s < 1 MB/s, +50% gain, 5s no-data), short jitter,
//! 256 KiB auto-probe cap (including ignored-Range 200 OK), multi-official parallel probing,
//! probe-vs-transfer races and stale-wave isolation, bounded anti-ping-pong retries, mode limits
//! across all download consumers, pause/cancel stopping both transfer and probes, local-error
//! isolation, and progress/switch projections.
use lizzie_core::{
    api::{ResourceCommand, ResourceItem, ResourceResult, UpdateCommand, UpdateDownloadPhase},
    engine::{
        gtp::LaunchSpec,
        runtime::{EngineIo, InstanceId, Launcher},
    },
    resources::{
        self as r, AdaptivePolicy, CandidateTier, ContentRange, DownloadEvent, DownloadPlan, DownloadProgress,
        DownloadSite, DownloadSourceKind, DownloadSpec, DownloadSwitchReason, Fetch, FetchResponse, ProbeClock,
        ResourceError, ResourceResult as RResult, AUTO_PROBE_BYTES,
    },
    settings::{DownloadSettings, DownloadSource, Storage},
    update::{self, AcceptedReleases, InstallForm, InstalledApp, ManifestCheck, UpdateChannel},
    workbench::{run_resource_job_adaptive, UpdateStep, UpdateTask, Workbench},
};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
use tempfile::TempDir;

struct FakeClock {
    micros: AtomicU64,
}
impl FakeClock {
    fn new() -> Self {
        Self { micros: AtomicU64::new(0) }
    }
    fn advance(&self, d: Duration) {
        self.micros.fetch_add(d.as_micros() as u64, Ordering::SeqCst);
    }
}
impl ProbeClock for FakeClock {
    fn now(&self) -> Duration {
        Duration::from_micros(self.micros.load(Ordering::SeqCst))
    }
}

fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31 + 17) % 251) as u8).collect()
}

fn fast_policy() -> AdaptivePolicy {
    AdaptivePolicy {
        connect_retries: 0,
        retry_delay: Duration::ZERO,
        poll_interval: Duration::from_millis(2),
        progress_interval: Duration::ZERO,
        ..AdaptivePolicy::default()
    }
}

/// Scripted body step: deliver `bytes` after advancing clock by `delay`, OR yield `WouldBlock`
/// after advancing clock by `delay` (simulating a silent stall without sleeping real time).
enum BodyStep {
    Data { delay: Duration, bytes: usize },
    Silent { delay: Duration },
    /// Like `Silent`, but also takes `pause` of real time, so a probe result sent meanwhile is
    /// read while the source is still quiet.
    Quiet { delay: Duration, pause: Duration },
    WaitGate(Arc<(Mutex<bool>, Condvar)>),
}

struct ScriptedBody {
    data: Vec<u8>,
    pos: usize,
    steps: std::collections::VecDeque<BodyStep>,
    clock: Arc<FakeClock>,
    bytes_read: Arc<AtomicU64>,
    default_chunk: usize,
    default_delay: Duration,
    default_pause: Duration,
}
impl ScriptedBody {
    fn paced(data: Vec<u8>, chunk: usize, delay: Duration, clock: Arc<FakeClock>) -> (Self, Arc<AtomicU64>) {
        let counter = Arc::new(AtomicU64::new(0));
        (
            Self {
                data,
                pos: 0,
                steps: std::collections::VecDeque::new(),
                clock,
                bytes_read: counter.clone(),
                default_chunk: chunk,
                default_delay: delay,
                default_pause: Duration::ZERO,
            },
            counter,
        )
    }
    fn scripted(data: Vec<u8>, steps: Vec<BodyStep>, clock: Arc<FakeClock>) -> (Self, Arc<AtomicU64>) {
        let counter = Arc::new(AtomicU64::new(0));
        (
            Self {
                data,
                pos: 0,
                steps: steps.into(),
                clock,
                bytes_read: counter.clone(),
                default_chunk: 64 * 1024,
                default_delay: Duration::from_millis(10),
                default_pause: Duration::ZERO,
            },
            counter,
        )
    }
    /// After the scripted steps, the rest comes slowly in clock time and takes real time too, so
    /// a probe result sent meanwhile is read before the transfer can end.
    fn then_trickle(mut self, chunk: usize, delay: Duration, pause: Duration) -> Self {
        self.default_chunk = chunk;
        self.default_delay = delay;
        self.default_pause = pause;
        self
    }
}
impl Read for ScriptedBody {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(step) = self.steps.pop_front() {
            match step {
                BodyStep::WaitGate(gate) => {
                    let (lock, cvar) = &*gate;
                    let (ready, _) = cvar
                        .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(10), |ready| !*ready)
                        .unwrap();
                    assert!(*ready, "timed out waiting for the scripted download gate");
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, "gate woken"));
                }
                BodyStep::Silent { delay } => {
                    self.clock.advance(delay);
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, "simulated stall"));
                }
                BodyStep::Quiet { delay, pause } => {
                    self.clock.advance(delay);
                    std::thread::sleep(pause);
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, "simulated stall"));
                }
                BodyStep::Data { delay, bytes } => {
                    if self.pos >= self.data.len() {
                        return Ok(0);
                    }
                    self.clock.advance(delay);
                    let n = buf.len().min(bytes).min(self.data.len() - self.pos);
                    buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                    self.pos += n;
                    self.bytes_read.fetch_add(n as u64, Ordering::SeqCst);
                    if bytes > n && self.pos < self.data.len() {
                        // Remaining bytes of this scripted step arrive immediately without extra delay.
                        self.steps.push_front(BodyStep::Data {
                            delay: Duration::ZERO,
                            bytes: bytes - n,
                        });
                    }
                    return Ok(n);
                }
            }
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        if !self.default_pause.is_zero() {
            std::thread::sleep(self.default_pause);
        }
        self.clock.advance(self.default_delay);
        let n = buf.len().min(self.default_chunk).min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        self.bytes_read.fetch_add(n as u64, Ordering::SeqCst);
        Ok(n)
    }
}

struct MockFetch {
    clock: Arc<FakeClock>,
    requests: Mutex<Vec<(String, Option<(u64, Option<u64>)>)>>,
    handler: Box<
        dyn Fn(&str, Option<(u64, Option<u64>)>, &Arc<FakeClock>, &Arc<AtomicBool>) -> RResult<FetchResponse>
            + Send
            + Sync,
    >,
}
impl MockFetch {
    fn new(
        clock: Arc<FakeClock>,
        handler: impl Fn(&str, Option<(u64, Option<u64>)>, &Arc<FakeClock>, &Arc<AtomicBool>) -> RResult<FetchResponse>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self {
            clock,
            requests: Mutex::new(Vec::new()),
            handler: Box::new(handler),
        }
    }
    fn requests(&self) -> Vec<(String, Option<(u64, Option<u64>)>)> {
        self.requests.lock().unwrap().clone()
    }
}
impl Fetch for MockFetch {
    fn get(&self, url: &str, start: Option<u64>) -> RResult<FetchResponse> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.get_cancellable(url, start.map(|s| (s, None)), &cancel)
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> RResult<FetchResponse> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.get_cancellable(url, Some((start, Some(end_inclusive))), &cancel)
    }
    fn get_cancellable(
        &self,
        url: &str,
        range: Option<(u64, Option<u64>)>,
        cancel: &Arc<AtomicBool>,
    ) -> RResult<FetchResponse> {
        self.requests.lock().unwrap().push((url.to_string(), range));
        (self.handler)(url, range, &self.clock, cancel)
    }
}

fn slice_response(
    data: &[u8],
    range: Option<(u64, Option<u64>)>,
    body: Box<dyn Read + Send>,
) -> FetchResponse {
    let total = data.len() as u64;
    match range {
        Some((start, end_opt)) => {
            let end = end_opt.unwrap_or(total - 1).min(total - 1);
            FetchResponse {
                status: 206,
                total_length: Some(total),
                content_type: Some("application/octet-stream".into()),
                content_range: Some(ContentRange { start, end, total }),
                body,
            }
        }
        None => FetchResponse {
            status: 200,
            total_length: Some(total),
            content_type: Some("application/octet-stream".into()),
            content_range: None,
            body,
        },
    }
}

fn auto_plan_single_official(gh: &str, sites: &[DownloadSite]) -> DownloadPlan {
    DownloadPlan::build(
        gh,
        &[],
        &DownloadSettings {
            source: DownloadSource::Auto,
            custom_prefix: "https://unused-custom.test/".into(),
        },
        sites,
    )
}

fn test_sites() -> Vec<DownloadSite> {
    vec![
        DownloadSite {
            id: "alpha".into(),
            name: "Alpha".into(),
            prefix: "https://alpha.test/".into(),
        },
        DownloadSite {
            id: "beta".into(),
            name: "Beta".into(),
            prefix: "https://beta.test/".into(),
        },
    ]
}

const GH_PKG: &str = "https://github.com/lightvector/KataGo/releases/download/v1.18.1/katago.zip";

#[test]
fn connect_threshold_sides_3000ms_does_not_probe_but_3001ms_probes_and_switches() {
    let data = payload(600_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "katago.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = vec![test_sites()[0].clone()];
    let plan = auto_plan_single_official(GH_PKG, &sites);

    // Side 1: Connect takes exactly 3000 ms (at threshold, NOT > 3s) -> ZERO third-party requests.
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let data_c = data.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_PKG, "3000ms connect must not contact third-party");
        clock.advance(Duration::from_millis(3000));
        let (body, _) = ScriptedBody::paced(data_c.clone(), 100_000, Duration::from_millis(50), clock.clone());
        Ok(slice_response(&data_c, range, Box::new(body)))
    });
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert_eq!(fetch.requests().len(), 1);
    assert_eq!(fetch.requests()[0].0, GH_PKG);

    // Side 2: Connect hangs past 3001 ms on official -> background probe runs and switches immediately.
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let data_c = data.clone();
    let gh_cancel_seen = Arc::new(AtomicBool::new(false));
    let gh_cancel_seen_c = gh_cancel_seen.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, req_cancel| {
        if url == GH_PKG {
            // Advance clock past 3000ms and wait until coordinator cancels this slow connect.
            clock.advance(Duration::from_millis(3001));
            for _ in 0..200 {
                if req_cancel.load(Ordering::Acquire) {
                    gh_cancel_seen_c.store(true, Ordering::SeqCst);
                    return Err(ResourceError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            return Err(ResourceError::TimedOut("slow connect".into()));
        }
        // Alpha responds fast to probe (256 KiB) and then delivers full file.
        let start = range.map_or(0, |(s, _)| s) as usize;
        let end = range.and_then(|(_, e)| e).map_or(data_c.len() - 1, |e| (e as usize).min(data_c.len() - 1));
        let slice = data_c[start..=end].to_vec();
        let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(10), clock.clone());
        Ok(slice_response(&data_c, range, Box::new(body)))
    });
    let mut switches = Vec::new();
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if let DownloadEvent::Switched { notice, .. } = ev {
                switches.push(notice);
            }
        },
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert!(gh_cancel_seen.load(Ordering::SeqCst), "slow connect should be cancelled once probe wins");
    assert_eq!(switches.len(), 1);
    assert_eq!(switches[0].reason, DownloadSwitchReason::SlowConnect);
    assert_eq!(switches[0].to.kind, DownloadSourceKind::Site { id: "alpha".into() });
}

#[test]
fn sustained_low_speed_thresholds_short_jitter_and_fifty_percent_margin() {
    // 1. Exact 1 MB/s (1_000_000 B/s) for 6 seconds -> NEVER triggers probe.
    let data_fast = payload(6_000_000);
    let spec_fast = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "fast.zip".into(),
        size: Some(data_fast.len() as u64),
        sha256: Some(sha256_hex(&data_fast)),
    };
    let sites = vec![test_sites()[0].clone()];
    let plan = auto_plan_single_official(GH_PKG, &sites);

    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let d_c = data_fast.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_PKG, "exact 1 MB/s must not trigger third-party probe");
        let steps = (0..6)
            .map(|_| BodyStep::Data {
                delay: Duration::from_secs(1),
                bytes: 1_000_000,
            })
            .collect();
        let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec_fast,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data_fast);
    assert_eq!(fetch.requests().len(), 1);

    // 2. Short jitter: 3s slow (400 KB/s), 1s fast (1.5 MB/s), 3s slow (400 KB/s) -> NEVER reaches 5 continuous slow seconds -> ZERO third-party probes.
    let data_jitter = payload(3 * 400_000 + 1_500_000 + 3 * 400_000);
    let spec_jitter = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "jitter.zip".into(),
        size: Some(data_jitter.len() as u64),
        sha256: Some(sha256_hex(&data_jitter)),
    };
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let d_c = data_jitter.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_PKG, "short jitter must not trigger third-party probe");
        let mut steps = Vec::new();
        for _ in 0..3 {
            steps.push(BodyStep::Data { delay: Duration::from_secs(1), bytes: 400_000 });
        }
        steps.push(BodyStep::Data { delay: Duration::from_secs(1), bytes: 1_500_000 });
        for _ in 0..3 {
            steps.push(BodyStep::Data { delay: Duration::from_secs(1), bytes: 400_000 });
        }
        let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec_jitter,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data_jitter);
    assert_eq!(fetch.requests().len(), 1);

    // 3. Sustained 5s at 500 KB/s: test BOTH sides of the +50% switch margin (+48% stays on official; +50% switches!).
    for (probe_bps, expect_switch) in [(740_000u64, false), (750_000u64, true)] {
        let data_slow = payload(3_500_000); // 7 seconds at 500 KB/s
        let spec_slow = DownloadSpec {
            urls: vec![GH_PKG.into()],
            file_name: "slow.zip".into(),
            size: Some(data_slow.len() as u64),
            sha256: Some(sha256_hex(&data_slow)),
        };
        let dir = TempDir::new().unwrap();
        let clock = Arc::new(FakeClock::new());
        let probe_done = Arc::new((Mutex::new(false), Condvar::new()));
        let probe_done_c = probe_done.clone();
        let probe_bytes_seen = Arc::new(AtomicU64::new(0));
        let probe_bytes_c = probe_bytes_seen.clone();
        let d_c = data_slow.clone();

        // Separate probe clock math: compute exact microsecond delay for 256 KiB at `probe_bps`.
        // Note: shared clock advances during probe too, so we run probe on a fast deterministic
        // delay while primary pauses at WaitGate until probe finishes (zero race).
        let probe_micros = (AUTO_PROBE_BYTES as u128 * 1_000_000) / probe_bps as u128;

        let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
            if url == GH_PKG {
                // 50 chunks of 50_000 B every 100ms = exact 500_000 B/s for 5.0s -> triggers slow probe!
                let mut steps = Vec::new();
                for _ in 0..50 {
                    steps.push(BodyStep::Data { delay: Duration::from_millis(100), bytes: 50_000 });
                }
                // Wait for background probe to complete before next chunk so +48% vs +50% is deterministic.
                steps.push(BodyStep::WaitGate(probe_done_c.clone()));
                for _ in 0..20 {
                    steps.push(BodyStep::Data { delay: Duration::from_millis(100), bytes: 50_000 });
                }
                let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
                Ok(slice_response(&d_c, range, Box::new(body)))
            } else if let Some((0, Some(end))) = range {
                // Bounded auto-probe request (256 KiB).
                assert_eq!(end, AUTO_PROBE_BYTES - 1);
                let slice = d_c[..=end as usize].to_vec();
                let clock_c = clock.clone();
                let gate = probe_done_c.clone();
                let counter = probe_bytes_c.clone();
                // Custom body that advances clock by `probe_micros` on read, then signals `gate` on drop.
                struct ProbeOnce {
                    data: Vec<u8>,
                    pos: usize,
                    delay: Duration,
                    clock: Arc<FakeClock>,
                    counter: Arc<AtomicU64>,
                    gate: Arc<(Mutex<bool>, Condvar)>,
                }
                impl Read for ProbeOnce {
                    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                        if self.pos >= self.data.len() {
                            return Ok(0);
                        }
                        let n = buf.len().min(self.data.len() - self.pos);
                        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                        self.pos += n;
                        self.counter.fetch_add(n as u64, Ordering::SeqCst);
                        if self.pos >= self.data.len() {
                            self.clock.advance(self.delay);
                        }
                        Ok(n)
                    }
                }
                impl Drop for ProbeOnce {
                    fn drop(&mut self) {
                        // Signal gate slightly after probe returns so probe_tx.send completes first.
                        let g = self.gate.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(5));
                            let (lock, cvar) = &*g;
                            *lock.lock().unwrap() = true;
                            cvar.notify_all();
                        });
                    }
                }
                let body = ProbeOnce {
                    data: slice,
                    pos: 0,
                    delay: Duration::from_micros(probe_micros as u64),
                    clock: clock_c,
                    counter,
                    gate,
                };
                Ok(slice_response(&d_c, range, Box::new(body)))
            } else {
                // Resumed transfer from Alpha!
                let start = range.map_or(0, |(s, _)| s) as usize;
                let slice = d_c[start..].to_vec();
                let (body, _) = ScriptedBody::paced(slice, 128 * 1024, Duration::from_millis(10), clock.clone());
                Ok(slice_response(&d_c, range, Box::new(body)))
            }
        });

        let mut progress_bytes = Vec::new();
        let mut switches = Vec::new();
        let done = r::download_adaptive(
            &fetch,
            clock.as_ref(),
            dir.path(),
            &spec_slow,
            &plan,
            &fast_policy(),
            &AtomicBool::new(false),
            |p| progress_bytes.push(p),
            |ev| {
                if let DownloadEvent::Switched { notice, .. } = ev {
                    switches.push(notice);
                }
            },
        )
        .unwrap();
        assert_eq!(fs::read(&done.path).unwrap(), data_slow);
        assert_eq!(probe_bytes_seen.load(Ordering::SeqCst), AUTO_PROBE_BYTES);
        // Probe bytes NEVER inflate progress beyond file length or create non-monotonic jumps.
        assert!(progress_bytes.iter().all(|p| p.bytes <= data_slow.len() as u64));
        if expect_switch {
            assert_eq!(switches.len(), 1, "expected switch at {probe_bps} B/s (+50%)");
            assert_eq!(switches[0].reason, DownloadSwitchReason::SlowSpeed);
            assert_eq!(switches[0].to.kind, DownloadSourceKind::Site { id: "alpha".into() });
            // Alpha transfer request resumed from 2_500_000 bytes!
            let reqs = fetch.requests();
            assert!(
                reqs.iter().any(|(u, r)| u.starts_with("https://alpha.test/") && *r == Some((2_500_000, None))),
                "expected resumed range from 2_500_000, got {reqs:?}"
            );
        } else {
            assert!(switches.is_empty(), "must NOT switch at {probe_bps} B/s (< +50%): {switches:?}");
        }
    }
}

#[test]
fn no_data_five_second_stall_switches_without_speed_margin_and_auto_probe_stops_at_256kib_on_200() {
    let data = payload(1_000_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "stalled.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = vec![test_sites()[0].clone()];
    let plan = auto_plan_single_official(GH_PKG, &sites);

    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let probe_read_counter = Arc::new(AtomicU64::new(0));
    let probe_counter_c = probe_read_counter.clone();
    let probe_done = Arc::new((Mutex::new(false), Condvar::new()));
    let probe_done_c = probe_done.clone();
    let d_c = data.clone();

    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_PKG {
            // Send 300 KB fast, then 4.5s silent (must NOT switch yet), then 0.6s more silent (>= 5s -> spawns probe!), then stay silent while probe runs.
            let mut steps = vec![
                BodyStep::Data { delay: Duration::from_millis(100), bytes: 300_000 },
                BodyStep::Silent { delay: Duration::from_millis(4500) },
                BodyStep::Silent { delay: Duration::from_millis(600) },
                BodyStep::WaitGate(probe_done_c.clone()),
            ];
            // The probe's result is read while GitHub stays quiet (well inside the probe's 10s).
            for _ in 0..900 {
                steps.push(BodyStep::Quiet { delay: Duration::from_millis(10), pause: Duration::from_millis(1) });
            }
            let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        } else if let Some((0, Some(_))) = range {
            // Alpha IGNORES Range and returns full 1 MB 200 OK at slow 200 KB/s (still accepted because primary has 5s no-data!).
            let (body, counter) = ScriptedBody::paced(d_c.clone(), 64 * 1024, Duration::from_millis(320), clock.clone());
            struct TrackingBody(ScriptedBody, Arc<AtomicU64>, Arc<AtomicU64>, Arc<(Mutex<bool>, Condvar)>);
            impl Read for TrackingBody {
                fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                    let n = self.0.read(buf)?;
                    self.2.store(self.1.load(Ordering::SeqCst), Ordering::SeqCst);
                    Ok(n)
                }
            }
            impl Drop for TrackingBody {
                fn drop(&mut self) {
                    let g = self.3.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(5));
                        let (lock, cvar) = &*g;
                        *lock.lock().unwrap() = true;
                        cvar.notify_all();
                    });
                }
            }
            Ok(FetchResponse {
                status: 200,
                total_length: Some(d_c.len() as u64),
                content_type: Some("application/octet-stream".into()),
                content_range: None,
                body: Box::new(TrackingBody(body, counter, probe_counter_c.clone(), probe_done_c.clone())),
            })
        } else {
            let start = range.map_or(0, |(s, _)| s) as usize;
            let slice = d_c[start..].to_vec();
            let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(10), clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        }
    });

    let mut switches = Vec::new();
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if let DownloadEvent::Switched { notice, .. } = ev {
                switches.push(notice);
            }
        },
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert_eq!(
        probe_read_counter.load(Ordering::SeqCst),
        AUTO_PROBE_BYTES,
        "auto-probe must stop at 256 KiB even on 200 OK ignoring Range"
    );
    assert_eq!(switches.len(), 1);
    assert_eq!(switches[0].reason, DownloadSwitchReason::Stalled);
    assert!(
        fetch
            .requests()
            .iter()
            .any(|(u, r)| u.starts_with("https://alpha.test/") && *r == Some((300_000, None))),
        "resumed transfer must start at 300_000: {:?}",
        fetch.requests()
    );
}

#[test]
fn multi_official_parallel_probes_prefer_fast_official_without_touching_third_party_and_fall_back_only_when_both_slow() {
    let data = payload(600_000);
    let r2 = "https://r2.official.test/app.AppImage".to_string();
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into(), r2.clone()],
        file_name: "app.AppImage".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = test_sites();
    let plan = DownloadPlan::build(
        GH_PKG,
        &[r2.clone()],
        &DownloadSettings {
            source: DownloadSource::Auto,
            custom_prefix: String::new(),
        },
        &sites,
    );
    assert_eq!(plan.candidates.iter().filter(|c| c.tier == CandidateTier::Official).count(), 2);
    assert_eq!(plan.candidates.iter().filter(|c| c.tier == CandidateTier::ThirdParty).count(), 2);

    // Case A: R2 is fast (16 KiB probe reads every 2 ms), GitHub slower -> picks R2, ZERO
    // third-party requests! Both probe at once on one clock, so GitHub's reads would count in R2's
    // time: GitHub holds its probe until R2's is over and then reads in real time, so R2's sample
    // is taken before GitHub moves the clock much.
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let d_c = data.clone();
    let r2_c = r2.clone();
    let r2_probed = Arc::new((Mutex::new(false), Condvar::new()));
    struct OpensOnDrop(ScriptedBody, Arc<(Mutex<bool>, Condvar)>);
    impl Read for OpensOnDrop {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Drop for OpensOnDrop {
        fn drop(&mut self) {
            *self.1 .0.lock().unwrap() = true;
            self.1 .1.notify_all();
        }
    }
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert!(url == GH_PKG || url == r2_c, "fast official must never probe third-party: {url}");
        let start = range.map_or(0, |(s, _)| s) as usize;
        let end = range.and_then(|(_, e)| e).map_or(d_c.len() - 1, |e| (e as usize).min(d_c.len() - 1));
        let slice = d_c[start..=end].to_vec();
        if url == r2_c {
            let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(2), clock.clone());
            return Ok(slice_response(&d_c, range, Box::new(OpensOnDrop(body, r2_probed.clone()))));
        }
        let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(40), clock.clone());
        let mut body = body.then_trickle(64 * 1024, Duration::from_millis(40), Duration::from_millis(20));
        body.steps.push_back(BodyStep::WaitGate(r2_probed.clone()));
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let mut final_source = None;
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |p| {
            if let Some(s) = p.source {
                final_source = Some(s.kind);
            }
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert_eq!(final_source, Some(DownloadSourceKind::OfficialMirror));
    assert!(
        fetch.requests().iter().all(|(u, _)| u == GH_PKG || u == &r2),
        "zero third-party requests when an official source is fast: {:?}",
        fetch.requests()
    );

    // Case B: Both official sources are slow (< 1 MB/s) -> probes third-party; beta is much faster -> picks beta!
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let d_c = data.clone();
    let r2_c = r2.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        let start = range.map_or(0, |(s, _)| s) as usize;
        let end = range.and_then(|(_, e)| e).map_or(d_c.len() - 1, |e| (e as usize).min(d_c.len() - 1));
        let slice = d_c[start..=end].to_vec();
        if url == GH_PKG || url == r2_c {
            // Official probes: slow 256 KiB / 600ms (~436 KB/s < 1 MB/s)
            let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(150), clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        } else if url.starts_with("https://alpha.test/") {
            // Alpha fails with HTML login page (rejected!)
            Ok(FetchResponse {
                status: 200,
                total_length: Some(42),
                content_type: Some("text/html".into()),
                content_range: None,
                body: Box::new(io::Cursor::new(b"<html><body>Login</body></html>".to_vec())),
            })
        } else {
            // Beta is fast: 256 KiB / 40ms (~6.5 MB/s)
            let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(10), clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        }
    });
    let mut final_source = None;
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |p| {
            if let Some(s) = p.source {
                final_source = Some(s.kind);
            }
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert_eq!(final_source, Some(DownloadSourceKind::Site { id: "beta".into() }));
}

#[test]
fn transfer_finishing_before_slow_probe_cancels_probe_and_prevents_ping_pong() {
    let data = payload(3_000_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "race.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = vec![test_sites()[0].clone()];
    let plan = auto_plan_single_official(GH_PKG, &sites);

    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let probe_cancelled = Arc::new(AtomicBool::new(false));
    let probe_cancelled_c = probe_cancelled.clone();
    let probe_started = Arc::new((Mutex::new(false), Condvar::new()));
    let probe_started_c = probe_started.clone();
    let d_c = data.clone();

    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, req_cancel| {
        if url == GH_PKG {
            // 5s slow (2.5 MB) triggers the probe; once the probe has asked the site, the
            // remaining 500 KB arrive at once and the file is done before the probe returns.
            let mut steps = Vec::new();
            for _ in 0..5 {
                steps.push(BodyStep::Data { delay: Duration::from_secs(1), bytes: 500_000 });
            }
            steps.push(BodyStep::WaitGate(probe_started_c.clone()));
            steps.push(BodyStep::Data { delay: Duration::from_millis(5), bytes: 500_000 });
            let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        } else {
            *probe_started_c.0.lock().unwrap() = true;
            probe_started_c.1.notify_all();
            // Slow probe waits until cancelled by coordinator finishing the file!
            for _ in 0..500 {
                if req_cancel.load(Ordering::Acquire) {
                    probe_cancelled_c.store(true, Ordering::SeqCst);
                    return Err(ResourceError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(ResourceError::TimedOut("probe hung".into()))
        }
    });

    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert!(
        probe_cancelled.load(Ordering::SeqCst),
        "transfer finishing first must cancel in-flight probe"
    );
}

#[test]
fn cancel_stops_transfer_and_probes_and_local_errors_never_fail_over() {
    let data = payload(600_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "cancel.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = test_sites();
    let plan = auto_plan_single_official(GH_PKG, &sites);

    // 1. InvalidProxy aborts immediately without trying next candidate.
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let fetch = MockFetch::new(clock.clone(), |_, _, _, _| {
        Err(ResourceError::InvalidProxy("bad proxy host".into()))
    });
    let err = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, ResourceError::InvalidProxy(_)), "{err:?}");
    assert_eq!(fetch.requests().len(), 1, "local InvalidProxy must not try any other candidate");

    // 2. Cancel during active transfer + active probe stops BOTH, retains `.part`, makes no further requests.
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    let cancel_requested = Arc::new((Mutex::new(false), Condvar::new()));
    let cancel_requested_c = cancel_requested.clone();
    let d_c = data.clone();

    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, req_cancel| {
        if url == GH_PKG {
            // Hold virtual time at the probe trigger until a probe requests cancellation.
            let steps = vec![
                BodyStep::Data { delay: Duration::from_millis(100), bytes: 64 * 1024 },
                BodyStep::Silent { delay: Duration::from_secs(5) },
                BodyStep::WaitGate(cancel_requested_c.clone()),
            ];
            let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        } else {
            cancel_c.store(true, Ordering::Release);
            *cancel_requested_c.0.lock().unwrap() = true;
            cancel_requested_c.1.notify_all();

            // The coordinator must propagate the user cancellation to the in-flight request.
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !req_cancel.load(Ordering::Acquire) {
                assert!(std::time::Instant::now() < deadline, "probe request was not cancelled");
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(ResourceError::Cancelled)
        }
    });

    let err = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &cancel,
        |_| {},
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(err, ResourceError::Cancelled), "{err:?}");
    assert!(*cancel_requested.0.lock().unwrap(), "expected cancellation from an active probe");
    assert_eq!(fs::metadata(dir.path().join("cancel.zip.part")).unwrap().len(), 64 * 1024);
    assert!(!dir.path().join("cancel.zip").exists());

    // Resume from retained `.part` finishes cleanly!
    let clock2 = Arc::new(FakeClock::new());
    let d_c = data.clone();
    let fetch2 = MockFetch::new(clock2.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_PKG);
        assert_eq!(range, Some((64 * 1024, None)));
        let slice = d_c[64 * 1024..].to_vec();
        let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(10), clock.clone());
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let done = r::download_adaptive(
        &fetch2,
        clock2.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
}

struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> io::Result<Box<dyn EngineIo>> {
        Err(io::Error::other("unused"))
    }
}

struct FakeProbe;
impl r::Probe for FakeProbe {
    fn run(&self, _: &str, _: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        Ok(r::ProbeOutput {
            exit_code: Some(0),
            stdout: "KataGo v1.18.1\n".into(),
            stderr: String::new(),
            timed_out: false,
        })
    }
    fn read_file(&self, _: &std::path::Path) -> io::Result<Vec<u8>> {
        Err(io::Error::new(io::ErrorKind::NotFound, "unused"))
    }
    fn list_dir(&self, _: &std::path::Path) -> io::Result<Vec<std::path::PathBuf>> {
        Ok(Vec::new())
    }
    fn env_var(&self, _: &str) -> Option<String> {
        None
    }
}

#[test]
fn all_consumers_select_sources_and_enforce_mode_limits_and_project_progress() {
    let sites = test_sites();
    let dir = TempDir::new().unwrap();
    let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(NoLaunch), vec![dir.path().into()]);
    wb.set_download_sites(sites.clone());

    // 1. Auto mode on b10-lightweight (GitHub weight) & QuickModel: official fails -> switches to alpha, projects source & switch!
    for (idx, item) in [
        ResourceItem::Model { model: "b10-lightweight".into() },
        ResourceItem::Model { model: "b10-balanced".into() },
        ResourceItem::QuickModel,
    ]
    .into_iter()
    .enumerate()
    {
        // Start each consumer cold so this test verifies failover + switch projection for each
        // consumer independently (same-network reuse is covered in `tests/route_cache.rs`).
        wb.sync_network_environment(r::NetworkEnvironment {
            network_id: format!("consumer-cold-{idx}"),
            ..r::NetworkEnvironment::default()
        });
        let mut job = wb
            .begin_resource_task(ResourceCommand::Download { item: item.clone() })
            .unwrap();
        let data = payload(200_000);
        let model_id = match &item {
            ResourceItem::Model { model } => model.as_str(),
            ResourceItem::QuickModel => "b10-lightweight",
            _ => unreachable!(),
        };
        let m = job.catalog.models.get_mut(model_id).unwrap();
        m.size_bytes = data.len() as u64;
        m.sha256 = sha256_hex(&data);
        let gh_url = job.catalog.model_url(&job.catalog.models[model_id]);
        let clock = Arc::new(FakeClock::new());
        let d_c = data.clone();
        let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
            if url == gh_url {
                return Err(ResourceError::Http(503));
            }
            if url.starts_with("https://beta.test/") {
                return Err(ResourceError::Http(502));
            }
            let start = range.map_or(0, |(s, _)| s) as usize;
            let end = range.and_then(|(_, e)| e).map_or(d_c.len() - 1, |e| (e as usize).min(d_c.len() - 1));
            let slice = d_c[start..=end].to_vec();
            let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(80), clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        });
        let mut saw_projection = false;
        let run = run_resource_job_adaptive(&job, &fetch, clock.as_ref(), &fast_policy(), &FakeProbe, |phase, p| {
            wb.resource_download_progress(job.id, phase, &p);
            if let Some(t) = wb.resource_snapshot().task {
                if t.source.as_ref().is_some_and(|s| s.kind == DownloadSourceKind::Site { id: "alpha".into() })
                    && t.switched.is_some()
                {
                    saw_projection = true;
                }
            }
        });
        assert!(run.result.is_ok(), "{item:?}: {:?}", run.result.err());
        assert!(saw_projection, "expected source + switch projection for {item:?}");
        assert!(wb.complete_resource_task(job.id, run));
        assert!(fetch.requests().iter().all(|(u, _)| !u.contains("unused-custom")));
    }

    // 2. GithubOnly on b10-lightweight: ZERO requests to built-in sites or custom prefix!
    let expected = wb.config().download.clone();
    assert_eq!(
        wb.set_download_source(
            DownloadSettings {
                source: DownloadSource::GithubOnly,
                custom_prefix: "https://custom.test/".into(),
            },
            &expected
        )
        .unwrap(),
        ResourceResult::Done
    );
    let mut job = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Model { model: "b10-balanced".into() },
        })
        .unwrap();
    let data = payload(100_000);
    let m = job.catalog.models.get_mut("b10-balanced").unwrap();
    m.size_bytes = data.len() as u64;
    m.sha256 = sha256_hex(&data);
    let clock = Arc::new(FakeClock::new());
    let fetch = MockFetch::new(clock.clone(), |_, _, _, _| Err(ResourceError::Http(503)));
    let run = run_resource_job_adaptive(&job, &fetch, clock.as_ref(), &fast_policy(), &FakeProbe, |_, _| {});
    assert!(run.result.is_err());
    assert_eq!(fetch.requests().len(), 1);
    assert!(fetch.requests()[0].0.starts_with("https://github.com/"));
    assert!(wb.complete_resource_task(job.id, run));

    // 3. UpdateDownloadJob projects source, speed, eta, and switched notice!
    let expected = wb.config().download.clone();
    assert_eq!(
        wb.set_download_source(
            DownloadSettings {
                source: DownloadSource::Auto,
                custom_prefix: String::new(),
            },
            &expected
        )
        .unwrap(),
        ResourceResult::Done
    );
    let installed = InstalledApp {
        version: "2612.10.1".parse().unwrap(),
        os: "linux".into(),
        arch: "x86_64".into(),
        form: InstallForm::AppImage,
        signing_configured: true,
    };
    wb.set_update_installation(installed.clone(), dir.path().join("updates"));
    let check_job = match wb.update(UpdateCommand::Check).unwrap() {
        UpdateStep { task: Some(UpdateTask::Check(j)), .. } => j,
        other => panic!("expected check, got {other:?}"),
    };
    let pkg_url = "https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/tauri-next-2612.20.1/app.AppImage";
    let r2_url = "https://r2.official.test/app.AppImage";
    let key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let pkg_sig = minisign::sign(
        Some(&key.pk),
        &key.sk,
        &b"dummy"[..],
        Some("timestamp:1\tfile:app.AppImage\tversion:2612.20.1"),
        None,
    )
    .unwrap();
    let pkg_sig_b64 = base64::engine::general_purpose::STANDARD.encode(pkg_sig.into_string());
    let manifest_payload = serde_json::json!({
        "version": "2612.20.1",
        "prerelease": false,
        "sequence": 1,
        "platforms": {
            "linux-x86_64-appimage": {
                "url": pkg_url,
                "mirrors": [r2_url],
                "signature": pkg_sig_b64,
                "size": 500_000,
            }
        }
    })
    .to_string();
    let manifest_sig = minisign::sign(
        Some(&key.pk),
        &key.sk,
        manifest_payload.as_bytes(),
        Some("timestamp:1\tfile:manifest\tversion:lizzieyzy-update-manifest-v1"),
        None,
    )
    .unwrap();
    let manifest_env = serde_json::json!({
        "payload": manifest_payload,
        "signature": base64::engine::general_purpose::STANDARD.encode(manifest_sig.into_string()),
    })
    .to_string();
    let pubkey_b64 = base64::engine::general_purpose::STANDARD.encode(key.pk.to_box().unwrap().into_string());
    let clock_m = Arc::new(FakeClock::new());
    let manifest_fetch = MockFetch::new(clock_m, move |_, _, _, _| {
        Ok(FetchResponse {
            status: 200,
            total_length: Some(manifest_env.len() as u64),
            content_type: Some("application/json".into()),
            content_range: None,
            body: Box::new(io::Cursor::new(manifest_env.as_bytes().to_vec())),
        })
    });
    let discovery = update::discover(
        &ManifestCheck {
            installed,
            channel: UpdateChannel::Stable,
            route: r::DownloadRoute::Official,
            fallback: Vec::new(),
            mirror: None,
            accepted: AcceptedReleases::default(),
        },
        &pubkey_b64,
        Duration::ZERO,
        &manifest_fetch,
    );
    let _ = wb.complete_update_check(check_job.id, discovery);
    let offer_id = wb.view(false).update.result.unwrap().offer.unwrap().id;
    let dl_job = match wb.update(UpdateCommand::Update { offer: offer_id }).unwrap() {
        UpdateStep { task: Some(UpdateTask::Download(j)), .. } => j,
        other => panic!("expected update download, got {other:?}"),
    };
    // Plan has 2 official (GitHub + R2) + 2 third-party (alpha + beta).
    assert_eq!(dl_job.plan.candidates.len(), 4);
    assert!(dl_job.plan.adaptive);
    assert_eq!(dl_job.plan.candidates[0].tier, CandidateTier::Official);
    assert_eq!(dl_job.plan.candidates[1].tier, CandidateTier::Official);
    assert_eq!(dl_job.plan.candidates[2].tier, CandidateTier::ThirdParty);
    assert_eq!(dl_job.plan.candidates[3].tier, CandidateTier::ThirdParty);

    assert!(wb.update_download_transfer_progress(
        dl_job.id,
        &DownloadProgress {
            bytes: 125_000,
            total: Some(500_000),
            source: Some(dl_job.plan.candidates[1].source.clone()),
            bytes_per_sec: Some(2_500_000),
            eta_secs: Some(1),
            switched: Some(r::DownloadSwitchNotice {
                from: None,
                to: dl_job.plan.candidates[1].source.clone(),
                reason: DownloadSwitchReason::Selected,
                seq: 1,
            }),
        }
    ));
    let uview = wb.view(false).update.download;
    assert_eq!(uview.phase, UpdateDownloadPhase::Downloading);
    assert_eq!(uview.source.as_ref().map(|s| &s.kind), Some(&DownloadSourceKind::OfficialMirror));
    assert_eq!(uview.bytes_per_sec, Some(2_500_000));
    assert_eq!(uview.eta_secs, Some(1));
    assert_eq!(uview.switched.as_ref().map(|s| s.reason), Some(DownloadSwitchReason::Selected));
}

#[test]
fn no_better_source_keeps_progressing_transfer_and_prevents_ping_pong() {
    let data = payload(3_500_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "keep.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let sites = test_sites();
    let plan = auto_plan_single_official(GH_PKG, &sites);

    // Case 1: Both third-party probes fail (404 / error page) while official progresses at 500 KB/s -> keeps official!
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let d_c = data.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_PKG {
            let steps = (0..7)
                .map(|_| BodyStep::Data { delay: Duration::from_secs(1), bytes: 500_000 })
                .collect();
            let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
            Ok(slice_response(&d_c, range, Box::new(body)))
        } else if url.starts_with("https://alpha.test/") {
            Err(ResourceError::Http(404))
        } else {
            Ok(FetchResponse {
                status: 200,
                total_length: Some(30),
                content_type: Some("text/html".into()),
                content_range: None,
                body: Box::new(io::Cursor::new(b"<html>error</html>".to_vec())),
            })
        }
    });
    let mut switches = Vec::new();
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if let DownloadEvent::Switched { notice, .. } = ev {
                switches.push(notice);
            }
        },
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert!(switches.is_empty(), "must not abandon progressing official when probes fail");

    // Case 2: Switch from slow GitHub to fast-probed Alpha; Alpha then fails with HTTP 502 (and Beta 404) -> bounded single fallback to GitHub completes!
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let probe_done = Arc::new((Mutex::new(false), Condvar::new()));
    let probe_done_c = probe_done.clone();
    let d_c = data.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_PKG {
            let start = range.map_or(0, |(s, _)| s) as usize;
            if start == 0 {
                let mut steps = Vec::new();
                for _ in 0..5 {
                    steps.push(BodyStep::Data { delay: Duration::from_secs(1), bytes: 500_000 });
                }
                // Held until alpha's probe is over, then trickling at 100 KB/s, so the probe's
                // result is in before GitHub could finish the file.
                steps.push(BodyStep::WaitGate(probe_done_c.clone()));
                let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
                let body = body.then_trickle(1024, Duration::from_millis(10), Duration::from_millis(1));
                Ok(slice_response(&d_c, range, Box::new(body)))
            } else {
                // Last-resort fallback resumes cleanly from where GitHub stopped.
                let slice = d_c[start..].to_vec();
                let (body, _) = ScriptedBody::paced(slice, 100_000, Duration::from_millis(10), clock.clone());
                Ok(slice_response(&d_c, range, Box::new(body)))
            }
        } else if url.starts_with("https://alpha.test/") {
            if let Some((0, Some(end))) = range {
                // Fast probe wins!
                let slice = d_c[..=end as usize].to_vec();
                let gate = probe_done_c.clone();
                struct FastProbe(Vec<u8>, usize, Arc<FakeClock>, Arc<(Mutex<bool>, Condvar)>);
                impl Read for FastProbe {
                    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                        if self.1 >= self.0.len() {
                            return Ok(0);
                        }
                        let n = buf.len().min(self.0.len() - self.1);
                        buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
                        self.1 += n;
                        if self.1 >= self.0.len() {
                            self.2.advance(Duration::from_millis(20)); // ~13 MB/s
                        }
                        Ok(n)
                    }
                }
                impl Drop for FastProbe {
                    fn drop(&mut self) {
                        let g = self.3.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(5));
                            let (lock, cvar) = &*g;
                            *lock.lock().unwrap() = true;
                            cvar.notify_all();
                        });
                    }
                }
                Ok(slice_response(&d_c, range, Box::new(FastProbe(slice, 0, clock.clone(), gate))))
            } else {
                // Transfer on Alpha fails with 502!
                Err(ResourceError::Http(502))
            }
        } else {
            Err(ResourceError::Http(404))
        }
    });
    let mut switches = Vec::new();
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if let DownloadEvent::Switched { notice, .. } = ev {
                switches.push(notice);
            }
        },
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    assert_eq!(switches.len(), 2, "expected GH->Alpha then Alpha->GH fallback: {switches:?}");
    assert_eq!(switches[0].to.kind, DownloadSourceKind::Site { id: "alpha".into() });
    assert_eq!(switches[1].to.kind, DownloadSourceKind::Github);
    assert_eq!(switches[1].reason, DownloadSwitchReason::Failed);
}

#[test]
fn download_plan_enforces_mode_limits_for_github_and_non_github_resources() {
    let sites = test_sites();
    let r2 = "https://r2.official.test/app.AppImage".to_string();

    // GithubOnly strips R2, sites, and custom prefix.
    let gh_only = DownloadPlan::build(
        GH_PKG,
        &[r2.clone()],
        &DownloadSettings {
            source: DownloadSource::GithubOnly,
            custom_prefix: "https://custom.test/".into(),
        },
        &sites,
    );
    assert!(!gh_only.adaptive);
    assert_eq!(gh_only.urls(), vec![GH_PKG]);

    // Site { id: "beta" } includes ONLY beta + GitHub (no alpha, no R2, no custom).
    let site_beta = DownloadPlan::build(
        GH_PKG,
        &[r2.clone()],
        &DownloadSettings {
            source: DownloadSource::Site { id: "beta".into() },
            custom_prefix: "https://custom.test/".into(),
        },
        &sites,
    );
    assert!(!site_beta.adaptive);
    assert_eq!(site_beta.urls(), vec![format!("https://beta.test/{GH_PKG}"), GH_PKG.into()]);

    // Custom includes ONLY validated custom prefix + GitHub (no built-in sites, no R2).
    let custom = DownloadPlan::build(
        GH_PKG,
        &[r2.clone()],
        &DownloadSettings {
            source: DownloadSource::Custom,
            custom_prefix: "https://custom.test/gh".into(),
        },
        &sites,
    );
    assert!(!custom.adaptive);
    assert_eq!(custom.urls(), vec![format!("https://custom.test/gh/{GH_PKG}"), GH_PKG.into()]);

    // Invalid custom falls back to GitHub alone (zero requests to invalid prefix).
    let invalid_custom = DownloadPlan::build(
        GH_PKG,
        &[r2.clone()],
        &DownloadSettings {
            source: DownloadSource::Custom,
            custom_prefix: "https://user:pass@custom.test/".into(),
        },
        &sites,
    );
    assert!(!invalid_custom.adaptive);
    assert_eq!(invalid_custom.urls(), vec![GH_PKG]);

    // Non-GitHub resource (katagotraining.org) never gets accelerator prefixes and never loses its URL in GithubOnly.
    let kata_url = "https://media.katagotraining.org/uploaded/networks/models/kata1/b11.bin.gz";
    for source in [
        DownloadSource::Auto,
        DownloadSource::GithubOnly,
        DownloadSource::Site { id: "alpha".into() },
        DownloadSource::Custom,
    ] {
        let p = DownloadPlan::build(
            kata_url,
            &[],
            &DownloadSettings {
                source,
                custom_prefix: "https://custom.test/".into(),
            },
            &sites,
        );
        assert_eq!(p.urls(), vec![kata_url]);
        assert!(!p.adaptive);
    }
}

#[test]
fn repro_r06_1_trickle_probe_enforces_probe_timeout() {
    let clock = Arc::new(FakeClock::new());
    let data = vec![0x5Au8; 512 * 1024];
    let fetch = MockFetch::new(clock.clone(), move |_url, _range, clock, _| {
        // Trickles 16 KiB every 1 s without ever returning WouldBlock: 256 KiB takes 16 s > 10 s timeout.
        let mut steps = Vec::new();
        for _ in 0..16 {
            steps.push(BodyStep::Data {
                delay: Duration::from_secs(1),
                bytes: 16 * 1024,
            });
        }
        let (body, _) = ScriptedBody::scripted(data.clone(), steps, clock.clone());
        Ok(FetchResponse {
            status: 206,
            total_length: Some(10 * 1024 * 1024),
            content_type: Some("application/octet-stream".into()),
            content_range: Some(ContentRange {
                start: 0,
                end: 262_143,
                total: 10 * 1024 * 1024,
            }),
            body: Box::new(body),
        })
    });
    let target = r::ProbeTarget {
        url: "https://alpha.test/trickle".into(),
        file_name: "trickle.zip".into(),
        expected_size: Some(10 * 1024 * 1024),
        expected_magic: None,
    };
    let cancel = AtomicBool::new(false);
    let err = r::probe_url(
        &fetch,
        clock.as_ref(),
        "https://alpha.test/trickle",
        &target,
        0,
        256 * 1024,
        &cancel,
    )
    .unwrap_err();
    assert!(
        matches!(err, r::ProbeOutcomeError::Failed { failure: r::SpeedTestFailure::TimedOut, .. }),
        "expected TimedOut, got {err:?}"
    );
    assert!(clock.now() <= Duration::from_secs(11), "probe must stop at 10s, got {:?}", clock.now());
}

#[test]
fn repro_r06_2_nvidia_manifest_fetch_tolerates_wouldblock() {
    let clock = Arc::new(FakeClock::new());
    let cuda_json = br#"{"cuda_cudart":{"windows-x86_64":{"relative_path":"cuda_cudart.zip","sha256":"0000000000000000000000000000000000000000000000000000000000000000","size":"10"}}}"#.to_vec();
    let cudnn_json = br#"{"cudnn":{"windows-x86_64":{"relative_path":"cudnn.zip","sha256":"0000000000000000000000000000000000000000000000000000000000000000","size":"10"}}}"#.to_vec();
    let fetch = MockFetch::new(clock.clone(), move |url, _range, clock, _| {
        let raw = if url == r::CUDA_MANIFEST_URL {
            cuda_json.clone()
        } else if url == r::CUDNN_MANIFEST_URL {
            cudnn_json.clone()
        } else {
            return Err(ResourceError::Http(404));
        };
        let half = raw.len() / 2;
        let rest = raw.len() - half;
        let (body, _) = ScriptedBody::scripted(
            raw.clone(),
            vec![
                BodyStep::Data {
                    delay: Duration::from_millis(10),
                    bytes: half,
                },
                BodyStep::Silent {
                    delay: Duration::from_millis(200),
                },
                BodyStep::Data {
                    delay: Duration::from_millis(50),
                    bytes: rest,
                },
            ],
            clock.clone(),
        );
        Ok(FetchResponse {
            status: 200,
            total_length: Some(raw.len() as u64),
            content_type: Some("application/json".into()),
            content_range: None,
            body: Box::new(body),
        })
    });

    let dir = TempDir::new().unwrap();
    let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(NoLaunch), vec![dir.path().into()]);
    let inspect = wb
        .begin_resource_task(ResourceCommand::Inspect { refresh: false })
        .unwrap();
    assert!(wb.complete_resource_task(
        inspect.id,
        Ok(lizzie_core::workbench::ResourceCompletion {
            machine: Some(r::MachineFacts {
                os: "windows".into(),
                arch: "x86_64".into(),
                ..Default::default()
            }),
            ..Default::default()
        }),
    ));
    let job = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::NvidiaRuntime {
                backend: "cuda".into(),
                confirmed: true,
            },
        })
        .unwrap();

    let run = run_resource_job_adaptive(
        &job,
        &fetch,
        clock.as_ref(),
        &fast_policy(),
        &FakeProbe,
        |_, _| {},
    );
    let err_msg = match &run.result {
        Err(e) => e.to_string(),
        Ok(_) => String::new(),
    };
    assert!(
        !err_msg.contains("simulated stall") && !err_msg.contains("WouldBlock") && !err_msg.contains("would block"),
        "manifest fetch failed on WouldBlock: {err_msg}"
    );
    assert!(wb.complete_resource_task(job.id, run));

    // Also verify a stalled manifest body exceeding stall_timeout aborts with TimedOut (not infinite loop).
    let stall_clock = Arc::new(FakeClock::new());
    let stall_fetch = MockFetch::new(stall_clock.clone(), move |_url, _range, clock, _| {
        let (body, _) = ScriptedBody::scripted(
            b"{\"cuda_cudart\":".to_vec(),
            vec![
                BodyStep::Data {
                    delay: Duration::from_millis(10),
                    bytes: 4,
                },
                BodyStep::Silent {
                    delay: Duration::from_secs(31),
                },
            ],
            clock.clone(),
        );
        Ok(FetchResponse {
            status: 200,
            total_length: None,
            content_type: Some("application/json".into()),
            content_range: None,
            body: Box::new(body),
        })
    });
    let job2 = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::NvidiaRuntime {
                backend: "cuda".into(),
                confirmed: true,
            },
        })
        .unwrap();
    let run2 = run_resource_job_adaptive(
        &job2,
        &stall_fetch,
        stall_clock.as_ref(),
        &fast_policy(),
        &FakeProbe,
        |_, _| {},
    );
    assert!(
        matches!(run2.result, Err(ResourceError::TimedOut(_))),
        "stalled manifest body must time out cleanly, got {:?}",
        run2.result.as_ref().err()
    );
}

#[test]
fn package_consumer_and_stale_wave_and_task_id_isolation() {
    use std::io::Write;
    let mut zip_buf = io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut zip_buf);
        for (name, bytes) in [
            ("katago", b"fixture executable".as_slice()),
            ("default_gtp.cfg", b"numSearchThreads=4"),
            ("analysis_example.cfg", b"analysis=1"),
        ] {
            zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(bytes).unwrap();
        }
        zw.finish().unwrap();
    }
    let zip_bytes = zip_buf.into_inner();
    let zip_sha = sha256_hex(&zip_bytes);

    let sites = test_sites();
    let dir = TempDir::new().unwrap();
    let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(NoLaunch), vec![dir.path().into()]);
    wb.set_download_sites(sites.clone());

    // 1. ResourceItem::Package in Auto mode: official fails -> switches to alpha, projects source & switch,
    //    and rejects stale task-id progress updates without clobbering active task state.
    let asset_id = "linux-cpu-avx2".to_string();
    let mut job = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Package {
                asset: asset_id.clone(),
                confirmed: true,
                backend: None,
                weight: None,
            },
        })
        .unwrap();
    let asset_entry = job.catalog.assets.get_mut(&asset_id).unwrap();
    asset_entry.size_bytes = zip_bytes.len() as u64;
    asset_entry.sha256 = zip_sha.clone();
    asset_entry.executable_size_bytes = b"fixture executable".len() as u64;
    asset_entry.executable_sha256 = sha256_hex(b"fixture executable");
    let gh_pkg_url = job.catalog.asset_url(&job.catalog.assets[&asset_id]).unwrap();

    let clock = Arc::new(FakeClock::new());
    let zc = zip_bytes.clone();
    let gh_c = gh_pkg_url.clone();
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == gh_c || url.starts_with("https://beta.test/") {
            return Err(ResourceError::Http(503));
        }
        let start = range.map_or(0, |(s, _)| s) as usize;
        let end = range.and_then(|(_, e)| e).map_or(zc.len() - 1, |e| (e as usize).min(zc.len() - 1));
        let slice = zc[start..=end].to_vec();
        let (body, _) = ScriptedBody::paced(slice, 64 * 1024, Duration::from_millis(5), clock.clone());
        Ok(slice_response(&zc, range, Box::new(body)))
    });
    let mut saw_pkg_switch = false;
    let run = run_resource_job_adaptive(&job, &fetch, clock.as_ref(), &fast_policy(), &FakeProbe, |phase, p| {
        // Stale task ID update must be ignored without altering active task state.
        let stale = DownloadProgress::bytes_only(999_999, Some(999_999));
        assert!(!wb.resource_download_progress(job.id + 99, phase, &stale));
        wb.resource_download_progress(job.id, phase, &p);
        if let Some(t) = wb.resource_snapshot().task {
            assert_ne!(t.bytes, 999_999, "stale task ID must never overwrite active task");
            if t.source
                .as_ref()
                .is_some_and(|s| s.kind == DownloadSourceKind::Site { id: "alpha".into() })
                && t.switched.is_some()
            {
                saw_pkg_switch = true;
            }
        }
    });
    assert!(run.result.is_ok(), "package download failed: {:?}", run.result.err());
    assert!(saw_pkg_switch, "expected ResourceItem::Package to project alpha + switch notice");
    assert!(wb.complete_resource_task(job.id, run));

    // 2. ResourceItem::Package in GithubOnly mode: contacts GitHub alone (zero third-party requests).
    let _ = fs::remove_file(
        wb.resource_store()
            .downloads_dir()
            .join(&job.catalog.assets[&asset_id].asset_name),
    );
    let expected = wb.config().download.clone();
    assert_eq!(
        wb.set_download_source(
            DownloadSettings {
                source: DownloadSource::GithubOnly,
                custom_prefix: "https://custom.test/".into(),
            },
            &expected
        )
        .unwrap(),
        ResourceResult::Done
    );
    let mut job_gh = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Package {
                asset: asset_id.clone(),
                confirmed: true,
                backend: None,
                weight: None,
            },
        })
        .unwrap();
    let asset_entry = job_gh.catalog.assets.get_mut(&asset_id).unwrap();
    asset_entry.size_bytes = zip_bytes.len() as u64;
    asset_entry.sha256 = zip_sha.clone();
    asset_entry.executable_size_bytes = b"fixture executable".len() as u64;
    asset_entry.executable_sha256 = sha256_hex(b"fixture executable");
    let gh_c2 = gh_pkg_url.clone();
    let clock_gh = Arc::new(FakeClock::new());
    let fetch_gh = MockFetch::new(clock_gh.clone(), move |url, _range, _clock, _| {
        assert_eq!(url, gh_c2, "GithubOnly Package must contact GitHub alone");
        Err(ResourceError::Http(503))
    });
    let run_gh = run_resource_job_adaptive(&job_gh, &fetch_gh, clock_gh.as_ref(), &fast_policy(), &FakeProbe, |_, _| {});
    assert!(matches!(run_gh.result, Err(ResourceError::Http(503))));
    assert!(
        fetch_gh
            .requests()
            .iter()
            .all(|(u, _)| !u.contains("alpha.test") && !u.contains("beta.test") && !u.contains("custom.test"))
    );
    assert!(wb.complete_resource_task(job_gh.id, run_gh));

    // 3. Stale task ID on update_download_transfer_progress is ignored cleanly.
    assert!(!wb.update_download_transfer_progress(
        999_999,
        &DownloadProgress::bytes_only(1234, Some(5678))
    ));

    // 4. Late probe completing only after the active transfer finishes is discarded without switching.
    let late_data = payload(2_550_000); // 50 * 50_000 (5s slow trigger) + 50_000 final chunk
    let late_clock = Arc::new(FakeClock::new());
    let probe_release = Arc::new((Mutex::new(false), Condvar::new()));
    let probe_release_fetch = probe_release.clone();
    let probe_release_progress = probe_release.clone();
    let d_late = late_data.clone();
    let late_fetch = MockFetch::new(late_clock.clone(), move |url, range, clock, _| {
        if url == GH_PKG {
            // 50 chunks of 50_000 B every 100ms = 500 KB/s for 5.0s -> deterministically triggers SlowSpeed probe,
            // then immediately delivers the final 50_000 B chunk to complete before alpha's probe is released.
            let mut steps = Vec::with_capacity(51);
            for _ in 0..50 {
                steps.push(BodyStep::Data {
                    delay: Duration::from_millis(100),
                    bytes: 50_000,
                });
            }
            steps.push(BodyStep::Data {
                delay: Duration::from_millis(10),
                bytes: 50_000,
            });
            let (body, _) = ScriptedBody::scripted(d_late.clone(), steps, clock.clone());
            Ok(slice_response(&d_late, range, Box::new(body)))
        } else {
            // Hold probe until primary reaches 100% of late_data so the probe always arrives late.
            let (lock, cvar) = &*probe_release_fetch;
            let mut released = lock.lock().unwrap();
            while !*released {
                let (guard, timeout) = cvar.wait_timeout(released, Duration::from_secs(2)).unwrap();
                released = guard;
                if timeout.timed_out() {
                    break;
                }
            }
            let end = range.and_then(|(_, e)| e).map_or(d_late.len() - 1, |e| (e as usize).min(d_late.len() - 1));
            let (body, _) = ScriptedBody::paced(d_late[..=end].to_vec(), 64 * 1024, Duration::from_millis(1), clock.clone());
            Ok(slice_response(&d_late, range, Box::new(body)))
        }
    });
    let late_dir = TempDir::new().unwrap();
    let late_plan = DownloadPlan::build(
        GH_PKG,
        &[],
        &DownloadSettings {
            source: DownloadSource::Auto,
            custom_prefix: String::new(),
        },
        &[DownloadSite {
            id: "alpha".into(),
            name: "alpha".into(),
            prefix: "https://alpha.test/".into(),
        }],
    );
    let late_spec = DownloadSpec {
        urls: late_plan.urls(),
        file_name: "late.bin".into(),
        size: Some(late_data.len() as u64),
        sha256: Some(sha256_hex(&late_data)),
    };
    let cancel_late = AtomicBool::new(false);
    let mut late_events = Vec::new();
    let done_late = r::download_adaptive(
        &late_fetch,
        late_clock.as_ref(),
        late_dir.path(),
        &late_spec,
        &late_plan,
        &fast_policy(),
        &cancel_late,
        |p| {
            if p.bytes >= late_data.len() as u64 {
                let (lock, cvar) = &*probe_release_progress;
                *lock.lock().unwrap() = true;
                cvar.notify_all();
            }
        },
        |ev| late_events.push(ev),
    )
    .unwrap();
    assert_eq!(fs::read(&done_late.path).unwrap(), late_data);
    // Even if alpha finishes after primary reached 100%, it must not trigger a switch after completion.
    assert!(
        late_events.iter().all(|e| !matches!(e, DownloadEvent::Switched { .. })),
        "late probe sample after primary completion must not trigger a switch: {late_events:?}"
    );
}

#[test]
fn repro_r06_3_oversized_chunked_response_capped_and_fails_over() {
    struct CountingOversizedFetch {
        good: Vec<u8>,
        bad_read: Arc<AtomicU64>,
    }
    struct CountingBody {
        remaining: usize,
        counter: Arc<AtomicU64>,
    }
    impl Read for CountingBody {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Ok(0);
            }
            let n = buf.len().min(self.remaining);
            buf[..n].fill(0xAB);
            self.remaining -= n;
            self.counter.fetch_add(n as u64, Ordering::Relaxed);
            Ok(n)
        }
    }
    impl Fetch for CountingOversizedFetch {
        fn get(&self, url: &str, _start: Option<u64>) -> RResult<FetchResponse> {
            if url.contains("bad-chunked") {
                Ok(FetchResponse {
                    status: 200,
                    total_length: None, // simulates Transfer-Encoding: chunked
                    content_type: Some("application/octet-stream".into()),
                    content_range: None,
                    body: Box::new(CountingBody {
                        remaining: 2_000_000,
                        counter: self.bad_read.clone(),
                    }),
                })
            } else {
                Ok(FetchResponse {
                    status: 200,
                    total_length: Some(self.good.len() as u64),
                    content_type: Some("application/octet-stream".into()),
                    content_range: None,
                    body: Box::new(io::Cursor::new(self.good.clone())),
                })
            }
        }
    }

    let good = payload(100_000);
    let bad_read = Arc::new(AtomicU64::new(0));
    let fetch = CountingOversizedFetch {
        good: good.clone(),
        bad_read: bad_read.clone(),
    };
    let clock = FakeClock::new();
    let dir = TempDir::new().unwrap();
    let urls = vec![
        "https://bad-chunked.test/file.bin".into(),
        "https://good.test/file.bin".into(),
    ];
    let spec = DownloadSpec {
        urls: urls.clone(),
        file_name: "pkg.bin".into(),
        size: Some(good.len() as u64),
        sha256: Some(sha256_hex(&good)),
    };
    let plan = DownloadPlan::from_urls(&urls, false);
    let cancel = AtomicBool::new(false);
    let mut shown: Vec<DownloadProgress> = Vec::new();

    let done = r::download_adaptive(
        &fetch,
        &clock,
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &cancel,
        |p| shown.push(p),
        |_| {},
    )
    .expect("oversized chunked source must fail over to good source");
    assert_eq!(fs::read(&done.path).unwrap(), good);
    assert!(!dir.path().join("pkg.bin.part").exists());
    let read_from_bad = bad_read.load(Ordering::Relaxed);
    assert!(
        read_from_bad <= 100_000 + 64 * 1024,
        "oversized chunked source must be cut off near spec.size (100_000), read {read_from_bad} bytes"
    );
    // The bad source's bytes were thrown away, so the switch shows none kept.
    let switch = shown.iter().find(|p| p.switched.is_some()).expect("the switch is shown");
    assert_eq!(switch.bytes, 0, "discarded bytes are not shown as kept: {shown:?}");
}

/// While a source sends nothing the download keeps showing the bytes that came, its speed and
/// time left are dropped once they cannot be measured (never kept from before), and a switch is
/// shown with the new source before that source sends anything.
#[test]
fn a_silent_source_shows_no_speed_or_time_left_and_a_switch_shows_before_new_bytes() {
    let data = payload(1_000_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "silent.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let plan = auto_plan_single_official(GH_PKG, &[test_sites()[0].clone()]);
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let probed = Arc::new((Mutex::new(false), Condvar::new()));
    let (probed_c, d_c) = (probed.clone(), data.clone());
    let fetch = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_PKG {
            // 200 KB, then silence: held until the site's probe is over, so the switch follows it.
            let mut steps = vec![
                BodyStep::Data { delay: Duration::from_millis(100), bytes: 100_000 },
                BodyStep::Data { delay: Duration::from_millis(100), bytes: 100_000 },
            ];
            steps.extend((0..5).map(|_| BodyStep::Silent { delay: Duration::from_secs(1) }));
            steps.push(BodyStep::WaitGate(probed_c.clone()));
            steps.extend((0..20).map(|_| BodyStep::Silent { delay: Duration::from_millis(100) }));
            let (body, _) = ScriptedBody::scripted(d_c.clone(), steps, clock.clone());
            return Ok(slice_response(&d_c, range, Box::new(body)));
        }
        if let Some((0, Some(_))) = range {
            struct Probe(ScriptedBody, Arc<(Mutex<bool>, Condvar)>);
            impl Read for Probe {
                fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                    self.0.read(buf)
                }
            }
            impl Drop for Probe {
                fn drop(&mut self) {
                    let gate = self.1.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(5));
                        *gate.0.lock().unwrap() = true;
                        gate.1.notify_all();
                    });
                }
            }
            let (body, _) = ScriptedBody::paced(d_c.clone(), 64 * 1024, Duration::from_millis(10), clock.clone());
            return Ok(slice_response(&d_c, range, Box::new(Probe(body, probed_c.clone()))));
        }
        // The site's resumed transfer: a moment of silence before its first bytes.
        let start = range.map_or(0, |(s, _)| s) as usize;
        let (body, _) = ScriptedBody::scripted(d_c[start..].to_vec(), vec![BodyStep::Silent { delay: Duration::from_millis(300) }], clock.clone());
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let mut shown: Vec<DownloadProgress> = Vec::new();
    let done = r::download_adaptive(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &fast_policy(),
        &AtomicBool::new(false),
        |p| shown.push(p),
        |_| {},
    )
    .unwrap();
    assert_eq!(fs::read(&done.path).unwrap(), data);
    let kind = |p: &DownloadProgress| p.source.as_ref().map(|s| s.kind.clone());
    let github = Some(DownloadSourceKind::Github);
    assert!(
        shown.iter().any(|p| kind(p) == github && p.bytes == 200_000 && p.bytes_per_sec.is_some() && p.eta_secs.is_some()),
        "GitHub's speed and time left while it sends: {shown:?}"
    );
    let silent = shown.iter().position(|p| kind(p) == github && p.bytes == 200_000 && p.bytes_per_sec.is_none());
    assert!(
        silent.is_some_and(|i| shown[i].eta_secs.is_none()),
        "a silent source drops its speed and time left: {shown:?}"
    );
    let switched = shown.iter().position(|p| p.switched.as_ref().is_some_and(|n| n.reason == DownloadSwitchReason::Stalled));
    let first_new_bytes = shown.iter().position(|p| p.bytes > 200_000);
    assert!(
        switched.is_some_and(|i| first_new_bytes.is_some_and(|j| i < j)
            && kind(&shown[i]) != github
            && shown[i].bytes == 200_000
            && shown[i].bytes_per_sec.is_none()
            && shown[i].eta_secs.is_none()),
        "the switch shows the new source before its bytes: {shown:?}"
    );
}

/// A stop that arrives together with a source's failure stops the download without counting the
/// failure against that source.
#[test]
fn a_stop_arriving_with_a_failure_does_not_count_against_the_source() {
    let data = payload(200_000);
    let spec = DownloadSpec {
        urls: vec![GH_PKG.into()],
        file_name: "stopped.zip".into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(&data)),
    };
    let settings = DownloadSettings { source: DownloadSource::GithubOnly, custom_prefix: String::new() };
    let plan = DownloadPlan::build(GH_PKG, &[], &settings, &[]);
    let dir = TempDir::new().unwrap();
    let clock = Arc::new(FakeClock::new());
    let stop = Arc::new(AtomicBool::new(false));
    let stop_c = stop.clone();
    let fetch = MockFetch::new(clock.clone(), move |_, _, _, _| {
        stop_c.store(true, Ordering::SeqCst);
        Err(ResourceError::Http(503))
    });
    let (result, observed) = r::download_adaptive_with_route(
        &fetch,
        clock.as_ref(),
        dir.path(),
        &spec,
        &plan,
        &r::RoutePlanHints::default(),
        &fast_policy(),
        &stop,
        |_| {},
        |_| {},
    );
    assert!(matches!(result, Err(ResourceError::Cancelled)), "{result:?}");
    assert!(observed.failed.is_empty() && observed.evicted.is_empty(), "{observed:?}");
}

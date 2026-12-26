//! Controlled-clock (T2) and security/mode-isolation (T6) tests for download route caching,
//! per-source Automatic cooldown, network/proxy invalidation, stale-result non-backfill, and
//! manual speed-test recovery.
use lizzie_core::{
    api::{ResourceCommand, ResourceItem, ResourceResult},
    engine::{
        gtp::LaunchSpec,
        runtime::{EngineIo, InstanceId, Launcher},
    },
    resources::{
        self as r, AdaptivePolicy, ContentRange, DownloadEvent, DownloadPlan, DownloadSite, DownloadSourceKind,
        DownloadSpec, Fetch, FetchResponse, NetworkEnvironment, ProbeClock, ProxyFingerprint, ResourceError,
        ResourceResult as RResult, RouteKey, RouteMemory, RouteObservation, SpeedTestEntryStatus, COOLDOWN_FAILURE_THRESHOLD,
        ROUTE_CACHE_TTL, SOURCE_COOLDOWN_TTL,
    },
    settings::{DownloadSettings, DownloadSource, NetworkSettings, ProxyMode, Storage},
    update::{self, AcceptedReleases, InstallForm, InstalledApp, ManifestCheck, UpdateChannel},
    workbench::{run_resource_job_adaptive, Workbench},
};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    io::{self, Read},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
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

fn payload(len: usize, seed: usize) -> Vec<u8> {
    let mut out: Vec<u8> = (0..len).map(|i| ((i * 29 + seed * 13 + 7) % 251) as u8).collect();
    if out.len() >= 2 {
        out[0] = 0x1f;
        out[1] = 0x8b;
    }
    out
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

enum BodyStep {
    Data { delay: Duration, bytes: usize },
    Silent { delay: Duration, yield_ms: u64 },
    /// Holds the read, in real time and without moving the clock, until another body sets the
    /// flag. A body that must not race a probe running beside it waits here for that probe.
    WaitFor(Arc<AtomicBool>),
}

/// Waits for `flag` in real time; a probe that never comes fails the test instead of hanging it.
fn wait_for(flag: &AtomicBool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !flag.load(Ordering::Acquire) {
        assert!(std::time::Instant::now() < deadline, "the awaited probe never finished");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A response body that sets `done` once the reader drops it (a probe is done with its sample).
struct DropSignal<R> {
    inner: R,
    done: Arc<AtomicBool>,
}
impl<R: Read> Read for DropSignal<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
impl<R> Drop for DropSignal<R> {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
    }
}

struct ScriptedBody {
    data: Vec<u8>,
    pos: usize,
    steps: VecDeque<BodyStep>,
    clock: Arc<FakeClock>,
    default_chunk: usize,
    default_delay: Duration,
    default_pause: Duration,
}
impl ScriptedBody {
    fn fast(data: Vec<u8>, clock: Arc<FakeClock>) -> Self {
        Self::paced(data, 64 * 1024, Duration::from_millis(5), clock)
    }
    fn paced(data: Vec<u8>, chunk: usize, delay: Duration, clock: Arc<FakeClock>) -> Self {
        Self {
            data,
            pos: 0,
            steps: VecDeque::new(),
            clock,
            default_chunk: chunk,
            default_delay: delay,
            default_pause: Duration::ZERO,
        }
    }
    fn scripted(data: Vec<u8>, steps: Vec<BodyStep>, clock: Arc<FakeClock>) -> Self {
        let mut body = Self::fast(data, clock);
        body.steps = steps.into();
        body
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
        while let Some(step) = self.steps.pop_front() {
            match step {
                BodyStep::WaitFor(flag) => wait_for(&flag),
                BodyStep::Silent { delay, yield_ms } => {
                    self.clock.advance(delay);
                    if yield_ms > 0 {
                        std::thread::sleep(Duration::from_millis(yield_ms));
                    }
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
                    if bytes > n && self.pos < self.data.len() {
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

fn slice_response(data: &[u8], range: Option<(u64, Option<u64>)>, body: Box<dyn Read + Send>) -> FetchResponse {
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

fn slice_bytes(data: &[u8], range: Option<(u64, Option<u64>)>) -> Vec<u8> {
    let start = range.map_or(0, |(s, _)| s) as usize;
    let end = range
        .and_then(|(_, e)| e)
        .map_or(data.len() - 1, |e| (e as usize).min(data.len() - 1));
    data[start..=end].to_vec()
}

fn sites() -> Vec<DownloadSite> {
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

fn auto_settings() -> DownloadSettings {
    DownloadSettings {
        source: DownloadSource::Auto,
        custom_prefix: "https://unused-custom.test/".into(),
    }
}

const GH_1: &str = "https://github.com/lightvector/KataGo/releases/download/v1.18.1/file1.bin.gz";
const GH_2: &str = "https://github.com/lightvector/KataGo/releases/download/v1.18.1/file2.bin.gz";
const GH_3: &str = "https://github.com/lightvector/KataGo/releases/download/v1.18.1/file3.bin.gz";
const R2_1: &str = "https://r2.example.test/releases/file1.bin.gz";
const R2_2: &str = "https://r2.example.test/releases/file2.bin.gz";
const KATA_WEIGHT: &str = "https://media.katagotraining.org/uploaded/networks/models/kata1/net1.bin.gz";

fn spec_for(name: &str, data: &[u8], plan: &DownloadPlan) -> DownloadSpec {
    DownloadSpec {
        urls: plan.urls(),
        file_name: name.into(),
        size: Some(data.len() as u64),
        sha256: Some(sha256_hex(data)),
    }
}

#[test]
fn cached_best_source_reused_before_24h_expires_at_24h_and_reselects_when_slow() {
    let clock = Arc::new(FakeClock::new());
    let mut mem = RouteMemory::new(NetworkEnvironment::default());
    let epoch = mem.epoch();
    let env = mem.environment().clone();
    let one_site = vec![sites()[0].clone()];

    // Download 1 at t=0: GitHub stalls -> switches to alpha -> completes; alpha is cached.
    let data1 = payload(400_000, 1);
    let plan1 = DownloadPlan::build(GH_1, &[], &auto_settings(), &one_site);
    let (eff1, hints1) = mem.prepare_plan(&plan1, clock.now());
    assert_eq!(hints1.start_index, None);
    let d1_c = data1.clone();
    let fetch1 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_1 {
            let mut steps = vec![
                BodyStep::Data {
                    delay: Duration::from_millis(50),
                    bytes: 32_768,
                },
                BodyStep::Silent {
                    delay: Duration::from_secs(6),
                    yield_ms: 5,
                },
            ];
            for _ in 0..80 {
                steps.push(BodyStep::Silent {
                    delay: Duration::from_millis(20),
                    yield_ms: 5,
                });
            }
            return Ok(slice_response(&d1_c, range, Box::new(ScriptedBody::scripted(d1_c.clone(), steps, clock.clone()))));
        }
        let body = ScriptedBody::fast(slice_bytes(&d1_c, range), clock.clone());
        Ok(slice_response(&d1_c, range, Box::new(body)))
    });
    let dir1 = TempDir::new().unwrap();
    let (res1, obs1) = r::download_adaptive_with_route(
        &fetch1,
        clock.as_ref(),
        dir1.path(),
        &spec_for("file1.bin.gz", &data1, &eff1),
        &eff1,
        &hints1,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(res1.is_ok());
    let t_cached = clock.now();
    assert!(mem.record_download(&obs1, epoch, &env, t_cached));
    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };
    assert_eq!(mem.cached_preferred(t_cached), vec![alpha_key.clone()]);

    // Download 2 at t_cached + 23h59m59s: reuses alpha DIRECTLY, ZERO GitHub requests, and
    // does NOT slide the 24h TTL forward.
    clock.advance(ROUTE_CACHE_TTL - Duration::from_secs(1));
    let data2 = payload(400_000, 2);
    let plan2 = DownloadPlan::build(GH_2, &[], &auto_settings(), &one_site);
    let (eff2, hints2) = mem.prepare_plan(&plan2, clock.now());
    assert_eq!(hints2.start_index, Some(1));
    let d2_c = data2.clone();
    let fetch2 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert!(url.starts_with("https://alpha.test/"), "must start directly from cached alpha, got {url}");
        let body = ScriptedBody::fast(slice_bytes(&d2_c, range), clock.clone());
        Ok(slice_response(&d2_c, range, Box::new(body)))
    });
    let mut reused_events = 0usize;
    let dir2 = TempDir::new().unwrap();
    let (res2, obs2) = r::download_adaptive_with_route(
        &fetch2,
        clock.as_ref(),
        dir2.path(),
        &spec_for("file2.bin.gz", &data2, &eff2),
        &eff2,
        &hints2,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if matches!(ev, DownloadEvent::CacheReused { .. }) {
                reused_events += 1;
            }
        },
    );
    assert!(res2.is_ok());
    assert_eq!(reused_events, 1);
    assert_eq!(fetch2.requests().len(), 1);
    assert!(!obs2.winner_selected, "direct cache reuse must not slide TTL");
    assert!(mem.record_download(&obs2, epoch, &env, clock.now()));

    // Advance past 24h from original selection -> cache expired -> Download 3 starts from GitHub!
    clock.advance(Duration::from_secs(2));
    assert!(clock.now().saturating_sub(t_cached) >= ROUTE_CACHE_TTL);
    let data3 = payload(300_000, 3);
    let plan3 = DownloadPlan::build(GH_3, &[], &auto_settings(), &one_site);
    let (eff3, hints3) = mem.prepare_plan(&plan3, clock.now());
    assert_eq!(hints3.start_index, None, "expired cache must not be reused");
    let d3_c = data3.clone();
    let fetch3 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_3, "after 24h expiry, Auto must start from official GitHub");
        let body = ScriptedBody::fast(slice_bytes(&d3_c, range), clock.clone());
        Ok(slice_response(&d3_c, range, Box::new(body)))
    });
    let dir3 = TempDir::new().unwrap();
    let (res3, obs3) = r::download_adaptive_with_route(
        &fetch3,
        clock.as_ref(),
        dir3.path(),
        &spec_for("file3.bin.gz", &data3, &eff3),
        &eff3,
        &hints3,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(res3.is_ok());
    assert!(mem.record_download(&obs3, epoch, &env, clock.now()));

    // Now re-cache alpha, then make cached alpha slow (< 1 MB/s for 5s) while GitHub is fast ->
    // must probe GitHub, switch back to GitHub, evict alpha without counting it as a failure!
    let seed_obs = RouteObservation {
        adaptive: true,
        winner: Some(alpha_key.clone()),
        winner_selected: true,
        evicted: vec![],
        failed: vec![],
    };
    assert!(mem.record_download(&seed_obs, epoch, &env, clock.now()));

    let data4 = payload(3_000_000, 4);
    let plan4 = DownloadPlan::build(GH_1, &[], &auto_settings(), &one_site);
    let (eff4, hints4) = mem.prepare_plan(&plan4, clock.now());
    assert_eq!(hints4.start_index, Some(1), "should start from cached alpha");
    let d4_c = data4.clone();
    let github_probe_done = Arc::new(AtomicBool::new(false));
    let probe_done_c = github_probe_done.clone();
    let fetch4 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url.starts_with("https://alpha.test/") {
            // 200 KB/s for 5 seconds triggers the slow-speed probe of GitHub. Alpha then holds
            // still (the clock is shared, so its reads would count in GitHub's probe time) until
            // the probe has its sample, and trickles at 100 KB/s while the result comes in.
            let mut steps: Vec<BodyStep> = (0..5)
                .map(|_| BodyStep::Data {
                    delay: Duration::from_secs(1),
                    bytes: 200_000,
                })
                .collect();
            steps.push(BodyStep::WaitFor(probe_done_c.clone()));
            let body = ScriptedBody::scripted(slice_bytes(&d4_c, range), steps, clock.clone()).then_trickle(
                1024,
                Duration::from_millis(10),
                Duration::from_millis(1),
            );
            return Ok(slice_response(&d4_c, range, Box::new(body)));
        }
        // GitHub answers probe & transfer very fast (> 5 MB/s).
        let body = ScriptedBody::paced(slice_bytes(&d4_c, range), 256 * 1024, Duration::from_millis(20), clock.clone());
        let body = DropSignal {
            inner: body,
            done: probe_done_c.clone(),
        };
        Ok(slice_response(&d4_c, range, Box::new(body)))
    });
    let dir4 = TempDir::new().unwrap();
    let (res4, obs4) = r::download_adaptive_with_route(
        &fetch4,
        clock.as_ref(),
        dir4.path(),
        &spec_for("slow_cached.bin.gz", &data4, &eff4),
        &eff4,
        &hints4,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(res4.is_ok());
    assert_eq!(obs4.winner, Some(RouteKey::Github));
    assert!(obs4.winner_selected);
    assert!(obs4.evicted.contains(&alpha_key));
    assert!(obs4.failed.is_empty(), "slow switch must not count as source failure");
    assert!(mem.record_download(&obs4, epoch, &env, clock.now()));
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 0);

    // Next download starts from GitHub (alpha was evicted).
    let (_, hints5) = mem.prepare_plan(&plan4, clock.now());
    assert_eq!(hints5.start_index, Some(0), "GitHub should now be preferred");
}

#[test]
fn t6_cache_never_bypasses_mode_limits_or_file_eligibility() {
    let clock = Arc::new(FakeClock::new());
    let mut mem = RouteMemory::new(NetworkEnvironment::default());
    let epoch = mem.epoch();
    let env = mem.environment().clone();
    let all_sites = sites();
    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };
    let r2_key = RouteKey::OfficialHost("r2.example.test".into());

    // Cache third-party `alpha` as best source.
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(alpha_key.clone()),
            winner_selected: true,
            evicted: vec![],
            failed: vec![],
        },
        epoch,
        &env,
        clock.now(),
    ));

    // 1. GithubOnly: must NEVER contact cached third-party alpha or R2 mirror!
    let gh_only_plan = DownloadPlan::build(
        GH_1,
        &[R2_1.into()],
        &DownloadSettings {
            source: DownloadSource::GithubOnly,
            custom_prefix: "https://custom.test/".into(),
        },
        &all_sites,
    );
    let (eff_gh, hints_gh) = mem.prepare_plan(&gh_only_plan, clock.now());
    assert_eq!(hints_gh.start_index, None);
    assert_eq!(eff_gh.urls(), vec![GH_1.to_string()]);

    let data = payload(200_000, 10);
    let d_c = data.clone();
    let fetch_gh = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert_eq!(url, GH_1, "GithubOnly must contact GitHub alone, never cached alpha or R2");
        Ok(slice_response(&d_c, range, Box::new(ScriptedBody::fast(slice_bytes(&d_c, range), clock.clone()))))
    });
    let dir = TempDir::new().unwrap();
    let (res, obs) = r::download_adaptive_with_route(
        &fetch_gh,
        clock.as_ref(),
        dir.path(),
        &spec_for("ghonly.bin.gz", &data, &eff_gh),
        &eff_gh,
        &hints_gh,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(res.is_ok());
    assert!(!obs.adaptive);
    assert_eq!(fetch_gh.requests().len(), 1);

    // 2. Manual Site { id: "beta" }: must NEVER use cached alpha!
    let beta_plan = DownloadPlan::build(
        GH_1,
        &[],
        &DownloadSettings {
            source: DownloadSource::Site { id: "beta".into() },
            custom_prefix: String::new(),
        },
        &all_sites,
    );
    let (eff_beta, hints_beta) = mem.prepare_plan(&beta_plan, clock.now());
    assert_eq!(hints_beta.start_index, None);
    assert!(eff_beta.candidates[0].url.starts_with("https://beta.test/"));
    assert!(eff_beta.candidates.iter().all(|c| !c.url.contains("alpha.test")));

    // 3. Manual Custom: must NEVER use cached alpha!
    let custom_plan = DownloadPlan::build(
        GH_1,
        &[],
        &DownloadSettings {
            source: DownloadSource::Custom,
            custom_prefix: "https://custom.test/".into(),
        },
        &all_sites,
    );
    let (eff_custom, hints_custom) = mem.prepare_plan(&custom_plan, clock.now());
    assert_eq!(hints_custom.start_index, None);
    assert!(eff_custom.candidates[0].url.starts_with("https://custom.test/"));
    assert!(eff_custom.candidates.iter().all(|c| !c.url.contains("alpha.test")));

    // 4. Non-GitHub file (katagotraining.org): alpha cannot serve it -> ignored!
    let kata_plan = DownloadPlan::build(KATA_WEIGHT, &[], &auto_settings(), &all_sites);
    let (eff_kata, hints_kata) = mem.prepare_plan(&kata_plan, clock.now());
    assert_eq!(hints_kata.start_index, None);
    assert_eq!(eff_kata.urls(), vec![KATA_WEIGHT.to_string()]);

    // 5. Removed site: alpha removed from admitted list -> ignored!
    let only_beta = vec![all_sites[1].clone()];
    let no_alpha_plan = DownloadPlan::build(GH_1, &[], &auto_settings(), &only_beta);
    let (_, hints_removed) = mem.prepare_plan(&no_alpha_plan, clock.now());
    assert_eq!(hints_removed.start_index, None);

    // 6. Multi-official R2 win cached -> reused for R2-capable release, ignored for GithubOnly and
    //    non-R2 engine package!
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(r2_key.clone()),
            winner_selected: true,
            evicted: vec![RouteKey::Github],
            failed: vec![],
        },
        epoch,
        &env,
        clock.now(),
    ));
    let release_auto = DownloadPlan::build(GH_2, &[R2_2.into()], &auto_settings(), &all_sites);
    let (eff_rel, hints_rel) = mem.prepare_plan(&release_auto, clock.now());
    assert_eq!(hints_rel.start_index, Some(1), "R2 mirror should be reused for release package");
    assert_eq!(eff_rel.candidates[1].url, R2_2);

    let release_gh_only = DownloadPlan::build(
        GH_2,
        &[R2_2.into()],
        &DownloadSettings {
            source: DownloadSource::GithubOnly,
            custom_prefix: String::new(),
        },
        &all_sites,
    );
    let (eff_rel_gh, hints_rel_gh) = mem.prepare_plan(&release_gh_only, clock.now());
    assert_eq!(hints_rel_gh.start_index, None);
    assert_eq!(eff_rel_gh.urls(), vec![GH_2.to_string()]);
}

#[test]
fn manual_proxy_input_stays_out_of_nested_route_debug_output() {
    let env = NetworkEnvironment::from_settings(&NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_host: " TestUser:TestPass@Marker.invalid/path?token=testquery ".into(),
        proxy_port: 8888,
    });
    let memory = RouteMemory::new(env.clone());
    for output in [format!("{:?}", env.proxy), format!("{env:?}"), format!("{memory:?}")] {
        let lower = output.to_ascii_lowercase();
        for marker in ["testuser", "testpass", "marker.invalid", "testquery"] {
            assert!(!lower.contains(marker), "manual input leaked: {output}");
        }
    }
}

#[test]
fn manual_proxy_cache_reuses_equivalent_hosts_and_rejects_late_observations() {
    let settings = |host: &str, port| NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_host: host.into(),
        proxy_port: port,
    };
    let original = settings(" Proxy.Example ", 8000);
    let mut env = NetworkEnvironment::from_settings(&original);
    env.network_id = "wifi".into();
    let digest: [u8; 32] = Sha256::digest(b"proxy.example:8000").into();
    assert_eq!(env.proxy, ProxyFingerprint::Manual(digest));
    let observation = RouteObservation {
        adaptive: true,
        winner: Some(RouteKey::Github),
        winner_selected: true,
        evicted: vec![],
        failed: vec![RouteKey::OfficialHost("mirror.test".into())],
    };
    let now = Duration::ZERO;
    for change in [
        Some(settings("proxy.example", 8001)),
        Some(settings("other.example", 8000)),
        None,
    ] {
        let mut memory = RouteMemory::new(env.clone());
        let epoch = memory.epoch();
        assert!(memory.record_download(&observation, epoch, &env, now));
        assert!(!memory.sync_proxy(&settings("proxy.example", 8000)));
        assert_eq!(memory.cached_preferred(now), vec![RouteKey::Github]);
        if let Some(proxy) = change {
            assert!(memory.sync_proxy(&proxy));
        } else {
            assert!(memory.sync_environment(NetworkEnvironment {
                network_id: "vpn".into(),
                ..env.clone()
            }));
        }
        assert!(memory.cached_preferred(now).is_empty());
        assert!(memory.sync_environment(env.clone()));
        assert!(!memory.record_download(&observation, epoch, &env, now));
        assert!(memory.cached_preferred(now).is_empty());
        let current = memory.epoch();
        assert!(memory.record_download(&observation, current, &env, now));
        let failed = &observation.failed[0];
        assert!(!memory.record_manual_speed_test_success(failed, epoch, &env));
        assert_eq!(memory.failure_count(failed, now), 1);
        assert!(memory.record_manual_speed_test_success(failed, current, &env));
    }
}

#[test]
fn network_or_proxy_change_invalidates_cache_lifts_cooldown_and_rejects_stale_backfill() {
    let clock = Arc::new(FakeClock::new());
    let env_a = NetworkEnvironment {
        proxy: ProxyFingerprint::Direct,
        system_proxy: None,
        network_id: "net-wifi-a".into(),
    };
    let mut mem = RouteMemory::new(env_a.clone());
    let epoch_a = mem.epoch();
    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };
    let beta_key = RouteKey::Site {
        id: "beta".into(),
        destination: "https://beta.test".into(),
    };

    // Cache alpha and cool down beta (3 failures) under env_a.
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(alpha_key.clone()),
            winner_selected: true,
            evicted: vec![],
            failed: vec![beta_key.clone()],
        },
        epoch_a,
        &env_a,
        clock.now(),
    ));
    for _ in 0..2 {
        assert!(mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: None,
                winner_selected: false,
                evicted: vec![],
                failed: vec![beta_key.clone()],
            },
            epoch_a,
            &env_a,
            clock.now(),
        ));
    }
    assert_eq!(mem.cached_preferred(clock.now()), vec![alpha_key.clone()]);
    assert!(mem.is_cooled_down(&beta_key, clock.now()));

    // Proxy change: Direct -> Manual immediately clears cache & lifts cooldown.
    let manual_net = NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_host: "127.0.0.1".into(),
        proxy_port: 8888,
    };
    assert!(mem.sync_proxy(&manual_net));
    assert!(mem.cached_preferred(clock.now()).is_empty());
    assert!(!mem.is_cooled_down(&beta_key, clock.now()));

    // Switch back to Direct (ABA!): epoch advanced so stale task from epoch_a MUST NOT backfill!
    assert!(mem.sync_proxy(&NetworkSettings {
        proxy_mode: ProxyMode::Direct,
        ..NetworkSettings::default()
    }));
    assert_ne!(mem.epoch(), epoch_a);
    assert!(
        !mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: Some(alpha_key.clone()),
                winner_selected: true,
                evicted: vec![],
                failed: vec![beta_key.clone()],
            },
            epoch_a,
            &env_a,
            clock.now(),
        ),
        "stale download from earlier epoch must not backfill even after ABA proxy switch"
    );
    assert!(mem.cached_preferred(clock.now()).is_empty());
    assert_eq!(mem.failure_count(&beta_key, clock.now()), 0);

    // Network interface change (net-wifi-a -> net-vpn-b) clears cache & cooldown.
    let epoch_now = mem.epoch();
    let env_now = mem.environment().clone();
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(alpha_key.clone()),
            winner_selected: true,
            evicted: vec![],
            failed: vec![],
        },
        epoch_now,
        &env_now,
        clock.now(),
    ));
    let env_b = NetworkEnvironment {
        proxy: ProxyFingerprint::Direct,
        system_proxy: None,
        network_id: "net-vpn-b".into(),
    };
    assert!(mem.sync_environment(env_b));
    assert!(mem.cached_preferred(clock.now()).is_empty());

    // System proxy change under ProxyMode::System also invalidates cache.
    let sys_1 = NetworkEnvironment {
        proxy: ProxyFingerprint::System,
        system_proxy: None,
        network_id: "net-vpn-b".into(),
    };
    assert!(mem.sync_environment(sys_1.clone()));
    let ep_sys = mem.epoch();
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(alpha_key.clone()),
            winner_selected: true,
            evicted: vec![],
            failed: vec![],
        },
        ep_sys,
        &sys_1,
        clock.now(),
    ));
    let sys_2 = NetworkEnvironment {
        proxy: ProxyFingerprint::System,
        system_proxy: Some("https=http://127.0.0.1:7890;http=-".into()),
        network_id: "net-vpn-b".into(),
    };
    assert!(mem.sync_environment(sys_2));
    assert!(mem.cached_preferred(clock.now()).is_empty());
}

#[test]
fn cooldown_threshold_auto_skip_manual_override_24h_expiry_and_all_cooled_official_fallback() {
    let clock = Arc::new(FakeClock::new());
    let mut mem = RouteMemory::new(NetworkEnvironment::default());
    let epoch = mem.epoch();
    let env = mem.environment().clone();
    let one_site = vec![sites()[0].clone()];
    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };

    // 2 consecutive failures -> NOT cooled down yet.
    for expected in 1..COOLDOWN_FAILURE_THRESHOLD {
        assert!(mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: Some(RouteKey::Github),
                winner_selected: false,
                evicted: vec![alpha_key.clone()],
                failed: vec![alpha_key.clone()],
            },
            epoch,
            &env,
            clock.now(),
        ));
        assert_eq!(mem.failure_count(&alpha_key, clock.now()), expected);
        assert!(!mem.is_cooled_down(&alpha_key, clock.now()));
    }

    // 3rd consecutive failure -> cooled down for 24h!
    let t_cooled = clock.now();
    assert!(mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(RouteKey::Github),
            winner_selected: false,
            evicted: vec![alpha_key.clone()],
            failed: vec![alpha_key.clone()],
        },
        epoch,
        &env,
        t_cooled,
    ));
    assert!(mem.is_cooled_down(&alpha_key, t_cooled));

    // At 23h59m59s: Auto skips alpha (ZERO requests to alpha even when GitHub fails!).
    clock.advance(SOURCE_COOLDOWN_TTL - Duration::from_secs(1));
    let plan_auto = DownloadPlan::build(GH_1, &[], &auto_settings(), &one_site);
    let (eff_auto, hints_auto) = mem.prepare_plan(&plan_auto, clock.now());
    assert_eq!(eff_auto.urls(), vec![GH_1.to_string()]);
    assert_eq!(hints_auto.skipped_cooldown.len(), 1);
    assert_eq!(
        hints_auto.skipped_cooldown[0].0.kind,
        DownloadSourceKind::Site { id: "alpha".into() }
    );

    let data = payload(200_000, 20);
    let fetch_skip = MockFetch::new(clock.clone(), move |url, _, _, _| {
        assert_eq!(url, GH_1, "cooled-down alpha must receive ZERO requests in Auto mode");
        Err(ResourceError::Http(503))
    });
    let mut skipped_events = 0usize;
    let dir = TempDir::new().unwrap();
    let (res_skip, _) = r::download_adaptive_with_route(
        &fetch_skip,
        clock.as_ref(),
        dir.path(),
        &spec_for("skip.bin.gz", &data, &eff_auto),
        &eff_auto,
        &hints_auto,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |ev| {
            if matches!(ev, DownloadEvent::SourceSkippedCooldown { .. }) {
                skipped_events += 1;
            }
        },
    );
    assert!(res_skip.is_err());
    assert_eq!(skipped_events, 1);
    assert!(fetch_skip.requests().iter().all(|(u, _)| !u.contains("alpha.test")));

    // Manual Site { id: "alpha" } STILL actively tries alpha while it is cooled down!
    let plan_manual = DownloadPlan::build(
        GH_1,
        &[],
        &DownloadSettings {
            source: DownloadSource::Site { id: "alpha".into() },
            custom_prefix: String::new(),
        },
        &one_site,
    );
    let (eff_manual, hints_manual) = mem.prepare_plan(&plan_manual, clock.now());
    assert!(hints_manual.skipped_cooldown.is_empty());
    assert!(eff_manual.candidates[0].url.starts_with("https://alpha.test/"));

    // At exactly 24h: cooldown expires -> alpha is eligible in Auto again and failure count resets!
    clock.advance(Duration::from_secs(1));
    assert!(!mem.is_cooled_down(&alpha_key, clock.now()));
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 0);
    let (eff_expired, hints_expired) = mem.prepare_plan(&plan_auto, clock.now());
    assert_eq!(eff_expired.candidates.len(), 2);
    assert!(hints_expired.skipped_cooldown.is_empty());

    // If EVERY candidate (both GitHub and alpha) is cooled down, Auto falls back ONLY to Official
    // (GitHub), never contacting the cooled-down third-party alpha!
    for _ in 0..COOLDOWN_FAILURE_THRESHOLD {
        assert!(mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: None,
                winner_selected: false,
                evicted: vec![],
                failed: vec![RouteKey::Github, alpha_key.clone()],
            },
            epoch,
            &env,
            clock.now(),
        ));
    }
    assert!(mem.is_cooled_down(&RouteKey::Github, clock.now()));
    assert!(mem.is_cooled_down(&alpha_key, clock.now()));
    let (eff_all_cooled, hints_all_cooled) = mem.prepare_plan(&plan_auto, clock.now());
    assert_eq!(eff_all_cooled.urls(), vec![GH_1.to_string()]);
    assert_eq!(hints_all_cooled.skipped_cooldown.len(), 1);
}

#[test]
fn success_breaks_streak_and_cancel_losing_probe_local_io_and_invalid_proxy_never_count() {
    let clock = Arc::new(FakeClock::new());
    let mut mem = RouteMemory::new(NetworkEnvironment::default());
    let epoch = mem.epoch();
    let env = mem.environment().clone();
    let one_site = vec![sites()[0].clone()];
    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };

    // 2 failures -> 1 success breaks streak -> 2 more failures -> NOT cooled down!
    for _ in 0..2 {
        mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: None,
                winner_selected: false,
                evicted: vec![],
                failed: vec![alpha_key.clone()],
            },
            epoch,
            &env,
            clock.now(),
        );
    }
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);
    mem.record_download(
        &RouteObservation {
            adaptive: true,
            winner: Some(alpha_key.clone()),
            winner_selected: false,
            evicted: vec![],
            failed: vec![],
        },
        epoch,
        &env,
        clock.now(),
    );
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 0);
    for _ in 0..2 {
        mem.record_download(
            &RouteObservation {
                adaptive: true,
                winner: None,
                winner_selected: false,
                evicted: vec![],
                failed: vec![alpha_key.clone()],
            },
            epoch,
            &env,
            clock.now(),
        );
    }
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);
    assert!(!mem.is_cooled_down(&alpha_key, clock.now()));

    // 1. Losing probe (alpha succeeds probe at only +20% faster than slow GitHub -> loses probe):
    //    must NOT increment alpha's failure count!
    let data = payload(3_000_000, 30);
    let plan = DownloadPlan::build(GH_1, &[], &auto_settings(), &one_site);
    let (eff, hints) = mem.prepare_plan(&plan, clock.now());
    let d_c = data.clone();
    let alpha_probe_done = Arc::new(AtomicBool::new(false));
    let probe_done_c = alpha_probe_done.clone();
    let fetch_lose = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url == GH_1 {
            // 500 KB/s sustained for 5s -> triggers alpha probe while 500 KB are still to come.
            // GitHub holds them until the probe has its sample, so the transfer cannot finish
            // (and cancel the probe) before alpha is measured.
            let mut steps: Vec<BodyStep> = (0..5)
                .map(|_| BodyStep::Data {
                    delay: Duration::from_secs(1),
                    bytes: 500_000,
                })
                .collect();
            steps.push(BodyStep::WaitFor(probe_done_c.clone()));
            return Ok(slice_response(&d_c, range, Box::new(ScriptedBody::scripted(d_c.clone(), steps, clock.clone()))));
        }
        // alpha answers 256 KiB probe in ~436 ms -> ~600 KB/s (+20%, < +50% margin -> loses!).
        let slice = slice_bytes(&d_c, range);
        let len = slice.len();
        let steps = vec![BodyStep::Data {
            delay: Duration::from_millis(440),
            bytes: len,
        }];
        let body = DropSignal {
            inner: ScriptedBody::scripted(slice, steps, clock.clone()),
            done: probe_done_c.clone(),
        };
        Ok(slice_response(&d_c, range, Box::new(body)))
    });
    let dir = TempDir::new().unwrap();
    let (res, obs) = r::download_adaptive_with_route(
        &fetch_lose,
        clock.as_ref(),
        dir.path(),
        &spec_for("lose_probe.bin.gz", &data, &eff),
        &eff,
        &hints,
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(res.is_ok());
    assert!(fetch_lose.requests().iter().any(|(u, _)| u.contains("alpha.test")));
    assert!(!obs.failed.contains(&alpha_key), "losing probe must never count as failure");
    mem.record_download(&obs, epoch, &env, clock.now());
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);

    // 2. User cancellation on alpha must NOT increment failure count!
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    let manual_alpha = DownloadPlan::build(
        GH_1,
        &[],
        &DownloadSettings {
            source: DownloadSource::Site { id: "alpha".into() },
            custom_prefix: String::new(),
        },
        &one_site,
    );
    let fetch_cancel = MockFetch::new(clock.clone(), move |_, _, _, _| {
        cancel_c.store(true, Ordering::Release);
        Err(ResourceError::Cancelled)
    });
    let dir_cancel = TempDir::new().unwrap();
    let (res_cancel, obs_cancel) = r::download_adaptive_with_route(
        &fetch_cancel,
        clock.as_ref(),
        dir_cancel.path(),
        &spec_for("cancel.bin.gz", &data, &manual_alpha),
        &manual_alpha,
        &r::RoutePlanHints::default(),
        &fast_policy(),
        &cancel,
        |_| {},
        |_| {},
    );
    assert!(matches!(res_cancel, Err(ResourceError::Cancelled)));
    assert!(obs_cancel.failed.is_empty());
    mem.record_download(&obs_cancel, epoch, &env, clock.now());
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);

    // 3. InvalidProxy must NOT increment failure count!
    let fetch_proxy = MockFetch::new(clock.clone(), move |_, _, _, _| {
        Err(ResourceError::InvalidProxy("bad proxy".into()))
    });
    let dir_proxy = TempDir::new().unwrap();
    let (res_proxy, obs_proxy) = r::download_adaptive_with_route(
        &fetch_proxy,
        clock.as_ref(),
        dir_proxy.path(),
        &spec_for("proxy.bin.gz", &data, &manual_alpha),
        &manual_alpha,
        &r::RoutePlanHints::default(),
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(matches!(res_proxy, Err(ResourceError::InvalidProxy(_))));
    assert!(obs_proxy.failed.is_empty());
    mem.record_download(&obs_proxy, epoch, &env, clock.now());
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);

    // 4. Local Io write error (`.part` path is a directory) must NOT increment failure count!
    let dir_io = TempDir::new().unwrap();
    fs::create_dir(dir_io.path().join("iofail.bin.gz.part")).unwrap();
    let small = payload(64 * 1024, 31);
    let s_c = small.clone();
    let fetch_io = MockFetch::new(clock.clone(), move |_, range, clock, _| {
        Ok(slice_response(&s_c, range, Box::new(ScriptedBody::fast(slice_bytes(&s_c, range), clock.clone()))))
    });
    let (res_io, obs_io) = r::download_adaptive_with_route(
        &fetch_io,
        clock.as_ref(),
        dir_io.path(),
        &spec_for("iofail.bin.gz", &small, &manual_alpha),
        &manual_alpha,
        &r::RoutePlanHints::default(),
        &fast_policy(),
        &AtomicBool::new(false),
        |_| {},
        |_| {},
    );
    assert!(matches!(res_io, Err(ResourceError::Io(_))));
    assert!(obs_io.failed.is_empty());
    mem.record_download(&obs_io, epoch, &env, clock.now());
    assert_eq!(mem.failure_count(&alpha_key, clock.now()), 2);
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> io::Result<Box<dyn EngineIo>> {
        Err(io::Error::other("unused"))
    }
}
struct EmptyProbe;
impl r::Probe for EmptyProbe {
    fn run(&self, _: &str, _: &[String], _: Duration) -> io::Result<r::ProbeOutput> {
        Err(io::Error::new(io::ErrorKind::NotFound, "unused"))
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
    fn logical_cpus(&self) -> Option<u32> {
        Some(4)
    }
    fn cpu_avx2_fma(&self) -> Option<bool> {
        Some(true)
    }
}

#[test]
fn workbench_reuses_route_clears_on_proxy_lifts_cooldown_via_manual_speed_test_and_keeps_manifest_check() {
    let dir = TempDir::new().unwrap();
    let storage = Storage::in_dirs(&dir.path().join("cfg"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage, Some("en-US"), Box::new(NoopLauncher), vec![]);
    let clock = Arc::new(FakeClock::new());
    wb.set_route_clock(clock.clone());
    let one_site = vec![sites()[0].clone()];
    wb.set_download_sites(one_site.clone());

    let alpha_key = RouteKey::Site {
        id: "alpha".into(),
        destination: "https://alpha.test".into(),
    };

    // Build custom catalog with small deterministic b10 weights for fast Workbench end-to-end runs.
    let m1_bytes = payload(128 * 1024, 41);
    let m2_bytes = payload(128 * 1024, 42);
    let mut base_cat = r::Catalog::embedded().unwrap();
    {
        let m1 = base_cat.models.get_mut("b10-lightweight").unwrap();
        m1.size_bytes = m1_bytes.len() as u64;
        m1.sha256 = sha256_hex(&m1_bytes);
        let m2 = base_cat.models.get_mut("b10-balanced").unwrap();
        m2.size_bytes = m2_bytes.len() as u64;
        m2.sha256 = sha256_hex(&m2_bytes);
    }

    // 1. Download b10-lightweight: GitHub fails 503 -> switches to alpha -> succeeds -> alpha cached!
    let mut job1 = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Model {
                model: "b10-lightweight".into(),
            },
        })
        .unwrap();
    job1.catalog = base_cat.clone();
    let m1_c = m1_bytes.clone();
    let fetch1 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url.starts_with("https://github.com/") {
            return Err(ResourceError::Http(503));
        }
        Ok(slice_response(&m1_c, range, Box::new(ScriptedBody::fast(slice_bytes(&m1_c, range), clock.clone()))))
    });
    let run1 = run_resource_job_adaptive(&job1, &fetch1, clock.as_ref(), &fast_policy(), &EmptyProbe, |_, _| {});
    assert!(run1.result.is_ok());
    assert!(wb.complete_resource_task(job1.id, run1));
    assert_eq!(wb.route_memory().cached_preferred(clock.now()), vec![alpha_key.clone()]);

    // 2. Download b10-balanced under same network & proxy -> starts DIRECTLY from alpha (ZERO GitHub requests)!
    let mut job2 = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::Model {
                model: "b10-balanced".into(),
            },
        })
        .unwrap();
    job2.catalog = base_cat.clone();
    let m2_c = m2_bytes.clone();
    let fetch2 = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        assert!(url.starts_with("https://alpha.test/"), "second download must reuse cached alpha, got {url}");
        Ok(slice_response(&m2_c, range, Box::new(ScriptedBody::fast(slice_bytes(&m2_c, range), clock.clone()))))
    });
    let run2 = run_resource_job_adaptive(&job2, &fetch2, clock.as_ref(), &fast_policy(), &EmptyProbe, |_, _| {});
    assert!(run2.result.is_ok());
    assert!(run2.events.iter().any(|e| e.contains("route cache reused")));
    assert_eq!(fetch2.requests().len(), 1);
    assert!(wb.complete_resource_task(job2.id, run2));

    // 3. Manifest check MUST NOT be replaced or bypassed by cached route `alpha`:
    //    `update::discover` still queries official GitHub manifest sources first!
    let check = ManifestCheck {
        installed: InstalledApp {
            version: semver::Version::new(0, 1, 0),
            os: "linux".into(),
            arch: "x86_64".into(),
            form: InstallForm::AppImage,
            signing_configured: true,
        },
        channel: UpdateChannel::Stable,
        route: r::DownloadRoute::Official,
        fallback: vec!["https://alpha.test/".into()],
        mirror: None,
        accepted: AcceptedReleases::default(),
    };
    let manifest_reqs = Arc::new(Mutex::new(Vec::<String>::new()));
    let mr_c = manifest_reqs.clone();
    let manifest_fetch = MockFetch::new(clock.clone(), move |url, _, _, _| {
        mr_c.lock().unwrap().push(url.to_string());
        Err(ResourceError::Http(404))
    });
    let keypair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let pubkey = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        keypair.pk.to_box().unwrap().into_string(),
    );
    let _ = update::discover(&check, &pubkey, Duration::from_millis(50), &manifest_fetch);
    let seen = manifest_reqs.lock().unwrap().clone();
    assert!(
        seen.iter().any(|u| u.starts_with("https://github.com/")),
        "update manifest check must still query official GitHub manifests regardless of route cache: {seen:?}"
    );

    // 4. Changing proxy settings clears the route cache so next download re-selects from GitHub!
    let res = wb
        .set_resource_proxy(NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_host: "127.0.0.1".into(),
            proxy_port: 9090,
        })
        .unwrap();
    assert_eq!(res, ResourceResult::Done);
    assert!(wb.route_memory().cached_preferred(clock.now()).is_empty());

    // 5. Cool down alpha with 3 consecutive failures via Workbench, prove Auto skips alpha,
    //    then lift cooldown via manual speed test success!
    let fail_count = Arc::new(AtomicUsize::new(0));
    for _ in 0..COOLDOWN_FAILURE_THRESHOLD {
        let mut job = wb
            .begin_resource_task(ResourceCommand::Download {
                item: ResourceItem::QuickModel,
            })
            .unwrap();
        job.catalog = base_cat.clone();
        let fc = fail_count.clone();
        let fetch = MockFetch::new(clock.clone(), move |url, _, _, _| {
            if url.starts_with("https://alpha.test/") {
                fc.fetch_add(1, Ordering::SeqCst);
            }
            Err(ResourceError::Http(502))
        });
        let run = run_resource_job_adaptive(&job, &fetch, clock.as_ref(), &fast_policy(), &EmptyProbe, |_, _| {});
        assert!(run.result.is_err());
        assert!(wb.complete_resource_task(job.id, run));
    }
    assert_eq!(fail_count.load(Ordering::SeqCst), 3);
    assert!(wb.route_memory().is_cooled_down(&alpha_key, clock.now()));

    // Next Auto download skips cooled-down alpha (zero requests to alpha).
    let mut job_skipped = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::QuickModel,
        })
        .unwrap();
    job_skipped.catalog = base_cat.clone();
    let fetch_skip = MockFetch::new(clock.clone(), move |url, _, _, _| {
        assert!(!url.contains("alpha.test"), "cooled-down alpha must be skipped in Auto");
        Err(ResourceError::Http(503))
    });
    let run_skip = run_resource_job_adaptive(&job_skipped, &fetch_skip, clock.as_ref(), &fast_policy(), &EmptyProbe, |_, _| {});
    assert!(run_skip.events.iter().any(|e| e.contains("skipped cooled-down source")));
    assert!(wb.complete_resource_task(job_skipped.id, run_skip));

    // Manual speed test failure must NOT count or change cooldown; manual speed test SUCCESS lifts it!
    let st_job = wb.start_download_speed_test(auto_settings()).unwrap();
    let alpha_idx = st_job
        .candidates
        .iter()
        .position(|c| c.destination == "https://alpha.test")
        .unwrap();
    let mut failed_entry = st_job.candidates[alpha_idx].pending_entry();
    failed_entry.status = SpeedTestEntryStatus::Failed;
    failed_entry.failure = Some(r::SpeedTestFailure::Http { status: 500 });
    assert!(wb.update_download_speed_test(st_job.id, alpha_idx, failed_entry, Some("HTTP 500")));
    assert!(wb.route_memory().is_cooled_down(&alpha_key, clock.now()));
    assert!(wb.complete_download_speed_test(st_job.id, None));

    // Start another speed test where alpha succeeds -> lifts cooldown immediately!
    let st_job2 = wb.start_download_speed_test(auto_settings()).unwrap();
    let mut ok_entry = st_job2.candidates[alpha_idx].pending_entry();
    ok_entry.status = SpeedTestEntryStatus::Done;
    ok_entry.ttfb_ms = Some(40);
    ok_entry.bytes_per_sec = Some(5_000_000);
    ok_entry.bytes_read = r::MANUAL_PROBE_BYTES;
    assert!(wb.update_download_speed_test(st_job2.id, alpha_idx, ok_entry, None));
    assert!(wb.complete_download_speed_test(st_job2.id, None));
    assert!(
        !wb.route_memory().is_cooled_down(&alpha_key, clock.now()),
        "manual speed test success must lift cooldown"
    );
    assert_eq!(wb.route_memory().failure_count(&alpha_key, clock.now()), 0);

    // Next Auto download can use alpha again!
    let mut job_recovered = wb
        .begin_resource_task(ResourceCommand::Download {
            item: ResourceItem::QuickModel,
        })
        .unwrap();
    job_recovered.catalog = base_cat.clone();
    let m1_c2 = m1_bytes.clone();
    let fetch_rec = MockFetch::new(clock.clone(), move |url, range, clock, _| {
        if url.starts_with("https://github.com/") {
            return Err(ResourceError::Http(503));
        }
        Ok(slice_response(&m1_c2, range, Box::new(ScriptedBody::fast(slice_bytes(&m1_c2, range), clock.clone()))))
    });
    let run_rec = run_resource_job_adaptive(&job_recovered, &fetch_rec, clock.as_ref(), &fast_policy(), &EmptyProbe, |_, _| {});
    assert!(run_rec.result.is_ok(), "recovered alpha should deliver download");
    assert!(fetch_rec.requests().iter().any(|(u, _)| u.starts_with("https://alpha.test/")));
    assert!(wb.complete_resource_task(job_recovered.id, run_rec));
}

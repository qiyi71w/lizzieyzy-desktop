//! Core tests for manual download speed test (Ticket 05): bounded Release-file probes,
//! controlled-clock TTFB & throughput math, login/error page & abnormal-range rejection,
//! mode-limit enforcement, and workbench cancel/retest isolation.
use lizzie_core::{
    api::{ResourceCommand, ResourceItem, ResourceResult},
    engine::{
        gtp::LaunchSpec,
        runtime::{EngineIo, InstanceId, Launcher},
    },
    resources::{
        self as r, Catalog, ContentRange, DownloadSite, Fetch, FetchResponse, ProbeClock, ProbeOutcomeError,
        ProbeTarget, ResourceResult as RResult, SpeedTestEntryStatus, SpeedTestFailure, SpeedTestTarget,
        MANUAL_PROBE_BYTES,
    },
    settings::{DownloadSettings, DownloadSource, NetworkSettings, ProxyMode, Storage},
    workbench::Workbench,
};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

/// Controlled monotonic clock advancing in microseconds on demand.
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

/// A body reader that tracks exact bytes read and advances `clock` by `per_chunk` on each read.
struct PacedBody {
    data: Vec<u8>,
    pos: usize,
    chunk_limit: usize,
    clock: Arc<FakeClock>,
    first_delay: Duration,
    per_chunk: Duration,
    first_done: bool,
    bytes_read: Arc<AtomicU64>,
    fail_after: Option<(usize, io::ErrorKind)>,
}
impl Read for PacedBody {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some((limit, kind)) = self.fail_after {
            if self.pos >= limit {
                return Err(io::Error::new(kind, "injected read error"));
            }
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        if !self.first_done {
            self.first_done = true;
            self.clock.advance(self.first_delay);
        } else {
            self.clock.advance(self.per_chunk);
        }
        let n = buf.len().min(self.chunk_limit).min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        self.bytes_read.fetch_add(n as u64, Ordering::SeqCst);
        Ok(n)
    }
}

fn gzip_blob(len: usize) -> Vec<u8> {
    let mut data = vec![0x5au8; len];
    if len >= 2 {
        data[0] = 0x1f;
        data[1] = 0x8b;
    }
    data
}

fn test_target(size: u64) -> ProbeTarget {
    ProbeTarget {
        url: "https://github.com/lightvector/KataGo/releases/download/v1.17.1/b10c384h6nbttflrs.bin.gz".into(),
        file_name: "b10c384h6nbttflrs.bin.gz".into(),
        expected_size: Some(size),
        expected_magic: Some(&[0x1f, 0x8b]),
    }
}

struct RecordedRequest {
    url: String,
    range: Option<(u64, Option<u64>)>,
}

struct MockFetch {
    clock: Arc<FakeClock>,
    requests: Mutex<Vec<RecordedRequest>>,
    handler: Box<dyn Fn(&str, Option<(u64, Option<u64>)>, &Arc<FakeClock>) -> RResult<FetchResponse> + Send + Sync>,
}
impl MockFetch {
    fn new(
        clock: Arc<FakeClock>,
        handler: impl Fn(&str, Option<(u64, Option<u64>)>, &Arc<FakeClock>) -> RResult<FetchResponse> + Send + Sync + 'static,
    ) -> Self {
        Self {
            clock,
            requests: Mutex::new(Vec::new()),
            handler: Box::new(handler),
        }
    }
    fn requests(&self) -> Vec<(String, Option<(u64, Option<u64>)>)> {
        self.requests.lock().unwrap().iter().map(|r| (r.url.clone(), r.range)).collect()
    }
}
impl Fetch for MockFetch {
    fn get(&self, url: &str, start: Option<u64>) -> RResult<FetchResponse> {
        let range = start.map(|s| (s, None));
        self.requests.lock().unwrap().push(RecordedRequest {
            url: url.into(),
            range,
        });
        (self.handler)(url, range, &self.clock)
    }
    fn get_range(&self, url: &str, start: u64, end_inclusive: u64) -> RResult<FetchResponse> {
        let range = Some((start, Some(end_inclusive)));
        self.requests.lock().unwrap().push(RecordedRequest {
            url: url.into(),
            range,
        });
        (self.handler)(url, range, &self.clock)
    }
}

#[test]
fn bounded_range_probe_measures_ttfb_and_transfer_speed_not_ping() {
    let total = 38_245_488u64;
    let target = test_target(total);
    let clock = Arc::new(FakeClock::new());
    let read_counter = Arc::new(AtomicU64::new(0));
    let counter_clone = read_counter.clone();

    let fetch = MockFetch::new(clock.clone(), move |_url, range, clock| {
        assert_eq!(range, Some((0, Some(MANUAL_PROBE_BYTES - 1))));
        // Simulate 120 ms for TLS/request/headers, then 30 ms to first payload byte,
        // and 64 chunks of 16 KiB taking 1_000 ms total transfer after headers.
        clock.advance(Duration::from_millis(120));
        let body = PacedBody {
            data: gzip_blob(MANUAL_PROBE_BYTES as usize),
            pos: 0,
            chunk_limit: 16 * 1024,
            clock: clock.clone(),
            first_delay: Duration::from_millis(30),
            // 63 remaining chunks * ~15.3968 ms? Use exact total: 1000ms = 30ms + 63 * X -> use 64 chunks * 15ms + 40ms first = 985ms.
            // Better: chunk_limit 64 KiB (16 chunks): first_delay 250ms, 15 * 50ms = 750ms -> total after headers = 1000ms!
            per_chunk: Duration::from_millis(50),
            first_done: false,
            bytes_read: counter_clone.clone(),
            fail_after: None,
        };
        let mut body = body;
        body.chunk_limit = 64 * 1024;
        body.first_delay = Duration::from_millis(250);
        // 16 chunks of 64 KiB = 1 MiB. Wait: probe_url reads in 16 KiB slices!
        // With 16 KiB slices: 64 reads total -> first_delay 37ms + 63 * 15ms = 982ms; or first_delay 55ms + 63 * 15ms = 1000ms!
        body.chunk_limit = 16 * 1024;
        body.first_delay = Duration::from_millis(55);
        body.per_chunk = Duration::from_millis(15);
        Ok(FetchResponse {
            status: 206,
            total_length: Some(total),
            content_type: Some("application/octet-stream".into()),
            content_range: Some(ContentRange {
                start: 0,
                end: MANUAL_PROBE_BYTES - 1,
                total,
            }),
            body: Box::new(body),
        })
    });

    let cancel = AtomicBool::new(false);
    let sample = r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel)
        .expect("valid bounded probe");

    // TTFB = 120ms (headers) + 55ms (first payload byte) = 175ms.
    assert_eq!(sample.ttfb_ms, 175);
    // Transfer after headers = 55ms + 63*15ms = 1000ms -> exact 1 MiB/s.
    assert_eq!(sample.bytes_per_sec, MANUAL_PROBE_BYTES);
    assert_eq!(sample.bytes_read, MANUAL_PROBE_BYTES);
    assert_eq!(read_counter.load(Ordering::SeqCst), MANUAL_PROBE_BYTES);
}

#[test]
fn ignored_range_200_stops_reading_at_one_mib() {
    let total = 4 * 1024 * 1024u64;
    let target = test_target(total);
    let clock = Arc::new(FakeClock::new());
    let read_counter = Arc::new(AtomicU64::new(0));
    let counter_clone = read_counter.clone();

    let fetch = MockFetch::new(clock.clone(), move |_url, range, clock| {
        assert_eq!(range, Some((0, Some(MANUAL_PROBE_BYTES - 1))));
        clock.advance(Duration::from_millis(40));
        Ok(FetchResponse {
            status: 200,
            total_length: Some(total),
            content_type: Some("application/octet-stream".into()),
            content_range: None,
            body: Box::new(PacedBody {
                data: gzip_blob(total as usize),
                pos: 0,
                chunk_limit: 16 * 1024,
                clock: clock.clone(),
                first_delay: Duration::from_millis(10),
                per_chunk: Duration::from_millis(10),
                first_done: false,
                bytes_read: counter_clone.clone(),
                fail_after: None,
            }),
        })
    });

    let cancel = AtomicBool::new(false);
    let sample = r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel)
        .expect("200 OK stops at 1 MiB");
    assert_eq!(sample.bytes_read, MANUAL_PROBE_BYTES);
    assert_eq!(
        read_counter.load(Ordering::SeqCst),
        MANUAL_PROBE_BYTES,
        "must stop reading at 1 MiB even when server sends 4 MiB 200 OK"
    );
}

#[test]
fn rejects_login_pages_error_pages_http_errors_and_abnormal_ranges() {
    let total = 38_245_488u64;
    let target = test_target(total);
    let cancel = AtomicBool::new(false);

    // 1. HTML login page with 200 OK
    let clock = Arc::new(FakeClock::new());
    let fetch = MockFetch::new(clock.clone(), move |_, _, _| {
        Ok(FetchResponse {
            status: 200,
            total_length: Some(total),
            content_type: Some("text/html; charset=utf-8".into()),
            content_range: None,
            body: Box::new(io::Cursor::new(b"<html><body>Sign in</body></html>".to_vec())),
        })
    });
    assert!(matches!(
        r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
        Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::UnexpectedContent, .. })
    ));

    // 2. Login page pretending to be application/octet-stream (without Content-Length)
    let fetch = MockFetch::new(clock.clone(), |_, _, _| {
        let mut page = b"<!DOCTYPE html><html><body>Login required</body></html>".to_vec();
        page.resize(MANUAL_PROBE_BYTES as usize, b' ');
        Ok(FetchResponse {
            status: 200,
            total_length: None,
            content_type: Some("application/octet-stream".into()),
            content_range: None,
            body: Box::new(io::Cursor::new(page)),
        })
    });
    assert!(matches!(
        r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
        Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::UnexpectedContent, .. })
    ));

    // 3. JSON error page with 200 OK
    let fetch = MockFetch::new(clock.clone(), |_, _, _| {
        Ok(FetchResponse {
            status: 200,
            total_length: Some(32),
            content_type: Some("application/json".into()),
            content_range: None,
            body: Box::new(io::Cursor::new(br#"{"error":"rate limited"}"#.to_vec())),
        })
    });
    assert!(matches!(
        r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
        Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::UnexpectedContent, .. })
    ));

    // 4. Wrong Content-Length on 200 OK even with gzip magic
    let fetch = MockFetch::new(clock.clone(), |_, _, _| {
        Ok(FetchResponse {
            status: 200,
            total_length: Some(2048),
            content_type: Some("application/octet-stream".into()),
            content_range: None,
            body: Box::new(io::Cursor::new(gzip_blob(2048))),
        })
    });
    assert!(matches!(
        r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
        Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::UnexpectedContent, .. })
    ));

    // 5. HTTP 403 / 502 error
    for status in [403u16, 404, 502] {
        let fetch = MockFetch::new(clock.clone(), move |_, _, _| {
            Ok(FetchResponse {
                status,
                total_length: Some(0),
                content_type: Some("text/plain".into()),
                content_range: None,
                body: Box::new(io::Cursor::new(Vec::new())),
            })
        });
        assert!(matches!(
            r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
            Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::Http { status: s }, .. }) if s == status
        ));
    }

    // 6. Abnormal 206 Content-Range: missing, wrong start, truncated end, oversized end, wrong total
    let abnormal_ranges = [
        None,
        Some(ContentRange { start: 100, end: MANUAL_PROBE_BYTES - 1, total }),
        Some(ContentRange { start: 0, end: 511, total }),
        Some(ContentRange { start: 0, end: MANUAL_PROBE_BYTES + 100, total }),
        Some(ContentRange { start: 0, end: MANUAL_PROBE_BYTES - 1, total: total - 1 }),
    ];
    for cr in abnormal_ranges {
        let fetch = MockFetch::new(clock.clone(), move |_, _, _| {
            Ok(FetchResponse {
                status: 206,
                total_length: cr.map(|c| c.total),
                content_type: Some("application/octet-stream".into()),
                content_range: cr,
                body: Box::new(io::Cursor::new(gzip_blob(MANUAL_PROBE_BYTES as usize))),
            })
        });
        assert!(
            matches!(
                r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
                Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::InvalidRange, .. })
            ),
            "expected InvalidRange for {cr:?}"
        );
    }

    // 7. Truncated stream (promises 1 MiB, drops after 64 KiB)
    let fetch = MockFetch::new(clock.clone(), move |_, _, _| {
        Ok(FetchResponse {
            status: 206,
            total_length: Some(total),
            content_type: Some("application/octet-stream".into()),
            content_range: Some(ContentRange {
                start: 0,
                end: MANUAL_PROBE_BYTES - 1,
                total,
            }),
            body: Box::new(io::Cursor::new(gzip_blob(64 * 1024))),
        })
    });
    assert!(matches!(
        r::probe_url(&fetch, clock.as_ref(), &target.url, &target, 0, MANUAL_PROBE_BYTES, &cancel),
        Err(ProbeOutcomeError::Failed { failure: SpeedTestFailure::Interrupted, .. })
    ));
}

#[test]
fn mode_limits_and_candidate_validation_prevent_unauthorized_requests() {
    let catalog = Catalog::embedded().unwrap();
    let target = catalog.speed_test_target().unwrap();
    assert!(target.url.starts_with("https://github.com/"));
    assert!(target.url.contains("/releases/download/"));
    let sites = vec![
        DownloadSite { id: "alpha".into(), name: "Alpha".into(), prefix: "https://alpha.test/".into() },
        DownloadSite { id: "beta".into(), name: "Beta".into(), prefix: "https://beta.test/".into() },
    ];

    // GithubOnly: ONLY GitHub even when sites and custom prefix exist.
    let gh = r::speed_test_candidates(
        &DownloadSettings {
            source: DownloadSource::GithubOnly,
            custom_prefix: "https://custom.test/".into(),
        },
        &sites,
        &target,
    )
    .unwrap();
    assert_eq!(gh.len(), 1);
    assert_eq!(gh[0].target, SpeedTestTarget::Github);
    assert_eq!(gh[0].url, target.url);

    // Auto: GitHub + admitted sites, NEVER custom_prefix.
    let auto = r::speed_test_candidates(
        &DownloadSettings {
            source: DownloadSource::Auto,
            custom_prefix: "https://custom.test/".into(),
        },
        &sites,
        &target,
    )
    .unwrap();
    assert_eq!(auto.len(), 3);
    assert_eq!(auto[0].target, SpeedTestTarget::Github);
    assert_eq!(auto[1].target, SpeedTestTarget::Site { id: "alpha".into() });
    assert_eq!(auto[2].target, SpeedTestTarget::Site { id: "beta".into() });
    assert!(auto.iter().all(|c| !c.url.contains("custom.test")));

    // Site: chosen site + GitHub only, NEVER other sites or custom_prefix.
    let site = r::speed_test_candidates(
        &DownloadSettings {
            source: DownloadSource::Site { id: "beta".into() },
            custom_prefix: "https://custom.test/".into(),
        },
        &sites,
        &target,
    )
    .unwrap();
    assert_eq!(site.len(), 2);
    assert_eq!(site[0].target, SpeedTestTarget::Site { id: "beta".into() });
    assert_eq!(site[1].target, SpeedTestTarget::Github);
    assert!(site.iter().all(|c| !c.url.contains("alpha.test") && !c.url.contains("custom.test")));

    // Unknown site refused.
    assert_eq!(
        r::speed_test_candidates(
            &DownloadSettings { source: DownloadSource::Site { id: "gone".into() }, custom_prefix: String::new() },
            &sites,
            &target,
        ),
        Err("Network.downloadSiteUnavailable")
    );

    // Custom: validated custom prefix + GitHub only, NEVER built-in sites.
    let custom = r::speed_test_candidates(
        &DownloadSettings {
            source: DownloadSource::Custom,
            custom_prefix: "https://custom.test/gh".into(),
        },
        &sites,
        &target,
    )
    .unwrap();
    assert_eq!(custom.len(), 2);
    assert_eq!(custom[0].target, SpeedTestTarget::Custom);
    assert_eq!(custom[0].url, format!("https://custom.test/gh/{}", target.url));
    assert_eq!(custom[1].target, SpeedTestTarget::Github);
    assert!(custom.iter().all(|c| !c.url.contains("alpha.test") && !c.url.contains("beta.test")));

    // Invalid or empty custom prefix refused (http, credentials, empty).
    for bad in ["", "http://custom.test/", "https://user:pass@custom.test/", "https://custom.test/?q=1"] {
        assert_eq!(
            r::speed_test_candidates(
                &DownloadSettings { source: DownloadSource::Custom, custom_prefix: bad.into() },
                &sites,
                &target,
            ),
            Err("Network.githubAcceleratorInvalid"),
            "expected refusal for {bad:?}"
        );
    }
}

struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> io::Result<Box<dyn EngineIo>> {
        Err(io::Error::other("unused in speed test"))
    }
}

#[test]
fn workbench_speed_test_does_not_save_write_disk_pollute_download_or_let_stale_runs_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage.clone(), None, Box::new(NoLaunch), vec![dir.path().into()]);
    wb.set_download_sites(vec![
        DownloadSite { id: "alpha".into(), name: "Alpha".into(), prefix: "https://alpha.test/".into() },
        DownloadSite { id: "beta".into(), name: "Beta".into(), prefix: "https://beta.test/".into() },
    ]);

    // Saved setting is GithubOnly; also start an active resource download task to prove independence.
    let expected = wb.config().download.clone();
    assert_eq!(
        wb.set_download_source(
            DownloadSettings { source: DownloadSource::GithubOnly, custom_prefix: String::new() },
            &expected
        )
        .unwrap(),
        ResourceResult::Done
    );
    let dl_job = wb
        .begin_resource_task(ResourceCommand::Download { item: ResourceItem::QuickModel })
        .expect("download task starts");
    assert!(wb.resource_progress(dl_job.id, "downloading", 123_456, Some(38_245_488)));

    // Starting a speed test with Auto draft while download runs: allowed, does not save Auto, does not touch download progress.
    let job1 = wb
        .start_download_speed_test(DownloadSettings {
            source: DownloadSource::Auto,
            custom_prefix: String::new(),
        })
        .expect("speed test starts beside active download");
    assert_eq!(wb.config().download.source, DownloadSource::GithubOnly, "speed test never auto-saves");
    let snap = wb.resource_snapshot();
    assert_eq!(snap.task.as_ref().map(|t| t.bytes), Some(123_456), "download progress untouched");
    assert_eq!(snap.speed_test.as_ref().unwrap().run, job1.id);
    assert_eq!(snap.speed_test.as_ref().unwrap().entries.len(), 3);

    // Run 1 reports first source done, then user cancels Run 1.
    let mut e0 = job1.candidates[0].pending_entry();
    e0.status = SpeedTestEntryStatus::Done;
    e0.ttfb_ms = Some(50);
    e0.bytes_per_sec = Some(2_000_000);
    e0.bytes_read = MANUAL_PROBE_BYTES;
    assert!(wb.update_download_speed_test(job1.id, 0, e0.clone(), None));

    assert_eq!(wb.cancel_download_speed_test(job1.id), ResourceResult::Cancelled);
    assert!(job1.cancel.load(Ordering::Acquire));

    // A late non-cancelled update from cancelled Run 1 MUST be rejected!
    let mut late = job1.candidates[1].pending_entry();
    late.status = SpeedTestEntryStatus::Done;
    late.ttfb_ms = Some(999);
    late.bytes_per_sec = Some(111);
    assert!(!wb.update_download_speed_test(job1.id, 1, late.clone(), None));

    // Start Run 2 (retest with GithubOnly) BEFORE Run 1 calls complete: Run 1 completion must be ignored!
    let job2 = wb
        .start_download_speed_test(DownloadSettings {
            source: DownloadSource::GithubOnly,
            custom_prefix: String::new(),
        })
        .expect("retest starts new run");
    assert_ne!(job2.id, job1.id);
    assert!(!wb.complete_download_speed_test(job1.id, None), "stale run completion ignored");
    assert!(!wb.update_download_speed_test(job1.id, 0, e0, None), "stale run update ignored");

    // Run 2 executes against a mock fetch: prove GithubOnly makes zero third-party requests.
    let clock = Arc::new(FakeClock::new());
    let total = job2.target.expected_size.unwrap();
    let fetch = MockFetch::new(clock.clone(), move |_, _, clock| {
        clock.advance(Duration::from_millis(25));
        Ok(FetchResponse {
            status: 206,
            total_length: Some(total),
            content_type: Some("application/octet-stream".into()),
            content_range: Some(ContentRange {
                start: 0,
                end: MANUAL_PROBE_BYTES - 1,
                total,
            }),
            body: Box::new(PacedBody {
                data: gzip_blob(MANUAL_PROBE_BYTES as usize),
                pos: 0,
                chunk_limit: 16 * 1024,
                clock: clock.clone(),
                first_delay: Duration::from_millis(5),
                per_chunk: Duration::from_millis(5),
                first_done: false,
                bytes_read: Arc::new(AtomicU64::new(0)),
                fail_after: None,
            }),
        })
    });
    r::run_speed_test(&job2.candidates, &job2.target, job2.max_bytes, &fetch, clock.as_ref(), &job2.cancel, |i, entry, detail| {
        assert!(wb.update_download_speed_test(job2.id, i, entry, detail.as_deref()));
    });
    assert!(wb.complete_download_speed_test(job2.id, None));

    assert_eq!(
        fetch.requests(),
        vec![(job2.target.url.clone(), Some((0, Some(MANUAL_PROBE_BYTES - 1))))]
    );
    let snap = wb.resource_snapshot();
    let st = snap.speed_test.as_ref().unwrap();
    assert_eq!(st.run, job2.id);
    assert!(!st.running);
    assert_eq!(st.entries.len(), 1);
    assert_eq!(st.entries[0].status, SpeedTestEntryStatus::Done);
    assert!(st.entries[0].bytes_per_sec.unwrap() > 0);
    // Download progress still untouched, and no files were written into resources/downloads or quick-analysis-models.
    assert_eq!(snap.task.as_ref().map(|t| t.bytes), Some(123_456));
    assert!(!storage.resources_dir.join("downloads").exists());
    assert!(!storage.resources_dir.join("quick-analysis-models").exists());
    // Proxy captured by job matches saved network settings.
    assert_eq!(job2.network, NetworkSettings::default());
    // Saved download source is still GithubOnly.
    assert_eq!(wb.config().download.source, DownloadSource::GithubOnly);
    // Silence unused import if any.
    let _: BTreeMap<String, String> = BTreeMap::new();
    assert_eq!(ProxyMode::Direct, job2.network.proxy_mode);
}

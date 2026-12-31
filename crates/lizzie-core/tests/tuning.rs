//! Java benchmark observations and application lifecycle through consumer interfaces.
#[path = "support/seal.rs"]
mod seal;

use lizzie_core::engine::{
    benchmark::{self, Observation, Progress},
    gtp::LaunchSpec,
    profile::{EngineProfile, EngineStartup},
    runtime::{EngineIo, InstanceId, Launcher},
    tuning::{self, ThreadPolicy, ThreadSource},
};
use lizzie_core::{settings::Storage, workbench::Workbench};
struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("not used"))
    }
}
fn fixture() -> (tempfile::TempDir, Workbench, String) {
    let dir = tempfile::tempdir().unwrap();
    for file in ["katago", "gtp.cfg", "model.bin.gz"] {
        std::fs::write(dir.path().join(file), b"fixture").unwrap();
    }
    let command = format!(
        "\"{}\" gtp -config \"{}\" -model \"{}\"",
        dir.path().join("katago").display(),
        dir.path().join("gtp.cfg").display(),
        dir.path().join("model.bin.gz").display()
    );
    let mut wb = Workbench::new(
        Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
        None,
        Box::new(NoLaunch),
        vec![dir.path().into()],
    );
    wb.save_engine_settings(
        vec![EngineProfile {
            id: "test".into(),
            name: "KataGo".into(),
            command,
            thread_policy: Some(ThreadPolicy::initial_setup()),
            ..EngineProfile::default()
        }],
        EngineStartup::Empty,
    )
    .unwrap();
    (dir, wb, "test".into())
}
fn valid() -> Observation {
    Observation {
        recommended_threads: 10,
        current_threads: 4,
        backend: "CUDA".into(),
        nn_server_threads: 2,
        batch_size: 5,
        visits_per_second: 386.0,
        nn_evals_per_second: 320.0,
        average_batch_size: 7.6,
        ..Observation::default()
    }
}
#[test]
fn a_caro_profile_is_not_a_go_benchmark_target() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    let (_d, mut wb, id) = fixture();
    let mut profiles = wb.config().engine.engines.clone();
    profiles[0].category = Some(CategoryChoice { category: EngineCategory::Caro, source: CategorySource::User });
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    assert!(wb.set_thread_source(&id, ThreadSource::BENCHMARK).is_err());
    assert!(wb.tuning_target(&id).is_err(), "offered Caro as a Go tuning target");
    assert!(wb.begin_benchmark(&id, false).is_err());
}

#[test]
fn benchmark_busy_cancel_stale_and_commit() {
    let (_dir, mut wb, id) = fixture();
    let first = wb.begin_benchmark(&id, false).unwrap();
    assert_eq!(
        wb.begin_benchmark(&id, false).err().unwrap().message,
        "EngineThreadPolicy.benchmarkBusy"
    );
    assert!(!wb.benchmark_progress(first.id + 1, "stale"));
    assert!(!wb.complete_benchmark(first.id + 1, Ok(valid())));
    assert!(wb.stop_benchmark());
    assert!(first.cancel.load(std::sync::atomic::Ordering::Acquire));
    assert!(wb.complete_benchmark(first.id, Ok(valid())));
    assert_eq!(wb.config().engine.engines[0].thread_policy.as_ref().unwrap().threads, 0);
    let outcome = wb.view(false).tuning.unwrap().outcome.unwrap();
    assert_eq!(outcome.key, "AutoSetup.benchmarkCancelled");
    assert!(wb.view(false).tuning.is_none_or(|view| view.outcome.is_none()));
    let next = wb.begin_benchmark(&id, false).unwrap();
    assert!(wb.complete_benchmark(next.id, Ok(valid())));
    let policy = wb.config().engine.engines[0].thread_policy.as_ref().unwrap();
    assert_eq!(policy.source, ThreadSource::BENCHMARK);
    assert!(!policy.initial_setup);
    assert_eq!(policy.threads, 10);
    assert_eq!(policy.batch_size, 5);
    assert!(policy.environment.is_some());
}
#[test]
fn deleted_and_invalid_results_do_not_commit() {
    let (_dir, mut wb, id) = fixture();
    let job = wb.begin_benchmark(&id, false).unwrap();
    wb.complete_benchmark(job.id, Ok(Observation::default()));
    assert_eq!(
        wb.view(false).tuning.unwrap().outcome.unwrap().key,
        "EngineThreadPolicy.invalidRecommendation"
    );
    let job = wb.begin_benchmark(&id, false).unwrap();
    wb.save_engine_settings(Vec::new(), EngineStartup::Empty).unwrap();
    wb.complete_benchmark(job.id, Ok(valid()));
    assert_eq!(
        wb.view(false).tuning.unwrap().outcome.unwrap().key,
        "EngineThreadPolicy.targetDeleted"
    );
}
#[test]
fn source_revision_prevents_initial_setup_switch() {
    let (_dir, mut wb, id) = fixture();
    assert!(wb.set_thread_source(&id, ThreadSource::BENCHMARK).is_err());
    let job = wb.begin_benchmark(&id, false).unwrap();
    wb.set_thread_source(&id, ThreadSource::CFG).unwrap();
    wb.complete_benchmark(job.id, Ok(valid()));
    let p = wb.config().engine.engines[0].thread_policy.as_ref().unwrap();
    assert_eq!(p.source, ThreadSource::CFG);
    assert_eq!(p.source_revision, 1);
    assert!(!p.initial_setup);
}
/// The output each published view carries for the run (None: nothing new).
fn published(wb: &mut Workbench, full: bool) -> Option<lizzie_core::api::BenchmarkOutput> {
    wb.view(full).tuning.and_then(|t| t.output)
}
#[test]
fn benchmark_output_is_kept_in_order_and_published_as_new_lines_only() {
    let (_dir, mut wb, id) = fixture();
    let job = wb.begin_benchmark(&id, false).unwrap();
    // A run that has printed nothing yet still replaces the previous output.
    let empty = published(&mut wb, false).unwrap();
    assert_eq!((empty.task_id, empty.start, empty.lines.len(), empty.omitted), (job.id, 0, 0, 0));
    for line in ["first", "second", "third"] {
        assert!(wb.benchmark_progress(job.id, line));
    }
    let first = published(&mut wb, false).unwrap();
    assert_eq!((first.start, first.lines.clone(), first.omitted), (0, vec!["first".into(), "second".into(), "third".into()], 0));
    assert!(wb.benchmark_progress(job.id, &"x".repeat(400)));
    let next = published(&mut wb, false).unwrap();
    assert_eq!((next.start, next.lines.len(), next.lines[0].chars().count()), (3, 1, 300));
    assert!(published(&mut wb, false).is_none(), "nothing new is not resent");
    // A full view (a reloaded window) carries every kept line.
    assert_eq!(published(&mut wb, true).unwrap().lines.len(), 4);
    // The output stays after the run ends, until the next run starts.
    assert!(wb.complete_benchmark(job.id, Ok(valid())));
    let view = wb.view(true).tuning.unwrap();
    assert!(view.task.is_none());
    assert_eq!(view.output.unwrap().lines[..2], ["first".to_string(), "second".into()]);
    assert_eq!(wb.inspect().tuning.unwrap().output.unwrap().lines.len(), 4);
    let again = wb.begin_benchmark(&id, false).unwrap();
    let fresh = published(&mut wb, false).unwrap();
    assert_eq!((fresh.task_id, fresh.lines.len()), (again.id, 0));
}
#[test]
fn benchmark_output_drops_the_oldest_lines_over_the_cap_and_counts_them() {
    use lizzie_core::api::BENCHMARK_OUTPUT_LINES as CAP;
    let (_dir, mut wb, id) = fixture();
    let job = wb.begin_benchmark(&id, false).unwrap();
    let line = |n: usize| format!("numSearchThreads = {n}: 1 / 6 positions, visits/s = 420.06 (3.8 secs) {}", "·".repeat(200));
    for n in 0..CAP + 7 {
        wb.benchmark_progress(job.id, &line(n));
    }
    let kept = published(&mut wb, true).unwrap();
    assert_eq!((kept.omitted, kept.start, kept.lines.len()), (7, 7, CAP));
    assert_eq!(kept.lines[0], line(7));
    assert_eq!(kept.lines[CAP - 1], line(CAP + 6));
    // Each further line costs one line per publication, not the whole log.
    wb.benchmark_progress(job.id, &line(CAP + 7));
    let view = wb.view(false).tuning.unwrap();
    let delta = view.output.clone().unwrap();
    assert_eq!((delta.omitted, delta.start, delta.lines.len()), (8, CAP as u64 + 7, 1));
    assert_eq!(delta.lines[0], line(CAP + 7));
    let bytes = serde_json::to_vec(&view.output).unwrap().len();
    assert!(bytes < 1024, "{bytes} bytes for one line");
}
#[test]
fn parses_katago_1182_java_samples() {
    // KataGoBenchmarkParserTest.java:62-82 (fixed Java cb53acc).
    let output="You are currently using the CUDA version of KataGo.\nYour GTP config is currently set to use numSearchThreads = 4\nnumSearchThreads = 10: 6 / 6 positions, visits/s = 386.0 nnEvals/s = 320.0 nnBatches/s = 42.0 avgBatchSize = 7.6 (10.0 secs)\nnumSearchThreads = 10: +72 Elo (recommended)\nRunning additional tests of a few other settings at numSearchThreads = 10.\nnumSearchThreads = 10: 6 / 6 positions, visits/s = 420.0 nnEvals/s = 350.0 nnBatches/s = 49.0 avgBatchSize = 5.0\nADDITIONAL RECOMMENDATION: 2 NN server threads per GPU measured faster. Set:\nnumNNServerThreadsPerModel = 2\nADDITIONAL RECOMMENDATION: set nnMaxBatchSize = 5\n";
    let result = benchmark::parse(output, 0);
    assert_eq!(result.recommended_threads, 10);
    assert_eq!(result.current_threads, 4);
    assert_eq!(result.backend, "CUDA");
    assert_eq!(result.visits_per_second, 386.0);
    assert_eq!(result.nn_server_threads, 2);
    assert_eq!(result.batch_size, 5);
    let single="numSearchThreads = 1: 6 / 6 positions, visits/s = 74.25 nnEvals/s = 63.50 nnBatches/s = 40.00 avgBatchSize = 1.59";
    assert!(benchmark::probe_passed(single));
    assert!(!benchmark::probe_passed(&format!("{single}\nFATAL: model load failed")));
    assert!(!benchmark::probe_passed(
        "numSearchThreads = 1: 0 / 6 positions, visits/s = NaN"
    ));
    assert!(benchmark::probe_passed(&format!(
        "Beginning GPU tuning\nError: failed candidate kernel\nDone tuning\n{single}"
    )));
    let mut progress = Progress::default();
    progress.line("Possible numbers of threads to test: 1 2 4 8");
    let a = progress.line("numSearchThreads = 4: 1/6 positions");
    let b = progress.line("numSearchThreads = 4: 2/6 positions");
    assert!(a > 0 && b > a && b < 1000);
}
#[test]
fn benchmark_target_command_and_environment() {
    let (_dir, wb, id) = fixture();
    let target = wb.tuning_target(&id).unwrap();
    let launch = target.benchmark(100);
    assert!(launch.args.windows(2).any(|p| p == ["-time", "15"]));
    assert!(launch.args.windows(2).any(|p| p == ["-n", "6"]));
    assert!(launch.args.contains(&"-s".into()));
    assert!(benchmark::Target::capture("leelaz -g -w x", &[]).is_err());
    assert!(benchmark::Target::capture("katago gtp", &[]).is_err());
}
#[test]
fn policy_launch_is_scoped_and_user_overrides_win() {
    let (_dir, wb, id) = fixture();
    let target = wb.tuning_target(&id).unwrap();
    let mut p = ThreadPolicy {
        source: ThreadSource::BENCHMARK,
        threads: 8,
        nn_server_threads: 2,
        batch_size: 16,
        environment: Some(target.environment.clone()),
        ..ThreadPolicy::default()
    };
    let mut spec = target.launch.clone();
    tuning::apply_launch_policy(&target.command, Some(&p), &mut spec);
    let overrides = tuning::overrides(&spec.args);
    assert_eq!(overrides["numsearchthreads"], "8");
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        // Apple Silicon leaves these to its hardware profile (`apply_apple_launch_policy`).
        assert!(!overrides.contains_key("numnnserverthreadspermodel"));
        assert!(!overrides.contains_key("nnmaxbatchsize"));
    } else {
        assert_eq!(overrides["nnmaxbatchsize"], "16");
    }
    p.source = ThreadSource::CFG;
    assert_eq!(p.threads_for_launch(&target.command), 0);
    p.source = ThreadSource::BENCHMARK;
    assert_eq!(
        p.threads_for_launch(&format!("{} -override-config numSearchThreads=3", target.command)),
        0
    );
    assert_eq!(p.threads_for_launch(&format!("{} -threads 3", target.command)), 0);
    p.environment = None;
    let mut stale = target.launch.clone();
    tuning::apply_launch_policy(&target.command, Some(&p), &mut stale);
    assert!(!tuning::overrides(&stale.args).contains_key("nnmaxbatchsize"));
}
fn report() -> serde_json::Value {
    let hash = "a".repeat(64);
    let mut runs = Vec::new();
    for round in 1..=3 {
        for profile in if round % 2 == 1 {
            ["baseline", "candidate"]
        } else {
            ["candidate", "baseline"]
        } {
            runs.push(serde_json::json!({"profile":profile,"round":round,"phase":"warm","seconds":if profile=="baseline"{10.0}else{8.0},"firstResultSeconds":0.1,"observedRootVisits":800,"responseSeconds":0.01,"edtP95Seconds":0.01,"maxMemoryMiB":1000,"maxEngineProcesses":1}));
        }
    }
    serde_json::json!({"schemaVersion":1,"measurementMode":"application","scene":"live","budget":800,"positions":1,"fixtureSha256":hash,"metricScope":"totalGpu","fingerprint":{"engineSha256":hash,"modelSha256":hash,"configSha256":hash,"gpuName":"GPU","driverVersion":"1","memoryMiB":8000,"configIncludes":[],"commandSemantics":{}},"baselineParameters":{"numSearchThreads":4,"nnMaxBatchSize":4},"candidateParameters":{"numSearchThreads":8,"nnMaxBatchSize":8},"runs":runs})
}
#[test]
fn measured_report_accepts_only_stable_complete_application_evidence() {
    let good = report();
    assert!(tuning::validate_measured_report(&good).is_ok());
    for (key, value) in [
        ("schemaVersion", serde_json::json!(2)),
        ("measurementMode", serde_json::json!("benchmark")),
        ("positions", serde_json::json!(2)),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(tuning::validate_measured_report(&bad).is_err());
    }
    let mut bad = good.clone();
    bad["runs"][1]["observedRootVisits"] = serde_json::json!(799);
    assert!(tuning::validate_measured_report(&bad).is_err());
    let mut bad = good;
    bad["candidateParameters"]["arbitraryCommand"] = serde_json::json!(1);
    assert!(tuning::validate_measured_report(&bad).is_err());
}

struct Protocol {
    replies: std::collections::VecDeque<Result<String, String>>,
    sent: Vec<String>,
}
impl lizzie_core::engine::gtp_config::Session for Protocol {
    fn request(&mut self, command: &str) -> Result<String, String> {
        self.sent.push(command.into());
        self.replies.pop_front().unwrap()
    }
}
fn schema() -> serde_json::Value {
    serde_json::json!({"protocol":"zengtp-config","version":1,"batchSemantics":"atomic","persistenceOwner":"client","fields":[{"name":"threads","type":"integer","minimum":1,"maximum":64,"defaultValue":4,"apply":"next-search","group":"basic"}]})
}
#[test]
fn gtp_configuration_inspects_validates_and_saves_engine_returned_profile() {
    use lizzie_core::engine::gtp_config;
    let mut unsupported = Protocol {
        replies: [Ok("false".into())].into(),
        sent: vec![],
    };
    assert!(gtp_config::inspect(&mut unsupported).unwrap().is_none());
    let mut probe = Protocol {
        replies: [
            Ok("true".into()),
            Ok(schema().to_string()),
            Ok(String::new()),
            Ok(r#"{"profile":{"threads":8},"state":{}}"#.into()),
        ]
        .into(),
        sent: vec![],
    };
    let saved = gtp_config::apply(&mut probe, &[("threads".into(), serde_json::json!(8))].into()).unwrap();
    assert_eq!(saved.profile["threads"], 8);
    assert_eq!(probe.sent.last().unwrap(), "zengtp_config_save");
    assert!(probe.sent[2].starts_with("zengtp_config_set {"));
    let mut bad = Protocol {
        replies: [Ok("true".into()), Ok(schema().to_string())].into(),
        sent: vec![],
    };
    assert!(gtp_config::apply(&mut bad, &[("threads".into(), serde_json::json!(0))].into()).is_err());
    assert_eq!(bad.sent.len(), 2);
    let mut bad_schema = schema();
    bad_schema["fields"][0]["requiresRestart"] = serde_json::json!(true);
    assert!(gtp_config::validate_schema(&bad_schema).is_err());
}
#[test]
fn measured_import_restore_never_rewrites_command() {
    let (_dir, mut wb, id) = fixture();
    let command = wb.config().engine.engines[0].command.clone();
    let mut engines = wb.config().engine.engines.clone();
    engines[0].thread_policy.as_mut().unwrap().measured_scenes =
        Some(serde_json::json!({"live":{"schemaVersion":1,"command":command,"report":report()}}));
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    let overlay = |wb: &mut Workbench| {
        let view = wb.view(true).tuning.unwrap();
        view.profiles.iter().find(|p| p.engine_id == id).unwrap().policy.measured_scenes.clone()
    };
    assert!(overlay(&mut wb).is_some());
    wb.restore_measured_tuning(&id).unwrap();
    assert_eq!(wb.config().engine.engines[0].command, command);
    assert!(wb.config().engine.engines[0]
        .thread_policy
        .as_ref()
        .unwrap()
        .measured_scenes
        .is_none());
    assert!(overlay(&mut wb).is_none());
}
#[test]
fn apple_candidates_respect_memory_and_model_limits() {
    let low = benchmark::apple_candidates(0, 0);
    assert_eq!(low.len(), 7);
    assert!(!low.iter().any(|c| c.devices.len() > 2));
    let high = benchmark::apple_candidates(16 * 1024 * 1024 * 1024, 1024);
    assert_eq!(high.len(), 11);
    assert!(high.iter().any(|c| c.devices == [0, 0, 100, 100]));
    assert_eq!(
        benchmark::apple_candidates(16 * 1024 * 1024 * 1024, 2 * 1024 * 1024 * 1024).len(),
        7
    );
    let candidate = low[0].clone();
    let mut fast = valid();
    fast.visits_per_second = 100.0;
    let mut slow = valid();
    slow.visits_per_second = 80.0;
    let shortlist = benchmark::apple_shortlist(vec![(low[1].clone(), fast), (candidate.clone(), slow)]).unwrap();
    assert_eq!(shortlist[0], candidate);
    assert!(benchmark::apple_shortlist(vec![(low[1].clone(), valid())]).is_err());
}
#[test]
fn fresh_fingerprint_detects_same_size_artifact_replacement() {
    let (dir, wb, id) = fixture();
    let target = wb.tuning_target(&id).unwrap();
    let before = tuning::measured_fingerprint(&target, "GPU", "driver", 8000).unwrap();
    std::fs::write(dir.path().join("model.bin.gz"), b"changed").unwrap();
    let after = tuning::measured_fingerprint(&target, "GPU", "driver", 8000).unwrap();
    assert_ne!(before["modelSha256"], after["modelSha256"]);
}
#[test]
fn display_path_drops_only_the_verbatim_prefix() {
    for (canonical, shown) in [
        (r"\\?\D:\katago\gtp.cfg", r"D:\katago\gtp.cfg"),
        (r"\\?\c:\", r"c:\"),
        (
            r"\\?\UNC\server\share\weights\model.bin.gz",
            r"\\server\share\weights\model.bin.gz",
        ),
        (r"\\?\UNC\server\share", r"\\server\share"),
    ] {
        assert_eq!(tuning::display_path(canonical), shown);
    }
    let long = format!(r"\\?\D:\{}\gtp.cfg", "k".repeat(250));
    for kept in [
        // Already plain.
        r"D:\katago\gtp.cfg",
        r"\\server\share\model.bin.gz",
        "/home/user/katago/gtp.cfg",
        // The plain form would name the console device, or a file without the trailing dot.
        r"\\?\D:\katago\CON",
        r"\\?\D:\katago\con.cfg",
        r"\\?\D:\katago\gtp.",
        // Without the prefix the path is too long for Win32.
        long.as_str(),
        // No plain form: a server without a share, a volume GUID path.
        r"\\?\UNC\server",
        r"\\?\Volume{0b8f2b4e-0000-0000-0000-100000000000}\gtp.cfg",
    ] {
        assert_eq!(tuning::display_path(kept), kept);
    }
}
#[test]
fn performance_rows_show_plain_paths_and_stored_results_still_match() {
    let (dir, mut wb, id) = fixture();
    let job = wb.begin_benchmark(&id, false).unwrap();
    assert!(wb.complete_benchmark(job.id, Ok(valid())));
    let policy = wb.config().engine.engines[0].thread_policy.clone().unwrap();
    let stored = policy.environment.as_ref().unwrap();
    let view = wb.view(true).tuning.unwrap();
    let profile = view.profiles.iter().find(|p| p.engine_id == id).unwrap();
    // The saved result keeps the canonical paths and is recognised for the same configuration.
    assert_eq!(profile.environment_status, None);
    for (key, file, shown) in [
        ("config", "gtp.cfg", &profile.config),
        ("model", "model.bin.gz", &profile.model),
    ] {
        let canonical = std::fs::canonicalize(dir.path().join(file)).unwrap();
        assert_eq!(stored[key]["path"].as_str(), Some(&*canonical.to_string_lossy()));
        assert!(!shown.starts_with(r"\\?\"), "{shown}");
        assert_eq!(std::fs::canonicalize(shown).unwrap(), canonical);
    }
}

#[test]
fn measured_live_overlay_requires_fresh_matching_hardware_and_artifacts() {
    let (dir, wb, id) = fixture();
    let target = wb.tuning_target(&id).unwrap();
    let mut measured = report();
    measured["fingerprint"] = tuning::measured_fingerprint(&target, "GPU", "driver", 8000).unwrap();
    let policy = ThreadPolicy {
        measured_scenes: Some(
            serde_json::json!({"live":{"schemaVersion":1,"command":target.command,"report":measured}}),
        ),
        ..ThreadPolicy::default()
    };
    let mut matching = target.launch.clone();
    tuning::apply_measured_live(&target.command, &policy, &[], &mut matching, "GPU", "driver", 8000);
    assert_eq!(tuning::overrides(&matching.args)["numsearchthreads"], "8");
    let mut wrong_gpu = target.launch.clone();
    tuning::apply_measured_live(
        &target.command,
        &policy,
        &[],
        &mut wrong_gpu,
        "other GPU",
        "driver",
        8000,
    );
    assert!(tuning::overrides(&wrong_gpu.args).is_empty());
    std::fs::write(dir.path().join("model.bin.gz"), b"changed").unwrap();
    let mut changed = target.launch.clone();
    tuning::apply_measured_live(&target.command, &policy, &[], &mut changed, "GPU", "driver", 8000);
    assert!(tuning::overrides(&changed.args).is_empty());
}
#[test]
fn apple_selection_requires_three_stable_samples_and_material_gain() {
    let candidates = benchmark::apple_candidates(0, 0);
    let baseline = candidates[0].clone();
    let challenger = candidates[1].clone();
    let observed = |speed| {
        let mut o = valid();
        o.recommended_threads = 8;
        o.visits_per_second = speed;
        o.metrics = vec![benchmark::Metrics {
            threads: 8,
            completed: 3,
            total: 3,
            visits: speed,
            nn_evals: 100.0,
            nn_batches: 25.0,
            average_batch: 4.0,
        }];
        o
    };
    let official = vec![
        (baseline.clone(), observed(100.0)),
        (challenger.clone(), observed(150.0)),
    ];
    let samples = [
        (
            baseline.id.clone(),
            vec![observed(100.0), observed(101.0), observed(99.0)],
        ),
        (
            challenger.id.clone(),
            vec![observed(120.0), observed(121.0), observed(119.0)],
        ),
    ]
    .into();
    assert_eq!(
        benchmark::apple_select(official.clone(), &samples)
            .unwrap()
            .apple_candidate
            .unwrap(),
        challenger
    );
    let samples = [
        (
            baseline.id.clone(),
            vec![observed(100.0), observed(101.0), observed(99.0)],
        ),
        (
            challenger.id.clone(),
            vec![observed(120.0), observed(180.0), observed(119.0)],
        ),
    ]
    .into();
    assert_eq!(
        benchmark::apple_select(official, &samples)
            .unwrap()
            .apple_candidate
            .unwrap(),
        baseline
    );
}

#[test]
fn java_apple_profile_is_content_and_hardware_scoped() {
    let (dir, wb, id) = fixture();
    let target = wb.tuning_target(&id).unwrap();
    let hardware = serde_json::json!({"model":"Mac16,1","chipName":"Apple M4","architecture":"arm64","logicalCores":"10","memoryBytes":"17179869184","osBuild":"24G90","rosetta":"0"});
    let digest = tuning::apple_fingerprint(&target.command, &target.launch, &hardware, false).unwrap();
    let policy = ThreadPolicy {
        tuning_profiles: Some(
            serde_json::json!({"schemaVersion":2,"mode":"EXPERIMENTAL_HARDWARE","fingerprintDigest":digest,"devices":[0,100],"batch":4,"threads":8}),
        ),
        ..ThreadPolicy::default()
    };
    let mut matched = target.launch.clone();
    tuning::apply_apple_launch_policy(&target.command, &policy, &mut matched, &hardware);
    let overrides = tuning::overrides(&matched.args);
    assert_eq!(overrides["numnnserverthreadspermodel"], "2");
    assert_eq!(overrides["metaldevicetousemodel0thread1"], "100");
    assert_eq!(overrides["nnmaxbatchsize"], "4");
    let mut changed_hardware = hardware.clone();
    changed_hardware["osBuild"] = serde_json::json!("new build");
    let mut unmatched = target.launch.clone();
    tuning::apply_apple_launch_policy(&target.command, &policy, &mut unmatched, &changed_hardware);
    assert!(tuning::overrides(&unmatched.args).is_empty());
    std::fs::write(dir.path().join("model.bin.gz"), b"changed").unwrap();
    let mut changed_model = target.launch.clone();
    tuning::apply_apple_launch_policy(&target.command, &policy, &mut changed_model, &hardware);
    assert!(tuning::overrides(&changed_model.args).is_empty());
}

#[test]
fn benchmark_target_reads_java_option_spellings() {
    // Java inspectSavedEngine splits `-option=value` before capturing the benchmark target.
    let (dir, mut wb, id) = fixture();
    let path = |name: &str| dir.path().join(name).display().to_string();
    let mut engines = wb.config().engine.engines.clone();
    engines[0].command = format!(
        "{} gtp --config={} --weights={}",
        path("katago"),
        path("gtp.cfg"),
        path("model.bin.gz")
    );
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    let args = wb.tuning_target(&id).unwrap().benchmark(5).args;
    assert!(
        args.windows(2)
            .any(|p| p[0] == "-model" && p[1] == path("model.bin.gz")),
        "{args:?}"
    );
    assert!(
        args.windows(2).any(|p| p[0] == "-config" && p[1] == path("gtp.cfg")),
        "{args:?}"
    );
}

type Lines = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
struct Recorder(std::sync::Arc<std::sync::Mutex<Vec<LaunchSpec>>>, Lines, Option<usize>);
struct Written(Lines, Option<usize>);
impl EngineIo for Written {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut lines = self.0.lock().unwrap();
        lines.push(line.to_string());
        if self.1 == Some(lines.len()) { return Err(std::io::ErrorKind::BrokenPipe.into()); }
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}
impl Launcher for Recorder {
    fn launch(&self, _: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0.lock().unwrap().push(spec.clone());
        Ok(Box::new(Written(self.1.clone(), self.2)))
    }
}

#[test]
fn fingerprinted_launch_is_checked_off_the_workbench_and_keeps_queued_commands() {
    deferred_handshake(None);
    deferred_handshake(Some(2));
}

fn deferred_handshake(fail_at: Option<usize>) {
    // Java MeasuredKataGoTuning.verifyFingerprint requires a worker thread: the workbench queues
    // the launch, the shell hashes, and only the current instance is then started.
    let (dir, probe, id) = fixture();
    let target = probe.tuning_target(&id).unwrap();
    let mut measured = report();
    measured["fingerprint"] = tuning::measured_fingerprint(&target, "GPU", "driver", 8000).unwrap();
    let launched = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines: Lines = Default::default();
    let mut wb = Workbench::new(
        Storage::in_dirs(&dir.path().join("config2"), &dir.path().join("data2")),
        None,
        Box::new(Recorder(launched.clone(), lines.clone(), fail_at)),
        vec![dir.path().into()],
    );
    let mut profile = probe.config().engine.engines[0].clone();
    profile.thread_policy = Some(ThreadPolicy {
        measured_scenes: Some(
            serde_json::json!({"live":{"schemaVersion":1,"command":target.command,"report":measured}}),
        ),
        ..ThreadPolicy::default()
    });
    wb.save_engine_settings(vec![profile], EngineStartup::Empty).unwrap();
    wb.set_measured_hardware(Some(("GPU".into(), "driver".into(), 8000)));

    wb.switch_engine(0).unwrap();
    assert!(
        launched.lock().unwrap().is_empty(),
        "no process before the off-lock check"
    );
    let stale = wb.take_launch_checks();
    assert_eq!(stale.len(), 1);
    wb.restart_engine().unwrap();
    let current = wb.take_launch_checks();
    assert_eq!(current.len(), 1);
    assert!(wb.take_launch_checks().is_empty(), "each check is handed out once");

    // The replaced instance's check completes late and must not start a process.
    wb.finish_launch(stale.into_iter().next().unwrap().run());
    assert!(launched.lock().unwrap().is_empty());

    wb.finish_launch(current.into_iter().next().unwrap().run());
    let launched = launched.lock().unwrap();
    assert_eq!(launched.len(), 1);
    assert_eq!(tuning::overrides(&launched[0].args)["numsearchthreads"], "8");
    let lines = lines.lock().unwrap();
    let words: Vec<&str> = lines.iter().filter_map(|l| l.split_whitespace().nth(1)).collect();
    assert_eq!(words, ["name", "version", "list_commands"][..fail_at.unwrap_or(3)]);
    use lizzie_core::diagnostics::journal::{read, Channel, Event, Outcome};
    seal::journal(wb.diagnostics());
    let rows = read(&Storage::in_dirs(&dir.path().join("config2"), &dir.path().join("data2")).logs_dir, Channel::Daily).unwrap().next().unwrap().unwrap().records;
    let attempts: Vec<_> = rows.iter().filter_map(|r| match r.event {
        Event::Command { outcome, .. } => Some((r.frame, outcome)),
        _ => None,
    }).collect();
    if fail_at.is_some() {
        assert_eq!(attempts, [(1, Outcome::Sent), (2, Outcome::WriteFailed)]);
    } else {
        assert_eq!(attempts, [(1, Outcome::Sent), (2, Outcome::Sent), (3, Outcome::Sent)]);
    }
}
#[test]
fn whole_game_measured_worker_checks_off_lock_and_ignores_late_cancelled_launches() {
    use lizzie_core::engine::{analysis_command, gtp, runtime::Engines};
    let (dir, probe, id) = fixture();
    let saved = probe.tuning_target(&id).unwrap();
    let command = saved.command.replace(" gtp ", " analysis ");
    let verify = analysis_command::optimize(&command, 800, 15, None);
    let launch = gtp::prepare_launch(&verify, &[]).unwrap();
    let target = benchmark::Target { environment: tuning::environment(&command, &launch).unwrap(), launch, command:command.clone() };
    let mut measured = report();
    measured["scene"] = serde_json::json!("whole-game");
    measured["baselineParameters"] = serde_json::json!({"numAnalysisThreads":2,"numSearchThreadsPerAnalysisThread":1,"nnMaxBatchSize":4});
    measured["candidateParameters"] = serde_json::json!({"numAnalysisThreads":6,"numSearchThreadsPerAnalysisThread":2,"nnMaxBatchSize":8});
    for run in measured["runs"].as_array_mut().unwrap() {
        let object = run.as_object_mut().unwrap();
        object.remove("firstResultSeconds"); object.remove("observedRootVisits");
        object.insert("rootVisitsByTurn".into(),serde_json::json!([800]));
    }
    measured["fingerprint"] = tuning::measured_fingerprint(&target,"GPU","driver",8000).unwrap();
    assert!(tuning::validate_measured_report(&measured).is_ok());
    let mut profile = probe.config().engine.engines[0].clone();
    profile.thread_policy = Some(ThreadPolicy { measured_scenes:Some(serde_json::json!({"whole-game":{"schemaVersion":1,"command":command,"report":measured}})), ..Default::default() });
    let launched = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines: Lines = Default::default();
    let mut engines = Engines::new(Box::new(Recorder(launched.clone(),lines.clone(),None)),vec![dir.path().into()]);
    engines.set_measured_hardware(Some(("GPU".into(),"driver".into(),8000)));
    let tuned = analysis_command::whole_game(&command,15,4);
    let old = engines.start_whole_game_worker(&tuned,&command,Some(&profile)).unwrap();
    engines.worker_send(old,"{\"id\":\"old\"}");
    let stale = engines.take_launch_checks().pop().unwrap(); engines.terminate(old);
    engines.finish_launch(stale.run()); assert!(launched.lock().unwrap().is_empty());
    let worker = engines.start_whole_game_worker(&tuned,&command,Some(&profile)).unwrap();
    engines.worker_send(worker,"{\"id\":\"current\"}");
    assert!(launched.lock().unwrap().is_empty());
    let current = engines.take_launch_checks().pop().unwrap(); engines.finish_launch(current.run());
    let launch = launched.lock().unwrap(); assert_eq!(launch.len(),1);
    let parameters = tuning::overrides(&launch[0].args);
    assert_eq!(parameters["numanalysisthreads"],"6"); assert_eq!(parameters["numsearchthreads"],"");
    assert_eq!(*lines.lock().unwrap(),vec!["{\"id\":\"current\"}".to_string()]);
}

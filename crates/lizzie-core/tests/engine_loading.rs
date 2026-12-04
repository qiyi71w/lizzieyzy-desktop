//! 引擎正在加载中 / 引擎未成功加载 / 引擎异常关闭: what the loading hint shows of a foreground engine
//! that is still starting (time since the start, its last stderr line, GPU tuning), why one that
//! failed is down and whether it failed before or after it was ready, through the public
//! `Workbench` operations with controlled GTP processes. Engines report no percentage; KataGo's
//! tuning announcements are its own stderr text (opencltuner.cpp, trtbackend.cpp).

#[path = "support/remote.rs"]
mod remote_engine;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use lizzie_core::api::EngineStartupView;
use lizzie_core::cloud::{CloudSettings, Provider};
use lizzie_core::engine::cloud::{CloudProvider, CloudStartFailure};
use lizzie_core::engine::diagnosis::{HostSystem, StartupDiagnosis};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{DownReason, EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::engine::ssh::RemoteFailure;
use lizzie_core::engine::tuning::{ThreadPolicy, ThreadSource};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;
use remote_engine::remote;

/// Launched processes: instance and lines not yet answered; whether launches fail.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Vec<(InstanceId, Vec<String>)>>>, Arc<AtomicBool>);

impl World {
    fn take(&self, id: InstanceId) -> Vec<String> {
        let mut w = self.0.lock().unwrap();
        w.iter_mut().find(|p| p.0 == id).map(|p| std::mem::take(&mut p.1)).unwrap_or_default()
    }
    fn last(&self) -> InstanceId {
        self.0.lock().unwrap().last().unwrap().0
    }
}

struct Io(World, InstanceId);
impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut w = self.0 .0.lock().unwrap();
        w.iter_mut().find(|p| p.0 == self.1).unwrap().1.push(line.to_string());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

struct Launch(World);
impl Launcher for Launch {
    fn launch(&self, id: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        if self.0 .1.load(Ordering::SeqCst) {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "No such file or directory"));
        }
        self.0 .0.lock().unwrap().push((id, Vec::new()));
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nkata-analyze\nstop";

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// One stderr line of `id`; whether the view changed.
fn err(wb: &mut Workbench, id: InstanceId, line: &str) -> bool {
    wb.engine_input(id, EngineInput::Stderr(line.to_string()))
}

/// Answers every command of `id` as KataGo (analysis requests get their header only, which the
/// next answer's blank line ends).
fn serve(wb: &mut Workbench, world: &World, id: InstanceId) {
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return;
        }
        for line in pending {
            out(wb, id, "");
            let (n, cmd) = line.split_once(' ').unwrap();
            let reply = match cmd.split(' ').next().unwrap() {
                "name" => "KataGo",
                "version" => "1.16.4",
                "list_commands" => KATA,
                _ => "",
            };
            out(wb, id, &format!("={n} {reply}"));
            if !cmd.starts_with("kata-analyze") {
                out(wb, id, "");
            }
        }
    }
}

fn workbench(dir: &std::path::Path, world: &World) -> Workbench {
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    let profile = EngineProfile { id: "kata".into(), name: "kata".into(), command: "/opt/katago gtp".into(), ..EngineProfile::default() };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb
}

/// A workbench with one KataGo profile, started: its process is the foreground engine, starting.
fn starting(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let mut wb = workbench(dir, world);
    wb.start_engines();
    let id = world.last();
    (wb, id)
}

fn startup(wb: &mut Workbench) -> Option<EngineStartupView> {
    wb.view(false).engine.foreground.expect("the starting engine holds the seat").startup
}

fn down(wb: &mut Workbench) -> Option<DownReason> {
    wb.view(false).engine.down.map(|d| d.reason)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn a_starting_engine_shows_when_it_started_and_its_last_line_until_it_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let before = now_ms();
    let (mut wb, id) = starting(dir.path(), &world);
    let s = startup(&mut wb).expect("引擎正在加载中");
    assert!(s.started_ms >= before && s.started_ms <= now_ms(), "the start, on the wall clock");
    assert_eq!((s.line.as_deref(), s.tuning), (None, false), "nothing printed yet");

    // KataGo's log time stamp is not part of what it says; blank lines say nothing. Each line
    // changes the view, so the shell publishes it at once.
    assert!(err(&mut wb, id, "2026-11-30 10:00:00+0800: Loading model and initializing benchmark..."));
    assert_eq!(startup(&mut wb).unwrap().line.as_deref(), Some("Loading model and initializing benchmark..."));
    err(&mut wb, id, "  ");
    assert_eq!(startup(&mut wb).unwrap().line.as_deref(), Some("Loading model and initializing benchmark..."));
    assert!(err(&mut wb, id, "Loaded model /models/b18.bin.gz"));
    let later = startup(&mut wb).unwrap();
    assert_eq!(later.line.as_deref(), Some("Loaded model /models/b18.bin.gz"));
    assert!(!later.tuning, "loading a model is not tuning");
    assert_eq!(later.started_ms, s.started_ms, "the same start");
    assert_eq!(wb.view(false).engine.down, None);

    serve(&mut wb, &world, id);
    let fg = wb.view(false).engine.foreground.unwrap();
    assert!(fg.ready);
    assert_eq!(fg.startup, None, "the hint goes once the engine is ready");
    err(&mut wb, id, "Warning: something after start-up");
    assert_eq!(startup(&mut wb), None);
}

#[test]
fn opencl_autotuning_and_a_new_tensorrt_cache_are_tuning_for_the_rest_of_the_start() {
    for lines in [
        &[
            "No existing tuning parameters found or parseable or valid at: /home/u/.katago/opencltuning/tune.txt",
            "Performing autotuning",
            "*** On some systems, this may take several minutes, please be patient ***",
        ][..],
        &["2026-11-30 10:00:01+0800: Creating new timing cache (usingFP16=true 19x19 maxBatchSizeLimit=8)"][..],
        &["2026-11-30 10:00:01+0800: Creating new plan cache"][..],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let (mut wb, id) = starting(dir.path(), &world);
        for line in lines {
            err(&mut wb, id, line);
        }
        assert!(startup(&mut wb).unwrap().tuning, "{lines:?}");
        err(&mut wb, id, "Done tuning, saved results to /home/u/.katago/opencltuning/tune.txt");
        let s = startup(&mut wb).unwrap();
        assert!(s.tuning, "it explains this start's wait until the engine is ready");
        assert_eq!(s.line.as_deref(), Some("Done tuning, saved results to /home/u/.katago/opencltuning/tune.txt"));
        serve(&mut wb, &world, id);
        assert_eq!(wb.view(false).engine.foreground.unwrap().startup, None);
    }
}

#[test]
fn an_engine_that_ends_while_starting_is_down_with_its_last_line_or_its_exit() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    err(&mut wb, id, "KataGo v1.16.4");
    err(&mut wb, id, "Uncaught exception: Could not open file /models/missing.bin.gz");
    wb.engine_input(id, EngineInput::Exited(Some(1)));
    let v = wb.view(false);
    assert!(v.engine.foreground.is_none());
    assert_eq!(down(&mut wb), Some(DownReason::Output { text: "Uncaught exception: Could not open file /models/missing.bin.gz".into() }));

    // Nothing printed: the exit itself.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    wb.engine_input(id, EngineInput::Exited(Some(127)));
    assert_eq!(down(&mut wb), Some(DownReason::Exited { code: Some(127) }));
}

#[test]
fn an_engine_that_cannot_be_launched_is_down_with_the_launch_error() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    world.1.store(true, Ordering::SeqCst);
    let mut wb = workbench(dir.path(), &world);
    wb.switch_engine(0).unwrap();
    let v = wb.view(false);
    assert!(v.engine.foreground.is_none());
    assert!(
        matches!(&v.engine.down.as_ref().unwrap().reason, DownReason::Message { text } if text.contains("No such file or directory")),
        "{:?}",
        v.engine.down
    );
}

/// The guide's engine list marks the engine that failed: `down.index` is its place in the list,
/// and there is none while no engine failed.
#[test]
fn the_down_view_names_the_engine_that_failed() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let second = EngineProfile { id: "other".into(), name: "other".into(), command: "/opt/other gtp".into(), ..EngineProfile::default() };
    let first = wb.config().engine.engines[0].clone();
    wb.save_engine_settings(vec![first, second], EngineStartup::Default).unwrap();
    assert_eq!(wb.view(false).engine.down, None, "nothing failed yet");
    world.1.store(true, Ordering::SeqCst);
    wb.switch_engine(1).unwrap();
    assert_eq!(wb.view(false).engine.down.expect("down").index, Some(1), "the second engine failed to launch");
    world.1.store(false, Ordering::SeqCst);
    wb.switch_engine(0).unwrap();
    let id = world.last();
    serve(&mut wb, &world, id);
    let v = wb.view(false);
    assert!(v.engine.foreground.unwrap().ready);
    assert_eq!(v.engine.down, None, "a ready engine took the seat");
}

#[test]
fn an_engine_that_ends_after_it_was_ready_is_down_with_its_exit_not_a_startup_line() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    let mut s = wb.config().engine.analysis.clone();
    s.auto_check_engine_alive = false;
    wb.set_analysis_settings(s).unwrap();
    err(&mut wb, id, "GTP ready, beginning main protocol loop");
    serve(&mut wb, &world, id);
    wb.engine_input(id, EngineInput::Exited(Some(139)));
    let v = wb.view(false);
    assert!(v.engine.foreground.is_none());
    assert_eq!(v.engine.down.map(|d| d.reason), Some(DownReason::Exited { code: Some(139) }));
    // A new start takes the seat: no longer down.
    wb.switch_engine(0).unwrap();
    let v = wb.view(false);
    assert_eq!(v.engine.down, None);
    assert!(v.engine.foreground.unwrap().startup.is_some());
}

/// Whether the engine failed before it was ready (引擎未成功加载) or after (引擎异常关闭): an engine
/// that cannot be launched, ends while starting or is a 智子 engine that never became ready failed
/// before; one that ends once ready, after.
#[test]
fn the_down_view_says_whether_the_engine_failed_before_or_after_it_was_ready() {
    let before_ready = |wb: &mut Workbench| wb.view(false).engine.down.expect("down").during_startup;

    // Ready, then the process exits (no automatic restart).
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    let mut s = wb.config().engine.analysis.clone();
    s.auto_check_engine_alive = false;
    wb.set_analysis_settings(s).unwrap();
    serve(&mut wb, &world, id);
    assert!(wb.view(false).engine.foreground.unwrap().ready);
    wb.engine_input(id, EngineInput::Exited(Some(139)));
    assert!(!before_ready(&mut wb), "it ended after it was ready");

    // A 智子 engine, selected through the public activation, that never became ready.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.activate_cloud(wb.cloud_ticket(), CloudSettings {
        provider: Provider::Zhizi,
        identifier: "fixture-account".into(),
        ..Default::default()
    }, true).unwrap();
    let id = world.last();
    let v = wb.view(false);
    let fg = v.engine.foreground.expect("the 智子 engine holds the seat");
    let provider = v.settings.engine.engines[fg.index as usize].cloud.as_ref().map(|c| c.provider);
    assert_eq!(provider, Some(CloudProvider::Zhizi), "the foreground engine is the 智子 one");
    assert!(!fg.ready);
    wb.engine_input(id, EngineInput::CloudStartFailed(CloudStartFailure::NotReady));
    assert!(before_ready(&mut wb), "it never became ready");

    // The process exits while starting.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    err(&mut wb, id, "Loading model and initializing benchmark...");
    wb.engine_input(id, EngineInput::Exited(Some(1)));
    assert!(before_ready(&mut wb), "it ended while starting");

    // It cannot be launched at all.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    world.1.store(true, Ordering::SeqCst);
    let mut wb = workbench(dir.path(), &world);
    wb.switch_engine(0).unwrap();
    assert!(before_ready(&mut wb), "it never started");
}

/// A remote engine's connection lost once the engine was ready is a failure after it was ready
/// (no automatic restart); one lost while it starts is a failure before.
#[test]
fn a_remote_engine_whose_connection_is_lost_is_down_before_or_after_it_was_ready() {
    for ready in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
        let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), Vec::new());
        wb.set_auto_quick_analyze(false).unwrap();
        let mut s = wb.config().engine.analysis.clone();
        s.auto_check_engine_alive = false;
        wb.set_analysis_settings(s).unwrap();
        wb.save_engine_settings(vec![remote("Remote", "gpu.example")], EngineStartup::Default).unwrap();
        wb.start_engines();
        let id = world.last();
        if ready {
            serve(&mut wb, &world, id);
            assert!(wb.view(false).engine.foreground.unwrap().ready);
        }
        wb.engine_input(id, EngineInput::Remote(RemoteFailure::Lost { detail: "keepalive timed out".into() }));
        let v = wb.view(false);
        assert!(v.engine.foreground.is_none(), "nothing restarted it");
        let down = v.engine.down.expect("down");
        assert_eq!(down.reason, DownReason::Remote { failure: RemoteFailure::Lost { detail: "keepalive timed out".into() } });
        assert_eq!(down.during_startup, !ready, "ready: {ready}");
    }
}

/// A credential an engine prints while starting, or a remote failure carries, is masked in what
/// the loading hint shows, as in the failure dialog; the rest of the line stays.
#[test]
fn credentials_in_startup_lines_and_failure_reasons_are_masked() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    err(&mut wb, id, "connecting with password=CANARY_SECRET");
    let line = startup(&mut wb).unwrap().line.unwrap();
    assert!(!line.contains("CANARY_SECRET") && line.starts_with("connecting with"), "{line}");
    wb.engine_input(id, EngineInput::Exited(Some(1)));
    let Some(DownReason::Output { text }) = down(&mut wb) else { panic!("{:?}", down(&mut wb)) };
    assert!(!text.contains("CANARY_SECRET") && text.starts_with("connecting with"), "{text}");

    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    wb.engine_input(id, EngineInput::Remote(RemoteFailure::Connect { detail: "ssh://user:CANARY_SECRET@host refused".into() }));
    let Some(DownReason::Remote { failure: RemoteFailure::Connect { detail } }) = down(&mut wb) else { panic!("{:?}", down(&mut wb)) };
    assert!(!detail.contains("CANARY_SECRET") && detail.ends_with("refused"), "{detail}");
}

/// What this program itself says about a failure reaches the view as its kind, so the interface
/// words it in its own language: a refused thread policy, a remote or 智子 failure, an exit.
#[test]
fn program_owned_failure_reasons_come_as_kinds_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    let profile = EngineProfile {
        id: "kata".into(),
        name: "kata".into(),
        command: "/opt/katago gtp".into(),
        thread_policy: Some(ThreadPolicy { source: ThreadSource::BENCHMARK, threads: 0, ..ThreadPolicy::default() }),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    assert_eq!(down(&mut wb), Some(DownReason::Refused { key: "EngineThreadPolicy.invalidRecommendation".into() }));

    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    err(&mut wb, id, "some startup line");
    wb.engine_input(id, EngineInput::Remote(RemoteFailure::Authentication));
    assert_eq!(down(&mut wb), Some(DownReason::Remote { failure: RemoteFailure::Authentication }));

    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    wb.engine_input(id, EngineInput::CloudStartFailed(CloudStartFailure::NotReady));
    assert_eq!(down(&mut wb), Some(DownReason::Cloud { failure: CloudStartFailure::NotReady }));
}

/// A start that fails without the process ending (its `name` refused) is down for that failure,
/// not for the ordinary line the engine printed before it.
#[test]
fn a_start_refused_after_an_ordinary_line_is_down_for_the_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = starting(dir.path(), &world);
    err(&mut wb, id, "Loaded model /models/b18.bin.gz");
    let pending = world.take(id);
    let n = pending.iter().find(|l| l.ends_with(" name")).expect("name sent first").split(' ').next().unwrap().to_string();
    out(&mut wb, id, &format!("?{n} unknown command"));
    out(&mut wb, id, "");
    assert_eq!(down(&mut wb), Some(DownReason::Message { text: "name: unknown command".into() }));
}

/// Each failure of the seat has its own number, also an immediate one with the same reason, so a
/// dismissed failure card does not hide the next.
#[test]
fn every_failure_of_the_seat_has_a_new_number() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    world.1.store(true, Ordering::SeqCst);
    let mut wb = workbench(dir.path(), &world);
    wb.switch_engine(0).unwrap();
    let first = wb.view(false).engine.down.expect("down");
    wb.restart_engine().unwrap();
    let second = wb.view(false).engine.down.expect("down again");
    assert_eq!(first.reason, second.reason, "the same launch error");
    assert_ne!(first.failure, second.failure);
}

/// A TensorRT KataGo tunes before it answers when its cache folder holds no cache yet, which it
/// writes only to its log file: the start says so from the launch on. With a cache, or another
/// backend, it does not.
#[test]
fn a_tensorrt_katago_without_a_tuning_cache_is_tuning_from_the_launch() {
    let home = tempfile::tempdir().unwrap();
    let tuning_at_start = |program: &str| {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
        let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), Vec::new());
        wb.set_auto_quick_analyze(false).unwrap();
        let command = format!("{program} gtp -override-config homeDataDir={}", home.path().display());
        let profile = EngineProfile { id: "kata".into(), name: "kata".into(), command, ..EngineProfile::default() };
        wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
        wb.start_engines();
        startup(&mut wb).unwrap().tuning
    };
    let tensorrt = "/opt/engines/windows-tensorrt-0123456789ab/katago";
    assert!(tuning_at_start(tensorrt), "no cache folder yet");
    std::fs::create_dir_all(home.path().join("trtcache")).unwrap();
    assert!(tuning_at_start(tensorrt), "an empty cache folder");
    std::fs::write(home.path().join("trtcache/trt-100900_gpu-1a2b3c4d_tune-0123456789ab_mx19x19_b8_fp16"), b"x").unwrap();
    assert!(!tuning_at_start(tensorrt), "a cache from an earlier run");
    std::fs::remove_dir_all(home.path().join("trtcache")).unwrap();
    assert!(!tuning_at_start("/opt/engines/windows-nvidia-0123456789ab/katago"), "CUDA does not tune");
}

/// A packaged KataGo this program refuses to start on too old a macOS is down for that refusal's
/// explanation, with both versions, so the interface words it as the failure dialog does, not
/// for the refusal's English log text.
#[test]
fn a_packaged_engine_refused_on_too_old_a_mac_is_down_for_the_explanation() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    // The resource store's layout: the receipt naming the asset beside the executable.
    let package = dir.path().join("packages/macos-arm64-0123456789ab");
    std::fs::create_dir_all(&package).unwrap();
    let zeros = "0".repeat(64);
    let receipt = format!(
        r#"{{"assetId":"macos-arm64","version":"1.18.2","archiveSha256":"{zeros}","executableSha256":"{zeros}","executable":"katago","executableSize":1,"source":"download","installedAt":0,"experimentalBackend":null}}"#
    );
    std::fs::write(package.join("resource.json"), receipt).unwrap();
    std::fs::write(package.join("katago"), b"x").unwrap();
    let mut wb = workbench(dir.path(), &world);
    wb.set_host_system(HostSystem { os: "macos".into(), version: Some("12.7.6".into()), ..HostSystem::default() });
    let command = format!("{} gtp", package.join("katago").display());
    let profile = EngineProfile { id: "kata".into(), name: "kata".into(), command, ..EngineProfile::default() };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    assert!(world.0.lock().unwrap().is_empty(), "no process is started");
    let too_old = StartupDiagnosis::MacOsTooOld { minimum: "15.0".into(), actual: "12.7.6".into() };
    assert_eq!(down(&mut wb), Some(DownReason::Diagnosis { diagnosis: too_old }));
}

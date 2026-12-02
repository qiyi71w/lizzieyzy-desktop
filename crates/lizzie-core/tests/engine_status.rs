//! 引擎设置's engine status (GLOSSARY 运行中的引擎, 默认引擎): the foreground engine once it is ready,
//! else the default engine — also while another engine is still loading in the foreground — read
//! through the public `Workbench` operations with controlled GTP processes.

use std::sync::{Arc, Mutex};

use lizzie_core::api::EngineStatusView;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::engine::ssh::SshSettings;
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;

/// Launched processes and the lines each has not answered yet.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Vec<(InstanceId, Vec<String>)>>>);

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
        self.0 .0.lock().unwrap().push((id, Vec::new()));
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nkata-analyze\nstop";

/// Answers every command of `id` as KataGo, until it asks nothing more.
fn serve(wb: &mut Workbench, world: &World, id: InstanceId) {
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return;
        }
        for line in pending {
            wb.engine_input(id, EngineInput::Stdout(String::new()));
            let (n, cmd) = line.split_once(' ').unwrap();
            let reply = match cmd.split(' ').next().unwrap() {
                "name" => "KataGo",
                "version" => "1.16.4",
                "list_commands" => KATA,
                _ => "",
            };
            wb.engine_input(id, EngineInput::Stdout(format!("={n} {reply}")));
            if !cmd.starts_with("kata-analyze") {
                wb.engine_input(id, EngineInput::Stdout(String::new()));
            }
        }
    }
}

fn profile(id: &str, command: &str, is_default: bool) -> EngineProfile {
    EngineProfile { id: id.into(), name: id.into(), command: command.into(), is_default, ..EngineProfile::default() }
}

fn workbench(dir: &std::path::Path, world: &World, engines: Vec<EngineProfile>) -> Workbench {
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    wb
}

fn status(wb: &Workbench) -> Option<EngineStatusView> {
    wb.resource_snapshot().engine_status
}

#[test]
fn without_engine_entries_there_is_no_status() {
    let dir = tempfile::tempdir().unwrap();
    let wb = workbench(dir.path(), &World::default(), Vec::new());
    assert_eq!(status(&wb), None);
}

#[test]
fn the_default_engine_until_another_engine_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let engines = vec![
        profile("other", "/opt/katago gtp -model /w/other.bin.gz -config /c/other.cfg", false),
        profile("main", "/opt/katago gtp -model /w/main.bin.gz -config /c/main.cfg", true),
    ];
    let mut wb = workbench(dir.path(), &world, engines);
    let stopped = EngineStatusView {
        index: 1,
        name: "main".into(),
        running: false,
        default_index: 1,
        default_name: "main".into(),
        remote: false,
        katago: true,
        executable: Some("/opt/katago".into()),
        weight: Some("/w/main.bin.gz".into()),
        model_name: None,
        config: Some("/c/main.cfg".into()),
    };
    assert_eq!(status(&wb), Some(stopped.clone()), "nothing runs: the default engine");
    // A non-default engine loading in the foreground is not running yet.
    wb.switch_engine(0).unwrap();
    let id = world.last();
    assert!(!wb.view(false).engine.foreground.expect("the loading engine holds the seat").ready);
    assert_eq!(status(&wb), Some(stopped), "loading another engine: still the default engine");
    serve(&mut wb, &world, id);
    assert!(wb.view(false).engine.foreground.unwrap().ready);
    let running = status(&wb).unwrap();
    assert_eq!(
        (running.index, running.name.as_str(), running.running, running.default_index, running.default_name.as_str()),
        (0, "other", true, 1, "main"),
    );
    assert_eq!(
        (running.weight.as_deref(), running.config.as_deref(), running.katago),
        (Some("/w/other.bin.gz"), Some("/c/other.cfg"), true),
    );
}

#[test]
fn without_a_marked_default_the_first_entry_is_the_default_engine() {
    let dir = tempfile::tempdir().unwrap();
    let engines = vec![profile("first", "leelaz -g -w /w/lz.gz", false), profile("second", "/opt/katago gtp", false)];
    let wb = workbench(dir.path(), &World::default(), engines);
    let s = status(&wb).unwrap();
    assert_eq!((s.index, s.name.as_str(), s.running, s.katago, s.remote), (0, "first", false, false, false));
    assert_eq!(s.executable.as_deref(), Some("leelaz"));
}

#[test]
fn a_remote_default_engine_names_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let remote = EngineProfile {
        ssh: Some(SshSettings { host: "gpu.example".into(), ..SshSettings::default() }),
        ..profile("remote", "katago gtp -model /w/remote.bin.gz -config /c/remote.cfg", true)
    };
    let wb = workbench(dir.path(), &World::default(), vec![remote]);
    let s = status(&wb).unwrap();
    assert_eq!((s.name.as_str(), s.running, s.remote), ("remote", false, true));
    assert_eq!((s.executable, s.weight, s.model_name, s.config), (None, None, None, None));
}

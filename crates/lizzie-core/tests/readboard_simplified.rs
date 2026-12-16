//! 棋盘同步工具(简易版) through the public `Workbench` operations with a recording helper host.
//! Independent expectations: Java `ReadBoard.startEngine`'s `javaReadBoard` branch and
//! `resolveJavaReadBoardWorkingDirectory` / `copyJavaReadBoardSupportFiles` (`wimi321/lizzieyzy-next`
//! `f718484e95d803247ea9a15b14e36de83595fa66`, `ReadBoard.java:491-528, 602-701`), its skipped
//! `checkVersion` and hosted-update announcement (`:782-783, 4546-4558`), and the language
//! resource `ReadBoard.language` (Thai sends a word the tool does not know, so it shows English).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lizzie_core::api::{EditCommand, ReadBoardCommand, ReadBoardNotice};
use lizzie_core::readboard::{simplified, HelperExit, HelperHost, HelperId, HelperInput, HelperKind, HelperLaunch};
use lizzie_core::record::{BoardSize, GameType, GomokuRule};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;

#[derive(Default)]
struct World {
    launched: Vec<(HelperId, HelperLaunch)>,
    sent: Vec<String>,
    refuse: bool,
    /// A stopped helper's process is still exiting: the test reports its exit
    /// (`Workbench::readboard_exited`). Otherwise it is gone when `stop` returns.
    exiting: bool,
    stopped: Vec<HelperId>,
}

#[derive(Clone, Default)]
struct Helpers(Arc<Mutex<World>>);

struct Host(Helpers);
impl HelperHost for Host {
    fn launch(&mut self, helper: HelperId, spec: &HelperLaunch) -> std::io::Result<()> {
        let mut world = self.0 .0.lock().unwrap();
        if world.refuse {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Permission denied"));
        }
        world.launched.push((helper, spec.clone()));
        Ok(())
    }
    fn send(&mut self, _: HelperId, line: &str) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().sent.push(line.to_string());
        Ok(())
    }
    fn stop(&mut self, helper: HelperId) -> bool {
        let mut world = self.0 .0.lock().unwrap();
        world.stopped.push(helper);
        world.exiting
    }
}

const JAR: &str = "readboard-1.6.2-shaded.jar";

/// The packaged runtime's launcher in tool directory `tool` (`java.exe` on Windows).
fn launcher(tool: &Path) -> PathBuf {
    tool.join("runtime").join("bin").join(if cfg!(windows) { "java.exe" } else { "java" })
}

/// A `readboard_java/` next to the program: the runtime's launcher, the jar and the help
/// documents (`runtime` and `jar` choose which of the first two exist).
fn install(base: &Path, runtime: bool, jar: bool) -> PathBuf {
    let dir = base.join("readboard_java");
    std::fs::create_dir_all(dir.join("runtime").join("bin")).unwrap();
    if runtime {
        std::fs::write(launcher(&dir), b"#!/bin/sh\n").unwrap();
    }
    if jar {
        std::fs::write(dir.join(JAR), b"PK").unwrap();
    }
    for (name, text) in [("help.docx", "zh"), ("help_en.docx", "en"), ("help_jp.docx", "ja")] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

struct Rig {
    wb: Workbench,
    helpers: Helpers,
    tool: PathBuf,
    data: PathBuf,
    _dir: tempfile::TempDir,
}

/// A workbench offering 棋盘同步工具(简易版); `config` is the settings file's text, `locale` the
/// system's.
fn rig(config: Option<&str>, locale: Option<&str>, runtime: bool, jar: bool) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("app");
    let tool = install(&base, runtime, jar);
    let config_dir = dir.path().join("config");
    if let Some(text) = config {
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("config.json"), text).unwrap();
    }
    let data = dir.path().join("data");
    let helpers = Helpers::default();
    let mut wb = Workbench::new(Storage::in_dirs(&config_dir, &data), locale, Box::new(NoEngines), vec![]);
    wb.set_auto_quick_analyze(false).unwrap();
    wb.set_readboard_host(Box::new(Host(helpers.clone())), HelperKind::Simplified, vec![dir.path().join("work"), base]);
    Rig { wb, helpers, tool, data, _dir: dir }
}

struct NoEngines;
impl lizzie_core::engine::runtime::Launcher for NoEngines {
    fn launch(
        &self,
        _: lizzie_core::engine::runtime::InstanceId,
        _: &lizzie_core::engine::gtp::LaunchSpec,
    ) -> std::io::Result<Box<dyn lizzie_core::engine::runtime::EngineIo>> {
        Err(std::io::Error::other("no engines here"))
    }
}

impl Rig {
    fn open(&mut self) {
        self.wb.readboard(ReadBoardCommand::Open).unwrap();
    }
    fn launches(&self) -> Vec<HelperLaunch> {
        self.helpers.0.lock().unwrap().launched.iter().map(|(_, l)| l.clone()).collect()
    }
    fn notices(&mut self) -> Vec<ReadBoardNotice> {
        self.wb.view(false).readboard.notices
    }
    fn warnings(&mut self) -> Vec<String> {
        self.wb.take_logs().into_iter().filter(|l| l.warn).map(|l| l.text).collect()
    }
}

/// Java's JVM arguments and the jar; in a Linux Wayland session the Robot property comes first.
fn jvm_and_jar_for(tool: &Path, wayland: bool) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if wayland {
        args.push("-Dawt.robot.screenshotMethod=dbusRemoteDesktop".to_string());
    }
    args.extend(
        [
            "-Dsun.java2d.uiScale=1.0",
            "--add-opens",
            "java.desktop/sun.awt=ALL-UNNAMED",
            "--add-opens",
            "java.desktop/java.awt=ALL-UNNAMED",
            "--add-opens",
            "java.base/java.lang=ALL-UNNAMED",
            "-jar",
        ]
        .map(String::from),
    );
    args.push(tool.join(JAR).display().to_string());
    args
}

/// Java's own arguments (macOS, X11, and the rig, which reports no Wayland session).
fn jvm_and_jar(tool: &Path) -> Vec<String> {
    jvm_and_jar_for(tool, false)
}

#[test]
fn only_a_linux_wayland_session_puts_the_robot_on_the_remote_desktop_portal() {
    use simplified::remote_desktop_robot as rd;
    // Wayland, told by the session type or by a Wayland display.
    assert!(rd("linux", Some("wayland"), None));
    assert!(rd("linux", None, Some("wayland-0")));
    assert!(rd("linux", Some("x11"), Some("wayland-0")));
    // X11 (or nothing known) without a Wayland display keeps Java's arguments.
    assert!(!rd("linux", Some("x11"), None));
    assert!(!rd("linux", None, None));
    assert!(!rd("linux", Some("tty"), Some("")));
    // macOS never, whatever its environment says.
    assert!(!rd("macos", Some("wayland"), Some("wayland-0")));
    assert!(!rd("macos", None, None));
}

#[test]
fn the_robot_property_is_given_in_a_wayland_session_and_javas_arguments_otherwise() {
    for wayland in [true, false] {
        let mut r = rig(None, Some("en-US"), true, true);
        r.wb.set_readboard_remote_desktop_robot(wayland);
        r.open();
        let launch = r.launches().pop().expect("started");
        let mut expected = jvm_and_jar_for(&r.tool, wayland);
        expected.extend(["en", "true", "12", "19", "19"].map(String::from));
        assert_eq!(launch.args, expected, "wayland {wayland}");
    }
}

#[test]
fn the_packaged_runtime_runs_the_jar_with_javas_arguments_in_the_user_data_directory() {
    // 界面字体大小 16 at a 1.5 display scale, a Thai interface and a 15x15 Gomoku record.
    let mut r = rig(Some(r#"{"appearance":{"frameFontSize":16}}"#), Some("th-TH"), true, true);
    let view = r.wb.view(false).readboard;
    assert_eq!((view.kind, view.available), (Some(HelperKind::Simplified), true));
    r.wb.edit(EditCommand::NewRecord {
        game_type: GameType::Gomoku,
        gomoku_rule: GomokuRule::Freestyle,
        size: Some(BoardSize { width: 15, height: 15 }),
        confirmed: None,
    })
    .unwrap();
    r.wb.set_readboard_display_scale(1.5);
    r.open();

    let launches = r.launches();
    assert_eq!(launches.len(), 1);
    let launch = &launches[0];
    assert_eq!(launch.program, launcher(&r.tool));
    let mut expected = jvm_and_jar(&r.tool);
    expected.extend(["en", "true", "24", "15", "15"].map(String::from));
    assert_eq!(launch.args, expected);
    let work = r.data.join("readboard_java");
    assert_eq!(launch.dir, work);
    for name in ["help.docx", "help_en.docx", "help_jp.docx"] {
        assert_eq!(std::fs::read(work.join(name)).unwrap(), std::fs::read(r.tool.join(name)).unwrap(), "{name}");
    }
    assert!(r.wb.view(false).readboard.running);
}

#[test]
fn a_chinese_go_record_sends_cn_and_its_board_and_help_documents_are_refreshed() {
    let mut r = rig(None, Some("zh-CN"), true, true);
    // The tool's own settings stay; a help document from another version is replaced, a current
    // one is left alone.
    let work = r.data.join("readboard_java");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("readboard_boofcv_config.txt"), "keep-sync-interval-millseconds 333\n").unwrap();
    std::fs::write(work.join("help.docx"), "older").unwrap();
    std::fs::write(work.join("help_en.docx"), "en").unwrap();
    r.open();

    let launch = r.launches().pop().expect("started");
    let mut expected = jvm_and_jar(&r.tool);
    expected.extend(["cn", "true", "12", "19", "19"].map(String::from));
    assert_eq!(launch.args, expected);
    assert_eq!(std::fs::read_to_string(work.join("help.docx")).unwrap(), "zh");
    assert_eq!(std::fs::read_to_string(work.join("readboard_boofcv_config.txt")).unwrap(), "keep-sync-interval-millseconds 333\n");
}

#[test]
fn missing_or_unreadable_help_documents_are_logged_while_the_tool_still_starts_and_copies_the_rest() {
    // Missing packaged help document: logged with file and reason, others still copied, tool launches.
    let mut r = rig(None, Some("en-US"), true, true);
    let missing = r.tool.join("help_en.docx");
    std::fs::remove_file(&missing).unwrap();
    r.open();

    assert_eq!(r.launches().len(), 1);
    assert!(r.wb.view(false).readboard.running);
    let work = r.data.join("readboard_java");
    assert_eq!(std::fs::read_to_string(work.join("help.docx")).unwrap(), "zh");
    assert_eq!(std::fs::read_to_string(work.join("help_jp.docx")).unwrap(), "ja");
    assert!(!work.join("help_en.docx").exists());
    let warnings = r.warnings();
    let expected_prefix = format!("readboard: copying a help document failed: {}:", missing.display());
    assert!(
        warnings.iter().any(|w| w.starts_with(&expected_prefix) && w.len() > expected_prefix.len() + 1),
        "{warnings:?}"
    );

    // Unreadable packaged help document (a directory where a file is expected): same behavior.
    let mut r = rig(None, Some("ja-JP"), true, true);
    let unreadable = r.tool.join("help_jp.docx");
    std::fs::remove_file(&unreadable).unwrap();
    std::fs::create_dir(&unreadable).unwrap();
    r.open();

    assert_eq!(r.launches().len(), 1);
    assert!(r.wb.view(false).readboard.running);
    let work = r.data.join("readboard_java");
    assert_eq!(std::fs::read_to_string(work.join("help.docx")).unwrap(), "zh");
    assert_eq!(std::fs::read_to_string(work.join("help_en.docx")).unwrap(), "en");
    assert!(!work.join("help_jp.docx").exists());
    let warnings = r.warnings();
    let expected_prefix = format!("readboard: copying a help document failed: {}:", unreadable.display());
    assert!(
        warnings.iter().any(|w| w.starts_with(&expected_prefix) && w.len() > expected_prefix.len() + 1),
        "{warnings:?}"
    );
}

#[test]
fn the_simplified_tool_gets_no_version_question_logging_contract_or_hosted_update() {
    let mut r = rig(None, None, true, true);
    r.open();
    let launch = r.launches().pop().expect("started");
    assert!(!launch.args.iter().any(|a| a.starts_with("--")
        && !a.starts_with("--add-opens")), "no logging arguments: {:?}", launch.args);
    // Whatever the tool prints first, the client never asks for a version or offers updates.
    let id = r.helpers.0.lock().unwrap().launched[0].0;
    for line in ["ready", "start 19 19", "sync"] {
        r.wb.readboard_input(id, HelperInput::Line(line.into()));
    }
    let sent = r.helpers.0.lock().unwrap().sent.clone();
    assert!(
        !sent.iter().any(|l| l == "version" || l.starts_with("readboardUpdate")),
        "sent {sent:?}"
    );
    let view = r.wb.view(false).readboard;
    assert!(view.syncing);
    assert_eq!(view.update_offer, None);
}

#[test]
fn without_its_runtime_or_its_jar_the_tool_is_unavailable_and_opening_says_so() {
    for (runtime, jar) in [(false, true), (true, false)] {
        let mut r = rig(None, None, runtime, jar);
        assert!(!r.wb.view(false).readboard.available, "runtime {runtime}, jar {jar}");
        r.open();
        assert!(r.launches().is_empty());
        assert_eq!(r.notices(), [ReadBoardNotice::SimplifiedMissing]);
        let warnings = r.warnings();
        assert!(warnings.iter().any(|w| w.contains("simplified board synchronization tool is missing") && w.contains(JAR)), "{warnings:?}");
    }
}

#[test]
fn a_tool_that_fails_to_start_is_reported_by_name_and_logged() {
    let mut r = rig(None, None, true, true);
    r.helpers.0.lock().unwrap().refuse = true;
    r.open();
    assert_eq!(r.notices(), [ReadBoardNotice::SimplifiedLoadFailed { detail: "Permission denied".into() }]);
    let warnings = r.warnings();
    let program = launcher(&r.tool).display().to_string();
    assert!(warnings.iter().any(|w| w.contains(&program) && w.contains("Permission denied")), "{warnings:?}");
    let view = r.wb.view(false).readboard;
    assert!(!view.running);
    // The next attempt starts it.
    r.helpers.0.lock().unwrap().refuse = false;
    r.open();
    assert_eq!(r.launches().len(), 1);
}

impl Rig {
    /// Opens the tool as a process whose exit the test reports; its lines arrive, then its
    /// output ends by itself.
    fn run_until_its_output_ends(&mut self, lines: &[&str]) -> HelperId {
        self.helpers.0.lock().unwrap().exiting = true;
        self.open();
        let id = self.helpers.0.lock().unwrap().launched.last().expect("started").0;
        for line in lines {
            self.wb.readboard_input(id, HelperInput::Line(line.to_string()));
        }
        self.wb.readboard_input(id, HelperInput::Ended { error: None });
        id
    }
}

fn failed(status: &str) -> HelperExit {
    HelperExit::Failed(status.to_string())
}

/// The runtime was created but never became the tool (a damaged jar, a runtime without its
/// modules): its own unsuccessful exit is the start failure, told once with what it printed.
#[test]
fn a_runtime_that_exits_unsuccessfully_right_after_starting_is_reported_once_and_logged() {
    let mut r = rig(None, None, true, true);
    let id = r.run_until_its_output_ends(&["Error occurred during initialization of VM", "Failed setting boot class path."]);
    assert!(!r.wb.view(false).readboard.running);
    assert_eq!(r.notices(), [], "the end of the output alone tells nothing yet");
    // Asked for again before its exit is known: that start waits, and still happens.
    r.open();
    r.warnings();

    assert!(r.wb.readboard_exited(id, failed("exit status: 1")));
    let expected = ReadBoardNotice::SimplifiedLoadFailed {
        detail: "Error occurred during initialization of VM Failed setting boot class path. (exit status: 1)".into(),
    };
    assert_eq!(r.notices(), [expected]);
    let warnings = r.warnings();
    assert!(
        warnings.iter().any(|w| w.contains("ended unsuccessfully: exit status: 1")
            && w.contains("Error occurred during initialization of VM | Failed setting boot class path.")),
        "{warnings:?}"
    );
    assert_eq!(r.launches().len(), 2, "the start that waited");

    assert!(!r.wb.readboard_exited(id, failed("exit status: 1")), "a repeated report");
    assert_eq!(r.notices(), [], "told once");
}

/// Once the tool spoke its protocol, what the runtime printed before is no reason any more: a
/// later breakdown is told with its exit status alone.
#[test]
fn a_tool_that_breaks_down_while_running_is_reported_with_its_exit_status() {
    let mut r = rig(None, None, true, true);
    let id = r.run_until_its_output_ends(&[
        "java.io.FileNotFoundException: readboard_boofcv_config.txt (No such file or directory)",
        "\tat boardsync.Config.readConfig(Config.java:102)",
        "nobothSync",
        "playponder on",
    ]);
    assert!(r.wb.readboard_exited(id, failed("signal: 6 (SIGABRT)")));
    assert_eq!(r.notices(), [ReadBoardNotice::SimplifiedLoadFailed { detail: "signal: 6 (SIGABRT)".into() }]);
    let warnings = r.warnings();
    assert!(warnings.iter().any(|w| w.contains("ended unsuccessfully: signal: 6 (SIGABRT)")), "{warnings:?}");
}

/// The user closing the tool (it exits successfully) and the host ending a process that closed
/// its output without leaving are not failures.
#[test]
fn a_tool_that_is_closed_gives_no_notice() {
    for exit in [HelperExit::Success, HelperExit::Killed] {
        let mut r = rig(None, None, true, true);
        let id = r.run_until_its_output_ends(&["nobothSync", "playponder on"]);
        assert!(!r.wb.readboard_exited(id, exit.clone()), "{exit:?}");
        assert_eq!(r.notices(), [], "{exit:?}");
        assert_eq!(r.warnings(), [] as [String; 0], "{exit:?}");
        // It opens again at once.
        r.open();
        assert_eq!(r.launches().len(), 2);
    }
}

/// A tool the program itself stopped (replaced by a reopen, or at application exit) may leave
/// with any status: that is no failure of the tool.
#[test]
fn a_tool_the_program_stopped_gives_no_notice_whatever_its_exit_status() {
    // Replaced: the reopen stops it and its successor starts when it has exited.
    let mut r = rig(None, None, true, true);
    r.helpers.0.lock().unwrap().exiting = true;
    r.open();
    let first = r.helpers.0.lock().unwrap().launched[0].0;
    r.open();
    assert_eq!(r.helpers.0.lock().unwrap().stopped, [first]);
    // Its late end of output is not its own end either.
    r.wb.readboard_input(first, HelperInput::Ended { error: None });
    assert!(r.wb.readboard_exited(first, failed("exit status: 143")));
    assert_eq!(r.launches().len(), 2);
    assert_eq!(r.notices(), []);
    assert_eq!(r.warnings(), [] as [String; 0]);

    // Application exit.
    let second = r.helpers.0.lock().unwrap().launched[1].0;
    r.wb.readboard_shutdown();
    assert!(!r.wb.readboard_exited(second, failed("exit status: 1")));
    assert_eq!(r.notices(), []);
    assert_eq!(r.warnings(), [] as [String; 0]);
}

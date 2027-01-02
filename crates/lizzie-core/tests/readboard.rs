//! 棋盘同步工具 through the public `Workbench` operations with a scripted helper and a controlled
//! KataGo. Independent expectations: Java `ReadBoard.java` (launch arguments 6747-6780, stale
//! helper output, `place` after a local move 6459-6512), the GMA hand
//! (`ReadBoardGmaPreparation`, `Leelaz.genmoveAnalyzeForReadBoard`, its restore barrier and
//! `engineStateUnrestored` quarantine, Leelaz.java:15320-15343, 21614-21676) and the refusal of
//! an automatic engine restart while GMA holds the engine (Leelaz.java:2121-2126). The
//! 棋盘同步工具(简易版) session at the end replays the real jar's lines recorded on X11
//! (`fixtures/readboard_java/x11-sync.tsv`).

#[path = "support/seal.rs"]
mod seal;

#[path = "support/folder_tasks.rs"]
mod folder_tasks;

#[path = "support/journal.rs"]
mod journal;
use lizzie_core::diagnostics::journal::Event as LogEvent;
use lizzie_core::diagnostics::journal::Notice as LogKind;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use lizzie_core::api::{
    BatchMode, Command, CommandResult, EditCommand, GameCommand, GameKind, ImportStatus, ImportTarget, LeaseAvailabilityView, OnlineCommand, OnlineJob,
    OpenSource, PageBoard, PageReport, PonderingNoticeDecision, ReadBoardCommand, ReadBoardNotice, TsumegoAnalysis, TsumegoCommand, TsumegoMode, TsumegoPhase,
};
use lizzie_core::browse::Navigation;
use lizzie_core::engine::cloud::{CloudLaunch, CloudProvider};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::online::OnlineText;
use lizzie_core::readboard::{HelperExit, HelperHost, HelperId, HelperInput, HelperKind, HelperLaunch};
use lizzie_core::record::{NodeKind, Point, Stone, ROOT};
use lizzie_core::settings::{AutoAnalysisSettings, GameSettings, Onboarding, Storage};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::web_board::parse_client_message;
use lizzie_core::workbench::Workbench;

// ------------------------------------------------------------------------ scripted helper

#[derive(Default)]
struct HelperWorld {
    launched: Vec<(HelperId, HelperLaunch)>,
    sent: Vec<(HelperId, String)>,
    stopped: Vec<HelperId>,
    /// A stopped helper's process is still exiting: its exit is reported by the test
    /// (`Workbench::readboard_exited`). Otherwise it is gone when `stop` returns.
    exiting: bool,
}

#[derive(Clone, Default)]
struct Helpers(Arc<Mutex<HelperWorld>>);

impl Helpers {
    fn last(&self) -> HelperId {
        self.0.lock().unwrap().launched.last().expect("a helper was started").0
    }
    fn sent_to(&self, helper: HelperId) -> Vec<String> {
        self.0.lock().unwrap().sent.iter().filter(|(h, _)| *h == helper).map(|(_, l)| l.clone()).collect()
    }
}

struct Host(Helpers);
impl HelperHost for Host {
    fn launch(&mut self, helper: HelperId, spec: &HelperLaunch) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().launched.push((helper, spec.clone()));
        Ok(())
    }
    fn send(&mut self, helper: HelperId, line: &str) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().sent.push((helper, line.to_string()));
        Ok(())
    }
    fn stop(&mut self, helper: HelperId) -> bool {
        let mut world = self.0 .0.lock().unwrap();
        world.stopped.push(helper);
        world.exiting
    }
}

// ------------------------------------------------------------------------ controlled engine

#[derive(Default)]
struct Process {
    id: InstanceId,
    sent: Vec<String>,
}
#[derive(Clone, Default)]
struct Engines(Arc<Mutex<Vec<Process>>>);
impl Engines {
    fn take(&self, id: InstanceId) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().iter_mut().find(|p| p.id == id).unwrap().sent)
    }
    fn last(&self) -> InstanceId {
        self.0.lock().unwrap().last().unwrap().id
    }
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}
struct Io(Engines, InstanceId);
impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().iter_mut().find(|p| p.id == self.1).unwrap().sent.push(line.into());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}
struct Launch(Engines);
impl Launcher for Launch {
    fn launch(&self, id: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0 .0.lock().unwrap().push(Process { id, ..Process::default() });
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nset_position\nundo\nkata-analyze\n\
kata-set-rules\nkata-get-rules\nkata-get-param\nkata-set-param\nkata-genmove_analyze\ngenmove\nstop";
const RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;

struct Rig {
    wb: Workbench,
    engines: Engines,
    helpers: Helpers,
    engine: InstanceId,
    /// Engine commands left unanswered: (gtp id, command).
    held: Vec<(String, String)>,
    analyzing: bool,
    _dir: tempfile::TempDir,
}

fn out(wb: &mut Workbench, id: InstanceId, text: &str) {
    wb.engine_input(id, EngineInput::Stdout(text.into()));
}

impl Rig {
    fn new() -> Rig {
        Rig::with_engine(EngineProfile { name: "KataGo".into(), command: "/opt/katago gtp".into(), ..EngineProfile::default() })
    }

    fn with_engine(profile: EngineProfile) -> Rig {
        Rig::with_tool(profile, HelperKind::Native)
    }

    /// 棋盘同步工具(简易版) (macOS and Linux): its runtime's launcher (`java.exe` where the program
    /// runs on Windows) and its jar next to the program.
    fn simplified() -> Rig {
        Rig::with_tool(EngineProfile { name: "KataGo".into(), command: "/opt/katago gtp".into(), ..EngineProfile::default() }, HelperKind::Simplified)
    }

    fn with_tool(profile: EngineProfile, kind: HelperKind) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("app");
        match kind {
            HelperKind::Native => {
                std::fs::create_dir_all(base.join("readboard")).unwrap();
                std::fs::write(base.join("readboard").join("readboard.exe"), b"helper").unwrap();
            }
            HelperKind::Simplified => {
                let tool = base.join("readboard_java");
                let launcher = tool.join("runtime").join("bin").join(if cfg!(windows) { "java.exe" } else { "java" });
                std::fs::create_dir_all(launcher.parent().unwrap()).unwrap();
                std::fs::write(launcher, b"#!/bin/sh\n").unwrap();
                std::fs::write(tool.join("readboard-1.6.2-shaded.jar"), b"PK").unwrap();
            }
        }
        let engines = Engines::default();
        let helpers = Helpers::default();
        let mut wb = Workbench::new(
            Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
            None,
            Box::new(Launch(engines.clone())),
            vec![],
        );
        wb.set_auto_quick_analyze(false).unwrap();
        wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
        wb.set_readboard_host(Box::new(Host(helpers.clone())), kind, vec![PathBuf::from(&base)]);
        wb.start_engines();
        let engine = engines.last();
        let mut r = Rig { wb, engines, helpers, engine, held: Vec::new(), analyzing: false, _dir: dir };
        r.serve(&|_| None);
        r
    }

    /// Answers what the engine was sent; `kata-genmove_analyze` is held. `answer` may give a
    /// reply (`?…` for a failure) or "HOLD".
    fn serve(&mut self, answer: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
        let mut seen = Vec::new();
        loop {
            let pending = self.engines.take(self.engine);
            if pending.is_empty() {
                return seen;
            }
            for line in pending {
                let (id, cmd) = line.split_once(' ').unwrap();
                seen.push(cmd.to_string());
                if std::mem::take(&mut self.analyzing) {
                    out(&mut self.wb, self.engine, "");
                }
                if cmd.starts_with("kata-genmove_analyze") {
                    self.held.push((id.to_string(), cmd.to_string()));
                    continue;
                }
                if let Some(text) = answer(cmd) {
                    if text == "HOLD" {
                        self.held.push((id.to_string(), cmd.to_string()));
                    } else {
                        self.reply(id, &text);
                    }
                    continue;
                }
                if cmd.starts_with("kata-analyze") {
                    out(&mut self.wb, self.engine, &format!("={id}"));
                    self.analyzing = true;
                    continue;
                }
                let text = match cmd.split(' ').next().unwrap() {
                    "name" => "KataGo",
                    "version" => "1.18.2",
                    "list_commands" => KATA,
                    "kata-get-rules" => RULES,
                    "kata-get-param" => match cmd.split(' ').nth(1) {
                        Some("ponderingEnabled") => "false",
                        Some("maxTime") => "1e+20",
                        _ => "1000000",
                    },
                    _ => "",
                };
                self.reply(id, text);
            }
        }
    }

    fn reply(&mut self, id: &str, text: &str) {
        match text.strip_prefix('?') {
            Some(error) => out(&mut self.wb, self.engine, &format!("?{id} {error}")),
            None => out(&mut self.wb, self.engine, &format!("={id} {text}")),
        }
        out(&mut self.wb, self.engine, "");
    }

    /// KataGo's `kata-genmove_analyze` answer: info lines, then `play <vertex>`.
    fn answer_genmove(&mut self, vertex: &str) {
        let at = self.held.iter().position(|(_, c)| c.starts_with("kata-genmove_analyze")).expect("a held GMA request");
        let (id, _) = self.held.remove(at);
        out(&mut self.wb, self.engine, &format!("={id}"));
        out(&mut self.wb, self.engine, &format!("info move {vertex} visits 10 winrate 0.5 scoreLead 0.1 prior 0.2 order 0 pv {vertex}"));
        out(&mut self.wb, self.engine, &format!("play {vertex}"));
        out(&mut self.wb, self.engine, "");
    }

    fn open(&mut self) -> HelperId {
        assert_eq!(self.wb.readboard(ReadBoardCommand::Open).unwrap(), CommandResult::Done);
        self.helpers.last()
    }

    fn line(&mut self, helper: HelperId, line: &str) -> bool {
        self.wb.readboard_input(helper, HelperInput::Line(line.to_string()))
    }

    fn lines(&mut self, helper: HelperId, lines: &[&str]) {
        for l in lines {
            self.line(helper, l);
        }
    }

    /// A 19×19 frame: `stones` as (x, y, code) with Java's codes (1 black, 2 white, 3/4 the
    /// marked last move), then `end`.
    fn frame(&mut self, helper: HelperId, stones: &[(usize, usize, u8)]) {
        for y in 0..19 {
            let mut row = vec!["0".to_string(); 19];
            for &(sx, sy, code) in stones {
                if sy == y {
                    row[sx] = code.to_string();
                }
            }
            self.line(helper, &format!("re={}", row.join(",")));
        }
        self.line(helper, "end");
    }

    fn main_line(&self) -> Vec<(Stone, Point)> {
        let rec = &self.wb.document().record;
        let mut node = ROOT;
        let mut moves = Vec::new();
        while let Some(c) = rec.main_child(node) {
            if let NodeKind::Move { color, point } = rec.node(c).kind {
                moves.push((color, point));
            }
            node = c;
        }
        moves
    }

    fn lease(&mut self) -> LeaseAvailabilityView {
        self.wb.view(false).engine.lease
    }
}

#[test]
fn revocation_after_helper_exit_retries_a_failed_save_on_shutdown() {
    use lizzie_core::api::CaptureAction;
    use lizzie_core::settings::{BoardCaptureSettings, CaptureConsent};
    let mut r = Rig::new();
    let file = r.wb.storage().config_dir.join("board-capture.json");
    let allowed = BoardCaptureSettings { consent: CaptureConsent::Allowed, ..Default::default() };
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_vec(&allowed).unwrap()).unwrap();
    let revoke = ReadBoardCommand::Capture {
        connection: Some("stale".into()), process_session_id: "old".into(), generation: 0, session: 0, action: CaptureAction::Revoke,
    };
    r.wb.readboard(revoke).unwrap();
    let failed = r.wb.capture_save().unwrap();
    r.wb.finish_capture_save(failed, false);
    assert!(r.wb.view(false).readboard.capture.unwrap().unsaved_denial);
    let retry = r.wb.close_capture().unwrap();
    retry.write().unwrap();
    let saved: BoardCaptureSettings = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(saved.consent, CaptureConsent::Denied);
}

// The native launch requires an absolute Windows path for its private log directory.
#[cfg(windows)]
#[test]
fn history_requires_a_bound_offer_and_rejects_stale_grants() {
    use lizzie_core::api::CaptureAction;
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "readboardLoggingV1 P1 on off off healthy 0"]);
    let lines = r.helpers.sent_to(h);
    let offer = lines.iter().find_map(|s| s.strip_prefix("readboardJournalOpen P1 ")).unwrap();
    r.line(h, &format!("readboardJournalReady P1 {offer} 1798541045214132499 3"));
    let peer = "P1 1798541045214132499 3";
    let nonce = "d017a42710024e6ba4fde03ee8fda47c";
    let last = |r: &Rig| r.helpers.sent_to(h).pop().unwrap();
    assert_eq!(last(&r), format!("readboardHistoryOpen {peer} 1"));
    let ready = format!("readboardHistoryReady {peer} 1 {nonce} 2");
    for wrong in [ready.replace(" 3 ", " 4 "), ready.replace("P1", "P2"), ready.replace(nonce, "test")] {
        assert!(!r.line(h, &wrong));
    }
    assert!(r.line(h, &ready));
    let set = format!("readboardHistorySet {peer} {nonce}");
    assert_eq!(last(&r), format!("{set} 2 1 off 2147483648 7 0"));
    let command = |generation, action| ReadBoardCommand::Capture {
        connection: Some(h.to_string()), process_session_id: "P1".into(), generation, session: 0, action,
    };
    let allow = command(1, CaptureAction::Allow);
    r.wb.readboard(allow.clone()).unwrap();
    let save = r.wb.capture_save().unwrap();
    assert_eq!(last(&r), format!("{set} 2 1 off 2147483648 7 0"));
    save.write().unwrap();
    r.wb.finish_capture_save(save, true);
    assert_eq!(last(&r), format!("{set} 3 2 normal 2147483648 7 0"));
    let observed = format!("readboardHistoryObserved {peer} {nonce} 3 2 normal ready 2 2147483648 7 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1");
    assert!(!r.line(h, &observed.replace(nonce, "00000000000000000000000000000000")));
    assert!(r.line(h, &observed));
    r.wb.readboard(command(2, CaptureAction::Revoke)).unwrap();
    let refusal = r.wb.capture_save().unwrap();
    r.wb.finish_capture_save(refusal, false);
    assert!(r.wb.view(false).readboard.capture.unwrap().unsaved_denial);
    assert!(!r.line(h, &observed));
    assert!(!r.line(h, &ready));
    assert_eq!(r.wb.readboard(allow.clone()).unwrap(), CommandResult::Unchanged);
    assert_eq!(last(&r), format!("{set} 4 3 off 2147483648 7 0"));
    r.open();
    assert_eq!(r.wb.readboard(allow).unwrap(), CommandResult::Unchanged);
    assert_eq!(r.wb.readboard(command(2, CaptureAction::Revoke)).unwrap(), CommandResult::Done);
    let refusal = r.wb.capture_save().unwrap();
    refusal.write().unwrap();
    r.wb.finish_capture_save(refusal, true);
    assert!(!r.wb.view(false).readboard.capture.unwrap().unsaved_denial);
}
fn p(x: u16, y: u16) -> Point {
    Point { x, y }
}

/// A helper syncing both ways with GMA armed for Black on an empty board, its first hand asked.
fn gma_rig() -> (Rig, HelperId) {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "play>black>5 100 0 gma"]);
    r.frame(h, &[]);
    (r, h)
}

/// The 自建算力 engine (`remote-compute://custom-websocket`), here answering as KataGo through the
/// controlled process; its real adapter rejects `ponderingEnabled` (`kata-get-param` and
/// `kata-set-param` answer `unknown parameter`).
fn websocket_rig() -> Rig {
    let cloud = CloudLaunch { provider: CloudProvider::Custom, identifier: String::new(), args: String::new(), url: "ws://127.0.0.1:9/analysis".into() };
    Rig::with_engine(EngineProfile {
        name: "Custom Compute".into(),
        command: "remote-compute://custom-websocket".into(),
        cloud: Some(cloud),
        ..EngineProfile::default()
    })
}

fn websocket_adapter(cmd: &str) -> Option<String> {
    cmd.contains("ponderingEnabled").then(|| "?unknown parameter".to_string())
}

/// GMA armed for Black on an empty board, the helper having asked for pondering or not.
fn arm_gma(r: &mut Rig, ponder: bool) -> HelperId {
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", if ponder { "playpon on" } else { "playpon off" }, "play>black>5 100 0 gma"]);
    r.frame(h, &[]);
    h
}

fn pondering_notice(r: &mut Rig) -> Option<u64> {
    r.wb.view(false).readboard.pondering_notice
}

fn answer(r: &mut Rig, generation: u64, decision: PonderingNoticeDecision) {
    let op = ReadBoardCommand::AnswerPonderingNotice { generation, decision };
    assert_eq!(r.wb.readboard(op).unwrap(), CommandResult::Done);
}

// ------------------------------------------------------------------------ helper lifecycle

#[test]
fn the_helper_starts_with_java_arguments_and_a_replaced_helper_is_ignored() {
    let mut r = Rig::new();
    let first = r.open();
    let spec = r.helpers.0.lock().unwrap().launched[0].1.clone();
    assert_eq!(&spec.args[..7], ["yzy", " ", " ", " ", "0", "cn", "-1"], "{:?}", spec.args);
    assert!(spec.program.ends_with("readboard/readboard.exe"));
    r.line(first, "ready");
    let sent = r.helpers.sent_to(first);
    assert_eq!(&sent[..3], ["version", "readboardUpdateSupported", "readboardUpdatePackageV2Supported"]);
    assert!(sent[3].starts_with("analysisState "), "{sent:?}");

    // Opening again closes the running helper first (`quit`, then stopped).
    let second = r.open();
    assert_ne!(first, second);
    assert_eq!(r.helpers.sent_to(first).last().map(String::as_str), Some("quit"));
    assert!(r.helpers.0.lock().unwrap().stopped.contains(&first));

    // The old helper's late lines and end change nothing of its successor's sync.
    assert!(!r.line(first, "sync"));
    assert!(!r.wb.readboard_input(first, HelperInput::Ended { error: None }));
    r.line(second, "sync");
    assert!(r.wb.view(false).readboard.syncing);
    r.frame(first, &[(3, 3, 3)]);
    assert!(r.main_line().is_empty(), "an old helper's frame never reaches the record");
}

/// Java `beginHostedReadBoardUpdate` / `queueReadBoardRestart`: while an accepted update is being
/// installed, opening the tool again starts nothing; the installer's restart is the only one.
#[test]
fn opening_the_tool_during_an_update_install_does_not_start_a_second_helper() {
    let mut r = Rig::new();
    let first = r.open();
    r.lines(first, &["ready", "version 230616"]);
    let zip_path = r._dir.path().join("readboard-github-release-v3.2.1.zip");
    {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        for (name, content) in [
            ("readboard.exe", "new-exe"),
            ("readboard.dll", "new-dll"),
            ("readboard.runtimeconfig.json", "{}"),
            ("readboard.deps.json", "{}"),
            ("language_cn.txt", "cn"),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    r.line(first, &format!("readboardUpdateReady\tv3.2.1\t{}", zip_path.display()));
    assert_eq!(r.wb.view(false).readboard.update_offer.as_deref(), Some("v3.2.1"));
    r.wb.readboard(ReadBoardCommand::AnswerUpdate { accept: true }).unwrap();
    let install = r.wb.take_readboard_install().expect("an accepted update is installed");

    // The user opens the tool while the installer runs: nothing starts.
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1, "no helper starts during the install");

    let result = install.run();
    r.wb.finish_readboard_install(install, result);
    let world = r.helpers.0.lock().unwrap();
    assert_eq!(world.launched.len(), 2, "the installer restarts the helper once");
    let current = world.launched[1].0;
    assert!(
        world.launched.iter().all(|(id, _)| *id == current || world.stopped.contains(id)),
        "every helper but the current one was stopped"
    );
}

/// 同步时不播放落子声: moves the helper syncs into the record make no stone sound.
#[test]
fn synced_moves_are_silent_when_sync_sounds_are_off() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync"]);
    r.wb.view(false);
    r.frame(h, &[(3, 3, 3)]);
    assert_eq!(r.main_line().len(), 1);
    assert!(r.wb.view(false).sounds.is_empty(), "no sound while syncing with the option on");

    r.wb.readboard(ReadBoardCommand::SetNoSoundInSync { enabled: false }).unwrap();
    r.frame(h, &[(3, 3, 1), (15, 3, 4)]);
    assert_eq!(r.main_line().len(), 2);
    assert!(!r.wb.view(false).sounds.is_empty(), "the stone sounds with the option off");
}

#[test]
fn without_the_helper_program_the_menu_says_so() {
    let mut r = Rig::new();
    std::fs::remove_file(r._dir.path().join("app/readboard/readboard.exe")).unwrap();
    assert!(!r.wb.view(false).readboard.available);
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert!(r.helpers.0.lock().unwrap().launched.is_empty());
    let notices = r.wb.view(false).readboard.notices;
    assert_eq!(notices, [ReadBoardNotice::Message { key: "FunctionSearch.unavailable.readBoard".into(), args: vec![] }]);
}

#[test]
fn synced_frames_become_moves_and_a_local_move_is_clicked_on_the_target() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
    r.frame(h, &[(3, 3, 3)]);
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3))]);
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(15, 15), color: None }).unwrap();
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3)), (Stone::White, p(15, 15))]);
    assert_eq!(r.helpers.sent_to(h).last().map(String::as_str), Some("place 15 15"));

    // While that `place` is unconfirmed, another local move is dropped.
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(16, 16), color: None }).unwrap();
    assert_eq!(r.main_line().len(), 2);
    // The frame showing the stone confirms it; the next move goes out again.
    r.frame(h, &[(3, 3, 1), (15, 15, 4)]);
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(16, 16), color: None }).unwrap();
    assert_eq!(r.helpers.sent_to(h).last().map(String::as_str), Some("place 16 16"));
}

/// With either tool a variation at an earlier move stays here; at the game's end the next move is
/// clicked again.
#[test]
fn a_variation_at_an_earlier_move_is_not_clicked_on_the_target() {
    for mut r in [Rig::new(), Rig::simplified()] {
        let h = r.open();
        r.lines(h, &["ready", "start 19 19", "bothSync", "sync"]);
        r.frame(h, &[(15, 3, 3)]);
        r.frame(h, &[(15, 3, 1), (3, 15, 4)]);
        r.wb.navigate(Navigation::Last);
        let (game, kept) = (r.main_line(), moves_kept(&r));
        assert_eq!(game.len(), 2);
        r.wb.navigate(Navigation::Back(1));
        play(&mut r, 15, 15);
        r.wb.engine_tick(Instant::now() + ACK_TIMEOUT);
        assert_eq!(places(&r, h), [""; 0]);
        assert_eq!(moves_kept(&r), kept + 1, "the variation stays");
        r.frame(h, &[(15, 3, 1), (3, 15, 4)]);
        assert_eq!(r.main_line(), game);

        r.wb.navigate(Navigation::MainTrunk);
        r.wb.navigate(Navigation::Last);
        play(&mut r, 3, 3);
        assert_eq!(places(&r, h), ["place 3 3"]);
    }
}

#[test]
fn one_way_sync_keeps_local_moves_off_the_synced_line() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync"]);
    r.frame(h, &[(3, 3, 3)]);
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(15, 15), color: None }).unwrap();
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3))], "the click is a variation");
    assert!(!r.helpers.sent_to(h).iter().any(|l| l.starts_with("place")));
    // The next synced move continues the main line.
    r.frame(h, &[(3, 3, 1), (16, 3, 4)]);
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3)), (Stone::White, p(16, 3))]);
}

// ------------------------------------------------------------------------ GMA

#[test]
fn a_gma_hand_plays_its_move_and_cleared_gma_gives_the_parameters_back() {
    let (mut r, h) = gma_rig();
    let sent = r.serve(&|_| None);
    for get in ["kata-get-param ponderingEnabled", "kata-get-param maxTime", "kata-get-param maxVisits"] {
        assert!(sent.iter().any(|c| c == get), "{get}: {sent:?}");
    }
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 5"), "{sent:?}");
    assert!(sent.iter().any(|c| c == "kata-set-param maxVisits 100"), "{sent:?}");
    assert!(r.held.iter().any(|(_, c)| c.starts_with("kata-genmove_analyze B")), "{:?}", r.held);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
    // Engine modes are refused while GMA holds the engine.
    let start = Command::Game {
        op: GameCommand::Start { kind: GameKind::Genmove, settings: GameSettings::default(), autoplay: None, engine: None },
    };
    assert_eq!(
        r.wb.game_gate(&start),
        Some(CommandResult::Refused { message_key: "AnalysisSettings.reuseStatus.readboard_gma".into() })
    );
    assert_eq!(
        r.wb.game_gate(&Command::RestartEngine),
        Some(CommandResult::Refused { message_key: "AnalysisSettings.reuseStatus.existing_lease".into() }),
        "a hand in flight holds the engine"
    );

    r.answer_genmove("Q16");
    r.serve(&|_| None);
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);
    assert_eq!(r.helpers.sent_to(h).last().map(String::as_str), Some("place 15 3"));
    assert_eq!(r.wb.game_gate(&Command::RestartEngine), None, "between hands the engine may be restarted");

    // `stopsync` clears GMA: the original parameters go back and the engine is free again.
    r.line(h, "stopsync");
    let sent = r.serve(&|_| None);
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 1e+20"), "{sent:?}");
    assert!(sent.iter().any(|c| c == "kata-set-param maxVisits 1000000"), "{sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
    assert_eq!(r.wb.view(false).readboard.gma, None);
}

#[test]
fn a_refused_parameter_leaves_the_engine_unrestored_until_it_is_restarted() {
    let (mut r, h) = gma_rig();
    r.serve(&|c| c.starts_with("kata-set-param maxTime").then(|| "?unknown parameter".to_string()));
    assert_eq!(r.lease(), LeaseAvailabilityView::EngineStateUnrestored);
    assert!(r.held.is_empty(), "no move is asked from an unrestored engine");
    // A new frame does not start another hand with the quarantined engine.
    r.frame(h, &[(3, 3, 4)]);
    r.frame(h, &[(3, 3, 2), (15, 15, 4)]);
    r.serve(&|_| None);
    assert!(r.held.is_empty());
    // The way out is restarting the engine; the old instance cannot touch its successor.
    let old = r.engine;
    assert_eq!(r.wb.game_gate(&Command::RestartEngine), None);
    r.wb.restart_engine().unwrap();
    r.engine = r.engines.last();
    assert_ne!(r.engine, old);
    out(&mut r.wb, old, "=99 late");
    r.serve(&|_| None);
    assert_ne!(r.lease(), LeaseAvailabilityView::EngineStateUnrestored);
}

/// `notifyAutoPlay` (Leelaz.java:8488-8491): with GMA armed, the analysis asked before it may
/// still report enough visits, but only GMA's own request moves; nothing is clicked on the target.
#[test]
fn analysis_reported_after_gma_is_armed_makes_no_move() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
    r.serve(&|_| None);
    assert!(r.analyzing, "the analysis of the empty board is reporting");
    r.line(h, "play>black>3 200 0 gma");
    out(&mut r.wb, r.engine, "info move R4 visits 866 winrate 0.5 scoreLead 0.1 prior 0.2 order 0 pv R4");
    r.serve(&|_| None);
    assert_eq!(r.main_line(), []);
    assert_eq!(places(&r, h), Vec::<String>::new());
}

#[test]
fn an_engine_that_dies_during_a_gma_hand_is_not_restarted_automatically_but_the_user_can() {
    let (mut r, h) = gma_rig();
    r.serve(&|_| None);
    assert!(!r.held.is_empty(), "the hand waits for its move");
    let before = r.engines.count();
    r.wb.engine_input(r.engine, EngineInput::Exited(Some(1)));
    assert_eq!(r.engines.count(), before, "no automatic restart while GMA reserves the engine");

    // The user stops the sync and restarts the engine: a new process, ready and analysing.
    r.line(h, "stopsync");
    assert_eq!(r.wb.game_gate(&Command::RestartEngine), None, "the dead hand does not hold the engine");
    r.wb.restart_engine().unwrap();
    assert_eq!(r.engines.count(), before + 1, "the user's restart starts a new process");
    r.engine = r.engines.last();
    r.held.clear();
    let sent = r.serve(&|_| None);
    assert!(r.wb.view(false).engine.foreground.is_some_and(|f| f.ready), "{sent:?}");
    assert!(sent.iter().any(|c| c.starts_with("kata-analyze")), "analysis continues: {sent:?}");
    assert_ne!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
}

#[test]
fn a_retired_cloud_session_is_not_rebuilt_while_gma_reserves_the_engine_or_left_it_unrestored() {
    // The cloud transport recovery goes through the same automatic restart admission
    // (`EngineManager.restartRemoteEngineInBackground` → `beginAutomaticRestartAttempt`).
    let (mut r, _h) = gma_rig();
    r.serve(&|_| None);
    assert!(!r.held.is_empty(), "the hand waits for its move");
    let before = r.engines.count();
    r.wb.engine_input(r.engine, EngineInput::CloudRecovery { message: "accepted progress stalled".into() });
    assert_eq!(r.engines.count(), before, "no session rebuild while a GMA hand reserves the engine");

    let (mut r, _h) = gma_rig();
    r.serve(&|c| c.starts_with("kata-set-param maxTime").then(|| "?unknown parameter".to_string()));
    assert_eq!(r.lease(), LeaseAvailabilityView::EngineStateUnrestored);
    let before = r.engines.count();
    r.wb.engine_input(r.engine, EngineInput::CloudRecovery { message: "accepted progress stalled".into() });
    assert_eq!(r.engines.count(), before, "no session rebuild of an engine left unrestored");
}

#[test]
fn contribution_does_not_start_while_a_gma_hand_reserves_the_engine() {
    let (mut r, _h) = gma_rig();
    r.serve(&|_| None);
    assert!(!r.held.is_empty(), "the hand waits for its move");
    let before = r.engines.count();
    // beginReadBoardGmaSession holds the lifecycle transition startContributeEngine needs
    // (Leelaz.java:21342-21357, 15190-15198).
    assert_eq!(
        r.wb.contribution_start(None, None).unwrap(),
        CommandResult::Refused { message_key: "AnalysisSettings.reuseStatus.existing_lease".into() }
    );
    assert_eq!(r.engines.count(), before);
    assert!(r.wb.view(false).engine.foreground.is_some(), "the GMA hand keeps its engine");
}

fn enter_trial(wb: &mut Workbench) -> Option<String> {
    let message = parse_client_message(r#"{"type":"enter_trial","clientId":"a"}"#).unwrap();
    wb.web_board_message(7, message, Instant::now())
}

/// A GMA hand holds `readBoardGmaReservation`, which Web 试下's `beginEngineModeReservation`
/// refuses (Leelaz.java:15200-15205); and GMA is not armed while a 试下 holds the engine
/// (`canArmReadBoardGma`, Leelaz.java:15165-15177).
#[test]
fn a_web_trial_and_a_gma_hand_do_not_take_the_engine_from_each_other() {
    let (mut r, _h) = gma_rig();
    r.serve(&|_| None);
    assert!(!r.held.is_empty(), "the hand waits for its move");
    assert_eq!(folder_tasks::in_the_way(&mut r.wb), [lizzie_core::api::FolderTask::BoardSync]);
    r.wb.web_board_started(7, "http://127.0.0.1:9998".into());
    let denied = enter_trial(&mut r.wb).expect("the hand holds the engine");
    assert!(denied.contains(r#""reason":"engine_busy""#), "{denied}");
    assert!(!r.wb.view(false).web_board.trial_active);

    let mut r = Rig::new();
    r.wb.web_board_started(7, "http://127.0.0.1:9998".into());
    assert_eq!(enter_trial(&mut r.wb), None);
    assert_eq!(folder_tasks::in_the_way(&mut r.wb), [lizzie_core::api::FolderTask::WebTrial]);
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "play>black>5 100 0 gma"]);
    r.frame(h, &[]);
    let sent = r.serve(&|_| None);
    assert!(r.held.is_empty() && !sent.iter().any(|c| c.starts_with("kata-set-param")), "no hand is asked: {sent:?}");
    // The refused `play>…gma` is not kept for later: after the 试下 the next frame asks no hand.
    let exit = parse_client_message(r#"{"type":"exit_trial","clientId":"a"}"#).unwrap();
    assert_eq!(r.wb.web_board_message(7, exit, Instant::now()), None);
    r.frame(h, &[]);
    let sent = r.serve(&|_| None);
    assert!(r.held.is_empty() && !sent.iter().any(|c| c.starts_with("kata-set-param")), "no hand is asked: {sent:?}");
    assert_ne!(r.lease(), LeaseAvailabilityView::ReadBoardGma);

    // A 试下 whose engine died still refuses arming: no hand is asked of the restarted engine.
    let mut r = Rig::new();
    r.wb.web_board_started(7, "http://127.0.0.1:9998".into());
    assert_eq!(enter_trial(&mut r.wb), None);
    r.wb.engine_input(r.engine, EngineInput::Exited(Some(1)));
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "play>black>5 100 0 gma"]);
    let exit = parse_client_message(r#"{"type":"exit_trial","clientId":"a"}"#).unwrap();
    assert_eq!(r.wb.web_board_message(7, exit, Instant::now()), None);
    r.wb.restart_engine().unwrap();
    r.engine = r.engines.last();
    r.serve(&|_| None);
    r.frame(h, &[]);
    let sent = r.serve(&|_| None);
    assert!(r.held.is_empty() && !sent.iter().any(|c| c.starts_with("kata-set-param")), "no hand is asked: {sent:?}");
    assert_ne!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
}

/// 远程算力 and a settings import replace the engine outside the desktop gate; a GMA hand's
/// reservation refuses them as it refuses a switch (EngineManager.java:14386-14426).
#[test]
fn remote_compute_and_a_settings_import_wait_for_the_gma_hand() {
    let (mut r, _h) = gma_rig();
    r.serve(&|_| None);
    assert!(!r.held.is_empty(), "the hand waits for its move");
    let before = r.engines.count();
    let engines = r.wb.config().engine.engines.clone();
    let zhizi = lizzie_core::cloud::CloudSettings {
        provider: lizzie_core::cloud::Provider::Zhizi,
        identifier: "fixture-account".into(),
        ..Default::default()
    };
    assert_eq!(r.wb.activate_cloud(r.wb.cloud_ticket(), zhizi, true).unwrap_err().message, "RemoteCompute.error.engineSwitchFailed");
    assert_eq!(r.wb.config().engine.engines, engines);

    let java = r._dir.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), r#"{"ui": {"play-sound": false}}"#).unwrap();
    let preview = r.wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    assert_eq!(
        r.wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap(),
        Err("AnalysisSettings.reuseStatus.existing_lease")
    );
    assert!(r.wb.config().ui.play_sound, "nothing is imported");
    assert_eq!(r.engines.count(), before, "the hand keeps its engine");
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
}

#[test]
fn the_helper_ending_stops_gma_and_the_hand_still_restores_the_engine() {
    let (mut r, h) = gma_rig();
    r.serve(&|_| None);
    assert!(r.wb.readboard_input(h, HelperInput::Ended { error: None }));
    assert!(!r.wb.view(false).readboard.running);
    // The retired hand's late answer is not played; the engine is given its parameters back.
    r.answer_genmove("Q16");
    let sent = r.serve(&|_| None);
    assert!(r.main_line().is_empty(), "a retired hand's move is not placed");
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 1e+20"), "{sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
}

/// GMA's first hand (`gma_rig`) is retired by the helper ending; its stale answer leads to its
/// parameters being given back, the last restore (`maxVisits`, the batch's fence) left
/// unanswered.
fn retired_gma_hand_restoring_parameters() -> Rig {
    let (mut r, h) = gma_rig();
    r.serve(&|_| None);
    assert!(r.held.iter().any(|(_, c)| c.starts_with("kata-genmove_analyze B")), "{:?}", r.held);
    assert!(r.wb.readboard_input(h, HelperInput::Ended { error: None }));
    r.answer_genmove("Q16");
    let sent = r.serve(&|c| (c == "kata-set-param maxVisits 1000000").then(|| "HOLD".to_string()));
    assert!(r.main_line().is_empty(), "a retired hand's move is not placed");
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 1e+20"), "{sent:?}");
    assert!(r.held.iter().any(|(_, c)| c == "kata-set-param maxVisits 1000000"), "{:?}", r.held);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
    r
}

/// The user plays D16 at the root (the helper is gone, so nothing gates the click): the
/// record's current position changes while the parameters are being given back.
fn change_position(r: &mut Rig) {
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(3, 3), color: None }).unwrap();
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3))]);
}

/// Answers the held commands `which` picks with `text`.
fn answer_held(r: &mut Rig, which: &dyn Fn(&str) -> bool, text: &str) {
    for (id, cmd) in std::mem::take(&mut r.held) {
        if which(&cmd) {
            r.reply(&id, text);
        } else {
            r.held.push((id, cmd));
        }
    }
}

/// A command syncing the engine board to a position.
fn syncs(command: &str) -> bool {
    ["undo", "clear_board", "set_position", "play "].iter().any(|s| command.starts_with(s))
}

/// Java `ReadBoardGmaSession` `RestoringRuntime` → `RestoringExact` (latest wins): the position
/// changes while the parameters are being given back; the reservation stays until the engine
/// holds that position, and only then is the engine free.
#[test]
fn a_position_changed_during_the_gma_parameter_restore_is_synced_before_the_engine_is_free() {
    let mut r = retired_gma_hand_restoring_parameters();
    change_position(&mut r);
    let start = Command::Game {
        op: GameCommand::Start { kind: GameKind::Genmove, settings: GameSettings::default(), autoplay: None, engine: None },
    };
    let gma_holds = Some(CommandResult::Refused { message_key: "AnalysisSettings.reuseStatus.readboard_gma".into() });
    assert_eq!(r.wb.game_gate(&start), gma_holds);

    // The parameters are back; the engine still holds the old position.
    answer_held(&mut r, &|c| c == "kata-set-param maxVisits 1000000", "");
    let sync = r.serve(&|_| Some("HOLD".to_string()));
    assert!(sync.iter().any(|c| syncs(c)), "the new position is synced: {sync:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
    assert_eq!(r.wb.game_gate(&start), gma_holds, "a game cannot take the engine before it is restored");
    assert_eq!(
        r.wb.game_gate(&Command::RestartEngine),
        Some(CommandResult::Refused { message_key: "AnalysisSettings.reuseStatus.existing_lease".into() }),
        "the hand still holds the reservation"
    );

    answer_held(&mut r, &|_| true, "");
    r.serve(&|_| None);
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
    assert_eq!(r.wb.game_gate(&Command::RestartEngine), None);
}

/// The latest position refused after the parameter restore ends the hand FAILED: the engine is
/// left unrestored (`引擎状态未恢复，请切换或重启引擎`) instead of being given back.
#[test]
fn a_position_refused_after_the_gma_parameter_restore_leaves_the_engine_unrestored() {
    let mut r = retired_gma_hand_restoring_parameters();
    change_position(&mut r);
    answer_held(&mut r, &|c| c == "kata-set-param maxVisits 1000000", "");
    let sent = r.serve(&|c| syncs(c).then(|| "?illegal move".to_string()));
    assert!(sent.iter().any(|c| syncs(c)), "{sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::EngineStateUnrestored);
}

/// GMA armed for Black (5 s, 100 visits) on an empty board, the helper having asked for
/// pondering or not, its first hand played (Q16). The engine's own `ponderingEnabled` is
/// `ponder_original`.
fn first_gma_hand_played(ponder: bool, ponder_original: &'static str) -> (Rig, HelperId) {
    let mut r = Rig::new();
    let h = arm_gma(&mut r, ponder);
    let sent = r.serve(&move |c| (c == "kata-get-param ponderingEnabled").then(|| ponder_original.to_string()));
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 5"), "{sent:?}");
    r.answer_genmove("Q16");
    r.serve(&|_| None);
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);
    assert!(r.held.is_empty(), "between hands: {:?}", r.held);
    (r, h)
}

/// GMA cleared (`stopsync`) between two hands while a viewer's Web 试下 holds the engine: its
/// parameters cannot be given back during the 试下 and go back as soon as it ends.
#[test]
fn gma_parameters_left_during_a_web_trial_go_back_when_the_trial_ends() {
    let (mut r, h) = first_gma_hand_played(false, "false");
    r.wb.web_board_started(7, "http://127.0.0.1:9998".into());
    assert_eq!(enter_trial(&mut r.wb), None, "between hands a 试下 may start");
    r.serve(&|_| None);
    r.line(h, "stopsync");
    let during = r.serve(&|_| None);
    assert!(!during.iter().any(|c| c.starts_with("kata-set-param")), "nothing reaches the 试下's engine: {during:?}");
    let exit = parse_client_message(r#"{"type":"exit_trial","clientId":"a"}"#).unwrap();
    assert_eq!(r.wb.web_board_message(7, exit, Instant::now()), None);
    let sent = r.serve(&|_| None);
    for restore in ["kata-set-param maxTime 1e+20", "kata-set-param maxVisits 1000000"] {
        assert!(sent.iter().any(|c| c == restore), "{restore} after the 试下: {sent:?}");
    }
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
}

/// GMA armed and between hands, the engine restarted: a GMA hand may share the engine with a 试下,
/// but an engine still starting takes none (`EngineNotReady`): the request is refused and leaves
/// the record alone; once the engine is up the same request is admitted.
#[test]
fn between_gma_hands_a_web_trial_waits_for_a_restarted_engine() {
    let (mut r, _h) = first_gma_hand_played(false, "false");
    r.wb.web_board_started(7, "http://127.0.0.1:9998".into());
    assert_eq!(r.wb.game_gate(&Command::RestartEngine), None, "no hand holds the engine");
    assert!(r.wb.restart_engine().unwrap());
    r.engine = r.engines.last();
    let (revision, cursor) = (r.wb.document().revision, r.wb.cursor());
    let denied = enter_trial(&mut r.wb).expect("the restarted engine is still starting");
    assert!(denied.contains(r#""reason":"engine_busy""#), "{denied}");
    assert!(!r.wb.view(false).web_board.trial_active);
    assert_eq!((r.wb.document().revision, r.wb.cursor()), (revision, cursor));
    r.serve(&|_| None);
    assert_eq!(enter_trial(&mut r.wb), None, "the ready engine takes the 试下");
    assert!(r.wb.view(false).web_board.trial_active);
}

/// `playpon on`, one hand played: the engine ponders by itself on the new position and no
/// analysis replaces that pondering while the same engine stays on the same position. Restarting
/// the engine between hands replaces that engine: Java hands the pondering intent to the new
/// instance once it is synced (EngineManager.java:4552-4560, 11947-11949), so the analysis runs
/// there; the old engine's pondering is not kept for it and nothing is played.
#[test]
fn a_restarted_engine_between_gma_hands_analyses_instead_of_the_old_native_ponder() {
    let (mut r, h) = first_gma_hand_played(true, "false");
    // The same engine on the same position keeps its own pondering: closing 综合设置 asks the
    // analysis again and none starts.
    r.wb.hold_analysis(true);
    r.wb.hold_analysis(false);
    let same = r.serve(&|_| None);
    assert!(!same.iter().any(|c| c.starts_with("kata-analyze")), "{same:?}");
    assert!(!r.wb.view(false).engine.paused);
    let placed = places(&r, h);

    assert!(r.wb.restart_engine().unwrap());
    let old = r.engine;
    r.engine = r.engines.last();
    assert_ne!(r.engine, old);
    let sent = r.serve(&|_| None);
    // The new engine is set up (its start probe included), then synced to the record and only
    // then analyses.
    let synced = sent.iter().rposition(|c| c == "play B Q16").unwrap_or_else(|| panic!("{sent:?}"));
    assert!(sent[synced..].iter().any(|c| c.starts_with("kata-analyze")), "the new engine analyses once synced: {sent:?}");
    assert!(!sent.iter().any(|c| c.starts_with("kata-genmove_analyze")), "{sent:?}");
    assert!(!r.wb.view(false).engine.paused);
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);
    assert_eq!(places(&r, h), placed);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma, "GMA stays armed");
}

/// A hand's answer arriving after GMA was cleared (Java `handleReadBoardGmaEnginePlay` only
/// finishes a retired hand, ReadBoard.java:4991-5016; with GMA cleared
/// `shouldStopPonderAfterEnginePlayLine` is false, Leelaz.java:8013-8031, 19813-19818): the
/// parameters and the position go back, nothing is played or clicked, and the analysis is not
/// paused by it: it runs again once the engine is restored. `stopsync` stops the analysis itself
/// (`nameCmd`, ReadBoard.java:985); here the user resumed it before the late answer. `endsync`
/// leaves it running.
#[test]
fn a_gma_answer_after_gma_was_cleared_neither_plays_nor_pauses_the_analysis() {
    for (clear, ponder) in [("stopsync", false), ("stopsync", true), ("endsync", false), ("endsync", true)] {
        let mut r = Rig::new();
        let h = arm_gma(&mut r, ponder);
        r.serve(&|_| None);
        assert!(r.held.iter().any(|(_, c)| c.starts_with("kata-genmove_analyze B")), "{clear} {ponder}: {:?}", r.held);
        assert!(!r.wb.view(false).engine.paused, "{clear} {ponder}");

        r.line(h, clear);
        r.serve(&|_| None);
        assert_eq!(r.wb.view(false).engine.paused, clear == "stopsync", "{clear} {ponder}");
        if clear == "stopsync" {
            assert!(r.wb.toggle_analysis().unwrap());
            r.serve(&|_| None);
            assert!(!r.wb.view(false).engine.paused, "{ponder}: the user resumed");
        }
        r.answer_genmove("Q16");
        let sent = r.serve(&|_| None);
        assert_eq!(r.main_line(), [], "{clear} {ponder}");
        assert_eq!(places(&r, h), Vec::<String>::new(), "{clear} {ponder}");
        for restore in ["kata-set-param maxTime 1e+20", "kata-set-param maxVisits 1000000"] {
            assert!(sent.iter().any(|c| c == restore), "{clear} {ponder}: {restore}: {sent:?}");
        }
        assert_eq!(r.lease(), LeaseAvailabilityView::Available, "{clear} {ponder}");
        assert!(!r.wb.view(false).engine.paused, "{clear} {ponder}: the late answer pauses nothing");
        assert!(sent.iter().any(|c| c.starts_with("kata-analyze")), "{clear} {ponder}: the analysis runs again: {sent:?}");
    }
}

/// `playpon on`, one hand played, then `playpon off` between hands: the engine's own pondering is
/// turned off and the analysis paused (`stopPonderingIfActive`). Resuming it with Space on the
/// same position (`togglePonderMannul` → `ponder()`) analyses there again; GMA stays armed and
/// nothing is played. Without `playpon off` and without a resume the position keeps the engine's
/// own pondering.
#[test]
fn resuming_after_playpon_off_between_gma_hands_analyses_the_same_position() {
    let (mut r, h) = first_gma_hand_played(true, "true");
    r.wb.hold_analysis(true);
    r.wb.hold_analysis(false);
    let kept = r.serve(&|_| None);
    assert!(!kept.iter().any(|c| c.starts_with("kata-analyze")), "{kept:?}");
    assert!(!r.wb.view(false).engine.paused);

    r.line(h, "playpon off");
    let sent = r.serve(&|_| None);
    assert!(sent.iter().any(|c| c == "kata-set-param ponderingEnabled false"), "{sent:?}");
    assert!(r.wb.view(false).engine.paused);
    let placed = places(&r, h);

    assert!(r.wb.toggle_analysis().unwrap());
    let sent = r.serve(&|_| None);
    assert!(!r.wb.view(false).engine.paused);
    assert!(sent.iter().any(|c| c.starts_with("kata-analyze")), "the resumed analysis runs: {sent:?}");
    assert!(!sent.iter().any(|c| c.starts_with("kata-genmove_analyze")), "{sent:?}");
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);
    assert_eq!(places(&r, h), placed);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma, "GMA stays armed");
}

/// `playpon off` between two hands (Java `disableReadBoardGmaPonderIfIdle`): the engine stops
/// pondering for GMA at once; its own value goes back when GMA is cleared.
#[test]
fn unticking_background_analysis_between_gma_hands_stops_the_pondering() {
    let (mut r, h) = first_gma_hand_played(true, "true");
    r.line(h, "playpon off");
    let sent = r.serve(&|_| None);
    assert!(sent.iter().any(|c| c == "kata-set-param ponderingEnabled false"), "{sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma, "GMA stays armed");
    r.line(h, "stopsync");
    let sent = r.serve(&|_| None);
    assert!(sent.iter().any(|c| c == "kata-set-param ponderingEnabled true"), "the engine's own value: {sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
}

/// `playpon off` while GMA waits for the opponent before its first hand and an ordinary 批量分析
/// analyses on the foreground engine meanwhile. Java `disableReadBoardGmaPonderIfIdle`
/// (ReadBoard.java:4595-4605) needs no earlier hand: the engine's own value is read, pondering
/// is turned off, the running analysis stops and nothing is played; clearing GMA gives the
/// value back.
#[test]
fn unticking_background_analysis_before_the_first_gma_hand_stops_the_running_analysis() {
    let own = |c: &str| (c == "kata-get-param ponderingEnabled").then(|| "true".to_string());
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "playpon on", "play>white>5 100 0 gma"]);
    r.frame(h, &[]);
    let armed = r.serve(&own);
    assert!(!armed.iter().any(|c| c.starts_with("kata-genmove_analyze") || c.contains("ponderingEnabled")), "no hand yet: {armed:?}");

    let game = r._dir.path().join("a.sgf");
    std::fs::write(&game, "(;SZ[19];B[pd];W[dd];B[pp];W[dp])").unwrap();
    let paths = vec![game.to_string_lossy().into_owned()];
    assert_eq!(r.wb.open_batch(BatchMode::Ordinary, paths, OpenSource::Chooser), Ok(true));
    for (ticket, path) in r.wb.take_batch_reads() {
        assert!(r.wb.complete_batch_read(ticket, formats::read_file(&path)));
    }
    let settings = AutoAnalysisSettings { visits_enabled: true, visits: 10, time_enabled: false, auto_save: false, ..Default::default() };
    assert_eq!(r.wb.start_batch_ordinary(settings).unwrap(), Ok(true));
    let batch = r.serve(&own);
    assert!(batch.iter().any(|c| c.starts_with("kata-analyze")), "the batch analyses: {batch:?}");

    r.line(h, "playpon off");
    let sent = r.serve(&own);
    let ponder: Vec<_> = sent.iter().filter(|c| c.contains("ponderingEnabled")).collect();
    assert_eq!(ponder, ["kata-get-param ponderingEnabled", "kata-set-param ponderingEnabled false"], "{sent:?}");
    assert!(r.wb.view(false).engine.paused, "the analysis stops (`stopPonderingIfActive`)");
    assert!(!sent.iter().any(|c| c.starts_with("kata-analyze") || c.starts_with("kata-genmove_analyze")), "{sent:?}");
    assert!(!r.serve(&own).iter().any(|c| c.starts_with("kata-analyze")), "the batch analyses no more");
    assert!(r.main_line().is_empty());
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma, "GMA stays armed");

    r.line(h, "stopsync");
    let sent = r.serve(&own);
    assert!(sent.iter().any(|c| c == "kata-set-param ponderingEnabled true"), "the engine's own value: {sent:?}");
    assert_eq!(r.lease(), LeaseAvailabilityView::Available);
}

/// Arming GMA leaves a running analysis alone (Java arms without `ponder()` or a stop,
/// ReadBoard.java:1086-1094); the helper's later `playpon off` stops it and turns the engine's
/// pondering off (`disableReadBoardGmaPonderIfIdle`, ReadBoard.java:4595-4605).
#[test]
fn an_analysis_running_when_gma_is_armed_goes_on_until_playpon_off_stops_it() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
    r.serve(&|_| None);
    assert!(r.analyzing, "the analysis of the empty board is running");

    r.lines(h, &["playpon on", "play>white>5 100 0 gma"]);
    r.frame(h, &[]);
    let armed = r.serve(&|_| None);
    assert!(!armed.iter().any(|c| c == "stop" || c.starts_with("kata-genmove_analyze")), "arming stops nothing: {armed:?}");
    assert!(r.analyzing, "the analysis goes on while GMA waits for the opponent");
    assert!(!r.wb.view(false).engine.paused);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);

    r.line(h, "playpon off");
    let sent = r.serve(&|c| (c == "kata-get-param ponderingEnabled").then(|| "true".to_string()));
    let ponder: Vec<_> = sent.iter().filter(|c| c.contains("ponderingEnabled")).collect();
    assert_eq!(ponder, ["kata-get-param ponderingEnabled", "kata-set-param ponderingEnabled false"], "{sent:?}");
    assert!(!r.analyzing, "the running analysis ends: {sent:?}");
    assert!(r.wb.view(false).engine.paused, "`stopPonderingIfActive`");
    assert!(!sent.iter().any(|c| c.starts_with("kata-analyze")), "{sent:?}");
    assert!(r.main_line().is_empty());
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma, "GMA stays armed");
}

/// With an analysis running while armed, a GMA hand first stops it, then prepares the parameters
/// and asks `kata-genmove_analyze`; nothing analyses in between. After the played move Java
/// marks the analysis stopped unless the engine keeps pondering natively (Leelaz.java:8013-8031):
/// with `playpon off` the analysis stays stopped, with `playpon on` the engine's own pondering
/// goes on and no analysis replaces it on that position.
#[test]
fn a_gma_hand_stops_the_running_analysis_before_asking_and_leaves_the_engine_pondering_as_java() {
    for ponder in [false, true] {
        let mut r = Rig::new();
        let h = r.open();
        r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
        r.serve(&|_| None);
        r.lines(h, &[if ponder { "playpon on" } else { "playpon off" }, "play>white>5 100 0 gma"]);
        r.frame(h, &[]);
        r.serve(&|_| None);
        assert!(r.analyzing, "ponder {ponder}: the analysis goes on while armed");

        // The opponent plays: the analysis follows the position, then GMA's hand takes the engine.
        // As in Java the hand's first command ends the running `kata-analyze` (a GTP command
        // interrupts it); no analysis starts again before the move is asked.
        r.frame(h, &[(3, 3, 3)]);
        let sent = r.serve(&|_| None);
        let analyse = sent.iter().rposition(|c| c.starts_with("kata-analyze")).unwrap_or_else(|| panic!("ponder {ponder}: {sent:?}"));
        let first_param = sent.iter().position(|c| c.starts_with("kata-get-param")).unwrap_or_else(|| panic!("{sent:?}"));
        assert!(analyse < first_param, "ponder {ponder}: the analysis ends with the hand's first command: {sent:?}");
        assert!(r.held.iter().any(|(_, c)| c.starts_with("kata-genmove_analyze W")), "ponder {ponder}: {:?}", r.held);
        assert!(!r.analyzing, "ponder {ponder}");

        r.answer_genmove("Q16");
        let after = r.serve(&|_| None);
        assert_eq!(r.main_line(), [(Stone::Black, p(3, 3)), (Stone::White, p(15, 3))]);
        assert!(!after.iter().any(|c| c.starts_with("kata-analyze")), "ponder {ponder}: {after:?}");
        assert_eq!(r.wb.view(false).engine.paused, !ponder, "ponder {ponder}");
    }
}

// ------------------------------------------------------------------------ helper restarts

/// The helper offers the update `tag` (a valid package in the rig's directory).
fn offer_update(r: &mut Rig, helper: HelperId, tag: &str) {
    use std::io::Write;
    let zip_path = r._dir.path().join(format!("readboard-github-release-{tag}.zip"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    for (name, content) in [
        ("readboard.exe", "new-exe"),
        ("readboard.dll", "new-dll"),
        ("readboard.runtimeconfig.json", "{}"),
        ("readboard.deps.json", "{}"),
        ("language_cn.txt", "cn"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    r.line(helper, &format!("readboardUpdateReady\t{tag}\t{}", zip_path.display()));
    assert_eq!(r.wb.view(false).readboard.update_offer.as_deref(), Some(tag));
}

/// Java `LizzieFrame.java:2753-2793`, `2955-3007`: reopening starts the successor only after the
/// old helper's process has exited (until then it may still click the target); Opens meanwhile
/// are that one start.
#[test]
fn reopening_waits_for_the_old_helper_to_exit_and_coalesces_requests() {
    let mut r = Rig::new();
    let first = r.open();
    r.line(first, "ready");
    r.helpers.0.lock().unwrap().exiting = true;
    assert_eq!(r.wb.readboard(ReadBoardCommand::Open).unwrap(), CommandResult::Done);
    assert_eq!(r.wb.readboard(ReadBoardCommand::Open).unwrap(), CommandResult::Done);
    assert_eq!(r.helpers.sent_to(first).last().map(String::as_str), Some("quit"));
    {
        let world = r.helpers.0.lock().unwrap();
        assert_eq!(world.launched.len(), 1, "nothing starts while the old helper still runs");
        assert_eq!(world.stopped, [first], "the old helper is stopped once");
    }
    assert!(!r.wb.view(false).readboard.running);

    // The old helper's late output, even the end of its output, reaches nothing and starts nothing.
    r.frame(first, &[(3, 3, 3)]);
    assert!(!r.wb.readboard_input(first, HelperInput::Ended { error: None }));
    assert!(r.main_line().is_empty());
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1, "the end of its output is not its exit");

    // Its exit starts exactly one successor with a new id; a repeated report starts nothing.
    assert!(r.wb.readboard_exited(first, HelperExit::Killed));
    assert!(!r.wb.readboard_exited(first, HelperExit::Killed));
    let second = {
        let world = r.helpers.0.lock().unwrap();
        assert_eq!(world.launched.len(), 2, "the two Opens are one start");
        world.launched[1].0
    };
    assert_ne!(second, first);
    assert!(r.wb.view(false).readboard.running);
    r.line(second, "sync");
    assert!(r.wb.view(false).readboard.syncing);

    // A later reopen waits for this helper in turn.
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert!(!r.wb.readboard_exited(first, HelperExit::Success), "only the replaced helper's exit counts");
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 2);
    assert!(r.wb.readboard_exited(second, HelperExit::Success));
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 3);
}

/// A helper whose output ended while its process still runs (closed output, read failure) is
/// still there for a reopen: the successor waits for its exit as for a replaced helper.
#[test]
fn a_helper_whose_output_ended_is_waited_for_before_a_reopen_starts_another() {
    let mut r = Rig::new();
    let first = r.open();
    r.line(first, "ready");
    r.helpers.0.lock().unwrap().exiting = true;
    assert!(r.wb.readboard_input(first, HelperInput::Ended { error: None }));
    assert!(!r.wb.view(false).readboard.running);
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1, "an end restarts nothing by itself");
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1, "nothing starts while its process runs");
    assert!(r.wb.readboard_exited(first, HelperExit::Success));
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 2, "its exit starts exactly one successor");

    // Exited before anyone reopened: the next Open starts at once.
    let second = r.helpers.0.lock().unwrap().launched[1].0;
    assert!(r.wb.readboard_input(second, HelperInput::Ended { error: None }));
    assert!(!r.wb.readboard_exited(second, HelperExit::Success), "no start waited");
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 3);
}

/// Java `beginHostedReadBoardUpdate` / `restartReadBoardAfterHostedUpdate`: the installer's
/// restart stays the only start when the replaced helper exits late and the tool is opened before
/// and after that exit.
#[test]
fn an_update_install_owns_the_restart_even_when_the_old_helper_exits_late() {
    let mut r = Rig::new();
    let first = r.open();
    r.lines(first, &["ready", "version 230616"]);
    r.helpers.0.lock().unwrap().exiting = true;
    offer_update(&mut r, first, "v3.2.1");
    r.wb.readboard(ReadBoardCommand::AnswerUpdate { accept: true }).unwrap();
    let install = r.wb.take_readboard_install().expect("an accepted update is installed");

    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert!(!r.wb.readboard_exited(first, HelperExit::Success), "the install, not the old helper's exit, restarts it");
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1, "no helper starts during the install");

    let result = install.run();
    assert!(r.wb.finish_readboard_install(install, result));
    {
        let world = r.helpers.0.lock().unwrap();
        assert_eq!(world.launched.len(), 2, "the installer restarts the helper once");
        assert_ne!(world.launched[1].0, first);
    }
    let notices = r.wb.view(false).readboard.notices;
    assert!(
        notices.iter().any(|n| matches!(n, ReadBoardNotice::Message { key, .. }
            if key == "ReadBoard.updateInstallSucceeded" || key == "ReadBoard.updateInstallFailed")),
        "{notices:?}"
    );
}

/// Application exit drops a start that waits for the old helper: nothing starts afterwards.
#[test]
fn application_exit_drops_a_waiting_restart() {
    let mut r = Rig::new();
    let first = r.open();
    r.helpers.0.lock().unwrap().exiting = true;
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    r.wb.readboard_shutdown();
    assert!(!r.wb.readboard_exited(first, HelperExit::Success));
    assert_eq!(r.helpers.0.lock().unwrap().launched.len(), 1);
}

/// A native helper whose runtime refuses to start prints the reason and leaves before the
/// protocol begins: the local notice retains the reason, the log only the error category.
#[test]
fn a_native_helper_that_fails_to_start_is_reported_once_with_what_it_printed() {
    let reason = "Your Windows doesn't fully support CET. Please install all available Windows updates.";
    let mut r = Rig::new();
    let first = r.open();
    r.helpers.0.lock().unwrap().exiting = true;
    r.line(first, "Fatal error.\r");
    r.line(first, &format!("{reason}\r"));
    r.line(first, "Authorization: Bearer helper-marker; password=\"secret");
    assert!(r.wb.readboard_input(first, HelperInput::Ended { error: None }));
    assert_eq!(r.wb.view(false).readboard.notices, [], "the end of the output alone tells nothing yet");

    let failed = || HelperExit::Failed("exit code: 0x80131506".into());
    assert!(r.wb.readboard_exited(first, failed()));
    let detail = format!("Fatal error. {reason} (exit code: 0x80131506)");
    assert_eq!(r.wb.view(false).readboard.notices, [ReadBoardNotice::NativeFailed { detail }]);
    let logs = journal::daily(&r.wb);
    assert!(logs.contains(&LogEvent::Application { kind: LogKind::HelperExitedUnexpectedly, warn: true }));
    assert!(!format!("{logs:?}").contains(reason));
    assert!(!r.wb.readboard_exited(first, failed()), "a repeated report");
}

/// Closing the native helper's window (a successful exit), the host ending a lingering process
/// and a helper the program stopped itself are no failures.
#[test]
fn a_native_helper_that_is_closed_or_stopped_gives_no_notice() {
    for exit in [HelperExit::Success, HelperExit::Killed] {
        let mut r = Rig::new();
        let first = r.open();
        r.line(first, "ready");
        r.helpers.0.lock().unwrap().exiting = true;
        r.wb.readboard_input(first, HelperInput::Ended { error: None });
        assert!(!r.wb.readboard_exited(first, exit.clone()), "{exit:?}");
        assert_eq!(r.wb.view(false).readboard.notices, [], "{exit:?}");
    }
    let mut r = Rig::new();
    let first = r.open();
    r.line(first, "ready");
    r.helpers.0.lock().unwrap().exiting = true;
    r.wb.readboard(ReadBoardCommand::Open).unwrap();
    assert!(r.wb.readboard_exited(first, HelperExit::Failed("exit code: 1".into())), "its successor starts");
    assert_eq!(r.wb.view(false).readboard.notices, []);
}

// ------------------------------------------------------------------------ snapshot carry

/// A rebuild keeps the captures and the move numbers of the sync start (Java stores them in the
/// snapshot `BoardData`); later moves add to the captures and show the carried numbers.
#[test]
fn a_rebuilt_snapshot_keeps_the_captures_and_numbers_for_later_moves() {
    let mut r = Rig::new();
    let mut display = r.wb.config().display.clone();
    display.move_numbers = -1;
    r.wb.set_display_settings(display).unwrap();
    // B[1,0] W[0,0] Bx[0,1] (takes 0,0) W[18,0] B[17,0]: Black has taken one stone.
    for (x, y) in [(1, 0), (0, 0), (0, 1), (18, 0), (17, 0)] {
        r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(x, y), color: None }).unwrap();
    }
    let before = r.wb.view(false).position;
    assert_eq!((before.black_captures, before.white_captures), (1, 0));

    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "forceRebuild"]);
    r.frame(h, &[(1, 0, 1), (0, 1, 1), (18, 0, 2), (17, 0, 3)]);
    let rebuilt = r.wb.view(false);
    assert_eq!((rebuilt.position.node, rebuilt.position.snapshot), (ROOT, true), "the board was rebuilt");
    assert!(r.main_line().is_empty());
    assert_eq!(rebuilt.position.stones, before.stones);
    assert_eq!((rebuilt.position.black_captures, rebuilt.position.white_captures), (1, 0));
    assert!(rebuilt.board.move_numbers.is_empty(), "the snapshot itself shows no numbers");
    assert_eq!(rebuilt.position.move_number, 5, "the five moves before the sync");

    assert!(r.wb.readboard_input(h, HelperInput::Ended { error: None }));
    // White elsewhere, then Black takes the corner stone at 18,0.
    for (x, y, color) in [(10, 10, Stone::White), (18, 1, Stone::Black)] {
        r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(x, y), color: Some(color) }).unwrap();
    }
    let after = r.wb.view(false);
    assert_eq!(after.position.stones[18], None, "the corner stone was taken");
    assert_eq!((after.position.black_captures, after.position.white_captures), (2, 0), "captures add up");
    let mut labels: Vec<(u16, u16, u32, bool)> =
        after.board.move_numbers.iter().map(|l| (l.point.x, l.point.y, l.number, l.last)).collect();
    labels.sort_unstable();
    let mut expected = vec![
        (0, 1, 3, false),
        (1, 0, 1, false),
        (10, 10, 6, false),
        (17, 0, 5, false),
        (18, 1, 7, true),
    ];
    expected.sort_unstable();
    assert_eq!(labels, expected, "the marked stone keeps its number on later positions");
}

// ------------------------------------------------------------------------ float board

/// The main line's end of the open record (first children all the way down).
fn main_end(r: &Rig) -> lizzie_core::record::NodeId {
    let rec = &r.wb.document().record;
    let mut node = ROOT;
    while let Some(c) = rec.main_child(node) {
        node = c;
    }
    node
}

fn places(r: &Rig, helper: HelperId) -> Vec<String> {
    r.helpers.sent_to(helper).into_iter().filter(|l| l.starts_with("place")).collect()
}

/// Java `dispatchPlaceCommandOffEventThread` (ReadBoard.java:6487-6510): with
/// `foreFoxWithInBoard`, a shown float board is hidden first and `place` written afterwards.
#[test]
fn a_shown_float_board_is_hidden_before_the_place_is_written_once() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "inboard 100 100 400 400 0", "foreFoxWithInBoard"]);
    r.frame(h, &[(3, 3, 3)]);
    assert!(r.wb.view(false).readboard.float_board.is_some());
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(15, 15), color: None }).unwrap();
    assert!(places(&r, h).is_empty(), "nothing is written while the window may still be on screen");
    let rb = r.wb.view(false).readboard;
    assert!(rb.float_board.is_none(), "the window is asked to hide");
    let request = rb.float_hide_request.expect("the place waits for the hide");

    let stale = r.wb.readboard(ReadBoardCommand::FloatBoardHidden { request: request + 1 }).unwrap();
    assert_eq!(stale, CommandResult::Unchanged);
    assert!(places(&r, h).is_empty());
    let hidden = r.wb.readboard(ReadBoardCommand::FloatBoardHidden { request }).unwrap();
    assert_eq!(hidden, CommandResult::Done);
    assert_eq!(places(&r, h), ["place 15 15"]);
    assert_eq!(r.wb.view(false).readboard.float_hide_request, None);
    let again = r.wb.readboard(ReadBoardCommand::FloatBoardHidden { request }).unwrap();
    assert_eq!(again, CommandResult::Unchanged);
    assert_eq!(places(&r, h).len(), 1, "exactly one place");
}

#[test]
fn a_hide_confirmed_after_the_helper_was_replaced_places_nothing() {
    let mut r = Rig::new();
    let first = r.open();
    r.lines(first, &["ready", "start 19 19", "sync", "bothSync", "inboard 100 100 400 400 0", "foreFoxWithInBoard"]);
    r.frame(first, &[(3, 3, 3)]);
    r.wb.edit(lizzie_core::api::EditCommand::Play { point: p(15, 15), color: None }).unwrap();
    let request = r.wb.view(false).readboard.float_hide_request.expect("the place waits for the hide");

    let second = r.open();
    assert_ne!(first, second);
    assert_eq!(r.wb.view(false).readboard.float_hide_request, None);
    let late = r.wb.readboard(ReadBoardCommand::FloatBoardHidden { request }).unwrap();
    assert_eq!(late, CommandResult::Unchanged);
    assert!(places(&r, first).is_empty(), "the retired helper never clicks");
    assert!(places(&r, second).is_empty(), "its successor never clicks a move it was not sent");
}

/// `ReadBoard.applySyncViewState` (5443-5446) and `FloatBoard.changeEetEditMode` (457-467).
#[test]
fn in_the_float_edit_mode_synced_moves_keep_the_view_and_leaving_it_shows_the_main_end() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "inboard 100 100 400 400 0"]);
    r.frame(h, &[(3, 3, 3)]);
    r.frame(h, &[(3, 3, 1), (15, 15, 4)]);
    assert_eq!(r.main_line().len(), 2);
    r.wb.navigate(Navigation::Back(1));
    let viewed = r.wb.cursor();
    assert_ne!(viewed, main_end(&r));
    assert_eq!(r.wb.readboard(ReadBoardCommand::SetFloatEditMode { enabled: true }).unwrap(), CommandResult::Done);

    r.frame(h, &[(3, 3, 1), (15, 15, 2), (16, 3, 3)]);
    assert_eq!(r.main_line(), [(Stone::Black, p(3, 3)), (Stone::White, p(15, 15)), (Stone::Black, p(16, 3))]);
    assert_eq!(r.wb.cursor(), viewed, "the view stays on the user's node");

    assert_eq!(r.wb.readboard(ReadBoardCommand::SetFloatEditMode { enabled: false }).unwrap(), CommandResult::Done);
    assert_eq!(r.wb.cursor(), main_end(&r), "leaving the edit mode shows the main line's end");
}

/// `BoardHistoryList.getCurOrMainEnd` (639-642) as `FloatBoardRenderer.prepareSelection` uses it.
#[test]
fn outside_the_edit_mode_the_float_board_draws_the_main_line_end() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "inboard 100 100 400 400 0"]);
    r.frame(h, &[(3, 3, 3)]);
    r.frame(h, &[(3, 3, 1), (15, 15, 4)]);
    r.wb.navigate(Navigation::Back(1));
    let view = r.wb.view(false);
    assert_ne!(view.position.node, main_end(&r));
    let scene = view.readboard.float_board.and_then(|f| f.scene).expect("the overlay's node is projected");
    assert_eq!(scene.node, main_end(&r));
    assert_eq!(scene.to_play, Stone::Black);
    assert_eq!(scene.last_action.and_then(|a| a.point), Some(p(15, 15)));
    assert_eq!(scene.stones[15 * 19 + 15], Some(Stone::White));
    assert_eq!(view.position.stones[15 * 19 + 15], None, "the main window shows the earlier node");

    r.wb.readboard(ReadBoardCommand::SetFloatEditMode { enabled: true }).unwrap();
    let edit = r.wb.view(false).readboard.float_board.expect("still shown");
    assert!(edit.scene.is_none(), "the edit mode draws the current position");
}

// ------------------------------------------------------------------------ diagnostics

#[test]
fn sync_journal_keeps_decisions_and_never_keeps_protocol_text() {
    use lizzie_core::diagnostics::journal::{read, Channel, FrameOutcome, SyncStep};
    let mut r = Rig::new();
    let h = r.open();
    r.wb.set_full_trace(true, None).unwrap();
    r.lines(h, &["ready", "version 230616", "roomToken secret-room", "start 19 19", "sync", "forceRebuild"]);
    // Two new stones are no single move: the frame goes to recovery, which rebuilds.
    r.frame(h, &[(3, 3, 1), (15, 15, 2)]);
    r.frame(h, &[(3, 3, 1), (15, 15, 2)]);
    r.lines(h, &["re=0", "end", "error place failed"]);
    for i in 0..120 {
        r.line(h, &format!("unknownLine{i}"));
    }
    seal::journal(r.wb.diagnostics());
    for channel in [Channel::Daily, Channel::BoardTrace] {
        let rows = read(&r.wb.storage().logs_dir, channel).unwrap().next().unwrap().unwrap().records;
        let frames: Vec<_> = rows.iter().filter(|e| e.connection == h && e.frame != 0).collect();
        let mut consumed = Vec::new();
        let mut received = None;
        for row in frames {
            match row.event {
                LogEvent::BoardReceived { helper_frame: 0, .. } => {
                    assert_eq!(received.replace(row.frame), None);
                }
                LogEvent::BoardConsumed { outcome, changes, .. } => {
                    assert_eq!(received.take(), Some(row.frame));
                    consumed.push((row.frame, outcome, changes));
                }
                LogEvent::Sync(SyncStep::Rebuild) => assert_eq!(received, Some(1)),
                _ => {}
            }
        }
        assert_eq!(consumed, [(1, FrameOutcome::RemoteRebuild, Some(2)),
            (2, FrameOutcome::Unchanged, Some(0)), (3, FrameOutcome::Invalid, None)]);
        assert!(rows.iter().any(|e| e.frame == 1 && e.event == LogEvent::Sync(SyncStep::Rebuild)));
        assert!(rows.iter().any(|e| e.connection == h && e.frame == 0 && e.event == LogEvent::Sync(SyncStep::Error)));
        assert_eq!(rows.iter().any(|e| matches!(e.event, LogEvent::HelperLine { .. })), channel == Channel::BoardTrace);
        let text = serde_json::to_string(&rows).unwrap();
        for marker in ["secret-room", "unknownLine"] { assert!(!text.contains(marker)); }
    }
}

// ------------------------------------------------------------------------ custom WebSocket engine
// Java `ReadBoard.scheduleReadBoardGmaIfNeeded` (ReadBoard.java:4893-4922),
// `Leelaz.supportsReadBoardGmaPondering` (20561-20564), `ReadBoardGmaPreparation.start`
// (20195-20201) and `Config.suppressReadBoardWebSocketPonderingNotice` (3576-3580).

fn genmove_held(r: &Rig) -> bool {
    r.held.iter().any(|(_, c)| c.starts_with("kata-genmove_analyze B"))
}

#[test]
fn a_custom_websocket_engine_plays_gma_without_the_pondering_parameter_it_lacks() {
    let mut r = websocket_rig();
    arm_gma(&mut r, false);
    let sent = r.serve(&websocket_adapter);
    assert!(!sent.iter().any(|c| c.contains("ponderingEnabled")), "{sent:?}");
    assert!(sent.iter().any(|c| c == "kata-set-param maxTime 5"), "{sent:?}");
    assert!(genmove_held(&r), "{:?}", r.held);
    assert_eq!(pondering_notice(&mut r), None, "nothing to explain without the wish to ponder");
    r.answer_genmove("Q16");
    r.serve(&websocket_adapter);
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);
}

#[test]
fn a_local_katago_ponders_for_gma_without_the_notice() {
    let mut r = Rig::new();
    arm_gma(&mut r, true);
    let sent = r.serve(&|_| None);
    assert!(sent.iter().any(|c| c == "kata-set-param ponderingEnabled true"), "{sent:?}");
    assert!(genmove_held(&r), "{:?}", r.held);
    assert_eq!(pondering_notice(&mut r), None);
}

#[test]
fn the_pondering_wish_on_a_websocket_engine_is_explained_once_per_arming_before_gma_plays() {
    let mut r = websocket_rig();
    let h = arm_gma(&mut r, true);
    let sent = r.serve(&websocket_adapter);
    assert!(!sent.iter().any(|c| c.starts_with("kata-get-param")) && !genmove_held(&r), "GMA waits: {sent:?}");
    let first = pondering_notice(&mut r).expect("the notice is shown");

    // Closed: GMA keeps waiting for this arming, and the notice is not shown again.
    answer(&mut r, first, PonderingNoticeDecision::Dismiss);
    r.frame(h, &[]);
    let sent = r.serve(&websocket_adapter);
    assert!(!sent.iter().any(|c| c.starts_with("kata-get-param")) && !genmove_held(&r), "{sent:?}");
    assert_eq!(pondering_notice(&mut r), None);

    // Armed again: asked again. 确定 lets this arming play, without pondering.
    r.line(h, "play>black>5 100 0 gma");
    r.frame(h, &[]);
    let second = pondering_notice(&mut r).expect("asked again for the new arming");
    assert_ne!(second, first);
    answer(&mut r, first, PonderingNoticeDecision::Confirm);
    assert_eq!(pondering_notice(&mut r), Some(second), "an answer for an earlier arming changes nothing");
    answer(&mut r, second, PonderingNoticeDecision::Confirm);
    assert_eq!(pondering_notice(&mut r), None);
    let sent = r.serve(&websocket_adapter);
    assert!(!sent.iter().any(|c| c.contains("ponderingEnabled")), "{sent:?}");
    assert!(genmove_held(&r), "{:?}", r.held);
    assert!(!r.wb.config().read_board.suppress_websocket_pondering_notice, "确定 saves nothing");
    r.answer_genmove("Q16");
    r.serve(&websocket_adapter);
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);

    // The same arming's next hand does not ask.
    r.frame(h, &[(15, 3, 3)]);
    r.frame(h, &[(15, 3, 1), (3, 3, 4)]);
    r.serve(&websocket_adapter);
    assert_eq!(pondering_notice(&mut r), None);
    assert!(genmove_held(&r), "{:?}", r.held);
}

#[test]
fn not_showing_the_pondering_notice_again_is_saved() {
    let mut r = websocket_rig();
    let h = arm_gma(&mut r, true);
    r.serve(&websocket_adapter);
    let generation = pondering_notice(&mut r).expect("the notice is shown");
    answer(&mut r, generation, PonderingNoticeDecision::Suppress);
    assert!(r.wb.config().read_board.suppress_websocket_pondering_notice);
    let reopened = Workbench::new(
        Storage::in_dirs(&r._dir.path().join("config"), &r._dir.path().join("data")),
        None,
        Box::new(Launch(Engines::default())),
        vec![],
    );
    assert!(reopened.config().read_board.suppress_websocket_pondering_notice, "saved for the next start");
    let sent = r.serve(&websocket_adapter);
    assert!(!sent.iter().any(|c| c.contains("ponderingEnabled")) && genmove_held(&r), "{sent:?}");
    r.answer_genmove("Q16");
    r.serve(&websocket_adapter);

    // Armed again, it plays at once.
    r.frame(h, &[(15, 3, 3)]);
    r.line(h, "play>black>5 100 0 gma");
    r.frame(h, &[(15, 3, 1), (3, 3, 4)]);
    r.serve(&websocket_adapter);
    assert_eq!(pondering_notice(&mut r), None);
    assert!(genmove_held(&r), "{:?}", r.held);
}

#[test]
fn the_java_choice_not_to_show_the_pondering_notice_is_imported() {
    let mut r = websocket_rig();
    let java = r._dir.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), r#"{"ui": {"suppress-readboard-websocket-pondering-notice": true}}"#).unwrap();
    // An import from the Help menu, the first-use guide finished: the imported engine starts.
    r.wb.set_onboarding(Onboarding::Completed).unwrap();
    let preview = r.wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    let item = preview.items.iter().find(|i| i.key == "ui.suppress-readboard-websocket-pondering-notice").expect("listed");
    assert_eq!((item.status, item.target), (ImportStatus::Imported, Some(ImportTarget::ReadBoardPonderingNotice)));
    r.wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();
    assert!(r.wb.config().read_board.suppress_websocket_pondering_notice);

    r.engine = r.engines.last();
    r.serve(&websocket_adapter);
    arm_gma(&mut r, true);
    r.serve(&websocket_adapter);
    assert_eq!(pondering_notice(&mut r), None);
    assert!(genmove_held(&r), "{:?}", r.held);
}

/// A Java settings import reaches the running helper session at once: with 焦点归还 imported
/// off, the float board no longer gives the focus back.
#[test]
fn a_java_import_reaches_the_running_helper_session() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync"]);
    r.serve(&|_| None);
    assert!(r.wb.config().read_board.get_focus, "焦点归还 is on");
    assert_eq!(r.wb.readboard(ReadBoardCommand::ReturnFocus).unwrap(), CommandResult::Done);
    assert_eq!(r.helpers.sent_to(h).last().map(String::as_str), Some("loss"), "the float board gives the focus back");

    let java = r._dir.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    std::fs::write(java.join("config.txt"), r#"{"ui": {"read-board-get-focus": false}}"#).unwrap();
    let preview = r.wb.preview_java_import(java_import::read(&JavaSource::new(&java, None)).unwrap());
    r.wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();
    r.engine = r.engines.last();
    r.serve(&|_| None);
    assert!(!r.wb.config().read_board.get_focus);
    let before = r.helpers.sent_to(h).len();
    assert_eq!(r.wb.readboard(ReadBoardCommand::ReturnFocus).unwrap(), CommandResult::Done);
    let sent = r.helpers.sent_to(h)[before..].to_vec();
    assert!(!sent.iter().any(|l| l == "loss"), "the running helper follows the imported setting: {sent:?}");
}

// ------------------------------------------------------------------------ 弈客 web window

const YIKE_ROOM: &str = "https://home.yikeweiqi.com/#/live/new-room/186031/0/0";

fn page_reloads(r: &mut Rig) -> Vec<String> {
    r.wb.take_online_jobs()
        .into_iter()
        .filter_map(|j| match j {
            OnlineJob::ReloadPage { url } => Some(url),
            _ => None,
        })
        .collect()
}

/// The helper's 弈客 signals drive the web window's sync (`handleYikeSyncStartCommand` /
/// `handleYikeSyncStopCommand`): `syncPlatform yike` and `yikeSyncStart` follow the room the page
/// shows, reloading it, unless that room is followed already; `yikeSyncStop` ends the sync.
#[test]
fn the_helpers_yike_signals_start_and_stop_the_web_window_sync() {
    let mut r = Rig::new();
    let h = r.open();
    r.line(h, "ready");
    r.line(h, "yikeSyncStart");
    assert!(r.wb.view(true).online.following.is_none(), "no page address, nothing to follow");
    r.wb.online_page(PageReport::Address { url: YIKE_ROOM.into() });
    let o = r.wb.view(true).online;
    assert!(!o.browser_sync && o.following.is_none(), "showing a room alone does not follow it");
    page_reloads(&mut r);

    r.line(h, "syncPlatform yike");
    let o = r.wb.view(true).online;
    assert!(o.browser_sync, "the window follows room addresses from now on");
    assert_eq!(o.following.map(|f| f.url).as_deref(), Some(YIKE_ROOM));
    assert_eq!(page_reloads(&mut r), [YIKE_ROOM]);
    r.line(h, "yikeSyncStart");
    assert_eq!(page_reloads(&mut r), Vec::<String>::new(), "the room is followed already");
    assert!(r.wb.view(true).online.following.is_some());

    r.line(h, "yikeSyncStop");
    let o = r.wb.view(true).online;
    assert!(!o.browser_sync && o.following.is_none(), "the helper's stop ends the web window's sync");
    assert_eq!(browser_stops(&r, h), 0, "a stop of the helper's own is not sent back to it");
}

fn browser_stops(r: &Rig, helper: HelperId) -> usize {
    r.helpers.sent_to(helper).iter().filter(|l| *l == "yikeBrowserSyncStop").count()
}

/// 停止同步 in the 弈客 web window stops the helper too: it is told once, its answer
/// (`yikeSyncStop`, `stopsync`) leaves the window's 已停止同步 and is not answered, and a move
/// played afterwards stays on the board without being sent to it.
#[test]
fn stopping_in_the_yike_web_window_stops_the_helper() {
    let mut r = Rig::new();
    let h = r.open();
    r.wb.online_page(PageReport::Address { url: YIKE_ROOM.into() });
    r.lines(h, &["ready", "start 19 19", "bothSync", "sync", "syncPlatform yike", "yikeSyncStart"]);
    assert!(r.wb.view(true).online.following.is_some());

    r.wb.online(OnlineCommand::BrowserStopSync).unwrap();
    assert_eq!(browser_stops(&r, h), 1);
    let stopped = Some(OnlineText::new("Online.stopped"));
    assert_eq!(r.wb.view(true).online.browser_status, stopped);

    r.lines(h, &["yikeSyncStop", "stopsync"]);
    assert_eq!(r.wb.view(true).online.browser_status, stopped);
    assert_eq!(browser_stops(&r, h), 1);
    r.wb.edit(EditCommand::Play { point: p(15, 15), color: None }).unwrap();
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 15))]);
    assert!(places(&r, h).is_empty());
}

/// 棋盘同步工具(简易版) knows no 弈客 sync and is sent nothing about it.
#[test]
fn stopping_in_the_yike_web_window_sends_the_simplified_tool_nothing() {
    let mut r = Rig::simplified();
    let h = r.open();
    r.line(h, "ready");
    r.wb.online(OnlineCommand::BrowserStopSync).unwrap();
    assert_eq!(browser_stops(&r, h), 0);
}

// ------------------------------------------------------------------------ 弈客 two-way placement

const UNITE: &str = "https://home.yikeweiqi.com/#/unite/66304678";
/// The 对局室 board measured on the live page at 100% (1240×684), as ReadBoard's
/// `LegacyProtocolAdapter.ParseYikeGeometry` reads it.
const BOARD: PageBoard = PageBoard {
    left: 7.5,
    top: 60.0,
    width: 614.0,
    height: 614.0,
    size: 19,
    first_x: 44.94,
    first_y: 97.44,
    cell_x: 29.95,
    cell_y: 29.95,
};
const GEOMETRY: &str = "yikeGeometry left=8 top=60 width=614 height=614 board=19 firstX=44.94 firstY=97.44 cellX=29.95 cellY=29.95";
const NO_GEOMETRY: &str = "yikeGeometry";
const ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(3000);

fn show_board(r: &mut Rig, url: &str, board: Option<PageBoard>) {
    r.wb.online_page(PageReport::Board { url: url.into(), board });
}

/// The followed room's game is now `moves` (SGF).
fn room_game(r: &mut Rig, moves: &str) {
    let hands = moves.matches(';').count();
    let body = serde_json::json!({ "data": { "sgf": format!("(;GM[1]SZ[19]{moves})"), "hands_count": hands } }).to_string();
    r.wb.online_page(PageReport::Unite { room: 66304678, tag: "resp".into(), status: 200, body, message: String::new() });
}

/// ReadBoard syncing the 对局室 on the page both ways, `moves` played there.
fn unite_rig(moves: &str) -> (Rig, HelperId) {
    let mut r = Rig::new();
    let h = r.open();
    r.wb.online_page(PageReport::Address { url: UNITE.into() });
    r.lines(h, &["ready", "start 19 19", "bothSync", "sync", "yikeSyncStart"]);
    room_game(&mut r, moves);
    show_board(&mut r, UNITE, Some(BOARD));
    r.wb.navigate(Navigation::Last);
    r.wb.take_online_jobs();
    (r, h)
}

fn play(r: &mut Rig, x: u16, y: u16) {
    r.wb.edit(EditCommand::Play { point: p(x, y), color: None }).unwrap();
}

/// What the helper was told about 弈客 and asked to click since `from` lines.
fn told(r: &Rig, helper: HelperId, from: usize) -> Vec<String> {
    r.helpers.sent_to(helper).split_off(from).into_iter().filter(|l| l.starts_with("yike") || l.starts_with("place")).collect()
}

fn sent(r: &Rig, helper: HelperId) -> usize {
    r.helpers.sent_to(helper).len()
}

/// The moves in the record, variations included.
fn moves_kept(r: &Rig) -> usize {
    let rec = &r.wb.document().record;
    let (mut open, mut count) = (vec![ROOT], 0);
    while let Some(node) = open.pop() {
        open.extend(&rec.node(node).children);
        count += rec.node(node).children.len();
    }
    count
}

fn room_reads(r: &mut Rig) -> usize {
    r.wb.take_online_jobs().iter().filter(|j| **j == OnlineJob::ReadUnite).count()
}

#[test]
fn readboard_is_told_the_room_and_where_its_board_is_once() {
    let (mut r, h) = unite_rig("");
    assert_eq!(told(&r, h, 0), ["yike room=66304678", GEOMETRY]);
    let from = sent(&r, h);
    show_board(&mut r, UNITE, Some(BOARD));
    r.lines(h, &["syncPlatform yike", "end", "syncPlatform yike"]);
    assert!(told(&r, h, from).is_empty(), "nothing changed");
    room_game(&mut r, ";B[pd];W[dp]");
    assert_eq!(told(&r, h, from), ["yike room=66304678 move=2"]);
}

const LOBBY: &str = "https://home.yikeweiqi.com/#/live";

/// Page reports as the platform hands them over: `(sent, report)` in the order they arrive.
fn arrive(r: &mut Rig, reports: impl IntoIterator<Item = (f64, PageReport)>) {
    for (sent, report) in reports {
        if !r.wb.online_page_overtaken(&report, sent) {
            r.wb.online_page(report);
        }
    }
}

/// Every arrival order of what a page sends: after each report the room's board can be clicked
/// exactly when nothing that has arrived says otherwise. That is, the latest report is of an address
/// of the room, and the latest board of that address is there and was sent after the page was last
/// at another.
#[test]
fn page_reports_in_any_arrival_order_leave_the_latest_board() {
    let address = |url: &'static str| (url, None);
    let board = |url: &'static str, there: bool| (url, Some(there));
    const SAME_ROOM: &str = "https://home.yikeweiqi.com/#/unite/66304678?from=list";
    // Each starts in the room with its board there; `n` is sent n + 1 ms after that, or more than a
    // minute later (a page in the background measures its board rarely).
    let histories = [
        // Out to the lobby and back.
        [address(LOBBY), board(LOBBY, false), address(UNITE), board(UNITE, true), board(UNITE, false)],
        // Straight through the room, then back in it before its board is there.
        [address(LOBBY), address(UNITE), board(UNITE, true), address(LOBBY), address(UNITE)],
        // The address repeated while the board is covered and uncovered.
        [board(UNITE, false), address(UNITE), board(UNITE, true), address(LOBBY), board(UNITE, true)],
        // The same room at another address and back.
        [address(SAME_ROOM), board(SAME_ROOM, true), address(UNITE), board(UNITE, false), board(UNITE, true)],
    ];
    let orders = (0..3125).map(|n| [n / 625, n / 125 % 5, n / 25 % 5, n / 5 % 5, n % 5]);
    let (mut r, h) = unite_rig(";B[pd]");
    let mut now = 0;
    for order in orders.filter(|o| (0..5).all(|i| o.contains(&i))) {
        for (history, pause) in histories.iter().flat_map(|h| [(h, 0), (h, 61_000)]) {
            let start = now + 10;
            now = start + pause + 5;
            arrive(&mut r, [(start as f64, PageReport::Board { url: UNITE.into(), board: Some(BOARD) })]);
            let mut arrived = vec![(0, board(UNITE, true))];
            for i in order {
                let (url, there) = history[i];
                let report = match there {
                    None => PageReport::Address { url: url.into() },
                    Some(there) => PageReport::Board { url: url.into(), board: there.then_some(BOARD) },
                };
                arrive(&mut r, [((start + pause + i + 1) as f64, report)]);
                arrived.push((i + 1, history[i]));
                let latest = |of: &dyn Fn(&(&str, Option<bool>)) -> bool| arrived.iter().filter(|(_, a)| of(a)).max_by_key(|(at, _)| *at);
                let here = latest(&|_| true).unwrap().1 .0;
                let elsewhere = latest(&|a| a.0 != here).map(|(at, _)| *at);
                let there = latest(&|a| a.0 == here && a.1.is_some()).is_some_and(|(at, a)| a.1 == Some(true) && Some(*at) > elsewhere);
                let expected = if here != LOBBY && there { GEOMETRY } else { NO_GEOMETRY };
                let geometry = r.helpers.sent_to(h).into_iter().rfind(|l| l.starts_with("yikeGeometry"));
                assert_eq!(geometry.as_deref(), Some(expected), "{arrived:?}");
            }
        }
    }
}

/// The app took the page to the lobby while reports of the room were still under way.
#[test]
fn reports_of_the_room_left_do_not_make_its_board_clickable_again() {
    let (mut r, h) = unite_rig(";B[pd]");
    arrive(&mut r, [
        (3.0, PageReport::Address { url: LOBBY.into() }),
        (1.0, PageReport::Address { url: UNITE.into() }),
        (2.0, PageReport::Board { url: UNITE.into(), board: Some(BOARD) }),
    ]);
    let geometry = told(&r, h, 0).into_iter().filter(|l| l.starts_with("yikeGeometry")).next_back();
    assert_eq!(geometry.as_deref(), Some(NO_GEOMETRY));
}

/// From the lobby into the room and straight back: the room's board arrives last.
#[test]
fn a_room_only_passed_through_does_not_leave_its_board_clickable() {
    let (mut r, h) = unite_rig(";B[pd]");
    arrive(&mut r, [(1.0, PageReport::Address { url: LOBBY.into() })]);
    let from = sent(&r, h);
    arrive(&mut r, [
        (4.0, PageReport::Address { url: LOBBY.into() }),
        (2.0, PageReport::Address { url: UNITE.into() }),
        (3.0, PageReport::Board { url: UNITE.into(), board: Some(BOARD) }),
    ]);
    assert_eq!(told(&r, h, from), [""; 0]);
}

/// A load that finishes repeats the address; a board covered meanwhile is still told.
#[test]
fn a_repeated_address_does_not_overtake_a_board() {
    let (mut r, h) = unite_rig(";B[pd]");
    let from = sent(&r, h);
    arrive(&mut r, [
        (3.0, PageReport::Address { url: UNITE.into() }),
        (2.0, PageReport::Board { url: UNITE.into(), board: None }),
    ]);
    assert_eq!(told(&r, h, from), [NO_GEOMETRY]);
}

/// The page's reports can arrive in another order than they were sent.
#[test]
fn a_page_report_overtaken_by_a_later_one_is_told() {
    const AT: f64 = 1_800_000_000_000.0;
    let mut r = Rig::new();
    let board = PageReport::Board { url: UNITE.into(), board: None };
    let game = PageReport::Unite { room: 7, tag: "resp".into(), status: 200, body: String::new(), message: String::new() };
    assert!(!r.wb.online_page_overtaken(&game, AT + 5.0));
    assert!(!r.wb.online_page_overtaken(&board, AT + 1.0), "the game has its own order");
    assert!(r.wb.online_page_overtaken(&board, AT));
    assert!(r.wb.online_page_overtaken(&game, AT + 4.9));
    assert!(!r.wb.online_page_overtaken(&board, AT + 2.0));
    let address = PageReport::Address { url: UNITE.into() };
    assert!(!r.wb.online_page_overtaken(&address, AT + 4.0));
    assert!(r.wb.online_page_overtaken(&board, AT + 3.0), "of the page before");
    assert!(!r.wb.online_page_overtaken(&board, AT + 4.1));
    assert!(!r.wb.online_page_overtaken(&board, AT - 3_600_000.0), "the clock was set back");
    assert!(!r.wb.online_page_overtaken(&board, AT - 3_599_000.0));
    let lobby = PageReport::Address { url: LOBBY.into() };
    assert!(!r.wb.online_page_overtaken(&lobby, AT - 7_200_000.0), "set back again, then elsewhere");
    r.wb.online_page(lobby);
    let board = PageReport::Board { url: LOBBY.into(), board: None };
    assert!(!r.wb.online_page_overtaken(&board, AT - 3_600_000.0 - 1.0), "as late as before it was set back");
}

/// The clock was set back and the room reloaded: what was sent by the old time counts no more, also
/// once the clock is about there again.
#[test]
fn a_board_covered_after_the_clock_was_set_back_is_told() {
    const AT: f64 = 1_800_000_000_000.0;
    let address = |url: &str| PageReport::Address { url: url.into() };
    let board = |board| PageReport::Board { url: UNITE.into(), board };
    let (mut r, h) = unite_rig(";B[pd]");
    arrive(&mut r, [(AT, address(LOBBY)), (AT + 1_000.0, board(Some(BOARD)))]);
    arrive(&mut r, [(AT - 119_000.0, board(Some(BOARD))), (AT - 61_000.0, board(Some(BOARD)))]);
    let from = sent(&r, h);
    arrive(&mut r, [(AT - 59_000.0, board(None))]);
    assert_eq!(told(&r, h, from), [NO_GEOMETRY]);

    // The reloaded page has no board yet; its address comes first. The next board counts again.
    let (mut r, h) = unite_rig(";B[pd]");
    arrive(&mut r, [(AT, board(Some(BOARD)))]);
    let from = sent(&r, h);
    arrive(&mut r, [(AT - 118_998.0, address(UNITE)), (AT - 119_000.0, board(None))]);
    assert_eq!(told(&r, h, from), [NO_GEOMETRY]);
    arrive(&mut r, [(AT - 118_000.0, board(Some(BOARD)))]);
    assert_eq!(told(&r, h, from), [NO_GEOMETRY, GEOMETRY]);
}

/// Each of these leaves nothing to click: the helper is told before a move played right after.
#[test]
fn a_board_that_cannot_be_clicked_is_taken_back_before_the_next_move() {
    type Change = fn(&mut Rig);
    let restorable: [(&str, Change, Change); 3] = [
        ("hidden or minimized", |r| r.wb.yike_browser_shown(false), |r| r.wb.yike_browser_shown(true)),
        ("covered or gone", |r| show_board(r, UNITE, None), |r| show_board(r, UNITE, Some(BOARD))),
        (
            "the lobby",
            |r| {
                r.wb.online_page(PageReport::Address { url: "https://home.yikeweiqi.com/#/live".into() });
            },
            |r| {
                r.wb.online_page(PageReport::Address { url: UNITE.into() });
                show_board(r, UNITE, Some(BOARD));
            },
        ),
    ];
    for (what, away, back) in restorable {
        let (mut r, h) = unite_rig(";B[pd]");
        let from = sent(&r, h);
        away(&mut r);
        play(&mut r, 3, 15);
        assert_eq!(told(&r, h, from), [NO_GEOMETRY, "place 3 15"], "{what}");
        r.lines(h, &["error: Yike geometry unavailable.", "error place failed"]);
        assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))], "{what}");
        let from = sent(&r, h);
        back(&mut r);
        assert_eq!(told(&r, h, from), [GEOMETRY], "{what}");
    }
    let (mut r, h) = unite_rig(";B[pd]");
    let from = sent(&r, h);
    r.wb.online_page(PageReport::Address { url: "https://home.yikeweiqi.com/#/unite/5".into() });
    assert_eq!(told(&r, h, from), [NO_GEOMETRY, "yike room=5"], "another room");
    let (mut r, h) = unite_rig(";B[pd]");
    let from = sent(&r, h);
    r.wb.online(OnlineCommand::BrowserStopSync).unwrap();
    assert_eq!(told(&r, h, from), [NO_GEOMETRY, "yikeBrowserSyncStop"], "stopped");
}

/// A move of another record, or of one that went ahead of the room, never reaches the room.
#[test]
fn only_the_rooms_own_game_is_clicked() {
    let (mut r, h) = unite_rig(";B[pd]");
    let from = sent(&r, h);
    r.lines(h, &["nobothSync"]);
    r.line(h, "endsync");
    play(&mut r, 3, 15);
    play(&mut r, 3, 3);
    r.lines(h, &["bothSync", "sync", "yikeSyncStart"]);
    play(&mut r, 15, 15);
    assert_eq!(told(&r, h, from), ["yike room=66304678 move=1", "place 15 15"], "two moves ahead of the room");
}

/// A variation tried at an earlier move is not the game's next move: it is not clicked, and what
/// happens in the room leaves it and the game alone.
#[test]
fn a_variation_at_an_earlier_move_is_not_clicked_in_the_room() {
    let (mut r, h) = unite_rig(";B[pd];W[dp]");
    let game = r.main_line();
    r.wb.navigate(Navigation::Back(1));
    play(&mut r, 15, 15);
    assert!(places(&r, h).is_empty());
    r.wb.engine_tick(Instant::now() + ACK_TIMEOUT);
    assert_eq!(r.main_line(), game);
    assert_eq!(moves_kept(&r), 3);
    r.wb.navigate(Navigation::MainTrunk);
    r.wb.navigate(Navigation::Last);
    play(&mut r, 3, 3);
    assert_eq!(places(&r, h), ["place 3 3"], "back at the game's end");
}

#[test]
fn a_helper_that_starts_syncing_again_is_told_everything_again() {
    let (mut r, h) = unite_rig(";B[pd]");
    let all = ["yike room=66304678 move=1", GEOMETRY];
    let from = sent(&r, h);
    r.line(h, "yikeSyncStart");
    assert_eq!(told(&r, h, from), all);
    let from = sent(&r, h);
    r.lines(h, &["stopsync", "sync", "syncPlatform yike"]);
    assert_eq!(told(&r, h, from), all);
    // Stopped by its own button it ends the follow; started again, the page reloads, and its board
    // is told once it is there.
    let from = sent(&r, h);
    r.lines(h, &["yikeSyncStop", "stopsync", "sync", "yikeSyncStart"]);
    assert_eq!(told(&r, h, from), ["yike room=66304678"]);
    room_game(&mut r, ";B[pd]");
    show_board(&mut r, UNITE, Some(BOARD));
    assert_eq!(told(&r, h, from), ["yike room=66304678", all[0], all[1]]);

    // A helper opened after the window already follows the room.
    let mut r = Rig::new();
    r.wb.online(OnlineCommand::BrowserLoad { url: UNITE.into() }).unwrap();
    r.wb.online_page(PageReport::Address { url: UNITE.into() });
    room_game(&mut r, ";B[pd]");
    show_board(&mut r, UNITE, Some(BOARD));
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "bothSync", "sync", "yikeSyncStart"]);
    assert_eq!(told(&r, h, 0), all);
}

#[test]
fn nothing_but_a_followed_game_room_synced_by_readboard_has_a_board_to_click() {
    // A broadcast room.
    let mut r = Rig::new();
    let h = r.open();
    r.wb.online_page(PageReport::Address { url: YIKE_ROOM.into() });
    r.lines(h, &["ready", "bothSync", "sync", "yikeSyncStart"]);
    show_board(&mut r, YIKE_ROOM, Some(BOARD));
    assert!(told(&r, h, 0).is_empty());
    // Another room's board, before that room's game is here.
    let (mut r, h) = unite_rig(";B[pd]");
    let from = sent(&r, h);
    show_board(&mut r, "https://home.yikeweiqi.com/#/unite/5", Some(BOARD));
    assert_eq!(told(&r, h, from), [NO_GEOMETRY, "yike room=5"]);
    // The helper syncs another platform.
    let from = sent(&r, h);
    r.line(h, "syncPlatform fox");
    show_board(&mut r, UNITE, Some(BOARD));
    assert!(told(&r, h, from).is_empty());
    // 棋盘同步工具(简易版).
    let mut r = Rig::simplified();
    let h = r.open();
    r.wb.online_page(PageReport::Address { url: UNITE.into() });
    r.lines(h, &["ready", "bothSync", "sync", "yikeSyncStart"]);
    room_game(&mut r, ";B[pd]");
    show_board(&mut r, UNITE, Some(BOARD));
    assert!(told(&r, h, 0).is_empty());
}

#[test]
fn a_board_out_of_range_is_no_board() {
    let bad = [
        PageBoard { left: -1.0, ..BOARD },
        PageBoard { top: f64::NAN, ..BOARD },
        PageBoard { width: 0.0, ..BOARD },
        PageBoard { height: 20_000.4, ..BOARD },
        PageBoard { size: 1, ..BOARD },
        PageBoard { size: 26, ..BOARD },
        PageBoard { first_x: 5.0, ..BOARD },
        PageBoard { left: 7.4, first_x: 7.2, ..BOARD },
        PageBoard { first_y: f64::INFINITY, ..BOARD },
        PageBoard { cell_x: 0.0, ..BOARD },
        PageBoard { cell_y: -29.95, ..BOARD },
        PageBoard { cell_x: 33.0, ..BOARD },
    ];
    for board in bad {
        let (mut r, h) = unite_rig(";B[pd]");
        let from = sent(&r, h);
        show_board(&mut r, UNITE, Some(board));
        assert_eq!(told(&r, h, from), [NO_GEOMETRY], "{board:?}");
    }
}

/// The poller alone reads the room every 5 seconds, later than the wait for a move ends, and
/// ReadBoard answers only once it recognised the stone or gave up.
#[test]
fn the_room_is_read_twice_a_second_while_a_sent_move_waits() {
    let half = std::time::Duration::from_millis(500);
    let (mut r, _) = unite_rig(";B[pd]");
    r.wb.engine_tick(Instant::now() + half);
    assert_eq!(room_reads(&mut r), 0, "nothing waits");
    let before = Instant::now();
    play(&mut r, 3, 15);
    let after = Instant::now();
    r.wb.engine_tick(before + half * 9 / 10);
    assert_eq!(room_reads(&mut r), 0, "not clicked yet");
    r.wb.engine_tick(after + half);
    assert_eq!(room_reads(&mut r), 1);
    r.wb.engine_tick(after + half * 2);
    assert_eq!(room_reads(&mut r), 1);
    room_game(&mut r, ";B[pd];W[dp]");
    r.wb.engine_tick(after + half * 3);
    assert_eq!(room_reads(&mut r), 0, "confirmed");

    // The next move is read for as well, and one taken back no longer.
    play(&mut r, 3, 3);
    let after = Instant::now();
    r.wb.engine_tick(after + half);
    assert_eq!(room_reads(&mut r), 1);
    r.wb.engine_tick(after + ACK_TIMEOUT);
    room_reads(&mut r);
    r.wb.engine_tick(after + ACK_TIMEOUT + half);
    assert_eq!(room_reads(&mut r), 0, "taken back");
}

/// The room's own game confirms the move: alone, with the opponent's answer, after a frame's end.
#[test]
fn the_followed_game_confirms_a_move_played_here() {
    let own = [(Stone::Black, p(15, 3)), (Stone::White, p(3, 15))];
    let answer = (Stone::Black, p(15, 15));
    for (what, game, line) in [
        ("alone", ";B[pd];W[dp]", own.to_vec()),
        ("with the answer", ";B[pd];W[dp];B[pp]", [own.to_vec(), vec![answer]].concat()),
    ] {
        let (mut r, h) = unite_rig(";B[pd]");
        play(&mut r, 3, 15);
        assert_eq!(places(&r, h), ["place 3 15"]);
        // A frame as ReadBoard sends it, showing both moves: 弈客 frames change and confirm nothing.
        r.lines(h, &["placeComplete", "start 19 19", "syncPlatform yike"]);
        r.frame(h, &[(15, 3, 1), (3, 15, 2), (9, 3, 1)]);
        assert_eq!(r.main_line(), own, "{what}: the frame is not applied");
        room_game(&mut r, game);
        assert_eq!(r.main_line(), line, "{what}");
        r.wb.engine_tick(Instant::now() + ACK_TIMEOUT * 2);
        assert_eq!(r.main_line(), line, "{what}: kept");
        assert_eq!(moves_kept(&r), line.len(), "{what}: no copy of the move");
        play(&mut r, 9, 9);
        assert_eq!(places(&r, h), ["place 3 15", "place 9 9"], "{what}: the next move is sent");
        assert_eq!(r.main_line().len(), line.len() + 1, "{what}");
    }
}

/// The confirmed move is the room's: taken back there, it goes here too.
#[test]
fn a_confirmed_move_taken_back_in_the_room_goes_here() {
    let (mut r, h) = unite_rig(";B[pd]");
    play(&mut r, 3, 15);
    r.line(h, "placeComplete");
    room_game(&mut r, ";B[pd];W[dp];B[pp]");
    room_game(&mut r, ";B[pd]");
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3))]);

    // Not with a comment the user wrote on it before the room confirmed it.
    let (mut r, h) = unite_rig(";B[pd]");
    play(&mut r, 3, 15);
    let own = r.wb.document().record.line_end(ROOT);
    r.wb.edit(EditCommand::SetComment { node: own, comment: "mine".into() }).unwrap();
    r.line(h, "placeComplete");
    room_game(&mut r, ";B[pd];W[dp]");
    room_game(&mut r, ";B[pd]");
    assert_eq!(r.main_line().len(), 2);
}

#[test]
fn a_move_the_room_does_not_show_in_time_is_taken_back_and_comes_back_once() {
    let (mut r, h) = unite_rig(";B[pd];W[dd]");
    let before = r.main_line();
    play(&mut r, 3, 15);
    r.line(h, "placeComplete");
    room_game(&mut r, ";B[pd]");
    assert_eq!(r.main_line().len(), 3, "a shorter line of the room does not end the wait");
    r.wb.engine_tick(Instant::now() + ACK_TIMEOUT);
    assert_eq!(r.main_line(), before);
    room_game(&mut r, ";B[pd];W[dd];B[dp]");
    assert_eq!(r.main_line(), [before, vec![(Stone::Black, p(3, 15))]].concat());
    assert_eq!(moves_kept(&r), 3);
}

/// The room went on with another move there: the wait ends, the move stays as a variation, and
/// the next one is sent.
#[test]
fn another_move_in_the_room_ends_the_wait() {
    let (mut r, h) = unite_rig(";B[pd]");
    play(&mut r, 3, 15);
    r.line(h, "placeComplete");
    room_game(&mut r, ";B[pd];W[dd]");
    assert_eq!(r.main_line(), [(Stone::Black, p(15, 3)), (Stone::White, p(3, 3))]);
    assert_eq!(moves_kept(&r), 3, "the own move stays beside it");
    play(&mut r, 9, 9);
    assert_eq!(places(&r, h), ["place 3 15", "place 9 9"]);
    r.wb.engine_tick(Instant::now() + ACK_TIMEOUT);
    assert_eq!(r.main_line().len(), 2, "only the unconfirmed one is taken back");
}

/// ReadBoard clicks, then answers `error place failed` when it cannot recognise the page's board
/// (v3.2.0 after 2 seconds): the room decides, before that answer or after it. Without a board to
/// click its answer is final (`a_board_that_cannot_be_clicked_is_taken_back_before_the_next_move`).
#[test]
fn a_click_readboard_could_not_see_is_judged_by_the_room() {
    for result in ["error place failed", "placeComplete"] {
        let (mut r, h) = unite_rig(";B[pd]");
        play(&mut r, 3, 15);
        r.line(h, result);
        assert_eq!(r.main_line().len(), 2, "{result}: still waiting");
        room_game(&mut r, ";B[pd];W[dp]");
        r.wb.engine_tick(Instant::now() + ACK_TIMEOUT * 2);
        assert_eq!(r.main_line().len(), 2, "{result} first");

        let (mut r, h) = unite_rig(";B[pd]");
        play(&mut r, 3, 15);
        room_game(&mut r, ";B[pd];W[dp];B[pp]");
        play(&mut r, 3, 3);
        r.line(h, result);
        assert_eq!(r.main_line().len(), 4, "{result} late: the next move waits on");
        r.wb.engine_tick(Instant::now() + ACK_TIMEOUT);
        assert_eq!(r.main_line().len(), 3, "{result} late");
    }
}

/// While GMA holds the foreground KataGo the 引擎参数 window refuses a new 激进度 side as the
/// toolbar does, saving nothing; once the hold ends the side is taken and sent.
#[test]
fn the_parameter_window_refuses_a_pda_side_while_gma_holds_the_engine() {
    use lizzie_core::api::{KataEngineParamsEdit, KataParamEdit};
    let (mut r, h) = gma_rig();
    r.serve(&|_| None);
    assert_eq!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
    let gma = Some("AnalysisSettings.reuseStatus.readboard_gma");
    assert_eq!(r.wb.set_kata_pda_side(Stone::Black).unwrap(), gma);
    let unchanged = KataParamEdit { enabled: false, value: Some(1.0), auto_load: false, edited: false, auto_load_edited: false };
    let edit = KataEngineParamsEdit { pda: Some(unchanged), pda_side: Some(Stone::Black), wrn: unchanged, show_pda: false, show_wrn: true };
    assert_eq!(r.wb.save_kata_engine_params(edit).unwrap(), gma);
    let sent = r.serve(&|_| None);
    let s = &r.wb.config().engine.kata_params;
    assert_eq!((s.pda_side, s.show_pda), (Stone::White, true), "nothing of the window is saved");
    assert!(!sent.iter().any(|c| c.contains("playoutDoublingAdvantagePla")), "{sent:?}");

    r.answer_genmove("Q16");
    r.serve(&|_| None);
    r.line(h, "stopsync");
    r.serve(&|_| None);
    assert_ne!(r.lease(), LeaseAvailabilityView::ReadBoardGma);
    assert_eq!(r.wb.save_kata_engine_params(edit).unwrap(), None);
    let sent = r.serve(&|_| None);
    assert_eq!(r.wb.config().engine.kata_params.pda_side, Stone::Black);
    assert!(sent.iter().any(|c| c.ends_with("kata-set-param playoutDoublingAdvantagePla BLACK")), "{sent:?}");
}

// ------------------------------------------------------------------------ recorded 棋盘同步工具(简易版)

/// A row of a recorded session: what the tool printed, what the app sent it, its end.
enum Wire {
    In(String),
    Out(String),
    End,
}

/// `<ms since launch>\t<IN|OUT|END>\t<line>` rows after `#` comments.
fn recorded(text: &str) -> Vec<Wire> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.splitn(3, '\t').skip(1);
            match (parts.next().unwrap(), parts.next().unwrap_or("")) {
                ("IN", line) => Wire::In(line.to_string()),
                ("OUT", line) => Wire::Out(line.to_string()),
                ("END", _) => Wire::End,
                (kind, _) => panic!("unknown row kind {kind}"),
            }
        })
        .collect()
}

fn vertex(point: Point) -> String {
    format!("{}{}", char::from(b"ABCDEFGHJKLMNOPQRST"[usize::from(point.x)]), 19 - point.y)
}

/// The real readboard-1.6.2 jar on X11, Two-way sync and Auto Play White (30 visits) on: the
/// target's Black move becomes a move of the record, `play>` turns 自动落子 on for White, KataGo's
/// answers and the user's move are sent as the recorded `place` lines, and the frames that follow
/// (first without the placed stone, then with it) keep every placed move. The app answers the jar
/// only with those lines: no `version` or update announcement.
#[test]
fn the_recorded_simplified_tool_session_syncs_both_ways_and_plays_its_auto_moves() {
    let mut r = Rig::simplified();
    let h = r.open();
    let mut sent = Vec::new();
    let mut autoplay = false;
    let mut target_move = false;
    for row in recorded(include_str!("fixtures/readboard_java/x11-sync.tsv")) {
        match row {
            Wire::In(line) => {
                r.line(h, &line);
                r.serve(&|_| None);
                if line.starts_with("play>") {
                    let a = r.wb.view(false).settings.autoplay;
                    assert!(a.enabled && a.settings.white && !a.settings.black && a.settings.playouts == 30, "{a:?}");
                    autoplay = true;
                }
                if line == "end" && !target_move && !r.main_line().is_empty() {
                    assert_eq!(r.main_line(), vec![(Stone::Black, p(3, 3))], "the target's move");
                    target_move = true;
                }
            }
            Wire::Out(line) => {
                let mut xy = line.strip_prefix("place ").expect("only place lines were sent").split(' ').map(|n| n.parse().unwrap());
                let point = p(xy.next().unwrap(), xy.next().unwrap());
                if r.wb.view(false).position.to_play == Stone::White {
                    // KataGo's analysis reaches the visits the tool asked for.
                    let v = vertex(point);
                    out(&mut r.wb, r.engine, &format!(
                        "info move {v} visits 30 winrate 0.5 scoreLead 0.5 prior 0.2 order 0 pv {v} rootInfo visits 30 winrate 0.5 scoreLead 0.5"
                    ));
                } else {
                    r.wb.edit(EditCommand::Play { point, color: None }).unwrap();
                }
                r.serve(&|_| None);
                sent.push(line);
                assert_eq!(r.helpers.sent_to(h), sent);
            }
            Wire::End => {
                r.wb.readboard_input(h, HelperInput::Ended { error: None });
            }
        }
    }
    assert!(autoplay && target_move);
    assert_eq!(
        r.main_line(),
        vec![(Stone::Black, p(3, 3)), (Stone::White, p(15, 16)), (Stone::Black, p(15, 15)), (Stone::White, p(16, 15))]
    );
    assert!(!r.wb.view(false).position.snapshot, "no frame rebuilt the position");
    assert_eq!(r.helpers.sent_to(h), sent);
}

// ------------------------------------------------------------------------ 死活分析

/// A corner synced both ways and entered as a problem.
fn synced_problem(before: &[&str]) -> (Rig, HelperId) {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "inboard 100 100 400 400 0"]);
    r.lines(h, before);
    r.frame(h, &CORNER);
    r.wb.tsumego(TsumegoCommand::Enter).unwrap();
    assert_eq!(r.wb.view(false).tsumego.unwrap().phase, TsumegoPhase::Analyzing);
    (r, h)
}

const CORNER: [(usize, usize, u8); 4] = [(2, 2, 1), (3, 2, 1), (2, 3, 2), (3, 3, 2)];

#[test]
fn the_helper_gets_no_engine_move_while_a_problem_is_solved() {
    // Armed in the session, or before it for the side whose turn comes only with the problem.
    for before in [false, true] {
        let (mut r, h) = synced_problem(if before { &["play>white>5 100 0 gma"] } else { &[] });
        r.serve(&|_| None);
        if before {
            r.wb.tsumego(TsumegoCommand::SetProblemToPlay { color: Stone::White }).unwrap();
        } else {
            r.line(h, "play>black>5 100 0 gma");
        }
        r.frame(h, &CORNER);
        let sent = r.serve(&|_| None);
        assert!(r.held.is_empty() && !sent.iter().any(|c| c.starts_with("kata-set-param")), "{before:?}: {sent:?}");
        assert_eq!(r.wb.view(false).tsumego.unwrap().analysis, Some(TsumegoAnalysis::Running));
    }
}

#[test]
fn the_helpers_automatic_moves_wait_while_a_problem_is_solved() {
    // 自动落子 asked for by the helper in the session, or already on when it starts.
    for before in [false, true] {
        let (mut r, h) = synced_problem(if before { &["play>black>0 100 0"] } else { &[] });
        if !before {
            r.line(h, "play>black>0 100 0");
        }
        r.serve(&|_| None);
        out(&mut r.wb, r.engine, "info move E16 visits 400 winrate 0.5 scoreLead 0.1 prior 0.2 order 0 pv E16 rootInfo visits 400");
        let view = r.wb.view(false);
        assert_eq!(view.position.move_number, 0, "on before: {before}");
        assert_eq!(view.tsumego.unwrap().analysis, Some(TsumegoAnalysis::Running));
        assert_eq!(view.analysis.unwrap().candidates.len(), 1);
    }
}

#[test]
fn a_local_study_leaves_the_helper_its_engine_moves() {
    let mut r = Rig::new();
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
    r.frame(h, &CORNER);
    r.wb.tsumego(TsumegoCommand::EnterLocalStudy).unwrap();
    r.serve(&|_| None);
    r.line(h, "play>black>5 100 0 gma");
    r.frame(h, &CORNER);
    r.serve(&|_| None);
    assert_eq!(r.held.len(), 1, "{:?}", r.held);
}

/// The corner synced both ways with GMA asking for Black's move, `held` its first unanswered
/// command.
fn helper_hand(r: &mut Rig, held: &'static str) -> HelperId {
    let h = r.open();
    r.lines(h, &["ready", "start 19 19", "sync", "bothSync", "inboard 100 100 400 400 0"]);
    r.frame(h, &CORNER);
    r.serve(&|_| None);
    ask_hand(r, h, held);
    h
}

fn ask_hand(r: &mut Rig, h: HelperId, held: &'static str) {
    r.line(h, "play>black>5 100 0 gma");
    r.frame(h, &CORNER);
    r.serve(&|c| c.starts_with(held).then(|| "HOLD".to_string()));
    assert_eq!(r.held.len(), 1, "{:?}", r.held);
    assert!(r.held[0].1.starts_with(held), "{:?}", r.held);
}

/// The held command is answered, and the hand's move with it.
fn play_hand(r: &mut Rig) {
    while !r.held.is_empty() {
        let (id, command) = r.held.remove(0);
        if command.starts_with("kata-genmove_analyze") {
            out(&mut r.wb, r.engine, &format!("={id}"));
            out(&mut r.wb, r.engine, "play E16");
            out(&mut r.wb, r.engine, "");
        } else {
            r.reply(&id, "false");
        }
        r.serve(&|_| None);
    }
}

fn captured_corner() -> TsumegoCommand {
    let mut stones = vec![0; 16];
    for (x, y, code) in CORNER {
        stones[y * 4 + x] = code;
    }
    TsumegoCommand::EnterCaptured {
        problem: CapturedProblem { whole_board: false, width: 4, height: 4, size: lizzie_core::record::BoardSize::STANDARD, x: Some(0), y: Some(0), stones },
    }
}

#[test]
fn a_problem_waits_for_the_helpers_engine_move_in_flight() {
    let waits = CommandResult::Refused { message_key: "product.tsumegoEngineMoving".into() };
    for held in ["kata-get-param", "kata-genmove_analyze"] {
        let mut r = Rig::new();
        helper_hand(&mut r, held);
        for op in [TsumegoCommand::Enter, TsumegoCommand::EnterLocalStudy, TsumegoCommand::CheckImport, captured_corner()] {
            assert_eq!(r.wb.tsumego(op).unwrap(), waits, "{held}");
        }
        assert!(r.wb.view(false).tsumego.is_none());
        play_hand(&mut r);
        assert_eq!(r.main_line().last(), Some(&(Stone::Black, p(4, 3))), "the record got the move asked for it");
        assert!(matches!(r.wb.tsumego(TsumegoCommand::Enter).unwrap(), CommandResult::TsumegoEntered { .. }));
        r.serve(&|_| None);
        let view = r.wb.view(false);
        assert_eq!((view.position.move_number, view.tsumego.unwrap().analysis), (0, Some(TsumegoAnalysis::Running)));
    }
}

#[test]
fn a_study_becomes_a_problem_only_after_the_helpers_engine_move() {
    for captured in [false, true] {
        let mut r = Rig::new();
        let h = r.open();
        r.lines(h, &["ready", "start 19 19", "sync", "bothSync"]);
        r.frame(h, &CORNER);
        r.wb.tsumego(TsumegoCommand::EnterLocalStudy).unwrap();
        r.serve(&|_| None);
        ask_hand(&mut r, h, "kata-get-param");
        let to_problem = || if captured { captured_corner() } else { TsumegoCommand::IsolateProblem };
        let waits = CommandResult::Refused { message_key: "product.tsumegoEngineMoving".into() };
        assert_eq!(r.wb.tsumego(TsumegoCommand::CheckImport).unwrap(), waits);
        assert_eq!(r.wb.tsumego(to_problem()).unwrap(), waits);
        assert_eq!(r.wb.view(false).tsumego.unwrap().mode, TsumegoMode::LocalStudy);
        play_hand(&mut r);
        assert_eq!(r.wb.tsumego(to_problem()).unwrap(), CommandResult::Done);
        assert_eq!(r.wb.view(false).tsumego.unwrap().mode, TsumegoMode::Frame);
    }
}

#[test]
fn the_float_board_shows_a_problems_moves_only_while_the_main_board_does() {
    let (mut r, _) = synced_problem(&[]);
    r.serve(&|_| None);
    out(&mut r.wb, r.engine, "info move E16 visits 40 winrate 0.5 scoreLead 0.1 prior 0.2 order 0 pv E16 rootInfo visits 40");
    let shown = |r: &mut Rig| {
        let view = r.wb.view(false);
        let float = view.readboard.float_board.and_then(|f| f.scene).expect("the float board shows");
        (view.analysis.map(|a| a.candidates.len()), float.analysis.map(|a| a.candidates.len()))
    };
    assert_eq!(shown(&mut r), (Some(1), Some(1)));
    r.wb.engine_input(r.engine, EngineInput::Exited(Some(1)));
    assert_eq!(shown(&mut r), (None, None));
}

#[test]
fn the_helper_clears_or_resizes_the_record_and_not_the_problem_being_solved() {
    // What it asks for, the size the record then has, and whether frames keep coming.
    for (asked, size, frames) in [("clearBoard", 19, true), ("clearBoard", 19, false), ("start 13 13", 13, false)] {
        let (mut r, h) = synced_problem(&[]);
        r.serve(&|_| None);
        for point in [p(4, 2), p(4, 3)] {
            r.wb.edit(EditCommand::Play { point, color: None }).unwrap();
        }
        r.wb.navigate(Navigation::Back(1));
        let shown = |r: &mut Rig| {
            let v = r.wb.view(false);
            (v.tsumego.map(|t| (t.phase, t.problem_stone_count, t.trail)), r.wb.cursor(), r.wb.record_text("t"))
        };
        let problem = shown(&mut r);
        r.line(h, asked);
        if frames {
            r.frame(h, &[(9, 9, 3)]);
            r.frame(h, &[(9, 9, 1), (10, 9, 4)]);
        }
        assert_eq!(shown(&mut r), problem, "{asked}: the trial is left alone");
        // Back on the record, the helper is followed again.
        assert_eq!(r.wb.tsumego(TsumegoCommand::Exit).unwrap(), CommandResult::Done);
        let rec = &r.wb.document().record;
        assert_eq!((rec.size.width, rec.position(ROOT).stones.iter().flatten().count(), r.main_line().len()), (size, 0, 0), "{asked}");
        if size == 19 {
            r.frame(h, &[(9, 9, 3)]);
            assert_eq!(r.main_line(), vec![(Stone::Black, p(9, 9))], "{asked}");
        }
        assert_eq!(r.wb.tsumego(TsumegoCommand::PreviousProblem).unwrap(), CommandResult::Done);
        assert_eq!(shown(&mut r), problem, "{asked}: it comes back whole");
    }
}

#[test]
fn moves_of_the_synced_board_wait_for_the_record_while_a_problem_is_solved() {
    let (mut r, h) = synced_problem(&[]);
    r.serve(&|_| None);
    r.wb.edit(EditCommand::Play { point: p(4, 2), color: None }).unwrap();
    let trial = r.wb.record_text("t");
    let moved: Vec<_> = CORNER.into_iter().chain([(9, 9, 3)]).collect();
    r.frame(h, &moved);
    assert_eq!(r.wb.record_text("t"), trial);
    assert!(!r.helpers.sent_to(h).iter().any(|l| l.starts_with("place")), "a trial move is not clicked: {:?}", r.helpers.sent_to(h));
    r.wb.tsumego(TsumegoCommand::Exit).unwrap();
    r.frame(h, &moved);
    assert_eq!(r.main_line(), vec![(Stone::Black, p(9, 9))]);
}

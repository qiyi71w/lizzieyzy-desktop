//! The record a command was sent for, through the gate the platform adapter asks before it runs
//! a command (`Workbench::record_gate`): a command that acts on the open record does nothing when
//! another record was opened since its sender took the record's id (a dialog left open over the
//! switch, a click before the new record's view arrived); commands of no record run regardless.

use lizzie_core::api::{
    AnalysisScope, Command, CommandResult, EditCommand, FlashTarget, GameCommand, OpenSource, RecordReplaced,
};
use lizzie_core::browse::Navigation;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::record::{Point, RecordFormat, ROOT};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in these tests"))
    }
}

const RECORD_A: &str = "(;SZ[9]PB[Alice A]PW[Bob A]KM[6.5];B[ee])";
const RECORD_B: &str = "(;SZ[19]PB[Carol B]PW[Dave B]KM[7.5];B[pd];W[dp])";

/// Opens `text` the way the platform adapter reads a file; returns the new record's id.
fn open(wb: &mut Workbench, text: &str) -> u64 {
    let read = formats::parse(RecordFormat::Sgf, text);
    let ticket = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(ticket, read.map(|r| (RecordFormat::Sgf, r))));
    wb.document().id
}

/// A workbench that reads record komi, with `RECORD_A` opened and then `RECORD_B`: the ids of
/// both, B being the open one.
fn a_then_b(dir: &std::path::Path) -> (Workbench, u64, u64) {
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(NoEngines), Vec::new());
    wb.set_read_komi(true).unwrap();
    let a = open(&mut wb, RECORD_A);
    let b = open(&mut wb, RECORD_B);
    assert_ne!(a, b);
    (wb, a, b)
}

/// A command as the platform adapter runs it for the record `document` its sender meant: the
/// record gate, the mode gates, then the operation.
fn send(wb: &mut Workbench, command: Command, document: Option<u64>) -> CommandResult {
    if let Some(answer) = wb.record_gate(&command, document) {
        return answer;
    }
    if let Some(answer) = wb.game_gate(&command) {
        return answer;
    }
    let done = |changed: bool| if changed { CommandResult::Done } else { CommandResult::Unchanged };
    match command {
        Command::Edit { op } => wb.edit(op).unwrap(),
        Command::SetKomi { komi } => done(wb.set_komi(komi).unwrap()),
        Command::Navigate { nav } => done(wb.navigate(nav)),
        Command::SetDisplaySettings { settings } => done(wb.set_display_settings(settings).unwrap()),
        other => panic!("not run in these tests: {other:?}"),
    }
}

/// What a command sent for another record must leave alone: the record's content and saved
/// mark, the session komi and the browsing position.
fn untouched(wb: &mut Workbench) -> (String, String, f64, u64, bool, lizzie_core::record::NodeId, usize) {
    let view = wb.view(false);
    let info = view.document.info;
    (
        info.black,
        info.white,
        view.komi,
        view.document.revision,
        view.document.unsaved,
        view.position.node,
        wb.document().record.node(ROOT).children.len(),
    )
}

fn game_info() -> Command {
    Command::Edit { op: EditCommand::SetGameInfo { black: "Alice A".into(), white: "Bob A".into(), komi: Some(6.5) } }
}

fn click(x: u16, y: u16) -> Command {
    Command::Edit { op: EditCommand::Play { point: Point { x, y }, color: None } }
}

#[test]
fn a_dialog_left_open_over_a_record_switch_does_not_change_the_new_record() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, a, b) = a_then_b(dir.path());
    let before = untouched(&mut wb);
    assert_eq!((before.0.as_str(), before.1.as_str(), before.2, before.4), ("Carol B", "Dave B", 7.5, false));

    // 编辑棋局信息 was opened on A; its 确定 arrives with B open.
    assert_eq!(send(&mut wb, game_info(), Some(a)), CommandResult::Unchanged);
    assert_eq!(untouched(&mut wb), before, "B keeps its names, komi and saved mark");

    // The same dialog opened on B applies as before.
    assert_eq!(send(&mut wb, game_info(), Some(b)), CommandResult::Done);
    let after = untouched(&mut wb);
    assert_eq!((after.0.as_str(), after.1.as_str(), after.2, after.4), ("Alice A", "Bob A", 6.5, true));
}

#[test]
fn a_click_sent_for_the_record_shown_before_the_switch_is_not_played() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, a, b) = a_then_b(dir.path());
    let before = untouched(&mut wb);

    // The page still showed A (9 lines) when the user clicked; B (19 lines) is open already.
    assert_eq!(send(&mut wb, click(4, 4), Some(a)), CommandResult::Unchanged);
    assert_eq!(send(&mut wb, Command::Navigate { nav: Navigation::Last }, Some(a)), CommandResult::Unchanged);
    assert_eq!(send(&mut wb, Command::SetKomi { komi: 0.5 }, Some(a)), CommandResult::Unchanged);
    assert_eq!(untouched(&mut wb), before, "no move, no browsing and no komi reach B");

    // A click on the record that is shown plays as before.
    assert_eq!(send(&mut wb, click(4, 4), Some(b)), CommandResult::Done);
    let after = untouched(&mut wb);
    assert_eq!((after.6, after.4), (2, true), "a second variation at the root of B");
}

#[test]
fn a_sender_that_names_no_record_acts_on_the_open_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, _, _) = a_then_b(dir.path());
    // Acceptance automation and the command line name no record.
    assert_eq!(send(&mut wb, click(4, 4), None), CommandResult::Done);
    assert_eq!(wb.document().record.node(ROOT).children.len(), 2);
}

#[test]
fn every_command_that_acts_on_the_open_record_is_held_to_the_record_it_was_sent_for() {
    let dir = tempfile::tempdir().unwrap();
    let (wb, a, b) = a_then_b(dir.path());
    let settings = wb.config().clone();
    let point = Point { x: 3, y: 3 };
    let held = [
        // The dialogs: 编辑棋局信息, 规则面板, 设置棋盘大小, 死活题, the game dialogs.
        game_info(),
        Command::SetKataRules { rules: "{}".into(), komi: 6.5, rule_set: None, auto_load: true },
        Command::Edit { op: EditCommand::SetBoardSize { width: 13, height: 13 } },
        Command::Edit { op: EditCommand::FrameTsumego { settings: settings.tsumego.frame.clone() } },
        Command::Game { op: GameCommand::Continue { kind: lizzie_core::api::GameKind::Genmove, human: Some(lizzie_core::record::Stone::Black) } },
        // Direct input: stones, passes, marks, the bottom bar's delete, variations, comments.
        click(3, 3),
        Command::Edit { op: EditCommand::Insert { point, color: lizzie_core::record::Stone::White } },
        Command::Edit { op: EditCommand::EditStone { point, change: lizzie_core::record::StoneChange::Delete } },
        Command::Edit { op: EditCommand::Pass },
        Command::Edit { op: EditCommand::ToggleMark { point, tool: lizzie_core::record::MarkTool::Triangle } },
        Command::Edit { op: EditCommand::DeleteMoveNoHint },
        Command::Edit { op: EditCommand::AddVariationAsBranch { moves: vec![Some(point)] } },
        Command::Edit { op: EditCommand::SetComment { node: ROOT, comment: "for A".into() } },
        // Analysis results, komi, browsing, saving.
        Command::ClearAnalysisInfo { scope: AnalysisScope::All },
        Command::ClearAnalysisCache { scope: AnalysisScope::Current },
        Command::SetKomi { komi: 6.5 },
        Command::SetDrawBias { value: 3 },
        Command::GotoNode { node: ROOT },
        Command::GotoMoveNumber { number: 1 },
        Command::StartFlashAnalysis { target: FlashTarget::MoveRange { start_move: 1, end_move: 1 } },
        Command::SaveRecord { confirmed: None, suggested_name: "Alice A_Vs_Bob A".into() },
        Command::CopyRecord,
    ];
    for command in &held {
        assert_eq!(wb.record_gate(command, Some(a)), Some(CommandResult::Unchanged), "{command:?}");
        assert_eq!(wb.record_gate(command, Some(b)), None, "sent for the open record: {command:?}");
        assert_eq!(wb.record_gate(command, None), None, "sent for no record: {command:?}");
    }
}

#[test]
fn settings_and_engine_commands_run_whatever_record_they_were_sent_for() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, a, _) = a_then_b(dir.path());
    let config = wb.config().clone();
    let free = [
        Command::SetDisplaySettings { settings: config.display.clone() },
        Command::SetEditSettings { settings: config.edit.clone() },
        Command::SetAnalysisSettings { settings: config.engine.analysis.clone() },
        Command::SaveInitSettings { display: config.display.clone(), analysis: config.engine.analysis.clone() },
        Command::SaveEngineSettings { engines: Vec::new(), startup: config.engine.startup.clone() },
        Command::SaveStartupRules { rule_set: None },
        Command::SetLogging { settings: config.logging.clone() },
        Command::SetLanguage { language: config.ui.language },
        Command::SetReadKomi { enabled: false },
        Command::RestartEngine,
        Command::ToggleAnalysis,
        Command::OpenRecord { path: "/y.sgf".into(), source: OpenSource::Drop },
        // What runs can always be stopped.
        Command::Game { op: GameCommand::End },
        Command::StopAutoAnalysis,
        Command::CancelFlashAnalysis,
    ];
    for command in &free {
        assert_eq!(wb.record_gate(command, Some(a)), None, "{command:?}");
    }

    // 综合设置 left open over the switch still saves.
    let mut display = config.display.clone();
    display.coordinates = !display.coordinates;
    assert_eq!(send(&mut wb, Command::SetDisplaySettings { settings: display.clone() }, Some(a)), CommandResult::Done);
    assert_eq!(wb.config().display, display);
}

#[test]
fn the_sender_is_told_the_record_its_own_command_made() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, a, b) = a_then_b(dir.path());
    assert_eq!(wb.replacement_of(a), None, "B was read: its view tells of it");

    // 清空棋盘 sent for B makes a new record in its place.
    assert_eq!(send(&mut wb, Command::Edit { op: EditCommand::ClearBoard }, Some(b)), CommandResult::Done);
    let made = wb.document().id;
    let after = wb.view(false).seq;
    assert_eq!(wb.replacement_of(b), Some(RecordReplaced { document: made, after }));
    // The sender's next click, sent for the record it was told of, is played there.
    assert_eq!(send(&mut wb, click(3, 3), Some(made)), CommandResult::Done);
    assert_eq!(wb.document().record.node(ROOT).children.len(), 1);

    // A record read meanwhile is not the one that command made.
    open(&mut wb, RECORD_A);
    assert_eq!(wb.replacement_of(b), None);
}

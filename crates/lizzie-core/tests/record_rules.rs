//! 棋谱规则 through the public `Workbench` operations and the SGF writer, with controlled engines:
//! a new game sets a foreground KataGo back to its startup rules (启动时自动应用 on) and takes the
//! rules the engine confirmed or reports as the record's; the 规则面板 changes the record's rules,
//! going on with the engine's rules does not; and the saved `RU` keeps the text read while the
//! rules are the ones it states, else names them or writes their JSON.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lizzie_core::api::{CommandResult, EditCommand, GameCommand, GameKind, OpenSource, RulesStatus};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::rules::KataRules;
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::{sgf, sgf_write};
use lizzie_core::record::{GameType, GomokuRule, Point, RecordFormat};
use lizzie_core::settings::{GameSettings, Storage, TsumegoFrameSettings};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::{TsumegoAttacker, TsumegoKoThreat, TsumegoToPlay};
use lizzie_core::workbench::{OpenOrigin, Workbench};

/// Each engine: the commands it was sent and not yet answered, the rules it holds, and whether it
/// refuses `kata-set-rules`.
#[derive(Default)]
struct Engine {
    sent: Vec<String>,
    rules: String,
    refuse_rules: bool,
}

/// The engines started; `leela`: they are Leela Zero, which has no rules commands.
#[derive(Clone, Default)]
struct World {
    engines: Arc<Mutex<HashMap<InstanceId, Engine>>>,
    leela: bool,
}

impl World {
    fn take(&self, id: InstanceId) -> Vec<String> {
        std::mem::take(&mut self.engines.lock().unwrap().get_mut(&id).unwrap().sent)
    }
    fn last(&self) -> InstanceId {
        *self.engines.lock().unwrap().keys().max().unwrap()
    }
    fn refuse_rules(&self, id: InstanceId) {
        self.engines.lock().unwrap().get_mut(&id).unwrap().refuse_rules = true;
    }
    /// The rules the engine holds now.
    fn rules(&self, id: InstanceId) -> String {
        self.engines.lock().unwrap()[&id].rules.clone()
    }
}

struct FakeIo(InstanceId, World);

impl EngineIo for FakeIo {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.1.engines.lock().unwrap().get_mut(&self.0).unwrap().sent.push(line.to_string());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

struct FakeLauncher(World);

impl Launcher for FakeLauncher {
    fn launch(&self, id: InstanceId, _spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        let engine = Engine { rules: TROMP_TAYLOR.into(), ..Engine::default() };
        self.0.engines.lock().unwrap().insert(id, engine);
        Ok(Box::new(FakeIo(id, self.0.clone())))
    }
}

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\nstop";
const LEELA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nlz-analyze";
/// KataGo's `kata-get-rules` answers; the engine starts with Tromp-Taylor rules, its own default.
const TROMP_TAYLOR: &str = r#"{"friendlyPassOk":false,"hasButton":false,"ko":"POSITIONAL","scoring":"AREA","suicide":true,"tax":"NONE","whiteHandicapBonus":"0"}"#;
const JAPANESE: &str = r#"{"friendlyPassOk":false,"hasButton":false,"ko":"SIMPLE","scoring":"TERRITORY","suicide":false,"tax":"SEKI","whiteHandicapBonus":"0"}"#;
const CHINESE: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
/// 中国规则 2027·平局先停胜: KataGo's chinese rules with the button.
const FIRST_PASS: &str = r#"{"friendlyPassOk":true,"hasButton":true,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
const AP: &str = "LizzieYzy Next 2";

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// Answers every outstanding command as the engine does: `kata-set-rules` takes the rules (unless
/// the engine refuses them), `kata-get-rules` reads back the rules held. Returns the commands
/// answered, without their ids, in the order they were sent.
fn answer_all(wb: &mut Workbench, world: &World, id: InstanceId) -> Vec<String> {
    let mut answered = Vec::new();
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return answered;
        }
        for line in pending {
            out(wb, id, "");
            let (n, cmd) = line.split_once(' ').unwrap();
            let reply = {
                let mut engines = world.engines.lock().unwrap();
                let engine = engines.get_mut(&id).unwrap();
                match cmd.split(' ').next().unwrap() {
                    "name" => Ok(Some(if world.leela { "Leela Zero" } else { "KataGo" }.to_string())),
                    "version" => Ok(Some(if world.leela { "0.17" } else { "1.18.1" }.to_string())),
                    "list_commands" => Ok(Some(if world.leela { LEELA } else { KATA }.to_string())),
                    "kata-set-rules" if engine.refuse_rules => Err(()),
                    "kata-set-rules" => {
                        engine.rules = cmd["kata-set-rules ".len()..].to_string();
                        Ok(Some(String::new()))
                    }
                    "kata-get-rules" => Ok(Some(engine.rules.clone())),
                    "kata-analyze" | "lz-analyze" => Ok(None),
                    _ => Ok(Some(String::new())),
                }
            };
            match reply {
                Ok(Some(text)) => {
                    out(wb, id, &format!("={n} {text}"));
                    out(wb, id, "");
                }
                Ok(None) => out(wb, id, &format!("={n}")),
                Err(()) => {
                    out(wb, id, &format!("?{n} illegal rules"));
                    out(wb, id, "");
                }
            }
            answered.push(cmd.to_string());
        }
    }
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

/// A workbench in `dir` with one engine entry, not started.
fn workbench(dir: &std::path::Path, world: &World) -> Workbench {
    let mut wb = Workbench::new(storage(dir), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    let profile = EngineProfile { name: "Engine".into(), command: "/opt/engine gtp".into(), ..EngineProfile::default() };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb
}

/// The workbench with its engine started and answered.
fn started(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let mut wb = workbench(dir, world);
    wb.start_engines();
    let id = world.last();
    answer_all(&mut wb, world, id);
    (wb, id)
}

/// A started KataGo whose startup rules (启动时自动应用 on) are the 2002 Chinese rules.
fn started_with_startup_rules(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let (mut wb, id) = started(dir, world);
    apply(&mut wb, world, id, CHINESE, true);
    (wb, id)
}

/// 规则面板 确定 with `rules`, answered by the engine.
fn apply(wb: &mut Workbench, world: &World, id: InstanceId, rules: &str, auto_load: bool) -> Vec<String> {
    let komi = wb.view(false).komi;
    match wb.set_kata_rules(rules, komi, None, auto_load).unwrap() {
        CommandResult::RulesApplied { .. } => {}
        other => panic!("not applied: {other:?}"),
    }
    answer_all(wb, world, id)
}

/// Opens `text` as the file `/game.sgf`; the engine answers what that sends it.
fn open(wb: &mut Workbench, world: &World, id: Option<InstanceId>, text: &str) {
    let ticket = wb.begin_open(OpenOrigin::File { path: "/game.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(ticket, Ok((RecordFormat::Sgf, sgf::read(text).unwrap()))));
    if let Some(id) = id {
        answer_all(wb, world, id);
    }
}

/// The open record as 保存 writes it.
fn saved(wb: &Workbench) -> String {
    sgf_write::write(&wb.document().record, AP, None)
}

/// The root `RU` of the open record as 保存 writes it, if it writes one.
fn saved_ru(wb: &Workbench) -> Option<String> {
    let text = saved(wb);
    let ru = sgf::read(&text).unwrap().info.rules;
    if let Some(ru) = &ru {
        assert!(text.contains(&format!("RU[{ru}]")), "{text}");
    } else {
        assert!(!text.contains("RU["), "{text}");
    }
    ru
}

fn status(wb: &mut Workbench) -> Option<RulesStatus> {
    wb.view(false).engine.session_rules.map(|s| s.status)
}

/// An edit that asks before it replaces a record with moves, confirmed.
fn edit_confirmed(wb: &mut Workbench, command: impl Fn(Option<lizzie_core::api::EditTarget>) -> EditCommand) {
    if let CommandResult::NeedsEditConfirmation { target } = wb.edit(command(None)).unwrap() {
        wb.edit(command(Some(target))).unwrap();
    }
}

/// A game with Japanese rules and a small corner group, so that it can be framed as a problem.
const JAPANESE_GAME: &str = "(;SZ[19]KM[6.5]RU[Japanese]AB[bb][cb][bc]AW[cc][dc][cd];B[db])";

/// The ways a new game begins on the board (AI 陪练 on a new board has its own scenarios).
const NEW_GAMES: [&str; 6] = ["清空棋盘", "新建棋谱", "新对局", "摆成新局面：死活题框定", "摆成新局面：抓取死活题", "设置棋盘大小"];

fn begin_new_game(wb: &mut Workbench, how: &str) {
    match how {
        "清空棋盘" => {
            wb.edit(EditCommand::ClearBoard).unwrap();
        }
        "新建棋谱" => edit_confirmed(wb, |confirmed| EditCommand::NewRecord {
            game_type: GameType::Go,
            gomoku_rule: GomokuRule::Freestyle,
            size: None,
            confirmed,
        }),
        "新对局" => {
            let settings = GameSettings { play_black: true, auto_save: false, ..GameSettings::default() };
            let start = GameCommand::Start { kind: GameKind::Genmove, settings, autoplay: None, engine: None };
            assert_eq!(wb.game(start).unwrap(), CommandResult::Done);
        }
        "摆成新局面：死活题框定" => {
            let settings = TsumegoFrameSettings {
                to_play: TsumegoToPlay::Keep,
                attacker: TsumegoAttacker::Auto,
                ko_threat: TsumegoKoThreat::None,
                wall_distance: 1,
            };
            let framed = wb.edit(EditCommand::FrameTsumego { settings }).unwrap();
            assert!(matches!(framed, CommandResult::TsumegoFramed { .. }), "{framed:?}");
        }
        "摆成新局面：抓取死活题" => {
            let problem = CapturedProblem { direction: 1, width: 2, height: 2, stones: vec![1, 2, 0, 1] };
            wb.edit(EditCommand::LoadCapturedProblem { problem }).unwrap();
        }
        "设置棋盘大小" => {
            wb.edit(EditCommand::SetBoardSize { width: 13, height: 13 }).unwrap();
        }
        other => panic!("{other}"),
    }
}

/// 启动时自动应用 on, a KataGo in the foreground: after a Japanese game, each way of beginning a
/// new game sends KataGo the startup rules and reads them back; until it has confirmed them the
/// record declares no rules, then they are its 棋谱规则.
#[test]
fn a_new_game_sets_katago_back_to_the_startup_rules() {
    for how in NEW_GAMES {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
        open(&mut wb, &world, Some(id), JAPANESE_GAME);
        assert_eq!(world.rules(id), JAPANESE, "{how}: the game's rules reached the engine");

        begin_new_game(&mut wb, how);
        assert_eq!(status(&mut wb), Some(RulesStatus::Pending), "{how}");
        assert_eq!(saved_ru(&wb), None, "{how}: nothing is declared before the engine confirmed");
        let sent = answer_all(&mut wb, &world, id);
        let rules: Vec<&String> = sent.iter().filter(|c| c.contains("-rules")).collect();
        assert_eq!(rules, [&format!("kata-set-rules {CHINESE}"), "kata-get-rules"], "{how}: {sent:?}");
        assert_eq!(world.rules(id), CHINESE, "{how}");
        // The question is part of one view only: this is the first since the answers.
        let view = wb.view(false);
        assert!(view.rules_prompt.is_none(), "{how}");
        assert_eq!(view.engine.session_rules.map(|s| s.status), Some(RulesStatus::Confirmed), "{how}");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"), "{how}");
    }
}

/// 启动时自动应用 off: a new game sends KataGo no rules, and the rules it reported, the ones the
/// game is played under, are the record's.
#[test]
fn without_auto_apply_a_new_game_keeps_the_engines_rules_and_declares_them() {
    for how in NEW_GAMES {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let (mut wb, id) = started(dir.path(), &world);
        open(&mut wb, &world, Some(id), JAPANESE_GAME);
        begin_new_game(&mut wb, how);
        let sent = answer_all(&mut wb, &world, id);
        assert!(!sent.iter().any(|c| c.starts_with("kata-set-rules")), "{how}: {sent:?}");
        assert_eq!(world.rules(id), JAPANESE, "{how}");
        assert_eq!(wb.view(false).engine.session_rules, None, "{how}");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"), "{how}");
    }
}

/// Another engine than KataGo in the foreground: with 启动时自动应用 on a new game sends it no
/// rules and asks nothing, and the record declares none.
#[test]
fn a_new_game_on_another_engine_sends_no_rules_and_declares_none() {
    let dir = tempfile::tempdir().unwrap();
    let kata = World::default();
    let (wb, _) = started_with_startup_rules(dir.path(), &kata);
    drop(wb);
    let world = World { leela: true, ..World::default() };
    let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    assert!(wb.config().engine.auto_load_kata_rules);
    wb.start_engines();
    let id = world.last();
    answer_all(&mut wb, &world, id);
    for how in NEW_GAMES {
        open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5]AB[bb][cb][bc]AW[cc][dc][cd];B[db])");
        begin_new_game(&mut wb, how);
        let sent = answer_all(&mut wb, &world, id);
        assert!(!sent.iter().any(|c| c.contains("-rules")), "{how}: {sent:?}");
        let view = wb.view(false);
        assert!(view.engine.session_rules.is_none() && view.rules_prompt.is_none(), "{how}");
        assert_eq!(saved_ru(&wb), None, "{how}");
        if how == "新对局" {
            wb.game(GameCommand::End).unwrap();
            answer_all(&mut wb, &world, id);
        }
    }
}

/// A KataGo that has not reported its rules yet, and no engine at all: the new game's record
/// declares no rules.
#[test]
fn a_new_game_declares_no_rules_before_the_engine_reported_any() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.edit(EditCommand::ClearBoard).unwrap();
    assert_eq!(saved_ru(&wb), None, "no engine");
    wb.start_engines();
    wb.edit(EditCommand::ClearBoard).unwrap();
    assert_eq!(saved_ru(&wb), None, "an engine that has answered nothing yet");
}

/// KataGo does not take the startup rules: the 规则不可用 question is asked, and the rules the
/// engine reports, the ones it goes on with, are the new game's.
#[test]
fn startup_rules_katago_does_not_take_ask_the_rules_question() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
    open(&mut wb, &world, Some(id), JAPANESE_GAME);
    world.refuse_rules(id);
    wb.edit(EditCommand::ClearBoard).unwrap();
    let sent = answer_all(&mut wb, &world, id);
    assert!(sent.contains(&format!("kata-set-rules {CHINESE}")), "{sent:?}");
    let view = wb.view(false);
    assert_eq!(view.engine.session_rules.map(|s| s.status), Some(RulesStatus::Failed));
    let prompt = view.rules_prompt.expect("asked");
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"), "the rules the engine reports");
    assert!(wb.answer_rules_prompt(prompt.prompt, true));
    answer_all(&mut wb, &world, id);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
}

/// 规则面板 确定 on an opened record: its 棋谱规则 are the new rules, it is unsaved, and 保存 writes
/// them; the same rules again change nothing.
#[test]
fn rules_chosen_in_the_panel_become_the_records_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5]RU[Japanese];B[pd])");
    assert!(!wb.document().unsaved());
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
    apply(&mut wb, &world, id, CHINESE, false);
    assert!(wb.document().unsaved());
    assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"));
    let revision = wb.document().revision;
    apply(&mut wb, &world, id, CHINESE, false);
    assert_eq!(wb.document().revision, revision);

    // A record without `RU` takes them too.
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5];B[pd])");
    assert_eq!(saved_ru(&wb), None);
    apply(&mut wb, &world, id, JAPANESE, false);
    assert!(wb.document().unsaved());
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
}

/// The engine cannot take the record's rules and the user goes on with the engine's: the record
/// keeps its rules, in the text it was read with, and is not changed.
#[test]
fn going_on_with_the_engines_rules_leaves_the_records_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    world.refuse_rules(id);
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[7.5]RU[cn];B[pd])");
    let prompt = wb.view(false).rules_prompt.expect("asked");
    assert!(wb.answer_rules_prompt(prompt.prompt, true));
    answer_all(&mut wb, &world, id);
    assert_eq!(world.rules(id), TROMP_TAYLOR, "the engine goes on with its own rules");
    assert_eq!(saved_ru(&wb).as_deref(), Some("cn"));
    assert!(!wb.document().unsaved());
}

/// Rules that are the ones the `RU` read states leave its text alone: Korean rules are KataGo's
/// Japanese rules, so `RU[Korean]` stays, also when the panel returns to them after other rules;
/// an `RU` the program does not understand stays until rules are chosen.
#[test]
fn rules_equal_to_the_ru_read_keep_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5]RU[Korean];B[pd])");
    apply(&mut wb, &world, id, JAPANESE, false);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Korean"));
    assert!(!wb.document().unsaved(), "the same rules");
    // Territory rules are the same whatever `friendlyPassOk` says.
    apply(&mut wb, &world, id, &JAPANESE.replace(r#""friendlyPassOk":false"#, r#""friendlyPassOk":true"#), false);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Korean"));
    apply(&mut wb, &world, id, CHINESE, false);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"));
    apply(&mut wb, &world, id, JAPANESE, false);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Korean"), "back to the rules read");

    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5]RU[Ing Goe 1991];B[pd])");
    assert_eq!(saved_ru(&wb).as_deref(), Some("Ing Goe 1991"));
}

/// What 保存 writes for rules that are not the ones read: an official preset by the name other
/// programs read, or by KataGo's name when it has no such name; Korean and Japanese rules as
/// Japanese; any other rules as KataGo's JSON. Each reads back as the same rules.
#[test]
fn newly_written_rules_are_a_name_or_katagos_json() {
    let custom = CHINESE.replace(r#""tax":"NONE""#, r#""tax":"SEKI""#);
    let cases = [
        ("chinese", "Chinese"),
        ("japanese", "Japanese"),
        ("aga", "AGA"),
        ("korean", "Japanese"),
        ("new-zealand", "NZ"),
        ("bga", "AGA"),
        ("tromp-taylor", "tromp-taylor"),
        ("stone-scoring", "stone-scoring"),
        ("chinese-ogs", "chinese-ogs"),
        ("goe", "goe"),
        ("aga-button", "aga-button"),
        ("ancient-territory", "ancient-territory"),
        (FIRST_PASS, FIRST_PASS),
        (custom.as_str(), custom.as_str()),
    ];
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    for (rules, written) in cases {
        apply(&mut wb, &world, id, rules, false);
        assert_eq!(saved_ru(&wb).as_deref(), Some(written), "{rules}");
        assert_eq!(KataRules::parse(written), KataRules::parse(rules), "{rules} reads back");
        // Saved and opened again, the engine is given the same rules.
        let text = saved(&wb);
        apply(&mut wb, &world, id, TROMP_TAYLOR, false);
        open(&mut wb, &world, Some(id), &text);
        assert_eq!(KataRules::parse(&world.rules(id)), KataRules::parse(rules), "{rules} reopened");
        assert_eq!(saved(&wb), text, "{rules} written again as read");
        wb.edit(EditCommand::ClearBoard).unwrap();
        answer_all(&mut wb, &world, id);
    }
}

/// A record without 棋谱规则 is written without `RU`: an opened one that has none, with any engine.
#[test]
fn a_record_without_rules_is_saved_without_ru() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5];B[pd])");
    assert_eq!(saved_ru(&wb), None);
    assert!(!wb.document().unsaved());
}

/// A Gomoku record's `RU` is its 五子棋规则: KataGo's rules chosen in the panel do not change it.
#[test]
fn a_gomoku_record_keeps_its_own_ru() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
    edit_confirmed(&mut wb, |confirmed| EditCommand::NewRecord {
        game_type: GameType::Gomoku,
        gomoku_rule: GomokuRule::Renju,
        size: None,
        confirmed,
    });
    let sent = answer_all(&mut wb, &world, id);
    assert!(!sent.iter().any(|c| c.starts_with("kata-set-rules")), "{sent:?}");
    let written = saved(&wb);
    assert!(written.contains("RU[Gomoku Renju]"), "{written}");
    apply(&mut wb, &world, id, JAPANESE, false);
    assert_eq!(saved(&wb), written);
}

/// 撤销 brings the kept record back as a whole: with its komi also its 棋谱规则, which the engine
/// is given again.
#[test]
fn undoing_an_edit_brings_back_the_rules_the_record_had_then() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, &world, Some(id), "(;SZ[19]KM[6.5]RU[Japanese];B[pd];W[dd])");
    wb.navigate(lizzie_core::browse::Navigation::Last);
    wb.edit(EditCommand::DeleteMove { confirmed: None }).unwrap();
    apply(&mut wb, &world, id, CHINESE, false);
    assert_eq!((saved_ru(&wb).as_deref(), world.rules(id).as_str()), (Some("Chinese"), CHINESE));
    assert_eq!(wb.edit(EditCommand::UndoEdit).unwrap(), CommandResult::Done);
    answer_all(&mut wb, &world, id);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
    assert_eq!(KataRules::parse(&world.rules(id)), KataRules::parse(JAPANESE));
}

/// A workbench started anew in `dir`, where 启动时自动应用 was turned on with the 2002 Chinese
/// rules: its engine is started and has answered nothing yet.
fn restarted_with_startup_rules(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let before = World::default();
    drop(started_with_startup_rules(dir, &before));
    let mut wb = Workbench::new(storage(dir), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    wb.start_engines();
    (wb, world.last())
}

fn play(wb: &mut Workbench, x: u16, y: u16) {
    wb.edit(EditCommand::Play { point: Point { x, y }, color: None }).unwrap();
}

/// The empty board the program starts with is a new game: with 启动时自动应用 on, the startup rules
/// KataGo confirmed while starting are its 棋谱规则, also when the first move was played before
/// the engine answered. Nothing more is sent for it than the engine's start sends.
#[test]
fn the_board_the_program_starts_with_takes_the_startup_rules_katago_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = restarted_with_startup_rules(dir.path(), &world);
    play(&mut wb, 3, 3);
    assert_eq!(saved_ru(&wb), None, "nothing is declared before the engine confirmed");
    let sent = answer_all(&mut wb, &world, id);
    let rules: Vec<&String> = sent.iter().filter(|c| c.contains("-rules")).collect();
    assert_eq!(rules, [&format!("kata-set-rules {CHINESE}"), "kata-get-rules"], "{sent:?}");
    assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"));
    assert!(saved(&wb).contains(";B[dd]"), "the same game");
    assert!(wb.view(false).rules_prompt.is_none());
}

/// 启动时自动应用 on, but KataGo does not take the startup rules while starting: the starting
/// board's rules are the ones the engine reports, never the configured ones.
#[test]
fn the_starting_board_takes_the_rules_katago_reports_when_it_kept_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = restarted_with_startup_rules(dir.path(), &world);
    world.refuse_rules(id);
    answer_all(&mut wb, &world, id);
    assert_eq!(world.rules(id), TROMP_TAYLOR);
    assert_eq!(saved_ru(&wb).as_deref(), Some("tromp-taylor"));
}

/// 启动时自动应用 off: the starting board takes the rules the foreground KataGo reported; with
/// another engine, or none, it has none.
#[test]
fn without_auto_apply_the_starting_board_takes_the_rules_katago_reported() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    play(&mut wb, 3, 3);
    let sent = answer_all(&mut wb, &world, id);
    assert!(!sent.iter().any(|c| c.starts_with("kata-set-rules")), "{sent:?}");
    assert_eq!(saved_ru(&wb).as_deref(), Some("tromp-taylor"));

    let dir = tempfile::tempdir().unwrap();
    let world = World { leela: true, ..World::default() };
    let (mut wb, id) = started(dir.path(), &world);
    play(&mut wb, 3, 3);
    answer_all(&mut wb, &world, id);
    assert_eq!(saved_ru(&wb), None, "Leela Zero");

    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path(), &World::default());
    play(&mut wb, 3, 3);
    assert_eq!(saved_ru(&wb), None, "no engine");
}

/// The rules the engine reports do not make an untouched starting board a changed record: it is
/// as little saved as before, and still the empty game a record opens over without a question.
#[test]
fn an_untouched_starting_board_is_not_changed_by_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = restarted_with_startup_rules(dir.path(), &world);
    let before = wb.view(false).document;
    answer_all(&mut wb, &world, id);
    let after = wb.view(false).document;
    assert_eq!(after.info.rules.as_deref(), Some("Chinese"));
    assert_eq!((after.unsaved, after.saved_revision, after.path), (before.unsaved, before.saved_revision, before.path));
    assert_eq!(wb.edit(EditCommand::UndoEdit).unwrap(), CommandResult::Unchanged, "nothing to undo");
    assert_eq!(wb.paste_decision("(;SZ[19];B[dd])", false), lizzie_core::workbench::PasteDecision::Proceed);
}

/// A record opened, or a new game begun, before the engine answered: the starting board's rules
/// are not written to it.
#[test]
fn the_starting_boards_rules_do_not_reach_another_record() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.start_engines();
    let id = world.last();
    open(&mut wb, &world, None, "(;SZ[19]KM[6.5];B[dd])");
    answer_all(&mut wb, &world, id);
    assert_eq!(saved_ru(&wb), None);
    assert!(!wb.document().unsaved());
}

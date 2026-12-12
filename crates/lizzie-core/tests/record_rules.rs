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
use lizzie_core::settings::{AiTimeMode, GameSettings, Storage, TsumegoFrameSettings};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::{TsumegoAttacker, TsumegoKoThreat, TsumegoToPlay};
use lizzie_core::workbench::{OpenOrigin, Workbench};

/// Each engine: the commands it was sent and not yet answered, the rules it holds, whether it
/// refuses `kata-set-rules`, and whether it is Leela Zero.
#[derive(Default)]
struct Engine {
    sent: Vec<String>,
    rules: String,
    refuse_rules: bool,
    leela: bool,
}

/// The engines started; `leela`: they are Leela Zero, which has no rules commands, as is any
/// engine whose program is named after it.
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
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        let leela = self.0.leela || spec.program.contains("leela");
        let engine = Engine { rules: TROMP_TAYLOR.into(), leela, ..Engine::default() };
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
const AP: &str = "LizzieYzy Next: test";

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// Answers every outstanding command as the engine does: `kata-set-rules` takes the rules (unless
/// the engine refuses them), `kata-get-rules` reads back the rules held. Returns the commands
/// answered, without their ids, in the order they were sent.
fn answer_all(wb: &mut Workbench, world: &World, id: InstanceId) -> Vec<String> {
    answer_in_turns(wb, world, id).concat()
}

/// [`answer_all`], keeping apart what the engine was sent before each round of answers.
fn answer_in_turns(wb: &mut Workbench, world: &World, id: InstanceId) -> Vec<Vec<String>> {
    let mut turns = Vec::new();
    loop {
        let answered = answer_once(wb, world, id);
        if answered.is_empty() {
            return turns;
        }
        turns.push(answered);
    }
}

/// One round of answers: to the commands outstanding now, all written before any of them was
/// answered.
fn answer_once(wb: &mut Workbench, world: &World, id: InstanceId) -> Vec<String> {
    let mut answered = Vec::new();
    for line in world.take(id) {
        out(wb, id, "");
        let (n, cmd) = line.split_once(' ').unwrap();
        let reply = {
            let mut engines = world.engines.lock().unwrap();
            let engine = engines.get_mut(&id).unwrap();
            let leela = engine.leela;
            match cmd.split(' ').next().unwrap() {
                "name" => Ok(Some(if leela { "Leela Zero" } else { "KataGo" }.to_string())),
                "version" => Ok(Some(if leela { "0.17" } else { "1.18.1" }.to_string())),
                "list_commands" => Ok(Some(if leela { LEELA } else { KATA }.to_string())),
                "genmove" => Ok(Some("D4".to_string())),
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
    answered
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
                allow_box_only: false,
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

fn entry(id: &str, program: &str, size: u16) -> EngineProfile {
    EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("{program} gtp"),
        width: size,
        height: size,
        is_default: id == "a",
        ..EngineProfile::default()
    }
}

/// A workbench with the engine entries `engines`; the default one, `a`, is started and has
/// answered.
fn started_with(dir: &std::path::Path, world: &World, engines: Vec<EngineProfile>) -> (Workbench, InstanceId) {
    let mut wb = Workbench::new(storage(dir), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    wb.save_engine_settings(engines, EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = world.last();
    answer_all(&mut wb, world, id);
    (wb, id)
}

fn rules_commands(sent: &[String]) -> Vec<&String> {
    sent.iter().filter(|c| c.contains("-rules")).collect()
}

/// A default KataGo entry of another board size than 19×19: the board the program starts with is
/// made that size before the engine runs, and takes its rules all the same: the startup rules
/// KataGo confirmed while starting (启动时自动应用 on), nothing more being sent for them.
#[test]
fn the_starting_board_of_a_small_board_engine_takes_the_startup_rules_katago_confirmed() {
    for size in [9, 13] {
        let dir = tempfile::tempdir().unwrap();
        let before = World::default();
        let (mut wb, id) = started_with(dir.path(), &before, vec![entry("a", "/opt/katago", size)]);
        apply(&mut wb, &before, id, CHINESE, true);
        drop(wb);

        let world = World::default();
        let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
        wb.set_auto_quick_analyze(false).unwrap();
        wb.start_engines();
        let id = world.last();
        assert_eq!(wb.document().record.size.width, size);
        let untouched = wb.view(false).document;
        let sent = answer_all(&mut wb, &world, id);
        assert_eq!(rules_commands(&sent), [&format!("kata-set-rules {CHINESE}"), "kata-get-rules"], "{size}: {sent:?}");
        let now = wb.view(false).document;
        assert_eq!(now.info.rules.as_deref(), Some("Chinese"), "{size}");
        assert_eq!((now.unsaved, now.saved_revision, now.path), (untouched.unsaved, untouched.saved_revision, untouched.path));
        assert_eq!(wb.edit(EditCommand::UndoEdit).unwrap(), CommandResult::Unchanged, "{size}: nothing to undo");
        play(&mut wb, 3, 3);
        let sent = answer_all(&mut wb, &world, id);
        assert!(rules_commands(&sent).is_empty(), "{size}: {sent:?}");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"), "{size}");
        assert!(wb.view(false).rules_prompt.is_none(), "{size}");
    }
}

/// The same with 启动时自动应用 off: the small starting board takes the rules KataGo reported, and
/// KataGo is sent none.
#[test]
fn without_auto_apply_the_starting_board_of_a_small_board_engine_takes_the_rules_katago_reported() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    wb.save_engine_settings(vec![entry("a", "/opt/katago", 9)], EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = world.last();
    play(&mut wb, 3, 3);
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(rules_commands(&sent), ["kata-get-rules"], "{sent:?}");
    assert_eq!(wb.document().record.size.width, 9);
    assert_eq!(saved_ru(&wb).as_deref(), Some("tromp-taylor"));
}

/// 启动时自动应用 off. On an empty board, choosing an engine entry of another board size makes a
/// new empty board of that size, whose 棋谱规则 are the ones the engine now in front reports:
/// another KataGo's own, none with Leela Zero, never the ones the engine before held.
#[test]
fn an_empty_board_resized_for_another_engine_takes_that_engines_rules() {
    for (program, written) in [("/opt/katago-b", Some("tromp-taylor")), ("/opt/leela", None)] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let engines = vec![entry("a", "/opt/katago", 19), entry("b", program, 9)];
        let (mut wb, a) = started_with(dir.path(), &world, engines);
        apply(&mut wb, &world, a, JAPANESE, false);
        assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));

        assert!(wb.switch_engine(1).unwrap());
        let b = world.last();
        assert_ne!(a, b);
        assert_eq!(saved_ru(&wb), None, "{program}: the engine has answered nothing yet");
        let sent = answer_all(&mut wb, &world, b);
        answer_all(&mut wb, &world, a);
        assert!(!sent.iter().any(|c| c.starts_with("kata-set-rules")), "{program}: {sent:?}");
        assert_eq!(wb.document().record.size.width, 9, "{program}");
        assert_eq!(saved_ru(&wb).as_deref(), written, "{program}");
        let view = wb.view(false);
        assert!(view.rules_prompt.is_none() && view.engine.session_rules.is_none(), "{program}");

        // Back to the first engine, which kept running with the rules it had.
        assert!(wb.switch_engine(0).unwrap());
        answer_all(&mut wb, &world, a);
        assert_eq!(world.last(), b, "{program}: no engine was started");
        assert_eq!(wb.document().record.size.width, 19, "{program}");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"), "{program}");
    }
}

/// 启动时自动应用 on: the board resized for another KataGo takes the rules that engine answered
/// when it was set to the startup rules at its start, sent to it once: the startup rules, or its
/// own when it did not take them. What the engine before confirmed does not count.
#[test]
fn with_auto_apply_a_board_resized_for_another_katago_takes_what_that_engine_answered() {
    for (refuses, written) in [(false, "Chinese"), (true, "tromp-taylor")] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let engines = vec![entry("a", "/opt/katago", 19), entry("b", "/opt/katago-b", 9)];
        let (mut wb, a) = started_with(dir.path(), &world, engines);
        apply(&mut wb, &world, a, CHINESE, true);

        assert!(wb.switch_engine(1).unwrap());
        let b = world.last();
        if refuses {
            world.refuse_rules(b);
        }
        let sent = answer_all(&mut wb, &world, b);
        assert_eq!(rules_commands(&sent), [&format!("kata-set-rules {CHINESE}"), "kata-get-rules"], "{refuses}: {sent:?}");
        assert_eq!(saved_ru(&wb).as_deref(), Some(written), "{refuses}");
    }
}

/// A board made before its engine ran, whose engine `leela` is a ready Leela Zero: after a move
/// was played, the KataGo entry `katago` of the same board size is chosen. The record stays, and
/// has no 棋谱规则 before or after.
fn katago_chosen_after_leela_zero(wb: &mut Workbench, world: &World, leela: InstanceId, katago: u32) {
    let record = wb.document().id;
    play(wb, 2, 2);
    answer_all(wb, world, leela);
    assert_eq!(saved_ru(wb), None, "under Leela Zero");

    assert!(wb.switch_engine(katago).unwrap());
    let c = world.last();
    assert_ne!(c, leela);
    let sent = answer_all(wb, world, c);
    answer_all(wb, world, leela);
    assert_eq!(rules_commands(&sent), ["kata-get-rules"], "{sent:?}");
    assert_eq!(wb.document().id, record, "the same record");
    assert_eq!(saved_ru(wb), None, "under the KataGo chosen later");
    assert!(saved(wb).contains(";B[cc]"), "{}", saved(wb));
}

/// 启动时自动应用 off. The engine that is ready in front of a board made before its engine ran
/// decides the board's 棋谱规则 for good. An empty board resized for a Leela Zero entry has none,
/// and a KataGo of the same board size chosen later, after a move was played, declares none.
#[test]
fn a_board_resized_for_leela_zero_takes_no_rules_from_a_katago_chosen_later() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let engines = vec![entry("a", "/opt/katago", 19), entry("b", "/opt/leela", 9), entry("c", "/opt/katago-c", 9)];
    let (mut wb, a) = started_with(dir.path(), &world, engines);
    assert!(wb.switch_engine(1).unwrap());
    let b = world.last();
    answer_all(&mut wb, &world, b);
    answer_all(&mut wb, &world, a);
    katago_chosen_after_leela_zero(&mut wb, &world, b, 2);
}

/// The same for the board the program starts with when the default engine is Leela Zero.
#[test]
fn the_starting_board_of_leela_zero_takes_no_rules_from_a_katago_chosen_later() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let engines = vec![entry("a", "/opt/leela", 19), entry("c", "/opt/katago-c", 19)];
    let (mut wb, a) = started_with(dir.path(), &world, engines);
    katago_chosen_after_leela_zero(&mut wb, &world, a, 1);
}

/// Another engine chosen before the one a board was made for is ready: the engine in front when
/// one is first ready there decides, a KataGo with the rules it reports, Leela Zero with none,
/// also when the engine the board was made for is chosen again.
#[test]
fn the_engine_first_ready_in_front_of_a_board_decides_its_rules() {
    for (made_for, chosen, written) in [("/opt/leela", "/opt/katago-c", Some("tromp-taylor")), ("/opt/katago-b", "/opt/leela", None)] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let engines = vec![entry("a", "/opt/katago", 19), entry("b", made_for, 9), entry("c", chosen, 9)];
        let (mut wb, _) = started_with(dir.path(), &world, engines);
        assert!(wb.switch_engine(1).unwrap());
        let b = world.last();
        let record = wb.document().id;
        assert!(wb.switch_engine(2).unwrap());
        let c = world.last();
        assert_ne!(b, c, "{chosen}");
        answer_all(&mut wb, &world, c);
        answer_all(&mut wb, &world, b);
        assert_eq!(wb.document().id, record, "{chosen}");
        assert_eq!(saved_ru(&wb).as_deref(), written, "{chosen}");

        assert!(wb.switch_engine(1).unwrap());
        answer_all(&mut wb, &world, world.last());
        answer_all(&mut wb, &world, b);
        assert_eq!(wb.document().id, record, "{chosen}");
        assert_eq!(saved_ru(&wb).as_deref(), written, "{chosen}: the engine the board was made for, chosen again");
    }
}

/// Choosing another engine of the same board size replaces no record: rules the record declares
/// stay its rules, and the engine now in front is given them.
#[test]
fn another_engine_of_the_same_board_size_leaves_declared_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let engines = vec![entry("a", "/opt/katago", 19), entry("b", "/opt/katago-b", 19)];
    let (mut wb, a) = started_with(dir.path(), &world, engines);
    apply(&mut wb, &world, a, CHINESE, true);
    open(&mut wb, &world, Some(a), "(;SZ[19]KM[6.5]RU[Japanese])");
    let record = wb.document().id;
    assert!(wb.switch_engine(1).unwrap());
    let b = world.last();
    answer_all(&mut wb, &world, b);
    assert_eq!(wb.document().id, record);
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
    assert_eq!(world.rules(b), JAPANESE);
}

/// 新对局 as White, so that the engine moves first. `ai_time`: how its time is set; 引擎自带时间
/// sends the engine nothing, so the game begins at once.
fn start_game_as_white(wb: &mut Workbench, ai_time: AiTimeMode) {
    let mut settings = GameSettings { play_black: false, auto_save: false, ..GameSettings::default() };
    settings.ai_time.mode = ai_time;
    let start = GameCommand::Start { kind: GameKind::Genmove, settings, autoplay: None, engine: None };
    assert_eq!(wb.game(start).unwrap(), CommandResult::Done);
}

/// 新对局 with the engine to move first, begun while the engine has not yet answered what the
/// record before sent it: once it has, it is set to the startup rules and has read them back
/// before it is asked for its move, so the move is found under the rules the record declares.
#[test]
fn the_engine_of_a_new_game_takes_the_startup_rules_before_it_is_asked_to_move() {
    for ai_time in [AiTimeMode::EngineOwned, AiTimeMode::Fixed] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
        open(&mut wb, &world, None, JAPANESE_GAME);
        start_game_as_white(&mut wb, ai_time);
        assert_eq!(saved_ru(&wb), None, "{ai_time:?}: nothing is declared before the engine confirmed");
        let turns = answer_in_turns(&mut wb, &world, id);
        let turn_of = |command: &str| turns.iter().position(|t| t.iter().any(|c| c.starts_with(command)));
        let (set, asked) = (turn_of(&format!("kata-set-rules {CHINESE}")), turn_of("genmove"));
        assert!(set.is_some() && asked.is_some(), "{ai_time:?}: {turns:?}");
        assert!(set < asked, "{ai_time:?}: the rules were answered before the move was asked for: {turns:?}");
        assert!(turns[set.unwrap()].iter().any(|c| c == "kata-get-rules"), "{ai_time:?}: {turns:?}");
        assert_eq!(world.rules(id), CHINESE, "{ai_time:?}");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Chinese"), "{ai_time:?}");
        assert!(saved(&wb).contains(";B[dp]"), "{ai_time:?}: the engine's move: {}", saved(&wb));
        assert!(wb.view(false).rules_prompt.is_none(), "{ai_time:?}");
    }
}

/// The same when KataGo does not take the startup rules: the 规则不可用 question is asked, and the
/// move, asked for after the engine answered, is found under the rules it reports, the record's.
#[test]
fn the_engine_of_a_new_game_that_keeps_its_rules_is_asked_to_move_after_it_said_so() {
    for ai_time in [AiTimeMode::EngineOwned, AiTimeMode::Fixed] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
        open(&mut wb, &world, None, JAPANESE_GAME);
        start_game_as_white(&mut wb, ai_time);
        // It takes the Japanese rules of the record before, then no others.
        let mut turns = vec![answer_once(&mut wb, &world, id)];
        world.refuse_rules(id);
        turns.extend(answer_in_turns(&mut wb, &world, id));
        let turn_of = |command: &str| turns.iter().position(|t| t.iter().any(|c| c.starts_with(command)));
        let (set, asked) = (turn_of(&format!("kata-set-rules {CHINESE}")), turn_of("genmove"));
        assert!(set.is_some() && set < asked, "{ai_time:?}: {turns:?}");
        assert_eq!(world.rules(id), JAPANESE, "{ai_time:?}");
        assert!(wb.view(false).rules_prompt.is_some(), "{ai_time:?}: asked");
        assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"), "{ai_time:?}");
    }
}

/// A new game begun while the rules of the record before are still on their way to the engine:
/// what the engine confirmed earlier does not count, the record's rules are the ones it answers
/// once it was set to the startup rules.
#[test]
fn a_new_game_behind_unanswered_rules_waits_for_the_answer_to_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started_with_startup_rules(dir.path(), &world);
    open(&mut wb, &world, None, JAPANESE_GAME);
    wb.edit(EditCommand::ClearBoard).unwrap();
    assert_eq!(status(&mut wb), Some(RulesStatus::Pending));
    assert_eq!(saved_ru(&wb), None);
    answer_once(&mut wb, &world, id);
    assert_eq!(world.rules(id), JAPANESE);
    assert_eq!(saved_ru(&wb), None);
    world.refuse_rules(id);
    let sent = answer_all(&mut wb, &world, id);
    assert!(sent.contains(&format!("kata-set-rules {CHINESE}")), "{sent:?}");
    assert!(wb.view(false).rules_prompt.is_some(), "asked");
    assert_eq!(saved_ru(&wb).as_deref(), Some("Japanese"));
}

/// Answers every engine in `ids` until none has outstanding commands, stopping before any
/// `genmove` so an active engine match stays in `MatchPhase::Playing` for inspection.
fn answer_engines(wb: &mut Workbench, world: &World, ids: &[InstanceId]) {
    loop {
        let mut any = false;
        for &id in ids {
            let pending = world.take(id);
            let mut deferred = Vec::new();
            let mut ready = Vec::new();
            for line in pending {
                if line.split_once(' ').is_some_and(|(_, cmd)| cmd.starts_with("genmove")) {
                    deferred.push(line);
                } else {
                    ready.push(line);
                }
            }
            if !ready.is_empty() {
                world.engines.lock().unwrap().get_mut(&id).unwrap().sent = ready;
                any |= !answer_once(wb, world, id).is_empty();
                world.engines.lock().unwrap().get_mut(&id).unwrap().sent.extend(deferred);
            } else {
                world.engines.lock().unwrap().get_mut(&id).unwrap().sent = deferred;
            }
        }
        if !any {
            break;
        }
    }
}

/// 人机续弈 (`GameKind::Genmove`, `continue_play: true`) replays the current line onto a new board:
/// a Go record with 棋谱规则 carries them over (keeping the read text or JSON and syncing a newly
/// chosen engine to them), one without declares none, and a Gomoku record keeps its 五子棋规则.
#[test]
fn replayed_human_continue_game_carries_original_record_rules() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};

    for (sgf_text, expected_ru, expected_engine_rules) in [
        ("(;SZ[19]KM[6.5]RU[Japanese];B[pd];W[dd])", Some("Japanese"), Some(JAPANESE)),
        ("(;SZ[19]KM[6.5]RU[Korean];B[pd];W[dd])", Some("Korean"), Some(JAPANESE)),
        (&format!("(;SZ[19]KM[7.5]RU[{FIRST_PASS}];B[pd];W[dd])"), Some(FIRST_PASS), Some(FIRST_PASS)),
        ("(;SZ[19]KM[6.5];B[pd];W[dd])", None, None),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let engines = vec![entry("a", "/opt/katago-a", 19), entry("b", "/opt/katago-b", 19)];
        let (mut wb, a) = started_with(dir.path(), &world, engines);
        apply(&mut wb, &world, a, CHINESE, true);
        open(&mut wb, &world, Some(a), sgf_text);
        wb.navigate(lizzie_core::browse::Navigation::Last);

        // Continue on the second engine (which starts under Chinese startup rules).
        let settings = GameSettings {
            play_black: true,
            continue_play: true,
            auto_save: false,
            ..GameSettings::default()
        };
        assert_eq!(
            wb.game(GameCommand::Start {
                kind: GameKind::Genmove,
                settings,
                autoplay: None,
                engine: Some("b".into()),
            })
            .unwrap(),
            CommandResult::Done,
            "{sgf_text}"
        );
        let b = world.last();
        assert_ne!(a, b);
        answer_engines(&mut wb, &world, &[a, b]);
        assert_eq!(saved_ru(&wb).as_deref(), expected_ru, "{sgf_text}");
        if let Some(rules) = expected_engine_rules {
            assert_eq!(world.rules(b), rules, "{sgf_text}: newly chosen engine synced to carried rules");
        }
        assert!(saved(&wb).contains(";B[pd];W[dd]"), "{sgf_text}: replayed moves kept");
    }

    // Gomoku continue-play keeps its Gomoku RU untouched.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let gomo = EngineProfile {
        id: "gomo".into(),
        name: "Gomo".into(),
        command: "/opt/katagomo gtp".into(),
        width: 15,
        height: 15,
        is_default: true,
        category: Some(CategoryChoice {
            category: EngineCategory::Gomoku,
            source: CategorySource::User,
        }),
        ..EngineProfile::default()
    };
    let (mut wb, id) = started_with(dir.path(), &world, vec![gomo]);
    open(&mut wb, &world, Some(id), "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi])");
    wb.navigate(lizzie_core::browse::Navigation::Last);
    let settings = GameSettings {
        play_black: true,
        continue_play: true,
        auto_save: false,
        ..GameSettings::default()
    };
    assert_eq!(
        wb.game(GameCommand::Start {
            kind: GameKind::Genmove,
            settings,
            autoplay: None,
            engine: None,
        })
        .unwrap(),
        CommandResult::Done
    );
    answer_all(&mut wb, &world, id);
    let written = saved(&wb);
    assert!(written.contains("GM[4]") && written.contains("RU[Gomoku Renju]"), "{written}");
}

/// 围棋引擎对局 declares the confirmed 本局规则 as the record's 棋谱规则 (written to SGF `RU`
/// per ADR 0008) only when both sides confirmed; when any side is unverified and the user consents
/// to start anyway, no `RU` is declared while the match rules details snapshot stays intact; a
/// Gomoku match keeps its 五子棋规则.
#[test]
fn go_engine_match_declares_record_rules_only_when_both_sides_confirm() {
    use lizzie_core::api::{MatchCommand, MatchPhase, MatchSessionSettings};
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    use lizzie_core::settings::MatchSettings;

    // Confirmed Go engine matches: standard preset name and custom KataGo JSON.
    for (target_rules, expected_ru) in [(JAPANESE, "Japanese"), (FIRST_PASS, FIRST_PASS)] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let engines = vec![entry("a", "/opt/katago-a", 19), entry("b", "/opt/katago-b", 19)];
        let (mut wb, a) = started_with(dir.path(), &world, engines);
        let session = MatchSessionSettings {
            kind: GameKind::Genmove,
            auto_save: true,
            ..MatchSessionSettings::default()
        };
        assert_eq!(
            wb.engine_match(MatchCommand::Start {
                settings: MatchSettings {
                    rules: target_rules.into(),
                    ..MatchSettings::default()
                },
                session,
                first_engine: "a".into(),
                second_engine: "b".into(),
            })
            .unwrap(),
            CommandResult::Done
        );
        let b = world.last();
        assert_ne!(a, b);
        answer_engines(&mut wb, &world, &[a, b]);
        let m = wb.view(false).engine_match.expect("match active");
        assert_eq!(m.phase, MatchPhase::Playing, "{expected_ru}");
        assert_eq!(saved_ru(&wb).as_deref(), Some(expected_ru), "{expected_ru}");
        assert!(matches!(wb.inspect_match_rules(), CommandResult::MatchRulesDetails { .. }));
        assert_eq!(wb.engine_match(MatchCommand::Stop).unwrap(), CommandResult::Done);
        answer_engines(&mut wb, &world, &[a, b]);
        assert_eq!(saved_ru(&wb).as_deref(), Some(expected_ru), "kept after stop");
    }

    // Unverified Go engine match (KataGo vs Leela Zero, user consents): no RU, details intact.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let engines = vec![entry("a", "/opt/katago-a", 19), entry("b", "/opt/leela", 19)];
    let (mut wb, a) = started_with(dir.path(), &world, engines);
    let session = MatchSessionSettings {
        kind: GameKind::Genmove,
        auto_save: false,
        ..MatchSessionSettings::default()
    };
    assert_eq!(
        wb.engine_match(MatchCommand::Start {
            settings: MatchSettings {
                rules: JAPANESE.into(),
                ..MatchSettings::default()
            },
            session,
            first_engine: "a".into(),
            second_engine: "b".into(),
        })
        .unwrap(),
        CommandResult::Done
    );
    let b = world.last();
    answer_engines(&mut wb, &world, &[a, b]);
    let m = wb.view(false).engine_match.expect("match waiting for consent");
    assert!(m.rules_consent_required);
    assert_eq!(
        wb.engine_match(MatchCommand::ConfirmRules { game: m.game, allow: true }).unwrap(),
        CommandResult::Done
    );
    answer_engines(&mut wb, &world, &[a, b]);
    let m = wb.view(false).engine_match.expect("match playing");
    assert_eq!(m.phase, MatchPhase::Playing);
    assert_eq!(saved_ru(&wb), None, "unverified match must not declare RU");
    assert!(
        matches!(wb.inspect_match_rules(), CommandResult::MatchRulesDetails { ref text } if !text.is_empty()),
        "match rules snapshot details must stay intact"
    );

    // Gomoku engine match keeps its Gomoku RU.
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let gomo = |id: &str| EngineProfile {
        id: id.into(),
        name: id.into(),
        command: format!("/opt/katagomo-{id} gtp"),
        width: 15,
        height: 15,
        is_default: id == "g1",
        category: Some(CategoryChoice {
            category: EngineCategory::Gomoku,
            source: CategorySource::User,
        }),
        ..EngineProfile::default()
    };
    let (mut wb, g1) = started_with(dir.path(), &world, vec![gomo("g1"), gomo("g2")]);
    edit_confirmed(&mut wb, |confirmed| EditCommand::NewRecord {
        game_type: GameType::Gomoku,
        gomoku_rule: GomokuRule::Renju,
        size: None,
        confirmed,
    });
    let session = MatchSessionSettings {
        kind: GameKind::Genmove,
        auto_save: false,
        ..MatchSessionSettings::default()
    };
    assert_eq!(
        wb.engine_match(MatchCommand::Start {
            settings: MatchSettings {
                rules: JAPANESE.into(),
                ..MatchSettings::default()
            },
            session,
            first_engine: "g1".into(),
            second_engine: "g2".into(),
        })
        .unwrap(),
        CommandResult::Done
    );
    let g2 = world.last();
    answer_engines(&mut wb, &world, &[g1, g2]);
    let written = saved(&wb);
    assert!(written.contains("GM[4]") && written.contains("RU[Gomoku Renju]"), "{written}");
}

//! 人机对弈 and 引擎对战 on Gomoku records with scripted KataGomo engines, through the public
//! `Workbench`: a winning five ends the game for its maker (`RE[B+]` / `RE[W+]`), a full board is a
//! draw (`RE[0]`), a pass is a move and two of them end nothing, 最大手数 still ends an engine game,
//! resignations and time-outs write `B+R` / `W+R` / `B+T` / `W+T`, the human's 禁手点 is not
//! played, a 禁手点 the black engine chooses ends the game without a result, and an engine of
//! another 引擎类别 than the record needs is refused. Engine games speak the Gomoku dialect: the
//! record's rule as a basic-rule command, the 和棋归属 as `komi`, no KataGo rules.
//!
//! Independent expectations: the rules of Gomoku and Renju (five in a row wins, a full board
//! without one is a draw, Black's 三三 is forbidden under Renju: RIF International Rules of Renju,
//! 3 and 9.2), SGF FF[4] `RE` (`B+`, `W+`, `0`, `+R`, `+T`), and KataGomo `Gom2026`
//! (9e65ca4124fe9d53be233fd41a94f7619b831497): `name` KataGo, `kata-get-rules` with `basicrule`,
//! `komi` the draw utility, `renju` the basic-rule command.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lizzie_core::api::{
    CategoryStopView, Command, CommandResult, EditCommand, GameCommand, GameEnd, GameKind, GamePhase, MatchCommand,
    MatchEnd, MatchPhase, MatchSessionSettings, OpenSource, OpeningLibraryCommand,
};
use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
use lizzie_core::engine::gtp::{self, LaunchSpec};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::sgf;
use lizzie_core::record::{DrawReason, ForbiddenKind, GomokuRule, NodeKind, Point, RecordFormat, Stone};
use lizzie_core::settings::{AutoPlaySettings, GameSettings, MatchSettings, Storage};
use lizzie_core::workbench::{OpenOrigin, Workbench};

/// Each process's lines received and not yet answered.
type Pending = Arc<Mutex<Vec<(InstanceId, Vec<String>)>>>;

/// The lines each process received and not yet answered, and the program each was launched as.
#[derive(Clone, Default)]
struct World(Pending, Arc<Mutex<HashMap<InstanceId, String>>>);
impl World {
    fn take(&self, id: InstanceId) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().iter_mut().find(|p| p.0 == id).unwrap().1)
    }
    fn ids(&self) -> Vec<InstanceId> {
        self.0.lock().unwrap().iter().map(|p| p.0).collect()
    }
    fn program(&self, id: InstanceId) -> String {
        self.1.lock().unwrap().get(&id).cloned().unwrap_or_default()
    }
}
struct Io(World, InstanceId);
impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().iter_mut().find(|p| p.0 == self.1).unwrap().1.push(line.into());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}
struct Launch(World);
impl Launcher for Launch {
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0 .0.lock().unwrap().push((id, Vec::new()));
        self.0 .1.lock().unwrap().insert(id, spec.program.clone());
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}

/// KataGomo's `list_commands` as far as this client uses it, with `genmove`.
const KATAGOMO_COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nclear_board\nkomi\nplay\nundo\nkata-get-rules\nkata-set-rule\nkata-set-rules\nkata-get-param\nkata-set-param\nkata-analyze\ngenmove\nstop";
const GOM2026_RULES: &str = r#"{"basicrule":"RENJU","firstpasswin":false,"maxmoves":0,"vcnrule":"NOVC"}"#;

fn katagomo(id: &str, name: &str) -> EngineProfile {
    EngineProfile {
        id: id.into(),
        name: name.into(),
        command: format!("/opt/{id} gtp"),
        width: 15,
        height: 15,
        category: Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::User }),
        ..EngineProfile::default()
    }
}

fn katago(id: &str) -> EngineProfile {
    EngineProfile {
        id: id.into(),
        name: "KataGo".into(),
        command: format!("/opt/{id} gtp"),
        category: Some(CategoryChoice { category: EngineCategory::Go, source: CategorySource::Rules }),
        ..EngineProfile::default()
    }
}

struct Bench {
    wb: Workbench,
    world: World,
    /// Unanswered `genmove` requests: (process, gtp id, command).
    held: Vec<(InstanceId, String, String)>,
    /// Every command each process received, in order.
    sent: HashMap<InstanceId, Vec<String>>,
    streams: Vec<InstanceId>,
    /// `kata-get-rules` answers by program (KataGo's for a Go entry, else KataGomo's by default).
    rules: HashMap<String, &'static str>,
    /// The program whose start-up stops after its `kata-get-rules` answer (its category is known,
    /// it is not ready yet) until [`Bench::resume`].
    stall: Option<String>,
    stalled: Option<InstanceId>,
    /// Lines a stalled process received, answered once it resumes.
    backlog: Vec<String>,
    _dir: tempfile::TempDir,
}

impl Bench {
    fn new(profiles: Vec<EngineProfile>) -> Bench {
        Bench::in_language(profiles, "en-US")
    }

    /// A bench whose interface language is the locale `language`.
    fn in_language(profiles: Vec<EngineProfile>, language: &str) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let mut wb = Workbench::new(
            Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
            Some(language),
            Box::new(Launch(world.clone())),
            vec![],
        );
        let rules = profiles
            .iter()
            .filter(|p| p.category.is_some_and(|c| c.category.is_go()))
            .map(|p| (format!("/opt/{}", p.id), KATAGO_RULES))
            .collect();
        wb.set_auto_quick_analyze(false).unwrap();
        wb.save_engine_settings(profiles, EngineStartup::Default).unwrap();
        let mut b = Bench {
            wb,
            world,
            held: Vec::new(),
            sent: HashMap::new(),
            streams: Vec::new(),
            rules,
            stall: None,
            stalled: None,
            backlog: Vec::new(),
            _dir: dir,
        };
        b.wb.start_engines();
        b.serve();
        b
    }

    fn out(&mut self, id: InstanceId, text: &str) {
        self.wb.engine_input(id, EngineInput::Stdout(text.into()));
    }

    fn reply(&mut self, id: InstanceId, gtp: &str, text: &str) {
        self.out(id, &format!("={gtp} {text}"));
        self.out(id, "");
    }

    /// Answers everything sent as KataGomo would, holding `genmove`.
    fn serve(&mut self) {
        loop {
            let mut any = false;
            for id in self.world.ids() {
                if self.stalled == Some(id) {
                    let lines = self.world.take(id);
                    self.backlog.extend(lines);
                    continue;
                }
                let mut lines = self.world.take(id).into_iter();
                while let Some(line) = lines.next() {
                    any = true;
                    let (gtp, cmd) = line.split_once(' ').unwrap();
                    self.sent.entry(id).or_default().push(cmd.to_string());
                    if let Some(at) = self.streams.iter().position(|s| *s == id) {
                        self.streams.remove(at);
                        self.out(id, "");
                    }
                    if cmd.starts_with("genmove") {
                        self.held.push((id, gtp.into(), cmd.into()));
                        continue;
                    }
                    if cmd.starts_with("kata-analyze") {
                        self.out(id, &format!("={gtp}"));
                        self.streams.push(id);
                        continue;
                    }
                    let program = self.world.program(id);
                    let text = match cmd.split(' ').next().unwrap() {
                        "name" => "KataGo",
                        "version" => "1.12.4",
                        "list_commands" => KATAGOMO_COMMANDS,
                        "kata-get-rules" => self.rules.get(&program).copied().unwrap_or(GOM2026_RULES),
                        "kata-get-param" => "0",
                        _ => "",
                    };
                    self.reply(id, gtp, text);
                    if cmd == "kata-get-rules" && self.stall.as_deref() == Some(program.as_str()) {
                        self.stall = None;
                        self.stalled = Some(id);
                        self.backlog.extend(lines.by_ref());
                    }
                }
            }
            if !any {
                return;
            }
        }
    }

    /// The stalled process answers what it was sent meanwhile, and from now on.
    fn resume(&mut self) {
        let Some(id) = self.stalled.take() else { return };
        let mut lines = std::mem::take(&mut self.backlog);
        lines.extend(self.world.take(id));
        self.world.0.lock().unwrap().iter_mut().find(|p| p.0 == id).unwrap().1 = lines;
        self.serve();
    }

    /// The commands sent to the process launched as `program`.
    fn sent_to(&self, program: &str) -> Vec<String> {
        self.sent.iter().filter(|(id, _)| self.world.program(**id) == program).flat_map(|(_, s)| s.clone()).collect()
    }

    /// The engine asked for a move answers `vertex`.
    fn genmove(&mut self, vertex: &str) {
        let (id, gtp, _) = self.held.pop().unwrap_or_else(|| panic!("no genmove waits"));
        assert!(self.held.is_empty(), "one engine moves at a time: {:?}", self.held);
        self.reply(id, &gtp, vertex);
        self.serve();
    }

    fn open(&mut self, text: &str) {
        let record = sgf::read(text).unwrap();
        let t = self.wb.begin_open(OpenOrigin::File { path: "/g.sgf".into(), source: OpenSource::Drop });
        assert!(self.wb.complete_open(t, Ok((RecordFormat::Sgf, record))));
        self.wb.navigate(lizzie_core::browse::Navigation::Last);
        self.serve();
    }

    fn play(&mut self, x: u16, y: u16) -> CommandResult {
        let r = self.wb.edit(EditCommand::Play { point: Point { x, y }, color: None }).unwrap();
        self.serve();
        r
    }

    fn game(&mut self, kind: GameKind, settings: GameSettings, autoplay: Option<AutoPlaySettings>) -> CommandResult {
        let r = self.wb.game(GameCommand::Start { kind, settings, autoplay, engine: None }).unwrap();
        self.serve();
        r
    }

    fn game_phase(&self) -> Option<GamePhase> {
        self.wb.inspect().game.map(|g| g.phase)
    }

    fn result(&self) -> String {
        self.wb.document().record.info.result.clone()
    }

    fn moves(&self) -> usize {
        let rec = &self.wb.document().record;
        rec.path_to(self.wb.cursor()).iter().filter(|&&n| matches!(rec.node(n).kind, NodeKind::Move { .. } | NodeKind::Pass { .. })).count()
    }

    /// An engine game of the list's first two entries.
    fn start_match(&mut self, session: MatchSessionSettings) -> CommandResult {
        let ids: Vec<String> = self.wb.inspect().settings.engine.engines.iter().map(|e| e.id.clone()).collect();
        let r = self
            .wb
            .engine_match(MatchCommand::Start {
                settings: MatchSettings { rules: "chinese".into(), komi: 7.5, ..MatchSettings::default() },
                session,
                first_engine: ids[0].clone(),
                second_engine: ids[1].clone(),
            })
            .unwrap();
        self.serve();
        r
    }

    fn match_phase(&self) -> Option<MatchPhase> {
        self.wb.inspect().engine_match.map(|m| m.phase)
    }

    fn all_sent(&self) -> Vec<String> {
        self.sent.values().flatten().cloned().collect()
    }
}

fn genmove_game(human_black: bool) -> GameSettings {
    GameSettings { play_black: human_black, continue_play: true, auto_save: false, ..GameSettings::default() }
}

fn genmove_match() -> MatchSessionSettings {
    MatchSessionSettings {
        kind: GameKind::Genmove,
        auto_save: false,
        exchange_colors: false,
        continue_position: true,
        ..MatchSessionSettings::default()
    }
}

/// 15×15 有禁手, Black to play: four black stones in column H (H8–H5 from the top: hh hi hj hk), four
/// white ones apart on the top row.
const BLACK_FOUR: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15]AB[hh][hi][hj][hk]AW[aa][ca][ea][ga]PL[B])";
/// White has the four in column H; Black's stones are apart on the top row; Black to play.
const WHITE_FOUR: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15]AW[hh][hi][hj][hk]AB[aa][ca][ea][ga]PL[B])";
/// Black's 三三 at hh (H8): two black stones below it in column H (hg is above; hf, hg) and two
/// left of it on row 8 (fh, gh), all open. Black to play.
const BLACK_DOUBLE_THREE: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15]AB[hf][hg][fh][gh]AW[aa][ca][ea][ga]PL[B])";
/// 3×3: eight stones, no five possible; Black to play at the last point (cc).
const ALMOST_FULL: &str = "(;GM[4]FF[4]RU[Gomoku Freestyle]SZ[3]AB[aa][ca][bb][bc]AW[ba][ab][cb][ac]PL[B])";

// ---------------------------------------------------------------- 人机对弈

#[test]
fn a_human_five_ends_the_game_as_a_black_win() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    assert_eq!(b.game(GameKind::Genmove, genmove_game(true), None), CommandResult::Done);
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
    // H4 (x 7, y 11) makes exactly five in column H.
    assert_eq!(b.play(7, 11), CommandResult::Done);
    let outcome = b.wb.view(false).game_outcome.expect("the five ends the game");
    assert_eq!((outcome.end, outcome.result.as_deref()), (GameEnd::Five, Some("B+")));
    assert_eq!(b.result(), "B+");
    assert!(b.held.is_empty(), "the engine is not asked for a move after the five");
    let saved = b.wb.begin_save("/tmp/unused.sgf", "test").text;
    assert!(saved.contains("RE[B+]") && saved.contains("GM[4]"), "{saved}");
    assert!(!saved.contains("KM["), "a Gomoku game has no komi: {saved}");
}

#[test]
fn an_engine_five_ends_the_game_as_a_white_win() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(WHITE_FOUR);
    b.game(GameKind::Genmove, genmove_game(true), None);
    b.play(14, 14);
    assert!(b.held.iter().any(|(_, _, c)| c == "genmove W"), "{:?}", b.held);
    b.genmove("H4");
    let outcome = b.wb.view(false).game_outcome.expect("the engine's five ends the game");
    assert_eq!((outcome.end, outcome.result.as_deref()), (GameEnd::Five, Some("W+")));
    assert_eq!(b.result(), "W+");
}

#[test]
fn a_full_board_without_a_five_is_a_draw() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(ALMOST_FULL);
    b.game(GameKind::Genmove, genmove_game(true), None);
    b.play(2, 2);
    let outcome = b.wb.view(false).game_outcome.expect("the full board ends the game");
    assert_eq!((outcome.end, outcome.result.as_deref()), (GameEnd::Draw, Some("0")));
    assert_eq!(outcome.draw, Some(DrawReason::FullBoard));
    assert_eq!(b.result(), "0");
}

#[test]
fn resignations_and_timeouts_write_their_results() {
    // The engine resigns: the human (Black) wins.
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    b.game(GameKind::Genmove, genmove_game(true), None);
    b.play(0, 14);
    b.genmove("resign");
    assert_eq!(b.result(), "B+R");
    // The human (White) resigns.
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    b.game(GameKind::Genmove, genmove_game(false), None);
    assert_eq!(b.wb.game(GameCommand::Resign).unwrap(), CommandResult::Done);
    assert_eq!(b.result(), "B+R");
    // The human (Black) runs out of time: 10 s 读秒, once.
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    let timed = GameSettings { limit_my_time: true, my_save_time: 0, my_byoyomi_seconds: 1, my_byoyomi_times: 0, ..genmove_game(true) };
    b.game(GameKind::Genmove, timed, None);
    let start = Instant::now();
    for s in 1..60 {
        b.wb.engine_tick(start + Duration::from_secs(s));
        if b.result() == "W+T" {
            break;
        }
    }
    assert_eq!(b.result(), "W+T");
    assert_eq!(b.wb.view(false).game_outcome.map(|o| o.end), Some(GameEnd::HumanTimeout));
}

#[test]
fn two_passes_in_a_row_end_a_gomoku_game_as_a_draw_and_a_single_pass_does_not() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    b.game(GameKind::Genmove, genmove_game(true), None);
    let before = b.moves();
    // A pass, then a move: no two passes in a row.
    assert_eq!(b.wb.edit(EditCommand::Pass).unwrap(), CommandResult::Done);
    b.serve();
    b.genmove("A1");
    assert_eq!(b.game_phase(), Some(GamePhase::Playing), "one pass is a move");
    let notices = b.wb.view(false).game_notices;
    assert!(!notices.iter().any(|n| n.message_key == "LizzieFrame.passInGameTip"), "no Go counting tip: {notices:?}");
    // The human passes and the engine answers with a pass.
    assert_eq!(b.wb.edit(EditCommand::Pass).unwrap(), CommandResult::Done);
    b.serve();
    assert_eq!(b.game_phase(), Some(GamePhase::Playing), "one pass is a move");
    b.genmove("pass");
    assert_eq!(b.moves(), before + 4, "the passes are recorded");
    let outcome = b.wb.view(false).game_outcome.expect("two passes in a row end the game");
    assert_eq!((outcome.end, outcome.result.as_deref()), (GameEnd::Draw, Some("0")));
    assert_eq!(outcome.draw, Some(DrawReason::TwoPasses));
    assert_eq!(b.result(), "0");
    assert!(b.held.is_empty(), "no move is asked for after the draw");
    let saved = b.wb.begin_save("/tmp/unused.sgf", "test").text;
    assert!(saved.contains("RE[0]"), "{saved}");
}

#[test]
fn the_humans_forbidden_point_is_not_played() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_DOUBLE_THREE);
    let shown = b.wb.inspect().position.forbidden_points;
    assert!(shown.iter().any(|f| f.point == Point { x: 7, y: 7 } && f.kind == ForbiddenKind::DoubleThree), "{shown:?}");
    b.game(GameKind::Genmove, genmove_game(true), None);
    let before = (b.wb.cursor(), b.wb.document().revision);
    assert_eq!(b.play(7, 7), CommandResult::Unchanged);
    assert_eq!((b.wb.cursor(), b.wb.document().revision), before, "nothing is played");
    assert!(b.held.is_empty(), "the engine is not asked to move");
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
    assert_eq!(b.play(0, 14), CommandResult::Done, "another point is played");
}

#[test]
fn a_black_engines_forbidden_point_stops_the_game_without_a_result() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_DOUBLE_THREE);
    // The human plays White: the engine moves first, as Black.
    b.game(GameKind::Genmove, genmove_game(false), None);
    let before = b.moves();
    b.genmove("H8");
    let outcome = b.wb.view(false).game_outcome.expect("the forbidden point ends the game");
    assert_eq!(outcome.end, GameEnd::ForbiddenMove);
    assert_eq!(outcome.result, None);
    let forbidden = outcome.forbidden.expect("the refused move");
    assert_eq!((forbidden.point, forbidden.kind), (Point { x: 7, y: 7 }, ForbiddenKind::DoubleThree));
    assert_eq!(forbidden.move_number, 1);
    assert_eq!(b.moves(), before, "the move is not played");
    assert_eq!(b.result(), "");
}

#[test]
fn an_analysis_game_engine_resigns_by_its_win_rate_alone() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    let settings = GameSettings { resign_start_move: 0, resign_move: 2, resign_percent: 10.0, ..genmove_game(true) };
    let autoplay = AutoPlaySettings { playouts_enabled: true, playouts: 100, ..AutoPlaySettings::default() };
    b.game(GameKind::Analysis, settings, Some(autoplay));
    let engine = b.world.ids()[0];
    // A high draw rate (scoreLead) with a good win rate: the engine plays on.
    b.play(0, 14);
    b.out(engine, "info move A14 visits 200 winrate 0.6 scoreMean 95 scoreLead 95 prior 0.5 order 0 pv A14");
    b.serve();
    assert_eq!(b.game_phase(), Some(GamePhase::Playing), "a draw rate is no reason to resign");
    // Two losing decisions in a row: it resigns, whatever its draw rate.
    b.play(2, 14);
    b.out(engine, "info move C14 visits 200 winrate 0.04 scoreMean 0 scoreLead 0 prior 0.5 order 0 pv C14");
    b.serve();
    b.play(4, 14);
    b.out(engine, "info move E14 visits 200 winrate 0.04 scoreMean 0 scoreLead 0 prior 0.5 order 0 pv E14");
    b.serve();
    assert_eq!(b.result(), "B+R");
    assert_eq!(b.wb.view(false).game_outcome.map(|o| o.end), Some(GameEnd::EngineResigned));
}

#[test]
fn an_engine_of_another_category_cannot_play_on_the_record() {
    let mut b = Bench::new(vec![katago("go"), katagomo("one", "KataGomo"), katagomo("two", "KataGomo 2")]);
    b.open(BLACK_FOUR);
    let refused = CommandResult::Refused { message_key: "product.playCategoryMismatch".into() };
    // The Go engine in front: no game.
    assert_eq!(b.game(GameKind::Genmove, genmove_game(true), None), refused);
    assert_eq!(b.wb.game(GameCommand::Continue { kind: GameKind::Genmove, human: None }).unwrap(), refused);
    assert!(b.wb.inspect().game.is_none());
    // Chosen in the dialog: the Gomoku engine plays.
    let r = b.wb.game(GameCommand::Start { kind: GameKind::Genmove, settings: genmove_game(true), autoplay: None, engine: Some("one".into()) }).unwrap();
    assert_eq!(r, CommandResult::Done);
    b.serve();
    b.wb.game(GameCommand::End).unwrap();
    b.serve();
    // An engine game needs both engines of the record's category.
    let start = |first: &str, second: &str| MatchCommand::Start {
        settings: MatchSettings::default(),
        session: genmove_match(),
        first_engine: first.into(),
        second_engine: second.into(),
    };
    assert_eq!(b.wb.engine_match(start("go", "one")).unwrap(), refused);
    assert_eq!(b.wb.engine_match(start("two", "go")).unwrap(), refused);
    assert!(b.wb.inspect().engine_match.is_none());
    assert_eq!(b.wb.engine_match(start("one", "two")).unwrap(), CommandResult::Done);
}

// ---------------------------------------------------------------- 引擎对战

#[test]
fn an_engine_game_ends_on_a_black_five() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_FOUR);
    assert!(b.wb.set_draw_bias(3));
    b.serve();
    assert_eq!(b.start_match(genmove_match()), CommandResult::Done);
    assert_eq!(b.match_phase(), Some(MatchPhase::Playing));
    b.genmove("H4");
    let outcome = b.wb.view(false).match_outcome.expect("the five ends the game");
    assert_eq!((outcome.end, outcome.winner, outcome.result.as_str()), (MatchEnd::Five, Some(Stone::Black), "B+"));
    assert_eq!(b.result(), "B+");
}

#[test]
fn an_engine_game_white_five_is_a_white_win_and_each_engine_has_the_records_rule() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(WHITE_FOUR);
    assert!(b.wb.set_draw_bias(3));
    b.serve();
    b.start_match(genmove_match());
    b.genmove("A1");
    b.genmove("H4");
    let outcome = b.wb.view(false).match_outcome.expect("the five ends the game");
    assert_eq!((outcome.end, outcome.winner, outcome.result.as_str()), (MatchEnd::Five, Some(Stone::White), "W+"));
    assert_eq!(b.result(), "W+");
    // Both engines played under the record's rule and the session's 和棋归属, never KataGo rules
    // or a Go komi.
    assert_eq!(b.sent.len(), 2);
    for (id, sent) in &b.sent {
        let first_move = sent.iter().position(|c| c.starts_with("genmove")).unwrap_or_else(|| panic!("{id:?} moved: {sent:?}"));
        let rule = sent.iter().position(|c| c == "renju").unwrap_or_else(|| panic!("{id:?} got the rule: {sent:?}"));
        assert!(rule < first_move, "the rule before the first move: {sent:?}");
        assert!(sent[..first_move].iter().any(|c| c == "komi 3"), "the draw bias before the first move: {sent:?}");
        assert!(!sent.iter().any(|c| c.starts_with("kata-set-rules") || c.starts_with("komi 7")), "{sent:?}");
    }
}

#[test]
fn an_engine_game_ends_as_a_draw_on_two_passes_in_a_row_and_goes_on_after_one() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_FOUR);
    b.start_match(MatchSessionSettings { max_moves_enabled: true, max_moves: 20, ..genmove_match() });
    b.genmove("pass");
    b.genmove("A1");
    b.genmove("pass");
    assert_eq!(b.match_phase(), Some(MatchPhase::Playing), "one pass ends no Gomoku game");
    b.genmove("pass");
    assert_eq!(b.moves(), 4);
    let outcome = b.wb.view(false).match_outcome.expect("two passes in a row end the game");
    assert_eq!((outcome.end, outcome.result.as_str(), outcome.winner), (MatchEnd::Draw, "0", None));
    assert_eq!(outcome.draw, Some(DrawReason::TwoPasses));
    assert_eq!(outcome.score.draws, 1);
    assert_eq!(outcome.score.double_passes, 0, "not counted as a Go double pass");
    assert_eq!(b.result(), "0");
}

/// The text the UI tables bundled with the product give `key` in `table` (the product's own key
/// table first, then the Java strings, as the UI's `t()` falls back).
fn bundled_text(table: &str, key: &str) -> String {
    let product: serde_json::Value = serde_json::from_str(include_str!("../../../ui/src/i18n/productStrings.json")).unwrap();
    let java: serde_json::Value = serde_json::from_str(include_str!("../../../ui/src/i18n/javaStrings.json")).unwrap();
    product["strings"][table][key]
        .as_str()
        .or_else(|| java["strings"][table][key].as_str())
        .unwrap_or_else(|| panic!("{table} {key}"))
        .to_string()
}

/// A drawn game of a batch: the saved record's file name and the batch summary give the draw as
/// the interface language's Gomoku draw word (`EngineGameInfo.gomokuDraw`), not Go's
/// `ScoreResult.draw` (in Japanese a drawn count of territory, which is a different word), while
/// the record keeps `RE[0]`.
#[test]
fn a_drawn_batch_game_is_saved_and_counted_with_the_gomoku_draw_word() {
    for (language, table) in [("ja-JP", "JaJp"), ("en-US", "EnUs")] {
        let word = bundled_text(table, "EngineGameInfo.gomokuDraw");
        let go_word = bundled_text(table, "ScoreResult.draw");
        if table == "JaJp" {
            assert_ne!(word, go_word, "Japanese words a Gomoku draw apart from a Go one");
        }
        let mut b = Bench::in_language(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")], language);
        b.open(BLACK_FOUR);
        b.start_match(MatchSessionSettings { batch_enabled: true, batch_limit: 2, ..genmove_match() });
        b.genmove("pass");
        b.genmove("pass");
        let jobs = b.wb.take_background_saves();
        for job in &jobs {
            assert!(b.wb.complete_save(job.ticket, Ok(())));
        }
        let outcome = b.wb.view(false).match_outcome.expect("two passes in a row end the game");
        assert_eq!((outcome.end, outcome.result.as_str()), (MatchEnd::Draw, "0"), "{language}");
        let saved = |extension: &str| {
            jobs.iter()
                .find(|j| j.path.extension().is_some_and(|e| e == extension))
                .unwrap_or_else(|| panic!("{language}: a .{extension} saved: {:?}", jobs.iter().map(|j| &j.path).collect::<Vec<_>>()))
        };
        let record = saved("sgf");
        let name = record.path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains(&format!(")_{word}_")), "{language}: {name}");
        assert!(record.text.contains("RE[0]"), "{language}: {}", record.text);
        let summary = &saved("txt").text;
        assert!(summary.contains(&format!(" {word}: 1")), "{language}: {summary}");
        if word != go_word {
            assert!(!name.contains(&format!("_{go_word}_")), "{language}: {name}");
            assert!(!summary.contains(&format!(" {go_word}: ")), "{language}: {summary}");
        }
    }
}

#[test]
fn an_engine_game_stops_at_its_move_limit() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_FOUR);
    b.start_match(MatchSessionSettings { max_moves_enabled: true, max_moves: 3, ..genmove_match() });
    b.genmove("pass");
    b.genmove("A1");
    b.genmove("C1");
    b.genmove("pass");
    assert_eq!(b.moves(), 4);
    // The move after the limit is not played.
    b.genmove("E1");
    assert_eq!(b.moves(), 4);
    let outcome = b.wb.view(false).match_outcome.expect("the move limit ends the game");
    assert_eq!((outcome.end, outcome.result.as_str()), (MatchEnd::MaxMoves, ""));
}

/// 当前局面续弈 from a position the rules have already ended (two passes in a row, a five): the
/// engine game ends with that result before any engine is asked for a move or a search, in both
/// modes, alone or as a batch's first game, and the record's last move stays. It counts as a game
/// that started (the 引擎对局 form closes), unlike a start that failed.
#[test]
fn an_engine_game_continuing_an_ended_position_ends_at_once_without_a_search() {
    let passed = BLACK_FOUR.replace(")", ";B[];W[])");
    let five = BLACK_FOUR.replace(")", ";B[hl])");
    let analysis = MatchSessionSettings {
        kind: GameKind::Analysis,
        time_enabled: false,
        visits_enabled: true,
        first_visits: 10,
        second_visits: 10,
        ..genmove_match()
    };
    for session in [genmove_match(), analysis] {
        for games in [1, 2] {
            for (record, end, re) in [(&passed, MatchEnd::Draw, "0"), (&five, MatchEnd::Five, "B+")] {
                let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
                b.open(record);
                let moves = b.moves();
                b.sent.clear();
                let session = MatchSessionSettings { batch_enabled: games > 1, batch_limit: games, ..session.clone() };
                assert_eq!(b.start_match(session.clone()), CommandResult::Done);
                let label = format!("{:?} {re} of {games}", session.kind);
                for job in b.wb.take_background_saves() {
                    assert!(b.wb.complete_save(job.ticket, Ok(())));
                }
                let outcome = b.wb.view(false).match_outcome.unwrap_or_else(|| panic!("{label}: the game ends at once"));
                assert_eq!((outcome.end, outcome.result.as_str()), (end, re), "{label}");
                assert!(outcome.started, "{label}: the game started");
                assert_eq!(outcome.batch_finished, games == 1, "{label}");
                assert_eq!((b.moves(), b.result().as_str()), (moves, re), "{label}: the last move stays");
                let asked: Vec<String> =
                    b.all_sent().into_iter().filter(|c| c.starts_with("genmove") || c.contains("analyze")).collect();
                assert!(asked.is_empty() && b.held.is_empty(), "{label}: no move or search asked for: {asked:?}");
            }
        }
    }
}

#[test]
fn a_black_engines_forbidden_point_stops_the_engine_game_without_a_result() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_DOUBLE_THREE);
    b.start_match(MatchSessionSettings { batch_enabled: true, batch_limit: 3, ..genmove_match() });
    let before = b.moves();
    b.genmove("H8");
    let outcome = b.wb.view(false).match_outcome.expect("the forbidden point ends the game");
    assert_eq!((outcome.end, outcome.result.as_str(), outcome.winner), (MatchEnd::ForbiddenMove, "", None));
    let forbidden = outcome.forbidden.expect("the refused move");
    assert_eq!((forbidden.point, forbidden.kind, forbidden.move_number), (Point { x: 7, y: 7 }, ForbiddenKind::DoubleThree, 1));
    assert!(outcome.batch_finished, "the batch stops: the same engines would choose it again");
    assert_eq!(b.moves(), before, "nothing is played");
    assert_eq!(b.result(), "");
}

#[test]
fn an_engine_that_resigns_loses_the_engine_game() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_FOUR);
    b.start_match(genmove_match());
    b.genmove("resign");
    let outcome = b.wb.view(false).match_outcome.expect("the resignation ends the game");
    assert_eq!((outcome.end, outcome.winner, outcome.result.as_str()), (MatchEnd::Resigned, Some(Stone::White), "W+R"));
    assert_eq!(b.result(), "W+R");
}

// ---------------------------------------------------------------- 开局库

const RENJU_EMPTY: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15])";
const FREESTYLE_EMPTY: &str = "(;GM[4]FF[4]RU[Gomoku Freestyle]SZ[15])";

impl Bench {
    /// Imports `text` (KataGomo's format) as a library of `rule`; its id.
    fn import_library(&mut self, text: &str, rule: GomokuRule) -> String {
        let import = OpeningLibraryCommand::Import { file_name: "mine.txt".into(), bytes: text.as_bytes().to_vec(), rule: Some(rule) };
        assert_eq!(self.wb.opening_library(import).unwrap(), CommandResult::Done);
        self.wb.inspect().settings.opening_libraries.last().unwrap().id.clone()
    }

    /// The record's moves up to the cursor as GTP vertices, Black first, after the size: a line of
    /// KataGomo's opening format.
    fn board_line(&self) -> String {
        let rec = &self.wb.document().record;
        let mut line = rec.size.width.to_string();
        for n in rec.path_to(self.wb.cursor()) {
            if let NodeKind::Move { point, .. } = rec.node(n).kind {
                line.push(' ');
                line.push_str(&gtp::vertex(rec.size, point));
            }
        }
        line
    }
}

fn library_game(library: &str) -> GameSettings {
    GameSettings { play_black: true, continue_play: false, auto_save: false, opening_library: Some(library.into()), ..GameSettings::default() }
}

/// The openings of KataGomo `renju5_982.txt` as written (comments dropped).
fn renju_982() -> Vec<String> {
    include_str!("../resources/openings/renju5_982.txt")
        .lines()
        .map(|l| l.split('#').next().unwrap().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn a_game_with_the_built_in_library_starts_from_one_of_its_openings() {
    let openings = renju_982();
    assert_eq!(openings.len(), 982);
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(RENJU_EMPTY);
    let builtin = b.wb.inspect().settings.opening_libraries[0].id.clone();
    assert_eq!(b.game(GameKind::Genmove, library_game(&builtin), None), CommandResult::Done);
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
    let line = b.board_line();
    assert!(openings.contains(&line), "{line} is an opening of the library");
    // Five moves: the engine (White) moves next.
    assert!(b.held.iter().any(|(_, _, c)| c == "genmove W"), "{:?}", b.held);
}

#[test]
fn each_game_picks_its_library_opening_at_random() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(FREESTYLE_EMPTY);
    let library = b.import_library("15 H8 J9\n15 A1 B2\n", GomokuRule::Freestyle);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..40 {
        assert_eq!(b.game(GameKind::Genmove, library_game(&library), None), CommandResult::Done);
        assert_eq!(b.game_phase(), Some(GamePhase::Playing));
        seen.insert(b.board_line());
        b.wb.game(GameCommand::End).unwrap();
        b.serve();
        if seen.len() == 2 {
            break;
        }
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["15 A1 B2", "15 H8 J9"]);
}

#[test]
fn a_library_of_another_rule_than_the_records_cannot_be_used() {
    let mut b = Bench::new(vec![katagomo("one", "Engine 1"), katagomo("two", "Engine 2")]);
    b.open(FREESTYLE_EMPTY);
    let builtin = b.wb.inspect().settings.opening_libraries[0].id.clone();
    let refused = CommandResult::Refused { message_key: "product.openingLibraryRuleMismatch".into() };
    assert_eq!(b.game(GameKind::Genmove, library_game(&builtin), None), refused);
    assert!(b.wb.inspect().game.is_none());
    let start = MatchCommand::Start {
        settings: MatchSettings { opening_library: Some(builtin.clone()), ..MatchSettings::default() },
        session: MatchSessionSettings { continue_position: false, ..genmove_match() },
        first_engine: "one".into(),
        second_engine: "two".into(),
    };
    assert_eq!(b.wb.engine_match(start).unwrap(), refused);
    assert!(b.wb.inspect().engine_match.is_none());
    // On a 有禁手 record the built-in library fits.
    b.open(RENJU_EMPTY);
    assert_eq!(b.game(GameKind::Genmove, library_game(&builtin), None), CommandResult::Done);
}

#[test]
fn an_engine_match_in_library_order_plays_each_opening_twice_exchanging_colours() {
    let mut b = Bench::new(vec![katagomo("one", "Engine 1"), katagomo("two", "Engine 2")]);
    b.open(FREESTYLE_EMPTY);
    let library = b.import_library("15 H8 J9 H9\n15 A1 B2 A2\n", GomokuRule::Freestyle);
    // 交换黑白 off: the order of the library exchanges the colours of each opening's two games.
    let session = MatchSessionSettings { batch_enabled: true, batch_limit: 4, continue_position: false, ..genmove_match() };
    let settings = MatchSettings { opening_library: Some(library), sgf_random: false, ..MatchSettings::default() };
    let start = MatchCommand::Start { settings, session, first_engine: "one".into(), second_engine: "two".into() };
    assert_eq!(b.wb.engine_match(start).unwrap(), CommandResult::Done);
    b.serve();
    let expected = [("15 H8 J9 H9", "Engine 1"), ("15 H8 J9 H9", "Engine 2"), ("15 A1 B2 A2", "Engine 1"), ("15 A1 B2 A2", "Engine 2")];
    for (n, (opening, black)) in expected.into_iter().enumerate() {
        assert_eq!(b.match_phase(), Some(MatchPhase::Playing), "game {}", n + 1);
        assert_eq!(b.board_line(), opening, "game {}", n + 1);
        assert_eq!(b.wb.document().record.info.black, black, "game {}", n + 1);
        assert_eq!(b.wb.inspect().engine_match.unwrap().first_is_black, black == "Engine 1");
        // White to move after three moves: it resigns.
        assert!(b.held.iter().any(|(_, _, c)| c == "genmove W"), "{:?}", b.held);
        b.genmove("resign");
        for job in b.wb.take_background_saves() {
            assert!(b.wb.complete_save(job.ticket, Ok(())));
        }
        b.wb.engine_tick(Instant::now() + Duration::from_secs(1));
        b.serve();
    }
    let outcome = b.wb.view(false).match_outcome.expect("the batch ended");
    assert!(outcome.batch_finished);
}

#[test]
fn a_game_or_match_on_a_deleted_library_is_refused_even_after_another_import() {
    let mut b = Bench::new(vec![katagomo("one", "Engine 1"), katagomo("two", "Engine 2")]);
    b.open(FREESTYLE_EMPTY);
    let a = b.import_library("15 H8 J9 H9\n", GomokuRule::Freestyle);
    assert_eq!(b.wb.opening_library(OpeningLibraryCommand::Delete { id: a.clone() }).unwrap(), CommandResult::Done);
    let new = b.import_library("15 A1 B2 A2\n", GomokuRule::Freestyle);
    let missing = CommandResult::Refused { message_key: "product.openingLibraryMissing".into() };
    assert_eq!(b.game(GameKind::Genmove, library_game(&a), None), missing, "a game asking for the deleted library");
    assert!(b.wb.inspect().game.is_none());
    let start = |library: &str| MatchCommand::Start {
        settings: MatchSettings { opening_library: Some(library.into()), ..MatchSettings::default() },
        session: MatchSessionSettings { continue_position: false, ..genmove_match() },
        first_engine: "one".into(),
        second_engine: "two".into(),
    };
    assert_eq!(b.wb.engine_match(start(&a)).unwrap(), missing, "a match asking for the deleted library");
    assert!(b.wb.inspect().engine_match.is_none());
    // The new library, chosen, is used.
    assert_eq!(b.game(GameKind::Genmove, library_game(&new), None), CommandResult::Done);
    assert_eq!(b.board_line(), "15 A1 B2 A2");
}

// ---------------------------------------------------------------- 引擎类别 known only once ready

/// KataGo's answer to `kata-get-rules`: no basic rule, so a Go engine.
const KATAGO_RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
/// A Go record with two moves (Black to play), so that the record does not follow a newly
/// started engine.
const GO_RECORD: &str = "(;GM[1]FF[4]SZ[19];B[pd];W[dp])";

/// An entry whose 引擎类别 is not known yet (it counts as Go until its engine reports one).
fn unidentified(id: &str, name: &str) -> EngineProfile {
    EngineProfile { id: id.into(), name: name.into(), command: format!("/opt/{id} gtp"), ..EngineProfile::default() }
}

fn entry_names(b: &Bench) -> Vec<String> {
    b.wb.inspect().settings.engine.engines.iter().map(|e| e.name.clone()).collect()
}

#[test]
fn a_game_engine_found_to_be_of_another_category_once_ready_ends_the_game_unplayed() {
    let mut b = Bench::new(vec![katago("go"), unidentified("new", "KataGomo new")]);
    b.open(GO_RECORD);
    // Not identified yet, the entry counts as Go and may start a game on a Go record; the engine
    // (Black) would move first.
    let start = GameCommand::Start { kind: GameKind::Genmove, settings: genmove_game(false), autoplay: None, engine: Some("new".into()) };
    assert_eq!(b.wb.game(start).unwrap(), CommandResult::Done);
    b.serve();
    // Starting, it reported a Gomoku engine (basicrule).
    let entry = b.wb.inspect().settings.engine.engines.iter().find(|e| e.id == "new").unwrap().category;
    assert_eq!(entry.map(|c| c.category), Some(EngineCategory::Gomoku));
    assert!(b.held.is_empty(), "no move is asked for: {:?}", b.held);
    let outcome = b.wb.view(false).game_outcome.expect("the game ended once its engine was ready");
    assert_eq!(outcome.result, None);
    assert_eq!(outcome.end, GameEnd::CategoryMismatch);
    let stop = CategoryStopView {
        engine: "KataGomo new".into(),
        engine_category: EngineCategory::Gomoku,
        record_category: EngineCategory::Go,
    };
    assert_eq!(outcome.category_stop, Some(stop));
    assert_eq!(b.result(), "");
    assert!(b.game_phase().is_none_or(|p| p == GamePhase::Ending), "{:?}", b.game_phase());
}

#[test]
fn a_game_engine_found_to_be_of_the_records_category_plays_as_usual() {
    let mut b = Bench::new(vec![katago("go"), unidentified("new", "KataGo new")]);
    b.rules.insert("/opt/new".into(), KATAGO_RULES);
    b.open(GO_RECORD);
    let start = GameCommand::Start { kind: GameKind::Genmove, settings: genmove_game(false), autoplay: None, engine: Some("new".into()) };
    assert_eq!(b.wb.game(start).unwrap(), CommandResult::Done);
    b.serve();
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
    assert!(b.held.iter().any(|(_, _, c)| c == "genmove B"), "the engine moves first: {:?}", b.held);
}

#[test]
fn an_engine_game_participant_found_to_be_of_another_category_once_ready_ends_it_unplayed() {
    let mut b = Bench::new(vec![katago("go"), unidentified("new", "KataGomo new")]);
    b.open(GO_RECORD);
    assert_eq!(b.start_match(MatchSessionSettings { batch_enabled: true, batch_limit: 2, ..genmove_match() }), CommandResult::Done);
    assert!(b.held.is_empty(), "no move is asked for: {:?}", b.held);
    assert!(!b.all_sent().iter().any(|c| c.starts_with("genmove")), "{:?}", b.all_sent());
    // The Gomoku engine is given no KataGo rules for the Go game.
    assert!(!b.sent_to("/opt/new").iter().any(|c| c.starts_with("kata-set-rules")), "{:?}", b.sent_to("/opt/new"));
    let outcome = b.wb.view(false).match_outcome.expect("the engine game ended once its engine was ready");
    assert_eq!((outcome.result.as_str(), outcome.winner), ("", None));
    assert_eq!(outcome.end, MatchEnd::CategoryMismatch);
    assert!(!outcome.started, "a failed start: the 引擎对局 form stays to choose again");
    assert_eq!(outcome.category_stop.map(|(n, s)| (n, s.engine, s.engine_category)),
        Some((2, "KataGomo new".into(), EngineCategory::Gomoku)));
    assert!(outcome.batch_finished, "the batch stops: the same engine would be refused again");
    assert_eq!(b.result(), "");
}

#[test]
fn the_stop_of_an_engine_game_names_which_of_two_participants_of_one_name_did_not_fit() {
    let mut b = Bench::new(vec![katago("go"), unidentified("new", "KataGo")]);
    b.open(GO_RECORD);
    assert_eq!(b.start_match(genmove_match()), CommandResult::Done);
    let outcome = b.wb.view(false).match_outcome.expect("the engine game ended once its engine was ready");
    assert_eq!(outcome.category_stop.map(|(n, s)| (n, s.engine)), Some((2, "KataGo".into())));
}

#[test]
fn an_engine_game_keeps_its_participants_when_one_moves_to_another_group() {
    let small = EngineProfile { name: "KataGo 13".into(), width: 13, height: 13, ..katago("small") };
    let mut b = Bench::new(vec![katago("go"), unidentified("new", "KataGomo new"), small]);
    b.open(GO_RECORD);
    // The second participant stops starting up once its category is known.
    b.stall = Some("/opt/new".into());
    assert_eq!(b.start_match(genmove_match()), CommandResult::Done);
    // Reported Gomoku: its entry moved behind the Go group.
    assert_eq!(entry_names(&b), ["KataGo", "KataGo 13", "KataGomo new"]);
    let m = b.wb.inspect().engine_match.expect("the engine game is starting");
    assert_eq!((m.first_name.as_str(), m.second_name.as_str()), ("KataGo", "KataGomo new"));
    // Its entry is where the list has it now, not where it was chosen.
    assert_eq!((m.first_engine, m.second_engine), (0, 2));
    b.resume();
    assert!(b.held.is_empty(), "no move is asked for: {:?}", b.held);
    let outcome = b.wb.view(false).match_outcome.expect("the engine game ended once its engine was ready");
    // The stop names the participant chosen, not the entry now at its old place.
    assert_eq!(outcome.category_stop.map(|(n, s)| (n, s.engine)), Some((2, "KataGomo new".into())));
}

#[test]
fn the_rule_panel_changing_only_the_draw_bias_works_in_a_game_as_the_toolbar_does() {
    let mut b = Bench::new(vec![katagomo("one", "KataGomo")]);
    b.open(BLACK_FOUR);
    assert_eq!(b.game(GameKind::Genmove, genmove_game(true), None), CommandResult::Done);
    panel_draw_bias_in(&mut b);
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
}

#[test]
fn the_rule_panel_changing_only_the_draw_bias_works_in_an_engine_game_as_the_toolbar_does() {
    let mut b = Bench::new(vec![katagomo("one", "Black engine"), katagomo("two", "White engine")]);
    b.open(BLACK_FOUR);
    assert_eq!(b.start_match(genmove_match()), CommandResult::Done);
    panel_draw_bias_in(&mut b);
    assert_eq!(b.match_phase(), Some(MatchPhase::Playing));
}

/// In a running game: the 五子棋规则 panel keeping 有禁手 sets 和棋归属 as the toolbar does (both
/// through the game's gate, as the application sends them), a changed rule is still refused, and
/// a commit for another record changes nothing.
fn panel_draw_bias_in(b: &mut Bench) {
    let doc = b.wb.inspect().document.id;
    let komi = |b: &Bench, value: i32| b.all_sent().iter().filter(|c| **c == format!("komi {value}")).count();
    let panel = |b: &mut Bench, document: u64, rule: GomokuRule, draw_bias: i32| {
        let op = EditCommand::ApplyGomokuRules { document, rule, draw_bias };
        let r = match b.wb.game_gate(&Command::Edit { op: op.clone() }) {
            Some(refusal) => refusal,
            None => b.wb.edit(op).unwrap(),
        };
        b.serve();
        r
    };
    let toolbar = |b: &mut Bench, value: i32| {
        assert_eq!(b.wb.game_gate(&Command::SetDrawBias { value }), None, "the toolbar is not held by the game");
        assert!(b.wb.set_draw_bias(value));
        b.serve();
    };
    let before = komi(b, 4);
    assert_eq!(panel(b, doc, GomokuRule::Renju, 4), CommandResult::Done);
    assert_eq!(b.wb.inspect().draw_bias, 4);
    let by_panel = komi(b, 4) - before;
    // The toolbar's entry: the same value, sent to the engines the same way.
    let before = komi(b, -2);
    toolbar(b, -2);
    assert_eq!(b.wb.inspect().draw_bias, -2);
    assert_eq!(komi(b, -2) - before, by_panel, "the panel and the toolbar reach the engines alike");
    assert_eq!(panel(b, doc, GomokuRule::Renju, 4), CommandResult::Done);
    assert_eq!(b.wb.inspect().draw_bias, 4);
    // Changing the rule waits for the game to end.
    assert!(matches!(panel(b, doc, GomokuRule::Freestyle, 4), CommandResult::Refused { .. }));
    assert_eq!(b.wb.document().record.gomoku_rule(), GomokuRule::Renju);
    // The panel of a record no longer open changes nothing.
    assert_eq!(panel(b, doc + 1000, GomokuRule::Renju, 6), CommandResult::Unchanged);
    assert_eq!(b.wb.inspect().draw_bias, 4);
}

// ---------------------------------------------------------------- the chosen entry, by identity

/// A Go record's list where the interface still shows the order before 「KataGomo new」 reported a
/// Gomoku engine: it shows KataGo, KataGomo new, KataGo 13; the list is now KataGo, KataGo 13,
/// KataGomo new. The commands carry a `-config` so an analysis command can be made from them.
fn regrouped_meanwhile(config: &std::path::Path) -> Bench {
    let with_config = |p: EngineProfile| EngineProfile { command: format!("/opt/{} gtp -config {}/{}/gtp.cfg", p.id, config.display(), p.id), ..p };
    for id in ["go", "new", "small"] {
        std::fs::create_dir_all(config.join(id)).unwrap();
    }
    let small = EngineProfile { name: "KataGo 13".into(), ..katago("small") };
    let mut b = Bench::new(vec![with_config(katago("go")), with_config(unidentified("new", "KataGomo new")), with_config(small)]);
    b.open(GO_RECORD);
    assert_eq!(entry_names(&b), ["KataGo", "KataGomo new", "KataGo 13"]);
    // 「KataGomo new」 starts and reports a Gomoku engine: the list regroups.
    b.wb.switch_engine(1).unwrap();
    b.serve();
    assert_eq!(entry_names(&b), ["KataGo", "KataGo 13", "KataGomo new"]);
    b
}

#[test]
fn an_engine_game_started_on_a_chosen_entry_that_moved_meanwhile_plays_that_entry() {
    let config = tempfile::tempdir().unwrap();
    let mut b = regrouped_meanwhile(config.path());
    // 白 KataGo 13, chosen where the interface showed it third: now second.
    let r = b.wb.engine_match(go_match("go", "small")).unwrap();
    b.serve();
    assert_eq!(r, CommandResult::Done);
    let m = b.wb.inspect().engine_match.expect("the engine game started");
    assert_eq!((m.first_name.as_str(), m.second_name.as_str()), ("KataGo", "KataGo 13"));
    assert_eq!((m.first_engine, m.second_engine), (0, 1));
}

#[test]
fn a_game_started_on_a_chosen_entry_that_moved_meanwhile_plays_that_entry() {
    let config = tempfile::tempdir().unwrap();
    let mut b = regrouped_meanwhile(config.path());
    assert_eq!(b.wb.game(go_game("small")).unwrap(), CommandResult::Done);
    b.serve();
    assert_eq!(b.wb.inspect().engine.foreground.map(|f| f.name), Some("KataGo 13".into()));
    assert_eq!(b.game_phase(), Some(GamePhase::Playing));
}

#[test]
fn an_analysis_command_chosen_from_an_entry_that_moved_meanwhile_is_made_from_that_entry() {
    let config = tempfile::tempdir().unwrap();
    let b = regrouped_meanwhile(config.path());
    let command = b.wb.generate_analysis_command(Some("small")).unwrap().command;
    assert!(command.starts_with("/opt/small analysis"), "{command}");
}

#[test]
fn a_chosen_entry_removed_meanwhile_is_refused_not_replaced_by_the_one_in_its_place() {
    let config = tempfile::tempdir().unwrap();
    let mut b = regrouped_meanwhile(config.path());
    let kept: Vec<EngineProfile> = b.wb.config().engine.engines.iter().filter(|p| p.id != "small").cloned().collect();
    b.wb.save_engine_settings(kept, EngineStartup::Default).unwrap();
    b.serve();
    let gone = CommandResult::Refused { message_key: "product.chosenEngineGone".into() };
    let in_front = b.wb.inspect().engine.foreground.map(|f| f.name);
    assert_eq!(b.wb.engine_match(go_match("go", "small")).unwrap(), gone);
    assert!(b.wb.inspect().engine_match.is_none());
    assert_eq!(b.wb.game(go_game("small")).unwrap(), gone);
    assert!(b.wb.inspect().game.is_none());
    assert_eq!(b.wb.inspect().engine.foreground.map(|f| f.name), in_front, "no engine was switched to");
    assert_eq!(b.wb.generate_analysis_command(Some("small")), Err("product.chosenEngineGone"));
}

#[test]
fn a_chosen_entry_found_meanwhile_to_be_of_another_category_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let mut b = regrouped_meanwhile(config.path());
    let mismatch = CommandResult::Refused { message_key: "product.playCategoryMismatch".into() };
    assert_eq!(b.wb.engine_match(go_match("go", "new")).unwrap(), mismatch);
    assert_eq!(b.wb.game(go_game("new")).unwrap(), mismatch);
    assert!(b.wb.inspect().engine_match.is_none() && b.wb.inspect().game.is_none());
}

fn go_match(first: &str, second: &str) -> MatchCommand {
    MatchCommand::Start {
        settings: MatchSettings { rules: "chinese".into(), komi: 7.5, ..MatchSettings::default() },
        session: genmove_match(),
        first_engine: first.into(),
        second_engine: second.into(),
    }
}

fn go_game(engine: &str) -> GameCommand {
    GameCommand::Start { kind: GameKind::Genmove, settings: genmove_game(false), autoplay: None, engine: Some(engine.into()) }
}

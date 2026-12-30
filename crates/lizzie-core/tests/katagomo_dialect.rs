//! KataGomo through the public `Workbench` with controlled processes: an engine entry takes the
//! 引擎类别 its engine's `kata-get-rules` answer reports at each start (a board size that is the old
//! category's default becomes the new one's) unless the user chose one, and the session speaks each
//! category's dialect: a Gomoku engine gets the record's rule as `freestyle` / `standard` /
//! `renju` and never `kata-set-rules`, a Caro engine no rule command, the `komi` channel carries
//! the 和棋归属, ownership is never asked for, and score fields are no score. The analysis engine
//! gets a Gomoku record's rule in the form KataGomo's `Rules::tryParseRules` reads, without komi.
//!
//! The scripted engine answers as KataGomo does (`hzyhhzy/KataGomo` `Gom2026`
//! 9e65ca4124fe9d53be233fd41a94f7619b831497, `Caro2024` 96e0bca2619566736b68251257d7999b33fa1dd9):
//! `name` is `KataGo`, `version` 1.12.4, `kata-get-rules` a JSON object with `basicrule` (Gom2026)
//! or `sixwinrule` (Caro2024), and `kata-analyze` reports the draw rate as `scoreLead`.

use std::sync::{Arc, Mutex};

use lizzie_core::api::{BatchMode, CommandResult, EditCommand, FlashTarget, KataEstimateMode, OpenSource};
use lizzie_core::browse::Navigation;
use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
use lizzie_core::engine::gtp::{parse_info, Dialect, LaunchSpec};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::record::{BoardSize, GameType, GomokuRule, Point, RecordFormat};
use lizzie_core::settings::{AnalysisEngineSettings, PvVisitsMode, Storage};
use lizzie_core::workbench::{OpenOrigin, Workbench};

#[derive(Default)]
struct Proc {
    program: String,
    args: Vec<String>,
    /// Lines not answered yet.
    pending: Vec<String>,
    /// Every line received, without its GTP id.
    log: Vec<String>,
}

/// How the scripted engine answers `kata-get-rules` and `list_commands`.
struct Script {
    rules: String,
    commands: String,
}

const GOM2026_RULES: &str = r#"{"basicrule":"FREESTYLE","firstpasswin":false,"maxmoves":0,"vcnrule":"NOVC"}"#;
const CARO2024_RULES: &str = r#"{"firstpasswin":false,"maxmoves":0,"sixwinrule":"SIXWINRULE_ALWAYS","vcnrule":"NOVC"}"#;
const KATAGO_RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
/// KataGomo's `list_commands` as far as this client uses it (basic-rule commands are not listed).
const KATAGOMO_COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nclear_board\nkomi\nplay\nundo\nkata-get-rules\nkata-set-rule\nkata-set-rules\nkata-get-param\nkata-set-param\nlz-analyze\nkata-analyze\nstop";
const ANALYSIS: &str = "katago analysis -config /a.cfg";

#[derive(Clone)]
struct World(Arc<Mutex<Vec<(InstanceId, Proc)>>>, Arc<Mutex<Script>>);

impl World {
    fn new(rules: &str) -> World {
        World(
            Arc::default(),
            Arc::new(Mutex::new(Script {
                rules: rules.into(),
                commands: KATAGOMO_COMMANDS.into(),
            })),
        )
    }
    fn with_commands(self, commands: &str) -> World {
        self.1.lock().unwrap().commands = commands.into();
        self
    }
    fn take(&self, id: InstanceId) -> Vec<String> {
        let mut w = self.0.lock().unwrap();
        w.iter_mut()
            .find(|p| p.0 == id)
            .map(|p| std::mem::take(&mut p.1.pending))
            .unwrap_or_default()
    }
    /// The latest process of `program`.
    fn engine(&self, program: &str) -> InstanceId {
        self.0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|p| p.1.program == program)
            .map(|p| p.0)
            .unwrap()
    }
    fn workers(&self) -> Vec<InstanceId> {
        let w = self.0.lock().unwrap();
        w.iter()
            .filter(|p| p.1.args.first().is_some_and(|a| a == "analysis"))
            .map(|p| p.0)
            .collect()
    }
    /// Every command `id` received so far.
    fn log(&self, id: InstanceId) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.0 == id)
            .map(|p| p.1.log.clone())
            .unwrap_or_default()
    }
}

struct FakeIo(World, InstanceId);

impl EngineIo for FakeIo {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut w = self.0 .0.lock().unwrap();
        let p = &mut w.iter_mut().find(|p| p.0 == self.1).unwrap().1;
        p.pending.push(line.to_string());
        let command = match line.split_once(' ') {
            Some((n, rest)) if n.parse::<u64>().is_ok() => rest,
            _ => line,
        };
        p.log.push(command.to_string());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

struct FakeLauncher(World);

impl Launcher for FakeLauncher {
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0 .0.lock().unwrap().push((
            id,
            Proc {
                program: spec.program.clone(),
                args: spec.args.clone(),
                ..Proc::default()
            },
        ));
        Ok(Box::new(FakeIo(self.0.clone(), id)))
    }
}

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// Answers every outstanding command of `id` as the scripted KataGomo; an analysis request
/// gets its header only. Returns the GTP id of the last analysis request answered.
fn serve(wb: &mut Workbench, world: &World, id: InstanceId) -> Option<u64> {
    let mut analysis = None;
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return analysis;
        }
        for line in pending {
            out(wb, id, "");
            let (n, cmd) = line.split_once(' ').unwrap();
            let (rules, commands) = {
                let s = world.1.lock().unwrap();
                (s.rules.clone(), s.commands.clone())
            };
            let reply = match cmd.split(' ').next().unwrap() {
                "name" => "KataGo".to_string(),
                "version" => "1.12.4".to_string(),
                "list_commands" => commands,
                "kata-get-rules" => rules,
                "kata-analyze" | "lz-analyze" => {
                    out(wb, id, &format!("={n}"));
                    analysis = n.parse().ok();
                    continue;
                }
                _ => String::new(),
            };
            out(wb, id, &format!("={n} {reply}"));
            out(wb, id, "");
        }
    }
}

fn workbench(dir: &std::path::Path, world: &World) -> Workbench {
    let mut wb = Workbench::new(
        Storage::in_dirs(&dir.join("config"), &dir.join("data")),
        None,
        Box::new(FakeLauncher(world.clone())),
        Vec::new(),
    );
    wb.set_auto_quick_analyze(false).unwrap();
    wb
}

fn katagomo(category: Option<CategoryChoice>) -> EngineProfile {
    EngineProfile {
        id: "gomo".into(),
        name: "KataGomo".into(),
        command: "/opt/katagomo gtp".into(),
        category,
        ..EngineProfile::default()
    }
}

fn new_record(wb: &mut Workbench, game_type: GameType, rule: GomokuRule) {
    wb.edit(EditCommand::NewRecord {
        game_type,
        gomoku_rule: rule,
        size: None,
        confirmed: None,
    })
    .unwrap();
}

/// Starts the entry on the open record and answers its start-up: the foreground engine.
fn start(wb: &mut Workbench, world: &World, profile: EngineProfile) -> InstanceId {
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = world.engine("/opt/katagomo");
    serve(wb, world, id);
    id
}

fn entry(wb: &Workbench) -> EngineProfile {
    wb.config().engine.engines[0].clone()
}

fn komis(log: &[String]) -> Vec<&str> {
    log.iter()
        .filter(|c| c.starts_with("komi "))
        .map(String::as_str)
        .collect()
}

const RULE_COMMANDS: [&str; 3] = ["freestyle", "standard", "renju"];

fn rule_commands(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|c| RULE_COMMANDS.contains(c))
        .collect()
}

#[test]
fn a_gomoku_engine_is_identified_on_its_first_start_and_spoken_to_as_gomoku() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    // KataGo rules applied at every start: a Gomoku engine never gets them.
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config/config.json"),
        r#"{"engine":{"kataRules":"japanese","autoLoadKataRules":true}}"#,
    )
    .unwrap();
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Renju);
    let id = start(&mut wb, &world, katagomo(None));

    let e = entry(&wb);
    assert_eq!(
        e.category,
        Some(CategoryChoice {
            category: EngineCategory::Gomoku,
            source: CategorySource::Basicrule
        })
    );
    assert_eq!(
        (e.width, e.height),
        (15, 15),
        "a Gomoku entry still at 19×19 becomes 15×15"
    );
    assert!(wb.view(false).engine.foreground.unwrap().ready);
    let log = world.log(id);
    assert!(
        !log.iter()
            .any(|c| c.starts_with("kata-set-rules") || c.contains("rootInfo")),
        "no Go start-up rules or probe: {log:?}"
    );
    assert_eq!(rule_commands(&log), ["renju"], "{log:?}");
    assert!(
        !komis(&log).is_empty() && komis(&log).iter().all(|k| *k == "komi 0"),
        "{log:?}"
    );
    let requests =
        |log: &[String]| -> Vec<String> { log.iter().filter(|c| c.starts_with("kata-analyze")).cloned().collect() };
    assert!(!requests(&log).is_empty(), "the engine analyses: {log:?}");

    // Kata形势 asks a Go engine for ownership; a Gomoku engine is never asked for it.
    wb.set_kata_estimate(KataEstimateMode::Main).unwrap();
    serve(&mut wb, &world, id);
    wb.edit(EditCommand::Play {
        point: Point { x: 7, y: 7 },
        color: None,
    })
    .unwrap();
    serve(&mut wb, &world, id);
    let log = world.log(id);
    let requests = requests(&log);
    assert!(requests.len() >= 2, "{log:?}");
    assert!(
        requests
            .iter()
            .all(|c| !c.contains("wnership") && !c.contains("rootInfo")),
        "{log:?}"
    );

    // The next start of the identified entry is spoken to as Gomoku from its first command.
    wb.restart_engine().unwrap();
    let restarted = world.engine("/opt/katagomo");
    assert_ne!(restarted, id);
    serve(&mut wb, &world, restarted);
    let log = world.log(restarted);
    let setup: Vec<&String> = log.iter().skip_while(|c| *c != "list_commands").skip(1).collect();
    assert!(setup[0].starts_with("komi "), "{log:?}");
    assert!(komis(&log).iter().all(|k| *k == "komi 0"), "{log:?}");
    assert!(
        !log.iter()
            .any(|c| c.starts_with("kata-set-rules") || c.contains("rootInfo")),
        "{log:?}"
    );
    assert_eq!(rule_commands(&log), ["renju"], "{log:?}");
}

#[test]
fn an_answer_with_both_fields_is_caro_whose_engine_takes_no_rule_command() {
    let dir = tempfile::tempdir().unwrap();
    let both = r#"{"basicrule":"FREESTYLE","sixwinrule":"SIXWINRULE_ALWAYS","vcnrule":"NOVC"}"#;
    let world = World::new(both);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Caro);
    let id = start(&mut wb, &world, katagomo(None));
    let e = entry(&wb);
    assert_eq!(
        e.category,
        Some(CategoryChoice {
            category: EngineCategory::Caro,
            source: CategorySource::Sixwinrule
        })
    );
    assert_eq!((e.width, e.height), (15, 15));
    let log = world.log(id);
    assert!(
        rule_commands(&log).is_empty() && !log.iter().any(|c| c.starts_with("kata-set-rules")),
        "{log:?}"
    );
    assert!(komis(&log).iter().all(|k| *k == "komi 0"), "{log:?}");

    // Caro2024 alone reports only `sixwinrule`.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(CARO2024_RULES);
    let mut wb = workbench(dir.path(), &world);
    let id = start(&mut wb, &world, katagomo(None));
    assert_eq!(entry(&wb).category.map(|c| c.category), Some(EngineCategory::Caro));
    assert!(rule_commands(&world.log(id)).is_empty());
}

#[test]
fn the_users_category_is_kept_whatever_the_engine_reports() {
    // The user's Go on a KataGomo entry: kept, the size stays, and it is spoken to as Go.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Renju);
    // A record with a move stays a Gomoku record whatever engine starts (an empty one would
    // follow a Go engine).
    wb.edit(EditCommand::Play { point: Point { x: 7, y: 7 }, color: None }).unwrap();
    let user = Some(CategoryChoice {
        category: EngineCategory::Go,
        source: CategorySource::User,
    });
    let id = start(&mut wb, &world, katagomo(user));
    let e = entry(&wb);
    assert_eq!((e.category, e.width, e.height), (user, 19, 19));
    let log = world.log(id);
    assert!(rule_commands(&log).is_empty(), "{log:?}");
    // A Gomoku record still sends no Go komi.
    assert!(komis(&log).iter().all(|k| *k == "komi 0"), "{log:?}");
}

#[test]
fn a_gomoku_entry_whose_engine_reports_caro_now_becomes_caro() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(CARO2024_RULES);
    let mut wb = workbench(dir.path(), &world);
    let gomoku = Some(CategoryChoice {
        category: EngineCategory::Gomoku,
        source: CategorySource::Basicrule,
    });
    let id = start(&mut wb, &world, katagomo(gomoku));
    assert_eq!(entry(&wb).category.map(|c| c.category), Some(EngineCategory::Caro));
    // Its engine takes no rule command, also not before it said what it is.
    assert!(rule_commands(&world.log(id)).is_empty(), "{:?}", world.log(id));
}

#[test]
fn an_unidentified_go_engine_on_a_gomoku_record_gets_its_start_up_rules_once_it_reports_go() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(KATAGO_RULES);
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config/config.json"),
        r#"{"engine":{"kataRules":"japanese","autoLoadKataRules":true}}"#,
    )
    .unwrap();
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
    // A record with a move stays a Gomoku record whatever engine starts (an empty one would
    // follow a Go engine).
    wb.edit(EditCommand::Play { point: Point { x: 7, y: 7 }, color: None }).unwrap();
    let id = start(&mut wb, &world, katagomo(None));
    let e = entry(&wb);
    assert_eq!(
        e.category,
        Some(CategoryChoice {
            category: EngineCategory::Go,
            source: CategorySource::Rules
        })
    );
    assert_eq!((e.width, e.height), (19, 19), "a Go entry keeps its size");
    let log = world.log(id);
    let rules_query = log.iter().position(|c| c == "kata-get-rules").unwrap();
    let set = log
        .iter()
        .position(|c| c.starts_with("kata-set-rules"))
        .expect("the start-up rules");
    let probe = log
        .iter()
        .position(|c| c.contains("rootInfo"))
        .expect("the focus probe");
    assert!(
        set > rules_query && probe > rules_query,
        "only after the engine reported Go rules: {log:?}"
    );
    assert!(wb.view(false).engine.foreground.unwrap().ready);
    assert!(
        komis(&log).iter().all(|k| *k == "komi 0"),
        "a Gomoku record sends no Go komi: {log:?}"
    );
}

#[test]
fn the_rule_command_and_the_draw_bias_follow_the_record_and_leave_console_settings_alone() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
    let gomoku = Some(CategoryChoice {
        category: EngineCategory::Gomoku,
        source: CategorySource::Basicrule,
    });
    let id = start(
        &mut wb,
        &world,
        EngineProfile {
            width: 15,
            height: 15,
            ..katagomo(gomoku)
        },
    );
    assert_eq!(rule_commands(&world.log(id)), ["freestyle"]);

    let mark = |world: &World| world.log(id).len();
    let since = |world: &World, from: usize| world.log(id)[from..].to_vec();
    let rule = |wb: &mut Workbench, rule| {
        wb.edit(EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule,
            draw_bias: 0,
        })
        .unwrap()
    };

    let from = mark(&world);
    rule(&mut wb, GomokuRule::Renju);
    serve(&mut wb, &world, id);
    assert_eq!(rule_commands(&since(&world, from)), ["renju"]);
    rule(&mut wb, GomokuRule::Renju);
    rule(&mut wb, GomokuRule::Standard);
    serve(&mut wb, &world, id);
    assert_eq!(rule_commands(&since(&world, from)), ["renju", "standard"]);

    let from = mark(&world);
    assert!(wb.set_draw_bias(8));
    serve(&mut wb, &world, id);
    assert_eq!(komis(&since(&world, from)), ["komi 8"]);
    assert!(wb.set_draw_bias(-3));
    serve(&mut wb, &world, id);
    assert_eq!(komis(&since(&world, from)), ["komi 8", "komi -3"]);

    // VCN, `mm` and `fpw` are the console's: syncing the position, browsing and a rule the engine
    // already holds send nothing that changes them.
    assert_eq!(wb.send_gtp("mm 40").unwrap(), None);
    serve(&mut wb, &world, id);
    let from = mark(&world);
    wb.edit(EditCommand::Play {
        point: Point { x: 7, y: 7 },
        color: None,
    })
    .unwrap();
    serve(&mut wb, &world, id);
    wb.edit(EditCommand::Play {
        point: Point { x: 8, y: 7 },
        color: None,
    })
    .unwrap();
    serve(&mut wb, &world, id);
    wb.navigate(lizzie_core::browse::Navigation::Back(2));
    serve(&mut wb, &world, id);
    let after = since(&world, from);
    assert!(after.iter().any(|c| c.starts_with("play")), "{after:?}");
    let touches = |c: &String| {
        let word = c.split(' ').next().unwrap().to_lowercase();
        [
            "mm",
            "maxmoves",
            "fpw",
            "firstpasswin",
            "kata-set-rule",
            "kata-set-rules",
            "freestyle",
            "standard",
            "renju",
        ]
        .contains(&word.as_str())
            || word.starts_with("vc")
            || word == "novc"
    };
    assert!(!after.iter().any(touches), "{after:?}");
    assert!(!world.log(id).iter().any(|c| c == "komi 7.5"), "never a Go komi");
}

#[test]
fn a_gomoku_engines_score_fields_are_its_draw_rate_in_either_kind_of_analysis_line() {
    // Shared entry: every analysis line goes through `parse_info`; a Gomoku or Caro engine's
    // `scoreLead` or `scoreMean` (whichever it reports) is the draw rate and leaves the score and
    // its uncertainty empty; the same line from a Go engine is points.
    let size = BoardSize { width: 15, height: 15 };
    let kata = "info move H8 visits 10 utility 0.1 winrate 0.6 scoreMean 23.5 scoreStdev 0 scoreLead 23.5 prior 0.2 lcb 0.55 order 0 pv H8 H9";
    let mean_only = "info move H8 visits 10 winrate 0.6 scoreMean 23.5 prior 0.2 order 0 pv H8";
    let lead_only = "info move H8 visits 10 winrate 0.6 scoreLead 23.5 prior 0.2 order 0 pv H8";
    let lz = "info move H8 visits 10 winrate 6000 scoreLead 23.5 prior 2000 lcb 5500 order 0 pv H8 H9";
    let lz_mean = "info move H8 visits 10 winrate 6000 scoreMean 23.5 prior 2000 lcb 5500 order 0 pv H8 H9";
    for (line, dialect) in [
        (kata, Dialect::Kata),
        (mean_only, Dialect::Kata),
        (lead_only, Dialect::Kata),
        (lz, Dialect::Leela),
        (lz_mean, Dialect::Leela),
    ] {
        for category in [EngineCategory::Gomoku, EngineCategory::Caro] {
            let info = parse_info(line, dialect, category, size);
            let c = &info.candidates[0];
            assert_eq!((c.score_lead, c.score_stdev, c.draw_rate), (None, None, Some(23.5)), "{category:?} {line}");
            assert!((c.winrate - 60.0).abs() < 1e-9, "the win rate stays the engine's: {line}");
        }
        let go = parse_info(line, dialect, EngineCategory::Go, size);
        assert_eq!((go.candidates[0].score_lead, go.candidates[0].draw_rate), (Some(23.5), None), "{line}");
    }
    let root = "info move H8 visits 10 winrate 0.6 scoreLead 23.5 prior 0.2 order 0 pv H8 rootInfo visits 12 winrate 0.6 scoreLead 23.5";
    assert_eq!(
        parse_info(root, Dialect::Kata, EngineCategory::Gomoku, size).root_score_lead,
        None
    );
}

#[test]
fn a_gomoku_engines_kata_analyze_and_lz_analyze_lines_both_reach_the_view_as_the_draw_rate() {
    // Dispatch: an engine with `kata-analyze` is asked with it, one with only `lz-analyze` with
    // that; both kinds of line come to the view through the shared entry: no score, the draw rate
    // on the candidate, the position and its win-rate graph point.
    for (commands, request, line, winrate) in [
        (
            KATAGOMO_COMMANDS.to_string(),
            "kata-analyze",
            "info move H8 visits 10 winrate 0.6 scoreMean 23.5 scoreLead 23.5 prior 0.2 order 0 pv H8",
            60.0,
        ),
        (
            KATAGOMO_COMMANDS.replace("kata-analyze\n", ""),
            "lz-analyze",
            "info move H8 visits 10 winrate 6000 scoreMean 23.5 scoreLead 23.5 prior 2000 order 0 pv H8",
            60.0,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::new(GOM2026_RULES).with_commands(&commands);
        let mut wb = workbench(dir.path(), &world);
        new_record(&mut wb, GameType::Gomoku, GomokuRule::Renju);
        let gomoku = Some(CategoryChoice {
            category: EngineCategory::Gomoku,
            source: CategorySource::Basicrule,
        });
        let id = start(
            &mut wb,
            &world,
            EngineProfile {
                width: 15,
                height: 15,
                ..katagomo(gomoku)
            },
        );
        assert!(
            world.log(id).iter().any(|c| c.starts_with(request)),
            "{:?}",
            world.log(id)
        );
        let r = report(&mut wb, id, line);
        assert!((r.winrate - winrate).abs() < 1e-9, "{request}: {}", r.winrate);
        assert_eq!((r.candidate_score, r.position_score), (None, None), "{request}");
        assert_eq!((r.candidate_draw, r.position_draw, r.graph_draw), (Some(23.5), Some(23.5), Some(23.5)), "{request}");
    }
}

/// What the view shows after `info` on the analysis stream `id` holds.
struct Reported {
    /// The best candidate's win rate.
    winrate: f64,
    candidate_score: Option<f64>,
    position_score: Option<f64>,
    candidate_draw: Option<f64>,
    position_draw: Option<f64>,
    /// The current position's point of the win-rate graph.
    graph_draw: Option<f64>,
}

fn report(wb: &mut Workbench, id: InstanceId, info: &str) -> Reported {
    out(wb, id, info);
    let v = wb.view(false);
    let a = v.analysis.expect("a result");
    let point = v.history.iter().find(|p| p.node == a.node).expect("a graph point");
    Reported {
        winrate: a.candidates[0].winrate,
        candidate_score: a.candidates[0].score_lead,
        position_score: a.score_lead,
        candidate_draw: a.candidates[0].draw_rate,
        position_draw: a.draw_rate,
        graph_draw: point.draw_rate,
    }
}

// ------------------------------------------------------------------ the analysis engine

const RENJU: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih])";

fn open(wb: &mut Workbench, text: &str) {
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: OpenSource::Drop,
    });
    assert!(wb.complete_open(
        t,
        formats::parse(RecordFormat::Sgf, text).map(|r| (RecordFormat::Sgf, r))
    ));
}

/// A workbench whose analysis engine is a process and whose foreground engine is an identified
/// KataGomo, ready.
fn with_analysis_engine(dir: &std::path::Path, world: &World, quick: bool) -> (Workbench, InstanceId) {
    let mut wb = workbench(dir, world);
    let settings = AnalysisEngineSettings {
        command: ANALYSIS.into(),
        ..AnalysisEngineSettings::default()
    };
    wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
    let gomoku = Some(CategoryChoice {
        category: EngineCategory::Gomoku,
        source: CategorySource::Basicrule,
    });
    let fg = start(
        &mut wb,
        world,
        EngineProfile {
            width: 15,
            height: 15,
            ..katagomo(gomoku)
        },
    );
    wb.set_auto_quick_analyze(quick).unwrap();
    (wb, fg)
}

fn queries(world: &World, worker: InstanceId) -> Vec<serde_json::Value> {
    world
        .take(worker)
        .iter()
        .map(|q| serde_json::from_str(q).unwrap())
        .collect()
}

/// The query asks for the record's rule as Gom2026 reads it and carries no komi and no
/// ownership request.
fn assert_katagomo_query(q: &serde_json::Value, basic_rule: &str) {
    assert_eq!(q["rules"], serde_json::json!({ "basicrule": basic_rule }), "{q}");
    let o = q.as_object().unwrap();
    for key in ["komi", "includeOwnership", "includeMovesOwnership"] {
        assert!(!o.contains_key(key), "{key}: {q}");
    }
    assert_eq!(
        (q["boardXSize"].as_u64(), q["boardYSize"].as_u64()),
        (Some(15), Some(15))
    );
}

#[test]
fn automatic_quick_analysis_asks_with_the_records_rule_and_no_komi() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, true);
    open(&mut wb, RENJU);
    let worker = *world.workers().last().expect("an analysis process");
    let qs = queries(&world, worker);
    assert_eq!(qs.len(), 3, "one query per main-trunk move");
    for q in &qs {
        assert_katagomo_query(q, "RENJU");
    }
}

#[test]
fn flash_analysis_asks_with_the_records_rule_and_no_komi() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, false);
    open(&mut wb, &RENJU.replace("Gomoku Renju", "Gomoku Standard"));
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().expect("an analysis process");
    let qs = queries(&world, worker);
    assert_eq!(qs.len(), 3);
    for q in &qs {
        assert_katagomo_query(q, "STANDARD");
    }
}

#[test]
fn batch_flash_analysis_asks_with_each_records_rule_and_no_komi() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, false);
    let file = dir.path().join("free.sgf");
    std::fs::write(&file, RENJU.replace("Gomoku Renju", "Gomoku Freestyle")).unwrap();
    wb.open_batch(
        BatchMode::Flash,
        vec![file.to_string_lossy().into_owned()],
        OpenSource::Chooser,
    )
    .unwrap();
    for (ticket, path) in wb.take_batch_reads() {
        assert!(wb.complete_batch_read(ticket, formats::read_file(&path)));
    }
    assert_eq!(wb.start_batch_flash(-1, -1, 1, false).unwrap(), Ok(true));
    for (ticket, path) in wb.take_batch_reads() {
        assert!(wb.complete_batch_read(ticket, formats::read_file(&path)));
    }
    let worker = *world.workers().last().expect("an analysis process");
    let qs = queries(&world, worker);
    assert_eq!(qs.len(), 3);
    for q in &qs {
        assert_katagomo_query(q, "FREESTYLE");
    }
}

// ------------------------------------------------------------------ early review R-B

/// A workbench with only the analysis engine configured.
fn analysis_only(dir: &std::path::Path, world: &World, pv_visits: PvVisitsMode) -> Workbench {
    let mut wb = workbench(dir, world);
    let settings = AnalysisEngineSettings {
        command: ANALYSIS.into(),
        ..AnalysisEngineSettings::default()
    };
    wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
    let mut display = wb.config().display.clone();
    display.pv_visits = pv_visits;
    wb.set_display_settings(display).unwrap();
    wb
}

/// Answers a query as KataGo's analysis engine does: `pvVisits` only when asked for.
fn answer_query(wb: &mut Workbench, worker: InstanceId, q: &serde_json::Value, best: &str) {
    let mut info = serde_json::json!({"move": best, "visits": 20, "winrate": 0.5, "scoreLead": 0.5, "prior": 0.2, "order": 0, "pv": [best]});
    if q["includePVVisits"] == true {
        info["pvVisits"] = serde_json::json!([20]);
    }
    let reply = serde_json::json!({"id": q["id"], "moveInfos": [info], "rootInfo": {"visits": 20, "winrate": 0.5}});
    out(wb, worker, &reply.to_string());
}

#[test]
fn analysis_engine_queries_ask_for_pv_visits_as_the_display_setting_says() {
    // A Go record: `includePVVisits` false while 显示 PV 访问次数 is off, true while it is on, and
    // the variation then shows the visits KataGo answered.
    for (mode, wanted) in [(PvVisitsMode::Off, false), (PvVisitsMode::AllMoves, true)] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::new(KATAGO_RULES);
        let mut wb = analysis_only(dir.path(), &world, mode);
        open(&mut wb, "(;FF[4]SZ[19]KM[7.5];B[pd];W[dp];B[pp])");
        assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
        let worker = *world.workers().last().expect("an analysis process");
        let qs = queries(&world, worker);
        assert!(!qs.is_empty());
        for q in &qs {
            assert_eq!(q["includePVVisits"], serde_json::json!(wanted), "{mode:?}: {q}");
            answer_query(&mut wb, worker, q, "D16");
        }
        wb.navigate(lizzie_core::browse::Navigation::Last);
        let a = wb.view(false).analysis.expect("a flash result");
        assert_eq!(!a.candidates[0].pv_visits.is_empty(), wanted, "{mode:?}");
    }
    // Gom2026's analysis engine reads `includePVVisits` too (`cpp/command/analysis.cpp`): a
    // Gomoku record's query carries it the same way.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = analysis_only(dir.path(), &world, PvVisitsMode::AllMoves);
    open(&mut wb, RENJU);
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().expect("an analysis process");
    for q in queries(&world, worker) {
        assert_eq!(q["includePVVisits"], serde_json::json!(true), "{q}");
        assert_katagomo_query(&q, "RENJU");
    }
}

fn identified_gomoku() -> EngineProfile {
    EngineProfile {
        width: 15,
        height: 15,
        ..katagomo(Some(CategoryChoice {
            category: EngineCategory::Gomoku,
            source: CategorySource::Basicrule,
        }))
    }
}

const H8: &str = "info move H8 visits 10 winrate 0.6 scoreLead 0.1 prior 0.2 order 0 pv H8";

#[test]
fn a_gomoku_rule_change_drops_the_old_rules_results() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
    let id = start(&mut wb, &world, identified_gomoku());
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some(), "the Freestyle result shows");

    wb.edit(EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: GomokuRule::Renju,
        draw_bias: 0,
    })
    .unwrap();
    assert!(wb.view(false).analysis.is_none(), "the stored Freestyle result is gone");
    // A line of the Freestyle search arriving after the change is not taken.
    out(&mut wb, id, H8);
    assert!(
        wb.view(false).analysis.is_none(),
        "a late Freestyle line shows as Renju's"
    );
    // The Renju search's result shows.
    serve(&mut wb, &world, id);
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some(), "the Renju result shows");
    // Choosing the rule the record already has keeps it.
    wb.edit(EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: GomokuRule::Renju,
        draw_bias: 0,
    })
    .unwrap();
    assert!(wb.view(false).analysis.is_some(), "the same rule again drops nothing");
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some());
}

#[test]
fn changing_the_game_type_publishes_the_new_games_session_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, "(;SZ[15]RU[Japanese])");
    assert!(wb.view(false).engine.session_rules.is_none(), "no engine yet");
    assert_eq!(
        wb.edit(EditCommand::SetGameType {
            game_type: GameType::Gomoku
        })
        .unwrap(),
        CommandResult::Done
    );
    let id = start(&mut wb, &world, identified_gomoku());
    let v = wb.view(false);
    assert!(v.rules_prompt.is_none(), "no Go rules question: {:?}", v.rules_prompt);
    assert!(
        v.engine.session_rules.is_none(),
        "Japanese still holds: {:?}",
        v.engine.session_rules
    );
    assert!(!v.engine.paused);
    let log = world.log(id);
    assert!(
        log.iter().any(|c| c.starts_with("kata-analyze B")),
        "it analyses at once: {log:?}"
    );
    assert!(!log.iter().any(|c| c.starts_with("kata-set-rules")), "{log:?}");

    // Back to Go: the record's Japanese rules are the session's again.
    wb.edit(EditCommand::SetGameType {
        game_type: GameType::Go,
    })
    .unwrap();
    let rules = wb.view(false).engine.session_rules.expect("the Go session rules");
    assert!(
        rules.rules.contains("\"ko\":\"SIMPLE\"") && rules.rules.contains("TERRITORY"),
        "{}",
        rules.rules
    );
}

#[test]
fn console_komi_on_a_gomoku_record_sets_the_draw_bias() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Renju);
    let id = start(&mut wb, &world, identified_gomoku());
    out(&mut wb, id, H8);
    let komi = wb.view(false).komi;
    let from = world.log(id).len();
    assert_eq!(wb.send_gtp("komi 8").unwrap(), None);
    serve(&mut wb, &world, id);
    let v = wb.view(false);
    assert_eq!((v.draw_bias, v.komi), (8, komi), "the draw bias, not the record's komi");
    assert!(v.analysis.is_some(), "the stored analysis stays");
    assert_eq!(komis(&world.log(id)[from..]), ["komi 8"], "{:?}", world.log(id));
    wb.send_gtp("komi 15").unwrap();
    assert_eq!(wb.view(false).draw_bias, 10, "held to +10");
    wb.send_gtp("komi -12.5").unwrap();
    assert_eq!(wb.view(false).draw_bias, -10, "held to -10");
    assert_eq!(wb.view(false).komi, komi);

    // A Go record: the console's komi is the game komi, as before.
    new_record(&mut wb, GameType::Go, GomokuRule::Freestyle);
    let bias = wb.view(false).draw_bias;
    wb.send_gtp("komi 6.5").unwrap();
    let v = wb.view(false);
    assert_eq!((v.komi, v.draw_bias), (6.5, bias));
}

#[test]
fn the_gomoku_rule_is_refused_while_whole_game_analysis_runs_or_is_paused() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, false);
    open(&mut wb, RENJU);
    assert_eq!(wb.start_whole_game_analysis(1000).unwrap(), Ok(true));
    let refused = CommandResult::Refused {
        message_key: "WholeGameAnalysis.conflict.analysis".into(),
    };
    let set = |wb: &mut Workbench| {
        wb.edit(EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule: GomokuRule::Freestyle,
            draw_bias: 0,
        })
        .unwrap()
    };
    assert_eq!(set(&mut wb), refused, "running");
    assert!(wb.pause_whole_game_analysis());
    assert_eq!(set(&mut wb), refused, "paused");
    assert_eq!(wb.view(false).document.gomoku_rule, GomokuRule::Renju);
    assert!(wb.stop_whole_game_analysis());
    assert_eq!(set(&mut wb), CommandResult::Done, "free again once it ends");
}

// ------------------------------------------------------------------ early review R-B2

/// A Freestyle record whose root and two moves carry the secondary engine's (`LZOP2`, `LZ2`)
/// and the primary engine's (`LZ`) analysis.
const FREESTYLE_ANALYSED: &str = "(;GM[4]FF[4]RU[Gomoku Freestyle]SZ[15]\
    LZOP2[b6 50.0 80 0.5 1.0\nmove H8 visits 80 winrate 5000 scoreMean 0.5 pv H8]\
    ;B[hh]LZ2[b6 40.0 100 1.0 2.0\nmove G7 visits 100 winrate 6000 scoreMean 1.0 pv G7]\
    ;W[hi]LZ[kata 70.0 300 3.0 1.0\nmove G6 visits 300 winrate 3000 scoreMean -3.0 pv G6]\
    LZ2[b6 45.0 200 -2.0 1.5\nmove G6 visits 200 winrate 5500 scoreMean -2.0 pv G6])";

/// Every node's primary and secondary analysis in the double-engine layout, root first.
fn shown_in_double_layout(wb: &mut Workbench) -> Vec<(bool, bool)> {
    wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    wb.navigate(Navigation::First);
    let mut shown = Vec::new();
    loop {
        let v = wb.view(false);
        let secondary = v.secondary.as_ref().is_some_and(|s| s.analysis.is_some());
        shown.push((v.analysis.is_some(), secondary));
        let at = v.position.node;
        wb.navigate(Navigation::Forward(1));
        if wb.view(false).position.node == at {
            return shown;
        }
    }
}

#[test]
fn a_gomoku_rule_change_drops_both_engines_results_whatever_the_layout() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, FREESTYLE_ANALYSED);
    let saved = wb.record_text("test");
    assert_eq!(
        (saved.matches("LZ2[").count(), saved.matches("LZOP2[").count()),
        (2, 1),
        "{saved}"
    );
    // The same rule again keeps everything.
    assert_eq!(
        wb.edit(EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule: GomokuRule::Freestyle,
            draw_bias: 0,
        })
        .unwrap(),
        CommandResult::Unchanged
    );
    assert_eq!(wb.record_text("test"), saved);

    // Single-engine layout: Renju drops the primary and the secondary engine's Freestyle results.
    assert_eq!(
        wb.edit(EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule: GomokuRule::Renju,
            draw_bias: 0,
        })
        .unwrap(),
        CommandResult::Done
    );
    let saved = wb.record_text("test");
    assert!(saved.contains("RU[Gomoku Renju]"), "{saved}");
    for tag in ["LZ[", "LZ2[", "LZOP2["] {
        assert!(!saved.contains(tag), "{tag} saved: {saved}");
    }
    assert_eq!(
        shown_in_double_layout(&mut wb),
        [(false, false); 3],
        "shown after the change"
    );
    // Reopened, nothing of the old rule comes back.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, &saved);
    assert_eq!(
        shown_in_double_layout(&mut wb),
        [(false, false); 3],
        "shown after reopening"
    );
}

#[test]
fn undo_and_redo_across_gomoku_rules_take_no_result_of_the_other_rule() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
    let id = start(&mut wb, &world, identified_gomoku());
    let play = |wb: &mut Workbench, x| {
        wb.edit(EditCommand::Play {
            point: Point { x, y: 7 },
            color: None,
        })
        .unwrap();
    };
    play(&mut wb, 7);
    serve(&mut wb, &world, id);
    play(&mut wb, 8);
    serve(&mut wb, &world, id);
    // Freestyle: the first move's result, then the second move removed (undo keeps both moves).
    wb.navigate(Navigation::Back(1));
    serve(&mut wb, &world, id);
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some());
    wb.navigate(Navigation::Last);
    serve(&mut wb, &world, id);
    assert_eq!(
        wb.edit(EditCommand::DeleteMove { confirmed: None }).unwrap(),
        CommandResult::Done
    );
    serve(&mut wb, &world, id);
    // Renju: the first move's own result.
    wb.edit(EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: GomokuRule::Renju,
        draw_bias: 0,
    })
    .unwrap();
    serve(&mut wb, &world, id);
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some(), "the Renju result shows");

    // Undo brings back the Freestyle record: neither the stored Renju result of the first move
    // nor a late line of the Renju search is taken for it.
    wb.edit(EditCommand::UndoEdit).unwrap();
    assert_eq!(wb.view(false).document.gomoku_rule, GomokuRule::Freestyle);
    out(&mut wb, id, H8);
    wb.navigate(Navigation::Back(1));
    assert!(
        wb.view(false).analysis.is_none(),
        "a Renju result on the Freestyle record"
    );
    serve(&mut wb, &world, id);
    out(&mut wb, id, H8);
    assert!(wb.view(false).analysis.is_some(), "the Freestyle result shows");

    // Redo brings back Renju: the same the other way round.
    wb.edit(EditCommand::RedoEdit).unwrap();
    assert_eq!(wb.view(false).document.gomoku_rule, GomokuRule::Renju);
    out(&mut wb, id, H8);
    assert!(
        wb.view(false).analysis.is_none(),
        "a Freestyle result on the Renju record"
    );
    let saved = wb.record_text("test");
    assert!(!saved.contains("LZ["), "{saved}");
}

#[test]
fn the_gomoku_rule_leaves_a_go_record_alone() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(KATAGO_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(
        &mut wb,
        "(;SZ[19]KM[7.5];B[pd]LZ[kata 70.0 300 3.0 1.0\nmove C3 visits 300 winrate 3000 scoreMean -3.0 pv C3])",
    );
    let saved = wb.record_text("test");
    let revision = wb.view(false).document.revision;
    assert_eq!(
        wb.edit(EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule: GomokuRule::Renju,
            draw_bias: 0,
        })
        .unwrap(),
        CommandResult::Unchanged
    );
    let v = wb.view(false);
    assert_eq!((v.document.game_type, v.document.revision), (GameType::Go, revision));
    assert_eq!(wb.record_text("test"), saved, "the Go record's analysis and rules stay");
}

#[test]
fn undo_and_redo_across_a_game_type_change_publish_the_restored_records_rules() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(KATAGO_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, "(;SZ[15]RU[Japanese];B[hh])");
    let go = Some(CategoryChoice {
        category: EngineCategory::Go,
        source: CategorySource::Rules,
    });
    let id = start(&mut wb, &world, katagomo(go));
    assert!(world
        .log(id)
        .iter()
        .any(|c| c.starts_with("kata-set-rules") && c.contains("TERRITORY")));
    wb.navigate(Navigation::Last);
    assert_eq!(
        wb.edit(EditCommand::DeleteMove { confirmed: None }).unwrap(),
        CommandResult::Done
    );
    assert_eq!(
        wb.edit(EditCommand::SetGameType {
            game_type: GameType::Gomoku
        })
        .unwrap(),
        CommandResult::Done
    );
    serve(&mut wb, &world, id);
    wb.view(false);

    // Undo: the Go record with its move and its Japanese rules, which the Go engine is given.
    let from = world.log(id).len();
    wb.edit(EditCommand::UndoEdit).unwrap();
    serve(&mut wb, &world, id);
    assert_eq!(wb.view(false).document.game_type, GameType::Go);
    let since = world.log(id)[from..].to_vec();
    assert!(
        since
            .iter()
            .any(|c| c.starts_with("kata-set-rules") && c.contains("TERRITORY")),
        "{since:?}"
    );
    let rules = wb.view(false).engine.session_rules.expect("the record's rules");
    assert!(rules.rules.contains("TERRITORY"), "{}", rules.rules);

    // Redo: the empty Gomoku record again; no Go rules are sent or asked about.
    let from = world.log(id).len();
    wb.edit(EditCommand::RedoEdit).unwrap();
    serve(&mut wb, &world, id);
    let v = wb.view(false);
    assert_eq!(v.document.game_type, GameType::Gomoku);
    assert!(v.rules_prompt.is_none(), "{:?}", v.rules_prompt);
    assert!(v.engine.session_rules.is_none(), "{:?}", v.engine.session_rules);
    let since = world.log(id)[from..].to_vec();
    assert!(!since.iter().any(|c| c.starts_with("kata-set-rules")), "{since:?}");
}

#[test]
fn quick_analysis_answers_of_the_old_rule_are_not_stored_after_a_rule_change() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, true);
    open(&mut wb, RENJU);
    let worker = *world.workers().last().expect("an analysis process");
    let renju = queries(&world, worker);
    assert_eq!(renju.len(), 3);
    wb.edit(EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: GomokuRule::Freestyle,
        draw_bias: 0,
    })
    .unwrap();
    for q in &renju {
        answer_query(&mut wb, worker, q, "A1");
    }
    wb.navigate(Navigation::First);
    for _ in 0..4 {
        assert!(
            wb.view(false).analysis.is_none(),
            "a Renju answer stored on the Freestyle record"
        );
        wb.navigate(Navigation::Forward(1));
    }
    assert!(!wb.record_text("test").contains("LZ["));
}

// ------------------------------------------------------------------ early review R-B3

/// What the 五子棋规则 panel's 确定 sends for the record `document` it was opened on: the
/// chosen rule and 和棋归属, as one command.
fn panel_commit(wb: &mut Workbench, document: u64, rule: GomokuRule, draw_bias: i32) -> CommandResult {
    wb.edit(EditCommand::ApplyGomokuRules {
        document,
        rule,
        draw_bias,
    })
    .unwrap()
}

const GO_ANALYSED: &str =
    "(;SZ[19]KM[7.5];B[pd]LZ[kata 70.0 300 3.0 1.0\nmove C3 visits 300 winrate 3000 scoreMean -3.0 pv C3]\
    LZ2[b6 45.0 200 -2.0 1.5\nmove C3 visits 200 winrate 5500 scoreMean -2.0 pv C3])";

#[test]
fn the_gomoku_rule_panels_commit_changes_nothing_once_another_record_is_open() {
    for b in [FREESTYLE_ANALYSED, GO_ANALYSED] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::new(GOM2026_RULES);
        let mut wb = workbench(dir.path(), &world);
        // The panel is opened on the Renju record A; B is adopted before its view reaches it.
        open(&mut wb, RENJU);
        let a = wb.view(false).document.id;
        open(&mut wb, b);
        let v = wb.view(false);
        assert_ne!(v.document.id, a);
        let before = (
            v.document.game_type,
            v.document.gomoku_rule,
            v.document.revision,
            v.draw_bias,
        );
        let saved = wb.record_text("test");
        assert_eq!(
            panel_commit(&mut wb, a, GomokuRule::Caro, 5),
            CommandResult::Unchanged,
            "{b}"
        );
        let v = wb.view(false);
        assert_eq!(
            (
                v.document.game_type,
                v.document.gomoku_rule,
                v.document.revision,
                v.draw_bias
            ),
            before,
            "{b}"
        );
        assert_eq!(
            wb.record_text("test"),
            saved,
            "B's rule and both engines' analysis stay: {b}"
        );
        let shown = shown_in_double_layout(&mut wb);
        assert!(
            shown.iter().any(|&(p, s)| p || s),
            "B's analysis still shows: {shown:?}"
        );
        // Saved and reopened, B is the same.
        let dir = tempfile::tempdir().unwrap();
        let mut again = workbench(dir.path(), &world);
        open(&mut again, &saved);
        assert_eq!(again.record_text("test"), saved);
        assert_eq!(shown_in_double_layout(&mut again), shown);
    }
    // Committed for the record that is open, it applies.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, FREESTYLE_ANALYSED);
    let b = wb.view(false).document.id;
    assert_eq!(panel_commit(&mut wb, b, GomokuRule::Caro, 5), CommandResult::Done);
    let v = wb.view(false);
    assert_eq!((v.document.gomoku_rule, v.draw_bias), (GomokuRule::Caro, 5));
    assert!(!wb.record_text("test").contains("LZ2["), "the old rule's analysis goes");
}

// ------------------------------------------------------------------ 和棋率 (draw rate)

#[test]
fn the_analysis_engines_drawrate_is_the_draw_rate_and_a_go_records_score_stays_points() {
    // KataGomo's analysis engine reports `drawrate` (a fraction) beside the win rate.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = analysis_only(dir.path(), &world, PvVisitsMode::Off);
    open(&mut wb, RENJU);
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().expect("an analysis process");
    for q in queries(&world, worker) {
        let info = serde_json::json!({"move": "A1", "visits": 20, "winrate": 0.75, "drawrate": 0.125, "prior": 0.2,
            "lcb": 0.7, "order": 0, "pv": ["A1"]});
        let reply = serde_json::json!({"id": q["id"], "isDuringSearch": false, "moveInfos": [info],
            "rootInfo": {"visits": 20, "winrate": 0.75}});
        out(&mut wb, worker, &reply.to_string());
    }
    wb.navigate(Navigation::Last);
    let a = wb.view(false).analysis.expect("a flash result");
    assert_eq!(
        (a.winrate, a.score_lead, a.draw_rate),
        (75.0, None, Some(12.5))
    );
    assert_eq!((a.candidates[0].score_lead, a.candidates[0].draw_rate), (None, Some(12.5)));

    // A Go record's answer carries `scoreLead`: points, no draw rate.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(KATAGO_RULES);
    let mut wb = analysis_only(dir.path(), &world, PvVisitsMode::Off);
    open(&mut wb, "(;FF[4]SZ[19]KM[7.5];B[pd];W[dp];B[pp])");
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().expect("an analysis process");
    for q in queries(&world, worker) {
        answer_query(&mut wb, worker, &q, "D16");
    }
    wb.navigate(Navigation::Last);
    let a = wb.view(false).analysis.expect("a flash result");
    assert_eq!((a.score_lead, a.draw_rate), (Some(0.5), None));
    assert_eq!((a.candidates[0].score_lead, a.candidates[0].draw_rate), (Some(0.5), None));
}

#[test]
fn a_gomoku_records_draw_rate_is_saved_in_the_score_places_and_read_back_as_the_draw_rate() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    wb.set_append_winrate_to_comment(false).unwrap();
    open(&mut wb, RENJU);
    let id = start(&mut wb, &world, identified_gomoku());
    wb.navigate(Navigation::First);
    serve(&mut wb, &world, id);
    out(&mut wb, id, "info move J9 visits 30 winrate 0.55 scoreMean 18 scoreStdev 0 scoreLead 18 prior 0.2 order 0 pv J9 J10");
    wb.navigate(Navigation::Forward(1));
    serve(&mut wb, &world, id);
    out(&mut wb, id, "info move J10 visits 40 winrate 0.5 scoreMean 21.5 scoreStdev 0 scoreLead 21.5 prior 0.2 order 0 pv J10");
    // The draw rate moved by 3.5 points with the first move; there is no score change.
    let change = wb.view(false).statistics.last_move.expect("both positions analysed");
    assert_eq!((change.score, change.draw_rate), (None, Some(3.5)));

    let text = wb.begin_save("gomoku.sgf", "interop:test").text;
    assert!(text.contains("GM[4]"), "{text}");
    assert!(text.contains("scoreMean 18.00") && text.contains("scoreMean 21.50"), "the score's places: {text}");

    let dir = tempfile::tempdir().unwrap();
    let mut reopened = workbench(dir.path(), &World::new(GOM2026_RULES));
    reopened.set_append_winrate_to_comment(false).unwrap();
    open(&mut reopened, &text);
    reopened.navigate(Navigation::First);
    let root = reopened.view(false).analysis.expect("the saved root analysis");
    assert_eq!((root.score_lead, root.score_stdev, root.draw_rate), (None, None, Some(18.0)));
    assert_eq!((root.candidates[0].score_lead, root.candidates[0].draw_rate), (None, Some(18.0)));
    reopened.navigate(Navigation::Forward(1));
    let v = reopened.view(false);
    let first = v.analysis.expect("the saved analysis of the first move");
    assert_eq!((first.score_lead, first.draw_rate), (None, Some(21.5)));
    assert_eq!(first.candidates[0].draw_rate, Some(21.5));
    let graph: Vec<_> = v.history.iter().map(|p| (p.score_lead, p.draw_rate)).collect();
    assert_eq!(graph, [(None, Some(18.0)), (None, Some(21.5))]);
    assert_eq!(v.statistics.last_move.map(|c| c.draw_rate), Some(Some(3.5)));
    // Saved again unchanged, it is written as it was read.
    assert_eq!(reopened.begin_save("again.sgf", "interop:test").text, text);
}

// ------------------------------------------------------------------ a Gomoku record's `KM`

/// A Go record without `KM` opened on a Go engine, after a Gomoku record with `KM[5.5]` or
/// straight away: the komi shown, the last `komi` the engine got and the `KM` saved.
fn go_record_without_km(after_gomoku: bool) -> (f64, Option<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(KATAGO_RULES);
    let mut wb = workbench(dir.path(), &world);
    wb.set_append_winrate_to_comment(false).unwrap();
    let id = start(&mut wb, &world, katagomo(None));
    if after_gomoku {
        open(&mut wb, "(;GM[4]FF[4]KM[5.5]RU[Gomoku Freestyle]SZ[15];B[hh];W[hi];B[ih])");
        serve(&mut wb, &world, id);
    }
    open(&mut wb, "(;FF[4]SZ[19];B[pd];W[dp];B[pp])");
    serve(&mut wb, &world, id);
    let saved = wb.begin_save("go.sgf", "interop:test").text;
    let km = saved.split_once("KM[").expect("a Go record states its komi").1;
    let komi = komis(&world.log(id)).last().map(|k| k.to_string());
    (wb.view(false).komi, komi, km[..km.find(']').unwrap()].to_string())
}

#[test]
fn a_gomoku_records_km_does_not_reach_the_go_record_opened_after_it() {
    assert_eq!(go_record_without_km(true), go_record_without_km(false));
}

/// The comment of the first move of a saved text.
fn first_move_comment(text: &str) -> String {
    let rec = formats::parse(RecordFormat::Sgf, text).unwrap();
    rec.node(rec.main_child(lizzie_core::record::ROOT).unwrap()).comment.clone()
}

#[test]
fn a_gomoku_records_analysis_summary_has_no_komi_line_and_replaces_an_earlier_one_that_had() {
    let java: serde_json::Value = serde_json::from_str(include_str!("../../../ui/src/i18n/javaStrings.json")).unwrap();
    let komi_label = java["strings"]["ZhCn"]["SGFParse.komi"].as_str().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, "(;GM[4]FF[4]KM[5.5]RU[Gomoku Renju]SZ[15];B[hh]C[my note];W[hi];B[ih])");
    let id = start(&mut wb, &world, identified_gomoku());
    wb.navigate(Navigation::First);
    wb.navigate(Navigation::Forward(1));
    serve(&mut wb, &world, id);
    out(&mut wb, id, "info move J10 visits 40 winrate 0.5 scoreMean 21.5 scoreStdev 0 scoreLead 21.5 prior 0.2 order 0 pv J10");

    let text = wb.begin_save("gomoku.sgf", "interop:test").text;
    let comment = first_move_comment(&text);
    let summary = comment.strip_prefix("my note\n\n").expect("the summary follows the note").to_string();
    assert!(summary.contains("KataGo") && !summary.contains(komi_label), "{summary}");
    // Saved again, the summary is replaced by itself.
    assert_eq!(first_move_comment(&wb.begin_save("again.sgf", "interop:test").text), comment);

    // A summary written with a komi line (by an earlier version) is replaced as a whole.
    let earlier = text.replace(&summary, &format!("{summary}\n{komi_label} 7.5"));
    assert_ne!(earlier, text);
    let dir = tempfile::tempdir().unwrap();
    let mut reopened = workbench(dir.path(), &World::new(GOM2026_RULES));
    open(&mut reopened, &earlier);
    assert_eq!(first_move_comment(&reopened.begin_save("later.sgf", "interop:test").text), comment);
}

// ------------------------------------------------------------------ the analysis engine's 棋类

/// A workbench with a Gomoku entry (the foreground engine, ready, whose command can make an
/// analysis command) and a Go entry, both of programs that exist (an analysis command whose
/// program is missing borrows the foreground engine instead); returns the two analysis commands
/// 选择引擎 makes.
fn two_categories(dir: &std::path::Path, world: &World) -> (Workbench, String, String) {
    let mut wb = workbench(dir, world);
    new_record(&mut wb, GameType::Gomoku, GomokuRule::Renju);
    let config = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for program in ["katagomo", "katago"] {
        std::fs::write(dir.join(program), "").unwrap();
    }
    let gomoku = EngineProfile {
        command: format!("{} gtp -config {}", config("katagomo"), config("gomo.cfg")),
        is_default: true,
        ..identified_gomoku()
    };
    let go = EngineProfile {
        id: "go".into(),
        name: "KataGo".into(),
        command: format!("{} gtp -config {}", config("katago"), config("go.cfg")),
        category: Some(CategoryChoice {
            category: EngineCategory::Go,
            source: CategorySource::Rules,
        }),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![gomoku, go], EngineStartup::Empty).unwrap();
    let at = wb.config().engine.engines.iter().position(|e| e.id == "gomo").unwrap() as u32;
    assert!(wb.switch_engine(at).unwrap());
    let fg = katagomo_process(world);
    serve(&mut wb, world, fg);
    let made = |wb: &Workbench, id: &str| wb.generate_analysis_command(Some(id)).unwrap().command;
    let (from_gomoku, from_go) = (made(&wb, "gomo"), made(&wb, "go"));
    (wb, from_gomoku, from_go)
}

/// 精析设置 > 确定 with `command` as 选择引擎 left it, made from entry `source`.
fn choose_analysis_engine(wb: &mut Workbench, command: &str, source: &str) {
    let settings = AnalysisEngineSettings {
        command: command.into(),
        command_source: Some(source.into()),
        ..wb.config().analysis_engine.clone()
    };
    wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
}

fn rules_refused(wb: &mut Workbench, worker: InstanceId, q: &serde_json::Value) {
    let reply = serde_json::json!({"id": q["id"], "field": "rules", "error": "Could not parse rules: {}"});
    out(wb, worker, &reply.to_string());
}

fn read_batch(wb: &mut Workbench) {
    for (ticket, path) in wb.take_batch_reads() {
        assert!(wb.complete_batch_read(ticket, formats::read_file(&path)));
    }
}

fn start_batch(wb: &mut Workbench, file: &std::path::Path) {
    wb.open_batch(BatchMode::Flash, vec![file.to_string_lossy().into_owned()], OpenSource::Chooser)
        .unwrap();
    read_batch(wb);
    assert_eq!(wb.start_batch_flash(-1, -1, 1, false).unwrap(), Ok(true));
    read_batch(wb);
}

fn records_in(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".sgf"))
        .count()
}

/// The latest process of [`two_categories`]' Gomoku entry.
fn katagomo_process(world: &World) -> InstanceId {
    let w = world.0.lock().unwrap();
    w.iter().rev().find(|p| p.1.program.ends_with("katagomo")).map(|p| p.0).unwrap()
}

/// Opens `text`, lets the foreground engine take its rule and the waiting quick analysis go on.
fn open_settled(wb: &mut Workbench, world: &World, text: &str) {
    open(wb, text);
    serve(wb, world, katagomo_process(world));
    wb.engine_tick(std::time::Instant::now() + std::time::Duration::from_secs(120));
}

#[test]
fn an_analysis_engine_made_from_an_entry_of_another_category_is_not_started() {
    use lizzie_core::api::{AnalysisUnfit, FlashOutcome};
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, from_gomoku, from_go) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    assert_eq!(wb.config().analysis_engine.command_source.as_deref(), Some("go"));
    let mismatch = Some(AnalysisUnfit::Category {
        record: EngineCategory::Gomoku,
        engine: EngineCategory::Go,
        name: "KataGo".into(),
    });

    // 自动快析: no process, no retry, and the view says why.
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    let v = wb.view(false);
    assert!(world.workers().is_empty(), "the Go analysis engine is not started for a Gomoku record");
    assert_eq!(v.quick.unfit, mismatch);
    assert!(!v.quick.running && !v.quick.retrying);

    // 整盘速览.
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let v = wb.view(false);
    assert!(world.workers().is_empty() && v.flash.is_none());
    assert!(
        matches!(&v.flash_outcome, Some(FlashOutcome::Unfit { unfit, .. }) if Some(unfit) == mismatch.as_ref()),
        "{:?}",
        v.flash_outcome
    );

    // 批量精析: the batch stops at the record and saves nothing.
    let records = dir.path().join("records");
    std::fs::create_dir_all(&records).unwrap();
    std::fs::write(records.join("batch.sgf"), RENJU).unwrap();
    start_batch(&mut wb, &records.join("batch.sgf"));
    let v = wb.view(false);
    assert!(world.workers().is_empty() && v.batch.running.is_none());
    assert_eq!(v.batch.notice.expect("the end is reported").unfit, mismatch);
    assert!(wb.take_background_saves().is_empty(), "an unfit batch record produces no background save");
    assert_eq!(records_in(&records), 1, "only the source record");

    // 精析设置 changed to an engine of the record's category: it analyses as usual.
    choose_analysis_engine(&mut wb, &from_gomoku, "gomo");
    let worker = *world.workers().last().expect("tried again with the new settings");
    let v = wb.view(false);
    assert!(v.quick.unfit.is_none() && v.quick.running);
    let qs = queries(&world, worker);
    assert_eq!(qs.len(), 3);
    for q in &qs {
        answer_query(&mut wb, worker, q, "H8");
    }
    let v = wb.view(false);
    assert!(!v.quick.running && v.quick.unfit.is_none());
    assert!(v.history.len() >= 3, "its results are the record's: {:?}", v.history);
}

#[test]
fn the_users_own_analysis_command_that_refuses_the_rules_is_not_asked_again() {
    use lizzie_core::api::{AnalysisUnfit, FlashOutcome};
    let later = |seconds| std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, true);
    assert_eq!(wb.config().analysis_engine.command_source, None);

    // 自动快析: asked once; the refusal of its rules ends the task for good.
    open(&mut wb, RENJU);
    let worker = *world.workers().last().expect("a command of unknown 棋类 is tried");
    let qs = queries(&world, worker);
    rules_refused(&mut wb, worker, &qs[0]);
    let v = wb.view(false);
    assert_eq!(v.quick.unfit, Some(AnalysisUnfit::RulesRefused));
    assert!(!v.quick.running && !v.quick.retrying);
    let asked = world.workers().len();
    wb.engine_tick(later(120));
    wb.navigate(Navigation::Forward(1));
    wb.engine_tick(later(240));
    assert_eq!(world.workers().len(), asked, "no retry");
    assert!(wb.view(false).history.is_empty(), "nothing of it is shown");

    // 整盘速览 asks by hand; the refusal ends it with the same reason.
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().unwrap();
    let qs = queries(&world, worker);
    rules_refused(&mut wb, worker, &qs[0]);
    let v = wb.view(false);
    assert!(v.flash.is_none());
    assert!(
        matches!(v.flash_outcome, Some(FlashOutcome::Unfit { unfit: AnalysisUnfit::RulesRefused, .. })),
        "{:?}",
        v.flash_outcome
    );

    // 批量精析.
    let records = dir.path().join("records");
    std::fs::create_dir_all(&records).unwrap();
    std::fs::write(records.join("batch.sgf"), RENJU).unwrap();
    start_batch(&mut wb, &records.join("batch.sgf"));
    let worker = *world.workers().last().unwrap();
    let qs = queries(&world, worker);
    rules_refused(&mut wb, worker, &qs[0]);
    let v = wb.view(false);
    assert!(v.batch.running.is_none());
    assert_eq!(v.batch.notice.expect("the end is reported").unfit, Some(AnalysisUnfit::RulesRefused));
    assert!(wb.take_background_saves().is_empty(), "a rules-refused batch record produces no background save");
    assert_eq!(records_in(&records), 1, "only the source record");

    // Another record is asked about afresh.
    let asked = world.workers().len();
    open(&mut wb, &RENJU.replace("B[ih]", "B[jj]"));
    assert_eq!(world.workers().len(), asked + 1, "a new record is tried");
    assert!(wb.view(false).quick.unfit.is_none());
    let worker = *world.workers().last().unwrap();
    let qs = queries(&world, worker);
    rules_refused(&mut wb, worker, &qs[0]);
    assert_eq!(wb.view(false).quick.unfit, Some(AnalysisUnfit::RulesRefused));

    // So is this one once 精析设置 changed.
    let asked = world.workers().len();
    let settings = AnalysisEngineSettings {
        command: format!("{ANALYSIS} -override-config x=1"),
        ..wb.config().analysis_engine.clone()
    };
    wb.save_analysis_engine_settings(settings, ANALYSIS, true).unwrap().unwrap();
    assert_eq!(world.workers().len(), asked + 1, "tried again with the new settings");
    assert!(wb.view(false).quick.unfit.is_none());
}

#[test]
fn another_refusal_than_of_the_rules_stays_a_failed_request() {
    use lizzie_core::api::FlashOutcome;
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = with_analysis_engine(dir.path(), &world, false);
    open(&mut wb, RENJU);
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let worker = *world.workers().last().unwrap();
    let qs = queries(&world, worker);
    let reply = serde_json::json!({"id": qs[0]["id"], "field": "moves", "error": "Illegal move"});
    out(&mut wb, worker, &reply.to_string());
    assert!(matches!(
        wb.view(false).flash_outcome,
        Some(FlashOutcome::Failed { ref message_key, .. }) if message_key == "AnalysisEngine.requestDispatchFailed"
    ));
}

#[test]
fn the_analysis_commands_entry_is_kept_until_the_command_is_changed_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, from_go) = two_categories(dir.path(), &world);
    let source = |wb: &Workbench| wb.config().analysis_engine.command_source.clone();

    // 选择引擎, then 确定: customized, with its entry.
    choose_analysis_engine(&mut wb, &from_go, "go");
    assert!(wb.config().analysis_engine.command_customized);
    assert_eq!(source(&wb).as_deref(), Some("go"));
    // Saved again with another setting changed: the entry stays.
    let visits = AnalysisEngineSettings {
        max_visits: 9,
        ..wb.config().analysis_engine.clone()
    };
    wb.save_analysis_engine_settings(visits, &from_go, false).unwrap().unwrap();
    assert_eq!(source(&wb).as_deref(), Some("go"));
    // The command changed by hand is the user's own, whatever entry is named with it.
    let edited = AnalysisEngineSettings {
        command: format!("{from_go} -override-config x=1"),
        ..wb.config().analysis_engine.clone()
    };
    wb.save_analysis_engine_settings(edited, &from_go, false).unwrap().unwrap();
    assert_eq!(source(&wb), None);
    // So it is tried on a Gomoku record rather than judged by the Go entry.
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    assert_eq!(world.workers().len(), 1);
    assert!(wb.view(false).quick.unfit.is_none());

    // A command that names an entry it was not made from has none either.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, ..) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, ANALYSIS, "go");
    assert_eq!(source(&wb), None);

    // A command whose entry was removed since is the user's own as well: tried, not judged.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, from_go) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    let kept: Vec<EngineProfile> = wb.config().engine.engines.iter().filter(|e| e.id != "go").cloned().collect();
    wb.save_engine_settings(kept, EngineStartup::Empty).unwrap();
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    assert_eq!(world.workers().len(), 1);
    assert!(wb.view(false).quick.unfit.is_none());

    // A configuration saved before entries were recorded reads as the user's own command.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config/config.json"),
        format!(r#"{{"analysisEngine":{{"command":"{ANALYSIS}","commandCustomized":true}}}}"#),
    )
    .unwrap();
    let wb = workbench(dir.path(), &World::new(GOM2026_RULES));
    let a = &wb.config().analysis_engine;
    assert!(a.command_customized && a.command == ANALYSIS && a.command_source.is_none());
}

const GO_RECORD: &str = "(;GM[1]FF[4]SZ[19]KM[7.5];B[pd];W[dp];B[pp])";

/// [`two_categories`] whose analysis command 选择引擎 made from the Go entry, which was then saved
/// with `change` applied. Returns that analysis command too.
fn go_entry_changed(
    dir: &std::path::Path,
    world: &World,
    change: impl Fn(&mut EngineProfile),
) -> (Workbench, String) {
    let (mut wb, _, from_go) = two_categories(dir, world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    let mut engines = wb.config().engine.engines.clone();
    change(engines.iter_mut().find(|e| e.id == "go").unwrap());
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    wb.set_auto_quick_analyze(true).unwrap();
    (wb, from_go)
}

/// The Go entry becomes a second KataGomo: another command and 引擎类别 under the same id.
fn becomes_gomoku(dir: &std::path::Path) -> impl Fn(&mut EngineProfile) {
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    std::fs::write(dir.join("katagomo2"), "").unwrap();
    let command = format!("{} gtp -config {}", path("katagomo2"), path("gomo2.cfg"));
    move |e| {
        e.command = command.clone();
        e.category = identified_gomoku().category;
        (e.width, e.height) = (15, 15);
    }
}

#[test]
fn an_entry_saved_as_another_engine_does_not_refuse_the_command_made_from_it_before() {
    use lizzie_core::api::{AnalysisUnfit, FlashOutcome};

    // A Go record and the Go command, whose entry is a Gomoku engine now: analysed as before.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, from_go) = go_entry_changed(dir.path(), &world, becomes_gomoku(dir.path()));
    assert_eq!(wb.config().analysis_engine.command, from_go);
    open_settled(&mut wb, &world, GO_RECORD);
    assert_eq!(wb.view(false).quick.unfit, None);
    let worker = *world.workers().last().expect("自动快析 starts the Go analysis engine");
    for q in &queries(&world, worker) {
        answer_query(&mut wb, worker, q, "Q16");
    }
    let v = wb.view(false);
    assert!(!v.quick.running && v.quick.unfit.is_none());
    assert!(v.history.len() >= 3, "its results are the record's: {:?}", v.history);
    // 整盘速览, of a record 自动快析 has not searched.
    wb.set_auto_quick_analyze(false).unwrap();
    open_settled(&mut wb, &world, &GO_RECORD.replace("B[pp]", "B[qq]"));
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    let v = wb.view(false);
    assert!(v.flash.is_some(), "{:?}", v.flash_outcome);
    let worker = *world.workers().last().unwrap();
    for q in &queries(&world, worker) {
        answer_query(&mut wb, worker, q, "Q16");
    }
    let outcome = wb.view(false).flash_outcome;
    assert!(matches!(outcome, Some(FlashOutcome::Completed { .. })), "{outcome:?}");
    // 批量精析.
    let records = dir.path().join("records");
    std::fs::create_dir_all(&records).unwrap();
    std::fs::write(records.join("batch.sgf"), GO_RECORD).unwrap();
    start_batch(&mut wb, &records.join("batch.sgf"));
    let v = wb.view(false);
    assert!(v.batch.running.is_some(), "{:?}", v.batch.notice.map(|n| n.unfit));
    assert!(wb.cancel_batch_flash());
    wb.set_auto_quick_analyze(true).unwrap();

    // 选择引擎 takes the entry again: the command is its Gomoku engine's, judged as one.
    let made = wb.generate_analysis_command(Some("go")).unwrap().command;
    assert_ne!(made, from_go);
    choose_analysis_engine(&mut wb, &made, "go");
    assert_eq!(wb.config().analysis_engine.command_source.as_deref(), Some("go"));
    let before = world.workers().len();
    open_settled(&mut wb, &world, &GO_RECORD.replace("B[pp]", "B[dd]"));
    assert_eq!(world.workers().len(), before, "not started for a Go record");
    assert_eq!(
        wb.view(false).quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Go,
            engine: EngineCategory::Gomoku,
            name: "KataGo".into(),
        })
    );
}

/// A Gomoku record and the Go command, whose entry is a Gomoku engine now: the entry does not
/// vouch for the command, so it is tried and its refusal of the rules is the probable mismatch.
#[test]
fn an_entry_saved_as_another_engine_does_not_vouch_for_the_command_made_from_it_before() {
    use lizzie_core::api::AnalysisUnfit;
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _) = go_entry_changed(dir.path(), &world, becomes_gomoku(dir.path()));
    open_settled(&mut wb, &world, RENJU);
    let worker = *world.workers().last().expect("a command of unknown 棋类 is tried");
    let qs = queries(&world, worker);
    rules_refused(&mut wb, worker, &qs[0]);
    let v = wb.view(false);
    assert_eq!(v.quick.unfit, Some(AnalysisUnfit::RulesRefused));
    assert!(!v.quick.running && !v.quick.retrying);

    // A record held for the entry's 引擎类别 is tried once the entry is saved as another engine.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, from_go) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    assert!(matches!(wb.view(false).quick.unfit, Some(AnalysisUnfit::Category { .. })));
    let mut engines = wb.config().engine.engines.clone();
    becomes_gomoku(dir.path())(engines.iter_mut().find(|e| e.id == "go").unwrap());
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    assert_eq!(world.workers().len(), 1, "tried with the command of no entry");
    assert!(wb.view(false).quick.unfit.is_none());
}

/// The entry is set up again from downloaded resources with 立即切换 while a Web 试下 holds the
/// foreground engine: the switch is refused, the entry is another engine all the same.
#[test]
fn an_entry_set_up_again_is_no_longer_the_analysis_commands_entry_when_its_switch_is_refused() {
    use lizzie_core::api::{AnalysisUnfit, ResourceResult};
    use lizzie_core::resources::{SetupChoice, SetupScope};
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, _) = two_categories(dir.path(), &world);
    let file = |name: &str| {
        std::fs::write(dir.path().join(name), "").unwrap();
        dir.path().join(name)
    };
    let mut engines = wb.config().engine.engines.clone();
    engines.iter_mut().find(|e| e.id == "go").unwrap().command = format!(
        "{} gtp -model {} -config {}",
        file("katago").display(),
        file("old.bin.gz").display(),
        file("go.cfg").display()
    );
    wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    let from_go = wb.generate_analysis_command(Some("go")).unwrap().command;
    choose_analysis_engine(&mut wb, &from_go, "go");
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    assert!(matches!(wb.view(false).quick.unfit, Some(AnalysisUnfit::Category { .. })));

    let choice = SetupChoice {
        asset_id: "linux-cpu".into(),
        executable: file("katago"),
        config: file("go.cfg"),
        weight: file("new.bin.gz"),
        model_display_name: "test model".into(),
        model_name: Some("kata1-b18c384-test".into()),
        engine_version: Some("1.18.2".into()),
        experimental_backend: None,
        update_profile_id: Some("go".into()),
        scope: SetupScope::Engine,
        set_as_default: false,
        switch_now: true,
    };
    let planned = wb.plan_resource_setup(choice);
    let ResourceResult::Plan { plan } = planned else { panic!("{planned:?}") };
    wb.web_board_started(7, "http://192.168.1.5:9998".into());
    let enter = lizzie_core::web_board::parse_client_message(r#"{"type":"enter_trial","clientId":"viewer"}"#).unwrap();
    wb.web_board_message(7, enter, std::time::Instant::now());
    assert!(wb.view(true).web_board.trial_active);

    let refused = wb.apply_resource_setup(plan.id, false, true, None).unwrap_err();
    assert_eq!(refused.message, "AnalysisSettings.reuseStatus.application_exclusive_mode");
    assert_ne!(wb.generate_analysis_command(Some("go")).unwrap().command, from_go);
    assert_eq!(wb.config().analysis_engine.command, from_go);
    assert_eq!(wb.config().analysis_engine.command_source, None);
    assert_eq!(world.workers().len(), 1, "tried with the command of no entry");
    assert!(wb.view(false).quick.unfit.is_none());
}

#[test]
fn the_analysis_commands_entry_stays_its_entry_while_that_makes_the_same_command() {
    use lizzie_core::api::AnalysisUnfit;
    let source = |wb: &Workbench| wb.config().analysis_engine.command_source.clone();
    let other_visits = |wb: &Workbench| AnalysisEngineSettings {
        max_visits: 9,
        ..wb.config().analysis_engine.clone()
    };

    // Renamed: still the entry of the command, under its new name.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, from_go) = go_entry_changed(dir.path(), &world, |e| e.name = "KataGo b18".into());
    open_settled(&mut wb, &world, RENJU);
    assert!(world.workers().is_empty());
    assert_eq!(
        wb.view(false).quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Go,
            name: "KataGo b18".into(),
        })
    );
    // 精析设置 saved with another setting changed keeps it.
    let visits = other_visits(&wb);
    wb.save_analysis_engine_settings(visits, &from_go, false).unwrap().unwrap();
    assert_eq!(source(&wb).as_deref(), Some("go"));

    // Another command for the entry, the same 引擎类别: the saved command is no longer the one the
    // entry makes, so it is the user's own (tried, not judged), and 精析设置 > 确定 keeps no entry
    // for it.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, from_go) = go_entry_changed(dir.path(), &world, |e| e.command.push_str(" -override-config x=1"));
    open_settled(&mut wb, &world, RENJU);
    assert_eq!(world.workers().len(), 1);
    assert!(wb.view(false).quick.unfit.is_none());
    let visits = other_visits(&wb);
    wb.save_analysis_engine_settings(visits, &from_go, false).unwrap().unwrap();
    assert_eq!(source(&wb), None);
}

#[test]
fn replacing_the_source_clears_a_category_hold_only_after_save_without_starting_analysis() {
    use lizzie_core::api::{AnalysisUnfit, EngineScope, JavaEngineChoice};
    use lizzie_core::java_import::{read_engines, JavaSource};
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, command) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &command, "go");
    wb.shutdown_engines(EngineScope::All);
    wb.set_auto_quick_analyze(true).unwrap();
    open(&mut wb, RENJU);
    wb.engine_tick(std::time::Instant::now() + std::time::Duration::from_secs(120));
    let held = wb.view(false).quick.unfit;
    assert!(matches!(held, Some(AnalysisUnfit::Category { .. })));
    std::fs::write(dir.path().join("new"), "fixture").unwrap();
    std::fs::write(dir.path().join("config.txt"), r#"{"leelaz":{"engine-settings-list":[{"name":"KataGo","command":"./new"}]}}"#).unwrap();
    let read = || read_engines(&JavaSource::new(dir.path(), None)).unwrap();
    let p = wb.preview_java_engines(read());
    let choice = [JavaEngineChoice { index: 0, replace_id: Some("go".into()) }];
    let file = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")).config_file;
    let backup = file.with_extension("orig");
    std::fs::rename(&file, &backup).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(wb.apply_java_engines(p.id, &choice, true, None, read()).is_err());
    assert_eq!(wb.config().analysis_engine.command_source.as_deref(), Some("go"));
    assert_eq!(wb.view(false).quick.unfit, held);
    std::fs::remove_dir(&file).unwrap();
    std::fs::rename(backup, file).unwrap();
    wb.apply_java_engines(p.id, &choice, true, None, read()).unwrap().unwrap();
    assert_eq!(wb.config().analysis_engine.command_source, None);
    assert_eq!(wb.config().analysis_engine.command, command);
    assert_eq!(wb.view(false).quick.unfit, None);
    wb.engine_tick(std::time::Instant::now() + std::time::Duration::from_secs(120));
    assert!(world.workers().is_empty() && wb.view(false).engine.foreground.is_none());
}

/// A2 (case 1): Java re-import brings an analysis engine command (clearing `command_source`) while
/// no foreground engine runs — the earlier automatic quick analysis 棋类不符 hold must release and
/// re-evaluate.
#[test]
fn java_reimport_clearing_analysis_source_without_foreground_releases_unfit_hold() {
    use lizzie_core::api::{AnalysisUnfit, EngineScope};
    use lizzie_core::java_import::{self, JavaSource};

    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, from_go) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    // Shut down every engine so no foreground engine is running before or after the import.
    wb.shutdown_engines(EngineScope::All);
    assert!(wb.view(false).engine.foreground.is_none());
    wb.set_auto_quick_analyze(true).unwrap();
    open(&mut wb, RENJU);
    wb.engine_tick(std::time::Instant::now() + std::time::Duration::from_secs(120));
    assert_eq!(
        wb.view(false).quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Go,
            name: "KataGo".into(),
        })
    );
    assert!(world.workers().is_empty());

    // Prepare a Java config.txt that sets an analysis engine command (which clears command_source)
    // and starts no foreground engine (auto-load-engine-type: 2 -> Empty).
    let java_dir = dir.path().join("java");
    std::fs::create_dir_all(&java_dir).unwrap();
    let imported_exe = dir.path().join("imported-katago");
    let imported_cfg = dir.path().join("imported.cfg");
    std::fs::write(&imported_exe, "").unwrap();
    std::fs::write(&imported_cfg, "").unwrap();
    let imported_cmd = format!("{} analysis -config {}", imported_exe.display(), imported_cfg.display());
    let config_txt = serde_json::json!({
        "ui": {
            "analysis-engine-command": imported_cmd,
            "analysis-engine-command-customized": true,
        },
        "leelaz": {
            "auto-load-engine-type": 2,
        }
    });
    std::fs::write(java_dir.join("config.txt"), config_txt.to_string()).unwrap();

    let candidate = java_import::read(&JavaSource::new(&java_dir, None)).unwrap();
    let preview = wb.preview_java_import(candidate);
    wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();

    assert!(wb.view(false).engine.foreground.is_none(), "still no foreground engine");
    assert_eq!(wb.config().analysis_engine.command_source, None);
    assert_eq!(wb.view(false).quick.unfit, None, "hold must be released after import cleared source");
    assert_eq!(world.workers().len(), 1, "quick analysis must re-evaluate and start with the imported command");
}

/// A2 (case 2): Saving engine entries in engine management when only an entry's 引擎类别 changed
/// (command text unchanged) must re-evaluate automatic quick analysis 棋类不符: releasing and
/// resuming when matching, keeping/updating or entering mismatch when not matching.
#[test]
fn changing_only_engine_category_in_engine_management_reevaluates_quick_unfit() {
    use lizzie_core::api::AnalysisUnfit;

    let set_go_category = |wb: &mut Workbench, category: EngineCategory| {
        let mut engines = wb.config().engine.engines.clone();
        engines.iter_mut().find(|e| e.id == "go").unwrap().category = Some(CategoryChoice {
            category,
            source: CategorySource::User,
        });
        wb.save_engine_settings(engines, EngineStartup::Empty).unwrap();
    };

    // Sub-case A: Held (Go on Gomoku) -> change category to Gomoku -> released & resumes.
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let (mut wb, _, from_go) = two_categories(dir.path(), &world);
    choose_analysis_engine(&mut wb, &from_go, "go");
    wb.set_auto_quick_analyze(true).unwrap();
    open_settled(&mut wb, &world, RENJU);
    assert_eq!(
        wb.view(false).quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Go,
            name: "KataGo".into(),
        })
    );
    assert!(world.workers().is_empty());

    set_go_category(&mut wb, EngineCategory::Gomoku);
    assert_eq!(wb.config().analysis_engine.command_source.as_deref(), Some("go"), "tie kept when command unchanged");
    let v = wb.view(false);
    assert_eq!(v.quick.unfit, None, "hold released once category matches");
    assert!(v.quick.running, "quick analysis resumed");
    assert_eq!(world.workers().len(), 1);

    // Sub-case C: Running (Gomoku on Gomoku) -> change category back to Go -> enters mismatch.
    set_go_category(&mut wb, EngineCategory::Go);
    let v = wb.view(false);
    assert!(!v.quick.running, "active task stopped when entry became mismatching");
    assert_eq!(
        v.quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Go,
            name: "KataGo".into(),
        })
    );

    // Sub-case B: Held (Go on Gomoku) -> change category to Caro -> stays unfit with updated category.
    set_go_category(&mut wb, EngineCategory::Caro);
    let v = wb.view(false);
    assert!(!v.quick.running);
    assert_eq!(
        v.quick.unfit,
        Some(AnalysisUnfit::Category {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Caro,
            name: "KataGo".into(),
        })
    );
    assert_eq!(world.workers().len(), 1, "no new worker started while still mismatching");
}

/// A3: A Gomoku record's analysis summary must not swallow a handwritten line starting with the
/// komi label immediately below it, while still replacing a historical numeric komi line once.
#[test]
fn gomoku_summary_preserves_handwritten_komi_line_and_replaces_numeric_legacy_line() {
    let java: serde_json::Value = serde_json::from_str(include_str!("../../../ui/src/i18n/javaStrings.json")).unwrap();
    let komi_label = java["strings"]["ZhCn"]["SGFParse.komi"].as_str().unwrap();
    let pda_label = java["strings"]["ZhCn"]["SGFParse.pda"].as_str().unwrap();
    let wrn_label = java["strings"]["ZhCn"]["SGFParse.wrn"].as_str().unwrap();

    let dir = tempfile::tempdir().unwrap();
    let world = World::new(GOM2026_RULES);
    let mut wb = workbench(dir.path(), &world);
    open(&mut wb, "(;GM[4]FF[4]KM[5.5]RU[Gomoku Renju]SZ[15];B[hh]C[my note];W[hi];B[ih])");
    let id = start(&mut wb, &world, identified_gomoku());
    wb.navigate(Navigation::First);
    wb.navigate(Navigation::Forward(1));
    serve(&mut wb, &world, id);
    out(&mut wb, id, "info move J10 visits 40 winrate 0.5 scoreMean 21.5 scoreStdev 0 scoreLead 21.5 prior 0.2 order 0 pv J10");

    let text = wb.begin_save("gomoku.sgf", "interop:test").text;
    let comment = first_move_comment(&text);
    let summary = comment.strip_prefix("my note\n\n").expect("summary follows note").to_string();

    // Handwritten lines starting with the komi label immediately after the summary (no blank line)
    // must stay intact across reopen + re-save, and the summary is replaced once.
    for handwritten in [
        format!("{komi_label} 五子棋没有贴目，这手黑好"),
        format!("{komi_label} 7.5 这行也是手写笔记"),
        format!("{komi_label}这边白棋不错"),
    ] {
        let with_note = text.replace(&summary, &format!("{summary}\n{handwritten}"));
        assert_ne!(with_note, text);
        let dir2 = tempfile::tempdir().unwrap();
        let mut reopened = workbench(dir2.path(), &World::new(GOM2026_RULES));
        open(&mut reopened, &with_note);
        let resaved = first_move_comment(&reopened.begin_save("resaved.sgf", "interop:test").text);
        assert_eq!(resaved, format!("{comment}\n{handwritten}"), "handwritten line lost: {handwritten}");
    }

    // Historical numeric komi lines (with or without PDA/WRN params) are still replaced once.
    for legacy_tail in [
        format!("{komi_label} 7.5"),
        format!("{komi_label} -6.5"),
        format!("{komi_label} 7.5 {pda_label}1.5 {wrn_label}0.04"),
    ] {
        let earlier = text.replace(&summary, &format!("{summary}\n{legacy_tail}"));
        assert_ne!(earlier, text);
        let dir2 = tempfile::tempdir().unwrap();
        let mut reopened = workbench(dir2.path(), &World::new(GOM2026_RULES));
        open(&mut reopened, &earlier);
        let resaved = first_move_comment(&reopened.begin_save("legacy.sgf", "interop:test").text);
        assert_eq!(resaved, comment, "legacy komi line must be replaced once: {legacy_tail}");
    }
}

/// A4: Starting or switching to an engine with a different 新局贴目 on an empty Gomoku record must
/// not pollute the session komi, the `komi` sent to a Go engine, or the `KM` saved for a later Go
/// record that has no `KM`.
#[test]
fn empty_gomoku_engine_start_and_switch_do_not_pollute_later_go_record_komi() {
    use lizzie_core::engine::profile::EngineKomi;

    let check = |prestart_gomoku: bool, gomoku_komi: f64| {
        let dir = tempfile::tempdir().unwrap();
        let world = World::new(GOM2026_RULES);
        let mut wb = workbench(dir.path(), &world);
        // Keep engines running across switches when testing switch-to-running.
        let mut analysis = wb.config().engine.analysis.clone();
        analysis.fast_engine_change = true;
        wb.set_analysis_settings(analysis).unwrap();

        let gomoku = EngineProfile {
            id: "gomo".into(),
            name: "KataGomo".into(),
            command: "/opt/katagomo gtp".into(),
            width: 15,
            height: 15,
            komi: EngineKomi::Fixed(gomoku_komi),
            is_default: true,
            category: Some(CategoryChoice {
                category: EngineCategory::Gomoku,
                source: CategorySource::User,
            }),
            ..EngineProfile::default()
        };
        let go = EngineProfile {
            id: "go".into(),
            name: "KataGo".into(),
            command: "/opt/katago gtp".into(),
            width: 19,
            height: 19,
            komi: EngineKomi::FollowRules,
            is_default: true,
            category: Some(CategoryChoice {
                category: EngineCategory::Go,
                source: CategorySource::User,
            }),
            ..EngineProfile::default()
        };
        let go2 = EngineProfile {
            id: "go2".into(),
            name: "KataGo 2".into(),
            command: "/opt/katago2 gtp".into(),
            width: 19,
            height: 19,
            komi: EngineKomi::Fixed(6.5),
            is_default: false,
            category: Some(CategoryChoice {
                category: EngineCategory::Go,
                source: CategorySource::User,
            }),
            ..EngineProfile::default()
        };
        wb.save_engine_settings(vec![go, go2, gomoku], EngineStartup::Empty).unwrap();
        let idx = |wb: &Workbench, id: &str| wb.config().engine.engines.iter().position(|e| e.id == id).unwrap() as u32;
        let go_idx = idx(&wb, "go");
        let go2_idx = idx(&wb, "go2");
        let gomo_idx = idx(&wb, "gomo");

        // Session starts at default Go komi 7.5.
        assert_eq!(wb.view(false).komi, 7.5);

        if prestart_gomoku {
            // Start Gomoku engine first, then switch back to Go and restore session komi 7.5 so the
            // Gomoku engine is already running when we switch to it on the empty Gomoku board.
            new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
            wb.switch_engine(gomo_idx).unwrap();
            let g_id = world.engine("/opt/katagomo");
            serve(&mut wb, &world, g_id);
            new_record(&mut wb, GameType::Go, GomokuRule::Freestyle);
            wb.switch_engine(go_idx).unwrap();
            let go_id = world.engine("/opt/katago");
            serve(&mut wb, &world, go_id);
            assert_eq!(wb.view(false).komi, 7.5);
        }

        // Now create an empty Gomoku record and start/switch to the Gomoku engine whose entry has
        // Fixed(gomoku_komi) != 7.5, and also clear the Gomoku board while that engine is in front.
        new_record(&mut wb, GameType::Gomoku, GomokuRule::Freestyle);
        assert_eq!(wb.view(false).komi, 7.5);
        wb.switch_engine(gomo_idx).unwrap();
        let g_id = world.engine("/opt/katagomo");
        serve(&mut wb, &world, g_id);
        wb.edit(EditCommand::ClearBoard).unwrap();
        serve(&mut wb, &world, g_id);

        // Open a Go record WITHOUT KM (non-empty, so a freshly started Go engine uses the record's
        // adopted session komi rather than its own new-game komi).
        open(&mut wb, "(;SZ[19];B[pd];W[dd])");
        assert_eq!(
            wb.view(false).komi,
            7.5,
            "prestart={prestart_gomoku}: session komi polluted by empty Gomoku engine"
        );
        let saved = wb.begin_save("go-no-km.sgf", "interop:test").text;
        assert!(
            saved.contains("KM[7.5]"),
            "prestart={prestart_gomoku}: saved Go SGF has wrong KM: {saved}"
        );
        // Start a fresh Go engine on this non-empty Go record and check the `komi` GTP command sent.
        wb.switch_engine(go2_idx).unwrap();
        let go2_id = world.engine("/opt/katago2");
        let sent = serve(&mut wb, &world, go2_id);
        let last_komi = world
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.0 == go2_id)
            .unwrap()
            .1
            .log
            .iter()
            .rev()
            .find(|l| l.starts_with("komi "))
            .cloned();
        assert_eq!(
            last_komi.as_deref(),
            Some("komi 7.5"),
            "prestart={prestart_gomoku}: Go engine received wrong komi (sent={sent:?})"
        );
    };

    check(false, 0.0);
    check(true, 5.5);
}

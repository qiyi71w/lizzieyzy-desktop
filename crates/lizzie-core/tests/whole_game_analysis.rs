//! WholeGameAnalysisSession's public behavior with controlled analysis/GTP processes.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use lizzie_core::api::{CommandResult, EditCommand, FlashOutcome, FlashTarget, OpenSource, WholeGameState as State};
use lizzie_core::browse::Navigation;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::sgf;
use lizzie_core::record::{DocumentEdit, GomokuRule, RecordFormat};
use lizzie_core::settings::{AnalysisEngineSettings, Storage, WholeGameSettings};
use lizzie_core::workbench::{OpenOrigin, Workbench};
use serde_json::{json, Value};

#[derive(Default)]
struct Process { id: InstanceId, args: Vec<String>, sent: Vec<String>, ended: bool, broken: bool }
#[derive(Clone, Default)]
struct World(Arc<Mutex<Vec<Process>>>);
impl World {
    fn take(&self, id: InstanceId) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().iter_mut().find(|p| p.id == id).unwrap().sent)
    }
    fn worker(&self) -> InstanceId {
        self.0.lock().unwrap().iter().rev().find(|p| p.args.first().is_some_and(|a| a == "analysis")).unwrap().id
    }
    fn ended(&self, id: InstanceId) -> bool { self.0.lock().unwrap().iter().find(|p| p.id == id).unwrap().ended }
    fn queries(&self, id: InstanceId) -> Vec<Value> { self.take(id).into_iter().map(|s| serde_json::from_str(&s).unwrap()).collect() }
}
struct Io(World, InstanceId);
impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut world = self.0.0.lock().unwrap();
        let p = world.iter_mut().find(|p| p.id == self.1).unwrap();
        if p.broken { return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed")); }
        p.sent.push(line.into()); Ok(())
    }
    fn terminate(self: Box<Self>) { self.0.0.lock().unwrap().iter_mut().find(|p| p.id == self.1).unwrap().ended = true; }
}
struct Launch(World);
impl Launcher for Launch {
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        if spec.program == "missing-katago" { return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "missing")); }
        self.0.0.lock().unwrap().push(Process { id, args: spec.args.clone(), ..Process::default() });
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}
const RECORD: &str = "(;SZ[19];B[pd];W[dd];B[pp];W[dp])";
const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\nstop";
const RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
fn make(path: &std::path::Path, world: &World) -> Workbench {
    let mut wb = Workbench::new(Storage::in_dirs(&path.join("config"), &path.join("data")), None, Box::new(Launch(world.clone())), vec![]);
    wb.set_auto_quick_analyze(false).unwrap();
    wb.save_analysis_engine_settings(AnalysisEngineSettings { command: "katago analysis -config /a.cfg".into(), command_customized: true, ..AnalysisEngineSettings::default() }, "", true).unwrap().unwrap();
    wb
}
fn open(wb: &mut Workbench, text: &str) {
    let ticket = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(ticket, Ok((RecordFormat::Sgf, sgf::read(text).unwrap()))));
}
fn output(wb: &mut Workbench, id: InstanceId, text: &str) { wb.engine_input(id, EngineInput::Stdout(text.into())); }
fn answer(wb: &mut Workbench, worker: InstanceId, q: &Value) {
    let visits = q["maxVisits"].as_u64().unwrap();
    let mut value = json!({"id":q["id"], "moveInfos":[{"move":"K10", "visits":visits, "winrate":0.5, "scoreLead":1.0, "order":0,"pv":["K10"]}], "rootInfo":{"visits":visits,"winrate":0.5,"scoreLead":1.0}});
    if q["includeOwnership"] == true { value["ownership"] = json!(vec![0.2;361]); }
    output(wb, worker, &value.to_string());
}
fn finish(wb: &mut Workbench, world: &World, worker: InstanceId) {
    loop {
        let qs = world.queries(worker); if qs.is_empty() { return; }
        for q in qs { answer(wb, worker, &q); }
    }
}
fn start(wb: &mut Workbench) { assert_eq!(wb.start_whole_game_analysis(1000).unwrap(), Ok(true)); }
fn serve(wb: &mut Workbench, world: &World, engine: InstanceId, visits: u64) -> Vec<String> {
    let mut result = vec![];
    loop {
        let pending = world.take(engine); if pending.is_empty() { return result; }
        for line in pending { result.push(reply(wb, engine, &line, visits)); }
    }
}
/// Answers one GTP command of the foreground engine; returns the command without its id.
fn reply(wb: &mut Workbench, engine: InstanceId, line: &str, visits: u64) -> String {
    output(wb, engine, "");
    let (id, cmd) = line.split_once(' ').unwrap();
    let text = match cmd.split(' ').next().unwrap() {
        "name" => "KataGo", "version" => "1.18.2", "list_commands" => KATA, "kata-get-rules" => RULES, _ => "",
    };
    if cmd.starts_with("kata-analyze") {
        // KataGo's response stays open until stop. A blank here would end/refuse the
        // stream, and any subsequent info would be unattributable to this request.
        output(wb, engine, &format!("={id}"));
        if visits > 0 {
            output(wb, engine, &format!("info move K10 visits {visits} winrate 0.5 scoreLead 0.5 prior 0.2 order 0 pv K10 rootInfo visits {visits} winrate 0.4 scoreLead -0.5"));
        }
    } else {
        output(wb, engine, &format!("={id} {text}")); output(wb, engine, "");
    }
    cmd.to_string()
}
fn foreground(wb: &mut Workbench, world: &World) -> InstanceId {
    wb.save_engine_settings(vec![EngineProfile { name:"KataGo".into(), command:"/opt/katago gtp".into(), ..EngineProfile::default() }], EngineStartup::Default).unwrap();
    wb.start_engines(); let id = world.0.lock().unwrap().last().unwrap().id; serve(wb, world, id, 0); id
}
fn borrow(wb: &mut Workbench) {
    let mut s = wb.config().analysis_engine.clone(); s.reuse_current_engine = true;
    wb.save_analysis_engine_settings(s, "", true).unwrap().unwrap();
}
fn foreground_searches(commands: &[String]) -> bool { commands.iter().any(|s| s.starts_with("kata-analyze") && !s.contains("maxmoves")) }

#[test]
fn import_reserves_the_whole_game_launch_source_not_an_unused_command_or_later_foreground() {
    use lizzie_core::api::{EngineScope, JavaEngineChoice};
    use lizzie_core::java_import::{read_engines, JavaSource};
    for borrowed in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
        let mut wb = Workbench::new(storage, None, Box::new(Launch(world.clone())), vec![]);
        wb.set_auto_quick_analyze(false).unwrap();
        let profile = |id: &str| EngineProfile {
            id: id.into(), name: id.into(),
            command: format!("/opt/katago-{id} gtp -config {}", dir.path().join("gtp.cfg").display()),
            ..Default::default()
        };
        wb.save_engine_settings(vec![profile("A"), profile("B")], EngineStartup::Default).unwrap();
        let id = if borrowed { "B" } else { "A" };
        if borrowed {
            let mut settings = wb.config().analysis_engine.clone();
            settings.command = wb.generate_analysis_command(Some(id)).unwrap().command;
            settings.command_source = Some(id.into());
            wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
            borrow(&mut wb);
        }
        std::fs::write(dir.path().join("new"), "fixture").unwrap();
        std::fs::write(dir.path().join("config.txt"), json!({"leelaz":{"engine-settings-list":[
            {"name":id,"command":"./new"}, {"name":"Another","command":"./new different"}
        ]}}).to_string()).unwrap();
        let read = || read_engines(&JavaSource::new(dir.path(), None)).unwrap();
        let idle = wb.preview_java_engines(read());
        assert!(!idle.rows[0].conflicts[0].occupied);
        wb.start_engines();
        let a = world.0.lock().unwrap().last().unwrap().id;
        serve(&mut wb, &world, a, 0);
        open(&mut wb, RECORD);
        serve(&mut wb, &world, a, 0);
        start(&mut wb);
        let choice = [JavaEngineChoice { index: 0, replace_id: Some(id.into()) }];
        if borrowed {
            assert!(serve(&mut wb, &world, a, 0).iter().any(|c| c.contains("maxmoves")));
            let p = wb.preview_java_engines(read());
            assert!(!p.rows[0].conflicts[0].occupied);
            wb.apply_java_engines(p.id, &choice, true, None, read()).unwrap().unwrap();
            assert!(!world.ended(a));
            continue;
        }
        let worker = world.worker();
        assert!(wb.switch_engine(1).unwrap());
        let b = world.0.lock().unwrap().last().unwrap().id;
        serve(&mut wb, &world, b, 0);
        wb.shutdown_engines(EngineScope::Others);
        assert!(world.ended(a) && !world.ended(worker));
        assert_eq!(wb.apply_java_engines(idle.id, &choice, true, None, read()).unwrap(), Err("product.jei_busy"));
        let p = wb.preview_java_engines(read());
        assert!(p.rows[0].conflicts[0].occupied);
        let add = [JavaEngineChoice { index: 1, replace_id: None }];
        wb.apply_java_engines(p.id, &add, false, None, read()).unwrap().unwrap();
        assert!(!world.ended(worker));
        assert!(wb.stop_whole_game_analysis());
        let p = wb.preview_java_engines(read());
        assert!(!p.rows[0].conflicts[0].occupied);
        wb.apply_java_engines(p.id, &choice, true, None, read()).unwrap().unwrap();
        assert!(world.ended(worker) && !world.ended(b));
    }
}

#[test]
fn baseline_then_deep_use_exact_visits_progress_and_clean_result_storage() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb, RECORD); let revision = wb.document().revision; start(&mut wb);
    let worker = world.worker(); let qs = world.queries(worker); assert_eq!(qs.len(), 5, "the root and four moves");
    assert!(qs[0]["moves"].as_array().unwrap().is_empty(), "the root position is planned first");
    assert!(qs.iter().all(|q| q["maxVisits"] == 32));
    answer(&mut wb, worker, &qs[0]); assert_eq!(wb.view(false).whole_game.percent, 4);
    for q in &qs[1..] { answer(&mut wb, worker, q); }
    let deep = world.queries(worker); assert_eq!(deep.len(), 5); assert!(deep.iter().all(|q| q["maxVisits"] == 1000));
    let v = wb.view(false).whole_game; assert_eq!((v.state,v.percent,v.completed),(State::Deep,20,0));
    answer(&mut wb, worker, &deep[0]); assert_eq!(wb.view(false).whole_game.percent,36);
    for q in &deep[1..] { answer(&mut wb, worker, q); }
    let v = wb.view(false); assert_eq!((v.whole_game.state,v.whole_game.percent),(State::Complete,100));
    assert_eq!(wb.document().revision,revision); assert!(!wb.document().unsaved()); assert!(world.ended(worker));
    wb.navigate(Navigation::Last); let v = wb.view(false); assert!(v.whole_game.show_results);
    assert_eq!(v.analysis.unwrap().engine,"整盘精析");
}
/// 规则面板 确定 while 整盘分析 runs is refused with its message: nothing is saved, the foreground
/// KataGo is told nothing.
#[test]
fn the_rules_panel_is_refused_during_whole_game_analysis() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb, &world);
    open(&mut wb, RECORD); serve(&mut wb, &world, fg, 0); start(&mut wb); serve(&mut wb, &world, fg, 0);
    assert_eq!(
        wb.set_kata_rules(RULES, 7.0, None, true).unwrap(),
        lizzie_core::api::CommandResult::Refused { message_key: "WholeGameAnalysis.conflict.analysis".into() }
    );
    assert!(world.take(fg).is_empty(), "the engine was told something");
    assert!(!wb.config().engine.auto_load_kata_rules);
    assert_eq!(wb.view(false).komi, 7.5);
}
#[test]
fn only_real_main_trunk_actions_are_planned_and_browsing_is_free() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,"(;SZ[19];B[pd];W[];DD[true](;B[pp])(;B[dp]))"); start(&mut wb);
    // DD attaches a dummy first child to W; the B continuations are later siblings. The main
    // trunk ends at that placeholder, so only the root, B[pd] and the real W pass are requested.
    let worker = world.worker(); let qs = world.queries(worker); assert_eq!(qs.len(),3);
    assert_eq!(qs[2]["moves"].as_array().unwrap().last().unwrap()[1], "pass");
    wb.navigate(Navigation::Last); assert_ne!(wb.cursor(),0); assert_eq!(wb.view(false).whole_game.state,State::Baseline);
    for q in qs { answer(&mut wb,worker,&q); } finish(&mut wb,&world,worker);
    assert_eq!(wb.view(false).whole_game.state,State::Complete);
    open(&mut wb,"(;SZ[19];B[pd];W[](;B[pp])(;DD[true])(;B[dp]))"); start(&mut wb);
    let worker = world.worker(); let qs = world.queries(worker); assert_eq!(qs.len(),4);
    assert!(qs.iter().all(|q| q["moves"].as_array().unwrap().last().is_none_or(|m| m[1] != "D4")));
    for q in qs { answer(&mut wb,worker,&q); } finish(&mut wb,&world,worker);
    assert_eq!(wb.view(false).whole_game.state,State::Complete);
}
#[test]
fn deeper_results_are_reused_even_when_always_override_is_on() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); assert_eq!(wb.start_whole_game_analysis(3000).unwrap(),Ok(true));
    let worker = world.worker(); finish(&mut wb,&world,worker);
    let mut settings = wb.config().analysis_engine.clone(); settings.always_override = true;
    wb.save_analysis_engine_settings(settings,"",true).unwrap().unwrap(); start(&mut wb);
    assert_eq!(wb.view(false).whole_game.state,State::Complete);
    wb.navigate(Navigation::Last); assert_eq!(wb.view(false).analysis.unwrap().visits,3000);
}
#[test]
fn pause_returns_process_resume_replans_only_missing_and_stop_keeps_answers() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb); let first = world.worker(); let qs = world.queries(first);
    answer(&mut wb,first,&qs[0]); assert!(wb.pause_whole_game_analysis()); assert!(world.ended(first));
    assert_eq!(wb.view(false).whole_game.state,State::Paused); assert!(wb.resume_whole_game_analysis());
    let worker = world.worker(); assert_ne!(worker,first); let qs = world.queries(worker); assert_eq!(qs.len(),4);
    assert!(qs.iter().all(|q| !q["moves"].as_array().unwrap().is_empty()), "the answered root is not asked again");
    assert!(wb.stop_whole_game_analysis()); assert!(world.ended(worker));
    let v = wb.view(false);
    assert_eq!(v.whole_game.state,State::Cancelled); assert_eq!(v.analysis.unwrap().visits,32);
    // Late callbacks from the closed process are not written.
    answer(&mut wb,worker,&qs[0]); wb.navigate(Navigation::Forward(1)); assert!(wb.view(false).analysis.is_none());
}
#[test]
fn a_main_line_edit_fails_but_comments_and_branches_do_not() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb);
    wb.edit_document(DocumentEdit::SetComment {node:1,comment:"still same positions".into()}).unwrap();
    wb.engine_tick(Instant::now()+Duration::from_secs(1)); assert_eq!(wb.view(false).whole_game.state,State::Baseline);
    wb.navigate(Navigation::Last); wb.edit(EditCommand::Pass).unwrap();
    wb.engine_tick(Instant::now()+Duration::from_secs(2));
    let v = wb.view(false).whole_game; assert_eq!(v.state,State::Failed); assert_eq!(v.detail_key,"WholeGameAnalysis.error.gameChanged");
}
#[test]
fn komi_edits_are_refused_and_external_komi_changes_trip_the_guard() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb);
    assert!(wb.set_komi(6.5).unwrap_err().message.contains("WholeGameAnalysis.conflict.analysis"));
    assert!(matches!(wb.edit(EditCommand::SetGameInfo {black:"a".into(),white:"b".into(),komi:Some(6.5)}).unwrap(),lizzie_core::api::CommandResult::Refused {..}));
    wb.edit_document(DocumentEdit::SetKomi {komi:6.5}).unwrap();
    wb.engine_tick(Instant::now()+Duration::from_secs(1));
    assert_eq!(wb.view(false).whole_game.detail_key,"WholeGameAnalysis.error.gameChanged");
}
#[test]
fn replacement_fails_the_session_and_deactivates_result_display() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb); let worker = world.worker(); let qs = world.queries(worker); answer(&mut wb,worker,&qs[0]);
    open(&mut wb,"(;SZ[9];B[aa])"); let v = wb.view(false).whole_game;
    assert_eq!(v.state,State::Failed); assert_eq!(v.detail_key,"WholeGameAnalysis.error.gameChanged"); assert!(!v.show_results); assert!(world.ended(worker));
}
#[test]
fn pause_does_not_hide_game_changes_on_resume() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb); wb.pause_whole_game_analysis();
    wb.navigate(Navigation::Last); wb.edit(EditCommand::Pass).unwrap(); assert!(wb.resume_whole_game_analysis());
    assert_eq!(wb.view(false).whole_game.detail_key,"WholeGameAnalysis.error.gameChanged");
}
#[test]
fn request_errors_retry_only_missing_nodes_three_times_then_fail() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb); let worker = world.worker();
    let first = world.queries(worker); answer(&mut wb,worker,&first[0]);
    for q in &first[1..] { output(&mut wb,worker,&json!({"id":q["id"],"error":"rejected"}).to_string()); }
    for _ in 0..2 { let qs = world.queries(worker); assert_eq!(qs.len(),4); for q in qs { output(&mut wb,worker,&json!({"id":q["id"],"error":"rejected"}).to_string()); } }
    assert_eq!(wb.view(false).whole_game.detail_key,"WholeGameAnalysis.error.request"); assert!(world.ended(worker));
}
#[test]
fn a_fully_answered_pass_ends_the_engine_game_marks_and_a_failed_one_does_not() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb, &RECORD.replacen("(;", "(;DZ[KB]", 1)); start(&mut wb); let worker = world.worker();
    assert!(wb.inspect().pk_board.is_some());
    // An error line fails Java's request before setResult: the marks stay.
    let first = world.queries(worker); answer(&mut wb, worker, &first[0]);
    for q in &first[1..] { output(&mut wb, worker, &json!({"id":q["id"],"error":"rejected"}).to_string()); }
    assert!(wb.inspect().pk_board.is_some());
    // The retried pass gets every answer: AnalysisEngine.java:1222 clearPkBoardStat.
    let retry = world.queries(worker); assert_eq!(retry.len(), 4);
    for q in &retry { answer(&mut wb, worker, q); }
    assert_eq!(wb.inspect().pk_board, None);
}
#[test]
fn startup_failure_is_reported_without_losing_the_saved_visit_choice() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let mut settings = wb.config().analysis_engine.clone(); settings.command = "missing-katago analysis".into();
    wb.save_analysis_engine_settings(settings,"",true).unwrap().unwrap(); open(&mut wb,RECORD); start(&mut wb);
    assert_eq!(wb.view(false).whole_game.detail_key,"WholeGameAnalysis.error.engine"); assert_eq!(wb.config().whole_game.deep_visits,1000);
}
#[test]
fn flash_conflicts_and_empty_game_refusals_use_java_keys() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    assert_eq!(wb.start_whole_game_analysis(1000).unwrap(),Err("WholeGameAnalysis.noGame".into())); open(&mut wb,RECORD);
    wb.start_flash_analysis(FlashTarget::WholeGame).unwrap().unwrap();
    assert_eq!(wb.start_whole_game_analysis(1000).unwrap(),Err("WholeGameAnalysis.conflict.analysis".into()));
}
#[test]
fn borrowed_engine_searches_sequentially_and_is_returned_on_completion() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb,&world); borrow(&mut wb); open(&mut wb,RECORD); serve(&mut wb,&world,fg,0); start(&mut wb);
    assert!(world.0.lock().unwrap().iter().all(|p| p.args.first().is_none_or(|a| a != "analysis")));
    let commands = serve(&mut wb,&world,fg,1000);
    assert!(commands.iter().any(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")));
    assert_eq!(wb.view(false).whole_game.state,State::Complete); assert!(!world.ended(fg));
    assert!(foreground_searches(&commands),"foreground analysis resumes after handback");
}
#[test]
fn borrowed_completion_is_published_only_after_the_engine_is_confirmed_back() {
    for fail in [false, true] {
        let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
        let fg = foreground(&mut wb,&world); borrow(&mut wb); open(&mut wb,RECORD); serve(&mut wb,&world,fg,0); start(&mut wb);
        let mut states = vec![]; let mut handbacks = 0;
        loop {
            let pending = world.take(fg); if pending.is_empty() { break; }
            for line in pending {
                let v = wb.view(false).whole_game;
                // The final stop follows the last stored answer; the session still owns the engine.
                if line.ends_with(" stop") && v.deep_completed == v.total {
                    handbacks += 1;
                    assert!(matches!(v.state, State::Baseline | State::Deep) && v.percent == 99, "no success before the handback: {:?}", v.state);
                    assert!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap().is_err(), "still exclusive");
                    if fail {
                        let id = line.split_once(' ').unwrap().0;
                        output(&mut wb, fg, ""); output(&mut wb, fg, &format!("?{id} failed")); output(&mut wb, fg, "");
                        states.push(wb.view(false).whole_game.state);
                        continue;
                    }
                }
                reply(&mut wb, fg, &line, 1000);
                states.push(wb.view(false).whole_game.state);
            }
        }
        assert_eq!(handbacks, 1);
        let finals: Vec<_> = states.iter().filter(|s| matches!(s, State::Complete | State::Failed)).collect();
        assert_eq!(finals.first().copied(), Some(&if fail { State::Failed } else { State::Complete }));
        assert!(finals.iter().all(|&&s| s == *finals[0]), "the outcome is published once: {finals:?}");
    }
}
#[test]
fn switching_away_from_a_borrowed_engine_retires_the_run_without_holding_the_successor() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let profile = |name: &str, command: &str| EngineProfile { name: name.into(), command: command.into(), ..EngineProfile::default() };
    wb.save_engine_settings(vec![profile("A", "/opt/katago gtp"), profile("B", "/opt/katago-b gtp")], EngineStartup::Default).unwrap();
    wb.start_engines(); let a = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, a, 0);
    borrow(&mut wb); open(&mut wb, RECORD); serve(&mut wb, &world, a, 0); start(&mut wb);
    // The first borrowed search is sent and left unanswered.
    assert!(serve(&mut wb, &world, a, 0).iter().any(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")));
    let stored = wb.view(false).whole_game.baseline_completed;
    assert!(wb.switch_engine(1).unwrap());
    let v = wb.view(false).whole_game;
    assert_eq!((v.state, v.detail_key.as_str()), (State::Failed, "WholeGameAnalysis.error.request"));
    let b = world.0.lock().unwrap().last().unwrap().id; assert_ne!(a, b);
    assert!(foreground_searches(&serve(&mut wb, &world, b, 0)), "the successor is not held by the old handback");
    // A's late answer is neither adopted nor followed by another search of A.
    output(&mut wb, a, "info move K10 visits 1000 winrate 0.5 scoreLead 0.5 prior 0.2 order 0 pv K10 rootInfo visits 1000 winrate 0.4 scoreLead -0.5");
    let later = serve(&mut wb, &world, a, 1000);
    assert!(!later.iter().any(|c| c.contains("maxmoves")), "{later:?}");
    assert_eq!(wb.view(false).whole_game.baseline_completed, stored);
    assert_eq!(wb.view(false).whole_game.state, State::Failed);
}
/// Answers the borrowed searches and returns the final handback `stop`, unanswered.
fn run_to_handback(wb: &mut Workbench, world: &World, fg: InstanceId) -> String {
    loop {
        let pending = world.take(fg); assert!(!pending.is_empty(), "no handback");
        for line in pending {
            let v = wb.view(false).whole_game;
            if line.ends_with(" stop") && v.deep_completed == v.total { return line; }
            reply(wb, fg, &line, 1000);
        }
    }
}
#[test]
fn switching_during_the_final_handback_fails_the_run_and_frees_the_successor() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let profile = |name: &str, command: &str| EngineProfile { name: name.into(), command: command.into(), ..EngineProfile::default() };
    wb.save_engine_settings(vec![profile("A", "/opt/katago gtp"), profile("B", "/opt/katago-b gtp")], EngineStartup::Default).unwrap();
    wb.start_engines(); let a = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, a, 0);
    borrow(&mut wb); open(&mut wb, RECORD); serve(&mut wb, &world, a, 0); start(&mut wb);
    let held = run_to_handback(&mut wb, &world, a);
    assert!(wb.switch_engine(1).unwrap());
    let v = wb.view(false).whole_game;
    assert_eq!((v.state, v.detail_key.as_str(), v.deep_completed), (State::Failed, "WholeGameAnalysis.error.request", v.total));
    let b = world.0.lock().unwrap().last().unwrap().id;
    assert!(foreground_searches(&serve(&mut wb, &world, b, 0)), "the successor is not held by A's handback");
    // A finishes returning afterwards: the run stays failed.
    reply(&mut wb, a, &held, 0); serve(&mut wb, &world, a, 0);
    assert_eq!(wb.view(false).whole_game.state, State::Failed);
}
#[test]
fn a_handback_that_cannot_be_written_fails_the_run_and_keeps_its_answers() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb,&world); borrow(&mut wb); open(&mut wb,RECORD); serve(&mut wb,&world,fg,0); start(&mut wb);
    let mut states = vec![];
    'serve: loop {
        let pending = world.take(fg); if pending.is_empty() { break; }
        for line in pending {
            let v = wb.view(false).whole_game;
            // Answering the last search's stop delivers its result; the final stop then fails to write.
            if line.ends_with(" stop") && v.deep_completed + 1 == v.total {
                world.0.lock().unwrap().iter_mut().find(|p| p.id == fg).unwrap().broken = true;
                reply(&mut wb, fg, &line, 1000);
                states.push(wb.view(false).whole_game.state);
                break 'serve;
            }
            reply(&mut wb, fg, &line, 1000);
            states.push(wb.view(false).whole_game.state);
        }
    }
    let v = wb.view(false).whole_game;
    assert!(!states.contains(&State::Complete), "{states:?}");
    assert_eq!((v.state, v.deep_completed), (State::Failed, v.total));
}
#[test]
fn borrowed_engine_pause_returns_before_resume_and_stop_returns_it_again() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb,&world); borrow(&mut wb); open(&mut wb,RECORD); serve(&mut wb,&world,fg,0); start(&mut wb);
    serve(&mut wb,&world,fg,0); wb.pause_whole_game_analysis(); serve(&mut wb,&world,fg,0);
    assert_eq!(wb.view(false).whole_game.state,State::Paused); assert!(wb.resume_whole_game_analysis());
    serve(&mut wb,&world,fg,0); assert!(wb.stop_whole_game_analysis()); serve(&mut wb,&world,fg,0);
    assert_eq!(wb.view(false).whole_game.state,State::Cancelled); assert!(!world.ended(fg));
}
#[test]
fn foreground_is_suspended_and_only_user_pause_prevents_resumption() {
    for paused in [false,true] {
        let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
        let fg = foreground(&mut wb,&world); open(&mut wb,RECORD); serve(&mut wb,&world,fg,0); start(&mut wb);
        let commands = serve(&mut wb,&world,fg,0); assert!(!foreground_searches(&commands));
        if paused {
            wb.toggle_analysis().unwrap(); // the first Space resumes the temporarily stopped engine
            serve(&mut wb,&world,fg,0);
            wb.toggle_analysis().unwrap(); // the second is the user's actual pause
        }
        wb.stop_whole_game_analysis(); let commands = serve(&mut wb,&world,fg,0);
        assert_eq!(foreground_searches(&commands),!paused); assert_eq!(wb.view(false).engine.paused,paused);
    }
}
#[test]
fn visit_settings_persist_and_invalid_stored_values_fall_back() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); wb.start_whole_game_analysis(3000).unwrap().unwrap(); wb.stop_whole_game_analysis();
    let reopened = Workbench::new(wb.storage().clone(),None,Box::new(Launch(world)),vec![]);
    assert_eq!(reopened.config().whole_game.deep_visits,3000);
    for n in [-1,0,499,1_000_001] { assert_eq!(WholeGameSettings::from_stored(n).deep_visits,1000); }
    assert_eq!(serde_json::from_value::<WholeGameSettings>(json!({"deepVisits":-7})).unwrap().deep_visits,1000);
}
#[test]
fn quick_analysis_is_taken_over_without_a_conflict() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb,&world); wb.set_auto_quick_analyze(true).unwrap(); open(&mut wb,RECORD);
    serve(&mut wb,&world,fg,0); wb.engine_tick(Instant::now()+Duration::from_secs(5));
    start(&mut wb); assert_eq!(wb.view(false).whole_game.state,State::Baseline);
    let worker = world.worker(); finish(&mut wb,&world,worker); assert_eq!(wb.view(false).whole_game.state,State::Complete);
}

#[test]
fn ownership_is_requested_only_in_deep_and_refills_without_replacing_deeper_results() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb, RECORD); wb.start_whole_game_analysis(3000).unwrap().unwrap();
    let worker = world.worker(); finish(&mut wb, &world, worker);
    wb.set_kata_estimate(lizzie_core::api::KataEstimateMode::Main).unwrap(); start(&mut wb);
    let worker = world.worker(); let qs = world.queries(worker);
    assert_eq!(qs.len(),5); assert!(qs.iter().all(|q| q["maxVisits"] == 1000 && q["includeOwnership"] == true));
    for q in qs { answer(&mut wb,worker,&q); }
    wb.navigate(Navigation::Last); let v = wb.view(false);
    assert_eq!(v.whole_game.state,State::Complete); assert_eq!(v.analysis.unwrap().visits,3000);
    assert!(v.kata_estimate.ownership.is_some());
}

#[test]
fn worker_exit_fails_request_and_does_not_discard_completed_nodes() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); start(&mut wb); let worker = world.worker(); let qs = world.queries(worker);
    answer(&mut wb,worker,&qs[0]); wb.engine_input(worker,EngineInput::Exited(Some(1)));
    assert_eq!(wb.view(false).whole_game.detail_key,"WholeGameAnalysis.error.request");
    assert_eq!(wb.view(false).analysis.unwrap().visits,32, "the answered root keeps its result");
}

#[test]
fn stored_benchmark_estimates_only_missing_work_and_result_overrides_do_not_mutate_settings() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    open(&mut wb,RECORD); assert_eq!(wb.estimate_whole_game_analysis(1000),None);
    wb.save_engine_settings(vec![EngineProfile { name:"KataGo".into(), command:"/opt/katago gtp".into(),
        thread_policy: Some(lizzie_core::engine::tuning::ThreadPolicy { threads:4, visits_per_second:1000.0,
            ..Default::default() }), ..Default::default() }],EngineStartup::Default).unwrap();
    assert_eq!(wb.estimate_whole_game_analysis(1000),Some(5160));
    let mut d = wb.config().display.clone(); d.move_numbers = -1; d.move_rank = -1;
    d.suggestion_winrate = false; d.suggestion_playouts = false; d.suggestion_variations = false;
    wb.set_display_settings(d.clone()).unwrap(); start(&mut wb);
    let worker = world.worker(); finish(&mut wb,&world,worker); wb.navigate(Navigation::Last);
    let v = wb.view(false); assert!(v.whole_game.show_results); assert!(v.board.ranks_after_numbers);
    assert!(!v.board.move_numbers.is_empty()); assert!(!v.board.ranks.is_empty());
    assert_eq!(wb.config().display,d); assert_eq!(wb.estimate_whole_game_analysis(1000),Some(1));
}

#[test]
fn percent_caps_at_99_until_all_callbacks_finish_even_if_foreground_fills_last_position() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let fg = foreground(&mut wb,&world); open(&mut wb,RECORD); wb.navigate(Navigation::Last); serve(&mut wb,&world,fg,0);
    start(&mut wb); let worker = world.worker();
    for q in world.queries(worker) { answer(&mut wb,worker,&q); }
    let deep = world.queries(worker); assert_eq!(deep.len(),5);
    wb.toggle_analysis().unwrap();
    assert!(foreground_searches(&serve(&mut wb,&world,fg,1000)));
    for q in deep.iter().filter(|q| q["moves"].as_array().unwrap().len() != 4) { answer(&mut wb,worker,q); }
    let v = wb.view(false).whole_game; assert_eq!((v.state,v.percent),(State::Deep,99));
    let last = deep.iter().find(|q| q["moves"].as_array().unwrap().len() == 4).unwrap(); answer(&mut wb,worker,last);
    assert_eq!(wb.view(false).whole_game.percent,100);
}

#[test]
fn whole_game_command_uses_java_throughput_profile_and_preserves_explicit_overrides() {
    use lizzie_core::engine::{analysis_command, gtp, tuning};
    let command = analysis_command::whole_game("katago analysis -model m.bin.gz -config a.cfg",15,16);
    let spec = gtp::prepare_launch(&command,&[]).unwrap(); let overrides = tuning::overrides(&spec.args);
    assert_eq!(overrides["numanalysisthreads"],"8"); assert_eq!(overrides["numsearchthreadsperanalysisthread"],"2");
    assert_eq!(overrides["numsearchthreads"],""); assert_eq!(overrides["analysispvlen"],"15");
    let command = analysis_command::whole_game("katago analysis -override-config numAnalysisThreads=3,numSearchThreadsPerAnalysisThread=4,analysisPVLen=9",15,16);
    let spec = gtp::prepare_launch(&command,&[]).unwrap(); let overrides = tuning::overrides(&spec.args);
    assert_eq!(overrides["numanalysisthreads"],"3"); assert_eq!(overrides["numsearchthreadsperanalysisthread"],"4"); assert_eq!(overrides["analysispvlen"],"9");
}

fn info(visits: u64) -> String {
    format!("info move K10 visits {visits} winrate 0.5 scoreLead 0.5 prior 0.2 order 0 pv K10 rootInfo visits {visits} winrate 0.4 scoreLead -0.5")
}
/// The borrowed foreground engine runs 整盘深入分析 of [`RECORD`] with a 10 000-visit deep budget.
fn borrowed_deep(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let mut wb = make(dir, world);
    let fg = foreground(&mut wb, world); borrow(&mut wb); open(&mut wb, RECORD); serve(&mut wb, world, fg, 0);
    assert_eq!(wb.start_whole_game_analysis(10_000).unwrap(), Ok(true));
    (wb, fg)
}
/// Commands the engine was sent at `at`, put back afterwards so the run can still be served.
fn sent_at_tick(wb: &mut Workbench, world: &World, fg: InstanceId, at: Instant) -> Vec<String> {
    wb.engine_tick(at);
    let sent = world.take(fg);
    world.0.lock().unwrap().iter_mut().find(|p| p.id == fg).unwrap().sent.splice(0..0, sent.clone());
    sent
}
/// A report of the borrowed engine read at `at`.
fn output_at(wb: &mut Workbench, id: InstanceId, text: &str, at: Instant) {
    wb.engine_input_at(id, EngineInput::Stdout(text.into()), at);
}
fn stops(sent: &[String]) -> bool { sent.iter().any(|c| c.ends_with(" stop")) }
/// The borrowed deep search of the first position, running since before `t0`: `t0` is when its
/// first controlled report comes.
fn deep_search_running(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId, Instant) {
    let (mut wb, fg) = borrowed_deep(dir, world);
    serve(&mut wb, world, fg, 2_000);
    assert_eq!(wb.view(false).whole_game.state, State::Deep);
    (wb, fg, Instant::now())
}
/// A deep search is stalled 8 s after its last report (`REMOTE_GTP_ANALYZE_STALL_TIMEOUT_MILLIS`
/// counts idle time, `AnalysisEngine.java:1106-1114`): a report at the start of the window and
/// then silence is stopped at the first tick 8 s after that report.
#[test]
fn a_borrowed_deep_search_silent_after_an_early_report_is_stopped_8_seconds_after_it() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default();
    let (mut wb, fg, t0) = deep_search_running(dir.path(), &world);
    output_at(&mut wb, fg, &info(4_000), t0);
    let at_7 = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_millis(7_500));
    assert!(!stops(&at_7), "7.5 s after the last report: {at_7:?}");
    let at_9 = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_secs(9));
    assert!(stops(&at_9), "9 s after the last report: {at_9:?}");
}
/// A report late in the first window: ticks after that window ends (whatever their phase) wait
/// for 8 s of silence counted from the report, then the search is stopped. The `stop` itself has
/// its own 1.2 s answer deadline (`REMOTE_GTP_STOP_ACK_TIMEOUT_MILLIS`), which a report does not
/// extend; unanswered, the search fails and the next position is searched.
#[test]
fn a_borrowed_deep_search_reporting_late_in_its_window_is_stopped_8_seconds_after_that_report() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default();
    let (mut wb, fg, t0) = deep_search_running(dir.path(), &world);
    output_at(&mut wb, fg, &info(4_000), t0 + Duration::from_secs(6));
    for at in [9_000, 11_300, 13_900] {
        let sent = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_millis(at));
        assert!(!stops(&sent), "{at} ms, last report at 6 s: {sent:?}");
    }
    let at_14 = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_secs(14));
    assert!(stops(&at_14), "8 s after the last report: {at_14:?}");
    world.take(fg);
    output_at(&mut wb, fg, &info(5_000), t0 + Duration::from_millis(14_500));
    let before = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_millis(15_100));
    assert!(before.is_empty(), "the stop is still awaited 1.1 s after it was sent: {before:?}");
    let after = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_millis(15_300));
    assert!(after.iter().any(|c| c.starts_with("kata-analyze") || c.contains(" kata-analyze")), "unanswered for 1.2 s, the next position is searched: {after:?}");
}
/// Reports keep a deep search alive past its first 8 s, until it reaches its target.
#[test]
fn a_reporting_borrowed_deep_search_reaches_its_target_after_8_seconds() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default();
    let (mut wb, fg, t0) = deep_search_running(dir.path(), &world);
    for (s, visits) in [(3, 4_000), (5, 6_000), (7, 8_000)] { output_at(&mut wb, fg, &info(visits), t0 + Duration::from_secs(s)); }
    let at_9 = sent_at_tick(&mut wb, &world, fg, t0 + Duration::from_secs(9));
    assert!(!stops(&at_9), "{at_9:?}");
    output_at(&mut wb, fg, &info(10_000), t0 + Duration::from_secs(10));
    for _ in 0..20 { serve(&mut wb, &world, fg, 10_000); }
    assert_eq!(wb.view(false).whole_game.state, State::Complete);
    wb.navigate(Navigation::First);
    let mut visits = vec![];
    for _ in 0..5 { visits.push(wb.view(false).analysis.map(|a| a.visits)); wb.navigate(Navigation::Forward(1)); }
    assert_eq!(visits, [Some(10_000); 5]);
}
/// Every deep search reports every 6 s and needs 12 s for its target.
#[test]
fn a_consistently_slow_reporting_engine_completes_the_deep_phase() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default();
    let (mut wb, fg) = borrowed_deep(dir.path(), &world);
    for _ in 0..40 {
        serve(&mut wb, &world, fg, 3_000);
        if !matches!(wb.view(false).whole_game.state, State::Deep | State::Baseline | State::Preparing) { break; }
        let start = Instant::now();
        let at_6 = sent_at_tick(&mut wb, &world, fg, start + Duration::from_secs(6));
        output_at(&mut wb, fg, &info(6_000), start + Duration::from_secs(6));
        let at_12 = sent_at_tick(&mut wb, &world, fg, start + Duration::from_secs(12));
        assert!(!stops(&at_6) && !stops(&at_12), "a reporting search is stopped: {at_12:?}");
        output_at(&mut wb, fg, &info(10_000), start + Duration::from_secs(12));
    }
    assert_eq!(wb.view(false).whole_game.state, State::Complete);
}

const GOMOKU: &str = "(;GM[4]FF[4]RU[Gomoku Freestyle]SZ[15];B[hh];W[hi];B[ih];W[ii])";
fn katagomo() -> EngineProfile {
    let category = Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::User });
    EngineProfile { id: "gomo".into(), name: "KataGomo".into(), command: "/opt/katagomo gtp".into(), width: 15, height: 15, category, ..EngineProfile::default() }
}
/// Which nodes of the main line have a stored result, from the root.
fn analysed(wb: &mut Workbench) -> Vec<bool> {
    wb.navigate(Navigation::First);
    let mut seen = vec![wb.view(false).analysis.is_some()];
    while wb.navigate(Navigation::Forward(1)) { seen.push(wb.view(false).analysis.is_some()); }
    seen
}
/// The record as it would be saved.
fn saved_text(wb: &mut Workbench, dir: &std::path::Path) -> String {
    wb.begin_save(dir.join("saved.sgf").to_str().unwrap(), "test").text
}

/// 棋类不符 holds the foreground engine's own analysis, and 整盘精析 and 闪电分析 do not borrow it
/// either; with an engine of the record's 棋类 they borrow it as before.
#[test]
fn a_foreground_engine_of_another_category_is_not_borrowed_until_a_matching_one_runs() {
    let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
    let katago = EngineProfile { id: "go".into(), name: "KataGo".into(), command: "/opt/katago gtp".into(), ..EngineProfile::default() };
    wb.save_engine_settings(vec![katago, katagomo()], EngineStartup::Default).unwrap();
    wb.start_engines(); let fg = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, fg, 0);
    borrow(&mut wb); open(&mut wb, GOMOKU); serve(&mut wb, &world, fg, 0);
    assert!(wb.view(false).engine.mismatch.is_some());
    assert_eq!(wb.start_whole_game_analysis(1000).unwrap(), Err("product.categoryMismatchPaused".into()));
    assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Err("product.categoryMismatchPaused".into()));
    let sent = serve(&mut wb, &world, fg, 1000);
    assert!(!sent.iter().any(|c| c.starts_with("kata-analyze")), "{sent:?}");
    assert!(analysed(&mut wb).iter().all(|a| !a));
    // The record's own 棋类: borrowed and searched.
    assert!(wb.switch_engine(1).unwrap());
    let gomo = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, gomo, 0);
    assert_eq!(wb.view(false).engine.mismatch, None);
    start(&mut wb);
    let sent = serve(&mut wb, &world, gomo, 1000);
    assert!(sent.iter().any(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")), "{sent:?}");
    assert_eq!(wb.view(false).whole_game.state, State::Complete);
}

/// A borrowed search's answer that arrives after 和棋归属 changed was searched for the earlier one:
/// it is not kept (in the view nor in the saved record); results kept before the change stay and
/// searches made after it are kept.
#[test]
fn a_borrowed_answer_for_an_earlier_draw_bias_is_not_kept() {
    for flash in [false, true] {
        let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
        wb.save_engine_settings(vec![katagomo()], EngineStartup::Default).unwrap();
        wb.start_engines(); let fg = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, fg, 0);
        borrow(&mut wb); open(&mut wb, GOMOKU); serve(&mut wb, &world, fg, 0);
        if flash { assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true)); } else { start(&mut wb); }
        // Every command is answered up to the second finite search, which is left open.
        let (mut searches, mut held) = (0, None);
        while held.is_none() {
            let pending = world.take(fg); assert!(!pending.is_empty(), "the second search is asked for");
            for line in pending {
                if held.is_none() && line.contains("maxmoves") { searches += 1; if searches == 2 { held = Some(line); continue; } }
                if held.is_some() { world.0.lock().unwrap().iter_mut().find(|p| p.id == fg).unwrap().sent.push(line); continue; }
                reply(&mut wb, fg, &line, 1000);
            }
        }
        let before = analysed(&mut wb);
        assert_eq!(before.iter().filter(|a| **a).count(), 1, "the first answer is kept: {before:?}");
        let saved = saved_text(&mut wb, dir.path());
        assert!(wb.set_draw_bias(3));
        reply(&mut wb, fg, &held.unwrap(), 1000);
        // Its finishing `stop` hands the result over.
        for line in world.take(fg) { reply(&mut wb, fg, &line, 1000); }
        assert_eq!(analysed(&mut wb), before, "flash: {flash}");
        let stale = saved_text(&mut wb, dir.path());
        assert_eq!(stale, saved, "flash: {flash}");
        // Searches asked for after the change are kept.
        serve(&mut wb, &world, fg, 1000);
        assert!(analysed(&mut wb).iter().filter(|a| **a).count() > 1, "flash: {flash}");
        // Reopened, the record saved after the stale answer has only the earlier result.
        open(&mut wb, &stale);
        assert_eq!(analysed(&mut wb), before, "flash: {flash}");
    }
}

/// A rule that makes the borrowed engine 棋类不符 mid-run (a Gomoku engine, the record made Caro
/// between two of its searches): automatic quick analysis and 闪电分析 send no search from then
/// on and store nothing; the rule back, the engine is borrowed again. 整盘精析 holds the rules
/// while it runs.
#[test]
fn a_rule_change_that_mismatches_the_borrowed_engine_stops_its_searches() {
    for mode in ["quick", "flash", "whole"] {
        let dir = tempfile::tempdir().unwrap(); let world = World::default(); let mut wb = make(dir.path(), &world);
        wb.save_engine_settings(vec![katagomo()], EngineStartup::Default).unwrap();
        wb.start_engines(); let fg = world.0.lock().unwrap().last().unwrap().id; serve(&mut wb, &world, fg, 0);
        borrow(&mut wb);
        if mode == "quick" { wb.set_auto_quick_analyze(true).unwrap(); }
        open(&mut wb, GOMOKU);
        if mode != "quick" {
            serve(&mut wb, &world, fg, 0);
            if mode == "flash" { assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true)); } else { start(&mut wb); }
        }
        // Every command is answered up to the second finite search, which is left open.
        let (mut searches, mut held, mut idle) = (0, None, 0);
        while held.is_none() {
            let pending = world.take(fg);
            if pending.is_empty() {
                idle += 1; assert!(idle < 5, "{mode}: the second search is asked for");
                wb.engine_tick(Instant::now() + Duration::from_secs(5)); continue;
            }
            for line in pending {
                if held.is_none() && line.contains("maxmoves") { searches += 1; if searches == 2 { held = Some(line); continue; } }
                if held.is_some() { world.0.lock().unwrap().iter_mut().find(|p| p.id == fg).unwrap().sent.push(line); continue; }
                reply(&mut wb, fg, &line, 1000);
            }
        }
        let doc = wb.view(false).document.id;
        let rules = |rule| EditCommand::ApplyGomokuRules { document: doc, rule, draw_bias: 0 };
        let changed = wb.edit(rules(GomokuRule::Caro)).unwrap();
        if mode == "whole" {
            assert_eq!(changed, CommandResult::Refused { message_key: "WholeGameAnalysis.conflict.analysis".into() });
            continue;
        }
        assert!(wb.view(false).engine.mismatch.is_some(), "{mode}");
        reply(&mut wb, fg, &held.unwrap(), 1000);
        let mut sent = serve(&mut wb, &world, fg, 1000);
        for _ in 0..3 { wb.engine_tick(Instant::now() + Duration::from_secs(30)); sent.extend(serve(&mut wb, &world, fg, 1000)); }
        let v = wb.view(false);
        if mode == "flash" {
            // The run ends as 闪电分析 refuses to start on such an engine.
            assert!(v.flash.is_none(), "{:?}", v.flash);
            assert!(matches!(&v.flash_outcome, Some(FlashOutcome::Failed { message_key, .. }) if message_key == "product.categoryMismatchPaused"), "{:?}", v.flash_outcome);
        } else {
            assert!(v.quick.running, "automatic quick analysis waits: {:?}", v.quick);
        }
        assert!(!sent.iter().any(|c| c.contains("maxmoves")), "{mode}: {sent:?}");
        assert!(analysed(&mut wb).iter().all(|a| !a), "{mode}");
        // The rule back: the engine is borrowed again.
        wb.edit(rules(GomokuRule::Freestyle)).unwrap();
        assert_eq!(wb.view(false).engine.mismatch, None, "{mode}");
        let mut sent = serve(&mut wb, &world, fg, 1000);
        if mode == "flash" { assert_eq!(wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true)); } else { wb.navigate(Navigation::Forward(1)); }
        for _ in 0..3 { sent.extend(serve(&mut wb, &world, fg, 1000)); wb.engine_tick(Instant::now() + Duration::from_secs(30)); }
        assert!(sent.iter().any(|c| c.contains("maxmoves")), "{mode}: {sent:?}");
        assert!(analysed(&mut wb).iter().any(|a| *a), "{mode}");
    }
}

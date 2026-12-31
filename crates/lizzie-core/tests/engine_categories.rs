//! 引擎类别 through the public `Workbench` with controlled processes: each category has its own
//! 默认引擎, independent of the global startup choice. A record of another category than
//! the foreground engine pauses that engine's
//! analysis without being changed (in 双引擎模式 only the engine that does not match stops), and an
//! empty record follows a newly chosen engine of another category once that engine is ready.
//!
//! The scripted engines answer as KataGo and KataGomo do: `kata-get-rules` is KataGo's rules JSON
//! for the Go engine and Gom2026's (`basicrule` `RENJU`) for the Gomoku engine; Leela Zero has no
//! such command.

use std::sync::{Arc, Mutex};

use lizzie_core::api::{CategoryMismatchView, EditCommand, OpenSource, RecordFollowedView};
use lizzie_core::engine::dialect::{CategoryChoice, CategoryOrder, CategorySource, EngineCategory};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{EngineProfile, EngineSettings, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::record::{GameType, GomokuRule, Point, RecordFormat};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};

const KATAGO: &str = "/opt/katago";
const KATAGOMO: &str = "/opt/katagomo";
const KATAGO_RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
const GOM2026_RULES: &str = r#"{"basicrule":"RENJU","firstpasswin":false,"maxmoves":0,"vcnrule":"NOVC"}"#;
const COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nclear_board\nkomi\nplay\nundo\nkata-get-rules\nkata-set-rules\nlz-analyze\nkata-analyze\nstop";
const LEELA: &str = "/opt/leelaz";
const LEELA_COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nclear_board\nkomi\nplay\nundo\nlz-analyze\nstop";
const RENJU_GAME: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih])";

#[derive(Default)]
struct Proc {
    program: String,
    pending: Vec<String>,
    log: Vec<String>,
}

#[derive(Clone, Default)]
struct World(Arc<Mutex<Vec<(InstanceId, Proc)>>>);

impl World {
    fn take(&self, id: InstanceId) -> (String, Vec<String>) {
        let mut w = self.0.lock().unwrap();
        let p = &mut w.iter_mut().find(|p| p.0 == id).unwrap().1;
        (p.program.clone(), std::mem::take(&mut p.pending))
    }
    /// The latest process of `program`.
    fn engine(&self, program: &str) -> InstanceId {
        self.0.lock().unwrap().iter().rev().find(|p| p.1.program == program).map(|p| p.0).unwrap()
    }
    fn started(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|p| p.1.program.clone()).collect()
    }
    fn log(&self, id: InstanceId) -> Vec<String> {
        self.0.lock().unwrap().iter().find(|p| p.0 == id).map(|p| p.1.log.clone()).unwrap_or_default()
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
        self.0 .0.lock().unwrap().push((id, Proc { program: spec.program.clone(), ..Proc::default() }));
        Ok(Box::new(FakeIo(self.0.clone(), id)))
    }
}

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// Answers every outstanding command of `id` as KataGo or KataGomo (by its program); an analysis
/// request gets its header only.
fn serve(wb: &mut Workbench, world: &World, id: InstanceId) {
    serve_until(wb, world, id, |_| false);
}

fn serve_until(wb: &mut Workbench, world: &World, id: InstanceId, done: impl Fn(&Workbench) -> bool) {
    while !done(wb) {
        let (program, pending) = world.take(id);
        if pending.is_empty() {
            return;
        }
        for line in pending {
            // A blank line ends an analysis stream before the next answer.
            out(wb, id, "");
            let (n, cmd) = line.split_once(' ').unwrap();
            let reply = match cmd.split(' ').next().unwrap() {
                "name" if program == LEELA => "Leela Zero",
                "name" => "KataGo",
                "version" => "1.12.4",
                "list_commands" if program == LEELA => LEELA_COMMANDS,
                "list_commands" => COMMANDS,
                "kata-get-rules" if program == KATAGOMO => GOM2026_RULES,
                "kata-get-rules" => KATAGO_RULES,
                "kata-analyze" | "lz-analyze" => {
                    out(wb, id, &format!("={n}"));
                    continue;
                }
                _ => "",
            };
            out(wb, id, &format!("={n} {reply}"));
            out(wb, id, "");
        }
    }
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

fn workbench(dir: &std::path::Path, world: &World) -> Workbench {
    let mut wb = Workbench::new(storage(dir), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    wb
}

fn write_config(dir: &std::path::Path, json: &str) {
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/config.json"), json).unwrap();
}

fn katago() -> EngineProfile {
    EngineProfile { id: "go".into(), name: "KataGo".into(), command: format!("{KATAGO} gtp"), ..EngineProfile::default() }
}

/// A KataGomo entry not identified yet (at the default 19×19).
fn katagomo() -> EngineProfile {
    EngineProfile { id: "gomo".into(), name: "KataGomo".into(), command: format!("{KATAGOMO} gtp"), ..EngineProfile::default() }
}

fn gomoku(choice: CategorySource) -> Option<CategoryChoice> {
    Some(CategoryChoice { category: EngineCategory::Gomoku, source: choice })
}

fn open(wb: &mut Workbench, text: &str) {
    let t = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(t, formats::parse(RecordFormat::Sgf, text).map(|r| (RecordFormat::Sgf, r))));
}

/// Analysis requests (`kata-analyze B …` / `W …`), not KataGo's start-up 选点重点研究 probe.
fn analyses(log: &[String]) -> usize {
    log.iter().filter(|c| c.starts_with("kata-analyze B") || c.starts_with("kata-analyze W")).count()
}

/// The record's game, rule (for a Gomoku record), size and number of moves (as the acceptance
/// channel sees it: nothing told once is taken).
fn record(wb: &Workbench) -> (GameType, Option<GomokuRule>, u16, u16, usize) {
    let v = wb.inspect();
    let d = &v.document;
    let rule = (d.game_type == GameType::Gomoku).then_some(d.gomoku_rule);
    let moves = v.tree.map_or(0, |t| t.nodes.len().saturating_sub(1));
    (d.game_type, rule, d.size.width, d.size.height, moves)
}

#[test]
fn appending_java_entries_keeps_the_analysing_process_and_detected_category() {
    use lizzie_core::java_import::{read_engines, JavaSource};
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.save_engine_settings(vec![katago()], EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = world.engine(KATAGO);
    serve(&mut wb, &world, id);
    let before = wb.inspect();
    assert!(before.engine.analysing);
    let category = wb.config().engine.engines[0].category;
    assert_eq!(category.unwrap().source, CategorySource::Rules);
    let log = world.log(id);
    let java = dir.path().join("java");
    std::fs::create_dir(&java).unwrap();
    // Java's 15x15 and global no-capture choice do not identify a launcher's game type.
    std::fs::write(java.join("config.txt"), r#"{"ui":{"no-capture":true},"leelaz":{"engine-settings-list":[
        {"name":"Unidentified", "command":"./local gtp", "width":15, "height":15, "isDefault":true}
    ]}}"#).unwrap();
    std::fs::write(java.join("local"), "offline").unwrap();
    let source = JavaSource::new(&java, None);
    let preview = wb.preview_java_engines(read_engines(&source).unwrap());
    let choice = lizzie_core::api::JavaEngineChoice { index: 0, replace_id: None };
    wb.apply_java_engines(preview.id, &[choice], false, None, read_engines(&source).unwrap()).unwrap().unwrap();
    let after = wb.inspect();
    assert!(after.engine.analysing);
    assert_eq!(after.engine.foreground, before.engine.foreground);
    assert_eq!(after.document, before.document);
    assert_eq!(world.started(), [KATAGO]);
    assert_eq!(world.log(id), log);
    let reopened = workbench(dir.path(), &world);
    let entries = &reopened.config().engine.engines;
    assert_eq!(entries[0].category, category);
    assert_eq!((entries[1].category, entries[1].width, entries[1].height), (None, 15, 15));
}

#[test]
fn global_default_and_matching_suggestions_are_independent() {
    let entry = |id: &str, category: Option<EngineCategory>, is_default: bool| EngineProfile {
        id: id.into(),
        command: format!("/opt/{id} gtp"),
        is_default,
        category: category.map(|category| CategoryChoice { category, source: CategorySource::User }),
        ..EngineProfile::default()
    };
    let mut s = EngineSettings {
        engines: vec![
            entry("go1", None, false),
            entry("go2", Some(EngineCategory::Go), true),
            entry("gomo1", Some(EngineCategory::Gomoku), false),
            entry("gomo2", Some(EngineCategory::Gomoku), true),
        ],
        ..EngineSettings::default()
    };
    let id = |s: &EngineSettings, i: Option<usize>| i.map(|i| s.engines[i].id.clone());
    EngineSettings::group(&mut s.engines, s.category_order);
    assert_eq!(id(&s, s.default_index()).as_deref(), Some("go2"));
    assert_eq!(id(&s, s.matching_index(EngineCategory::Gomoku)).as_deref(), Some("gomo1"));
    assert_eq!(s.matching_index(EngineCategory::Caro), None);
    EngineSettings::make_default(&mut s.engines, 2);
    assert_eq!(
        s.engines.iter().map(|e| e.is_default).collect::<Vec<_>>(),
        [false, false, true, false]
    );
    s.startup = EngineStartup::Last;
    s.last_engine = Some("removed".into());
    assert_eq!(id(&s, s.startup_index()).as_deref(), Some("gomo1"));
    assert_eq!(id(&s, s.matching_index(EngineCategory::Go)).as_deref(), Some("go1"));
}

#[test]
fn saving_the_catalog_groups_it_by_category_with_one_default() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let gomo = |id: &str, is_default: bool| EngineProfile { id: id.into(), is_default, category: gomoku(CategorySource::User), ..katagomo() };
    let go = |id: &str, is_default: bool| EngineProfile { id: id.into(), is_default, ..katago() };
    wb.save_engine_settings(vec![gomo("c", true), go("a", false), gomo("d", true), go("b", true)], EngineStartup::Empty)
        .unwrap();
    let saved: Vec<(String, bool)> = wb.config().engine.engines.iter().map(|e| (e.id.clone(), e.is_default)).collect();
    assert_eq!(
        saved,
        [("a".into(), false), ("b".into(), true), ("c".into(), false), ("d".into(), false)]
    );
}

#[test]
fn startup_default_is_independent_of_exit_category_and_last_engine() {
    let entries = r#"[{"id":"go","name":"KataGo","command":"/opt/katago gtp","isDefault":true},
        {"id":"gomo","name":"KataGomo","command":"/opt/katagomo gtp","width":15,"height":15,"isDefault":true,"category":{"category":"Gomoku","source":"Basicrule"}}]"#;
    let start = |config: &str| {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), config);
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        wb.start_engines();
        (dir, world, wb)
    };

    // First start (no category remembered): Go.
    let (_d, world, _) = start(&format!(r#"{{"engine":{{"engines":{entries}}}}}"#));
    assert_eq!(world.started(), [KATAGO]);

    let (_d, world, _) = start(&format!(r#"{{"engine":{{"engines":{entries},"lastCategory":"Gomoku","lastEngine":"gomo"}}}}"#));
    assert_eq!(world.started(), [KATAGO]);

    let pinned = entries.replace(r#""id":"gomo""#, r#""id":"gomo","startupDefault":true"#);
    let (_d, world, mut wb) = start(&format!(r#"{{"engine":{{"engines":{pinned},"lastCategory":"Go"}}}}"#));
    assert_eq!(world.started(), [KATAGOMO]);
    let id = world.engine(KATAGOMO);
    serve(&mut wb, &world, id);
    assert_eq!(record(&wb), (GameType::Gomoku, Some(GomokuRule::Renju), 15, 15, 0));
    assert_eq!(wb.view(false).record_followed, None, "no notice at start-up");
    assert!(analyses(&world.log(id)) > 0, "it analyses the record it made");

    for (mode, expected) in [("Last", vec![KATAGO]), ("Manual", vec![]), ("Empty", vec![])] {
        let (_d, world, _) = start(&format!(r#"{{"engine":{{"engines":{pinned},"startup":"{mode}","lastEngine":"go"}}}}"#));
        assert_eq!(world.started(), expected, "{mode}");
    }

    // The order of the groups is no choice of the start-up engine, and the settings view names it.
    let unmarked = entries.replace(r#","isDefault":true"#, "");
    for (entries, expected, name) in [(entries, KATAGO, "KataGo"), (&unmarked, KATAGO, "KataGo"), (&pinned, KATAGOMO, "KataGomo")] {
        let (_d, world, wb) = start(&format!(r#"{{"engine":{{"engines":{entries},"categoryOrder":["Gomoku","Go","Caro"]}}}}"#));
        assert_eq!(world.started(), [expected], "{entries}");
        let settings = wb.inspect().settings.engine;
        assert_eq!(settings.engines[0].name, "KataGomo", "the Gomoku group is first");
        assert_eq!(settings.engines[settings.default_index.unwrap() as usize].name, name, "{entries}");
        let saved = serde_json::to_value(wb.config()).unwrap();
        assert!(!saved.to_string().contains("startupDefault"));
        assert_eq!(settings.engines.iter().filter(|e| e.is_default).count(), 1);
    }
}

#[test]
fn an_entry_without_a_command_is_no_default_engine() {
    let start = |entries: &str| {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), &format!(r#"{{"engine":{{"engines":[{entries}]}}}}"#));
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        wb.start_engines();
        (dir, world, wb)
    };
    let gomo = r#"{"id":"gomo","name":"KataGomo","command":"/opt/katagomo gtp","isDefault":true,"category":{"category":"Gomoku","source":"Basicrule"}}"#;
    let go = r#"{"id":"go","name":"KataGo","command":"/opt/katago gtp"}"#;
    // An entry added empty counts as Go, and the first one of a list is marked default.
    for blank in [r#"{"id":"new","command":""}"#, r#"{"id":"new","command":" ","isDefault":true}"#] {
        for (others, expected) in [(gomo.to_owned(), KATAGOMO), (format!("{go},{gomo}"), KATAGOMO)] {
            let (_d, world, wb) = start(&format!("{blank},{others}"));
            assert_eq!(world.started(), [expected], "{blank},{others}");
            let v = wb.inspect();
            assert!(v.engine.down.is_none(), "no failed load");
            let settings = &v.settings.engine;
            assert_eq!(settings.engines[settings.default_index.unwrap() as usize].id, "gomo");
        }
        let (_d, world, mut wb) = start(blank);
        assert!(world.started().is_empty());
        assert!(wb.inspect().engine.down.is_none(), "nothing is loaded, so nothing failed");
        assert_eq!(wb.inspect().settings.engine.default_index, None);
    }
    // A stale legacy marker on a blank entry is not a launch request.
    let (_d, world, wb) = start(&format!(r#"{{"id":"new","command":"","startupDefault":true}},{go}"#));
    assert_eq!(world.started(), [KATAGO]);
    assert!(wb.inspect().engine.down.is_none());
}

#[test]
fn last_survives_failed_switch_and_falls_back_after_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let mut go = katago();
    go.is_default = true;
    let gomo = EngineProfile { category: gomoku(CategorySource::User), ..katagomo() };
    wb.save_engine_settings(vec![go.clone(), gomo], EngineStartup::Last).unwrap();
    wb.switch_engine(1).unwrap();
    serve(&mut wb, &world, world.engine(KATAGOMO));
    wb.switch_engine(0).unwrap();
    wb.engine_input(world.engine(KATAGO), EngineInput::Exited(Some(1)));
    assert_eq!(wb.config().engine.last_engine.as_deref(), Some("gomo"));
    let mut reopened = workbench(dir.path(), &World::default());
    assert_eq!(reopened.config().engine.startup_index(), Some(1));
    reopened.save_engine_settings(vec![go], EngineStartup::Last).unwrap();
    assert_eq!(reopened.config().engine.startup_index(), Some(0));
}

#[test]
fn startup_mode_changes_keep_the_global_choice_and_preload_setting() {
    for last in ["null", r#""go""#] {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), &format!(r#"{{"engine":{{"lastEngine":{last},"engines":[
            {{"id":"go","command":"/opt/katago gtp","isDefault":true}},
            {{"id":"other","command":"/opt/other gtp","startupDefault":true}},
            {{"id":"gomo","command":"/opt/katagomo gtp","category":{{"category":"Gomoku","source":"User"}}}}
        ]}}}}"#));
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        wb.start_engines();
        assert_eq!(world.started(), ["/opt/other"]);
        wb.switch_engine(2).unwrap();
        assert_ne!(wb.config().engine.last_engine.as_deref(), Some("gomo"));
        serve(&mut wb, &world, world.engine(KATAGOMO));
        assert_eq!(wb.config().engine.last_engine.as_deref(), Some("gomo"));
        let mut entries = wb.config().engine.engines.clone();
        wb.save_engine_settings(entries.clone(), EngineStartup::Last).unwrap();
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        wb.start_engines();
        assert_eq!(world.started(), [KATAGOMO]);
        entries[0].preload = true;
        wb.save_engine_settings(entries.clone(), EngineStartup::Empty).unwrap();
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        wb.start_engines();
        assert!(world.started().is_empty());
        wb.save_engine_settings(entries, EngineStartup::Default).unwrap();
        let mut wb = workbench(dir.path(), &world);
        assert_eq!(wb.config().engine.default_index(), Some(1));
        wb.start_engines();
        assert_eq!(world.started(), ["/opt/other", KATAGO]);
    }
}

#[test]
fn a_java_catalog_without_a_mark_keeps_its_default_after_reordering() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = serde_json::json!({
        "ui": { "autoload-default": false },
        "leelaz": { "engine-settings-list": [
            { "name": "KataGo", "command": "/opt/katago gtp", "isDefault": false },
            { "name": "KataGomo", "command": "/opt/katagomo gtp", "isDefault": false },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    // This product last exited on a Gomoku record: an imported catalog has no Gomoku entry yet.
    write_config(&product, r#"{"engine":{"lastCategory":"Gomoku"}}"#);
    let world = World::default();
    let mut wb = workbench(&product, &world);
    let candidate = lizzie_core::java_import::read(&lizzie_core::java_import::JavaSource::new(&java, None)).unwrap();
    let preview = wb.preview_java_import(candidate);
    wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();
    let s = &wb.config().engine;
    let chosen = s.engines[s.default_index().unwrap()].id.clone();
    assert_eq!(s.engines.iter().filter(|p| p.is_default).count(), 1);
    let mut entries = s.engines.clone();
    entries.reverse();
    wb.save_engine_settings(entries, EngineStartup::Manual).unwrap();
    let wb = workbench(&product, &World::default());
    let s = &wb.config().engine;
    assert_eq!(s.engines[s.default_index().unwrap()].id, chosen);
}

#[test]
fn an_imported_java_choice_is_the_global_default() {
    let tmp = tempfile::tempdir().unwrap();
    let java = tmp.path().join("java");
    std::fs::create_dir_all(&java).unwrap();
    let config = serde_json::json!({
        "ui": { "default-engine": 1, "autoload-default": true },
        "leelaz": { "engine-settings-list": [
            { "name": "KataGo", "command": "/opt/katago gtp", "isDefault": false },
            { "name": "KataGomo", "command": "/opt/katagomo gtp", "isDefault": true },
        ] },
    });
    std::fs::write(java.join("config.txt"), config.to_string()).unwrap();
    let product = tmp.path().join("product");
    // This product last exited on a Gomoku record: an imported catalog has no Gomoku entry yet.
    write_config(&product, r#"{"engine":{"lastCategory":"Gomoku"}}"#);
    let world = World::default();
    let mut wb = workbench(&product, &world);
    let candidate = lizzie_core::java_import::read(&lizzie_core::java_import::JavaSource::new(&java, None)).unwrap();
    let preview = wb.preview_java_import(candidate);
    wb.apply_java_import(preview.id, &[], false, false, true, None).unwrap().unwrap();
    let s = &wb.config().engine;
    assert!(s.engines.iter().all(|e| e.category.is_none()), "imported entries are not identified yet");
    let default = s.default_index().map(|i| s.engines[i].name.as_str());
    assert_eq!(default, Some("KataGomo"));
    assert_eq!(s.startup_index().map(|i| s.engines[i].name.as_str()), Some("KataGomo"));
    wb.start_engines();
    serve(&mut wb, &world, world.engine(KATAGOMO));
    wb.flush_engine_settings();
    let world = World::default();
    let mut wb = workbench(&product, &world);
    wb.start_engines();
    assert_eq!(world.started(), [KATAGOMO]);
}

#[test]
fn an_upgraded_single_default_is_preserved() {
    // Settings from before engine categories: one default, no category anywhere.
    let dir = tempfile::tempdir().unwrap();
    write_config(
        dir.path(),
        r#"{"engine":{"engines":[{"id":"go","name":"KataGo","command":"/opt/katago gtp"},
            {"id":"gomo","name":"KataGomo","command":"/opt/katagomo gtp","isDefault":true}]}}"#,
    );
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let s = &wb.config().engine;
    assert_eq!(s.default_index(), Some(1));
    wb.start_engines();
    assert_eq!(world.started(), [KATAGOMO], "the one default starts as before");
}

#[test]
fn a_settings_file_listing_categories_out_of_order_loads_grouped() {
    let dir = tempfile::tempdir().unwrap();
    write_config(
        dir.path(),
        r#"{"engine":{"engines":[{"id":"caro","name":"Caro","command":"/opt/caro gtp","category":{"category":"Caro","source":"Sixwinrule"}},
            {"id":"gomo","name":"KataGomo","command":"/opt/katagomo gtp","isDefault":true,"category":{"category":"Gomoku","source":"Basicrule"}},
            {"id":"go","name":"KataGo","command":"/opt/katago gtp"},
            {"id":"gomo2","name":"KataGomo 2","command":"/opt/katagomo gtp","isDefault":true,"category":{"category":"Gomoku","source":"User"}}]}}"#,
    );
    let world = World::default();
    let wb = workbench(dir.path(), &world);
    let listed: Vec<_> = wb.config().engine.engines.iter().map(|e| (e.id.as_str(), e.is_default)).collect();
    assert_eq!(listed, [("go", false), ("gomo", true), ("gomo2", false), ("caro", false)]);
}

#[test]
fn mismatch_never_suggests_the_secondary_engine() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let gomo = EngineProfile { category: gomoku(CategorySource::User), width: 15, height: 15, ..katagomo() };
    let other = EngineProfile { id: "other".into(), name: "Other".into(), ..gomo.clone() };
    wb.save_engine_settings(vec![katago(), gomo, other], EngineStartup::Empty).unwrap();
    wb.switch_engine(0).unwrap();
    serve(&mut wb, &world, world.engine(KATAGO));
    wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    assert!(wb.switch_secondary_engine(1).unwrap());
    serve(&mut wb, &world, world.engine(KATAGOMO));
    open(&mut wb, RENJU_GAME);
    let mismatch = wb.view(false).engine.mismatch.unwrap();
    assert_eq!(mismatch.default_index, Some(2));
    wb.switch_engine(mismatch.default_index.unwrap()).unwrap();
    assert_eq!(wb.view(false).engine.foreground.unwrap().index, 2);
    assert!(wb.view(false).engine.mismatch.is_none());
    wb.switch_engine(0).unwrap();
    let mut profiles = wb.config().engine.engines.clone();
    profiles.retain(|p| p.id != "other");
    wb.save_engine_settings(profiles, EngineStartup::Empty).unwrap();
    assert_eq!(wb.view(false).engine.mismatch.unwrap().default_index, None);
}

#[test]
fn mismatch_skips_a_default_zhizi_model_for_another_rule() {
    use lizzie_core::engine::cloud::{CloudLaunch, CloudProvider};
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let local = EngineProfile { category: gomoku(CategorySource::User), width: 15, height: 15, ..katagomo() };
    let cloud = EngineProfile {
        id: "renju".into(), name: "Renju".into(), is_default: true, category: gomoku(CategorySource::User),
        cloud: Some(CloudLaunch { provider: CloudProvider::Zhizi, args: "--kata-weight renju".into(),
            identifier: "fixture".into(), url: String::new() }), ..Default::default()
    };
    wb.save_engine_settings(vec![katago(), cloud, local], EngineStartup::Default).unwrap();
    wb.switch_engine(0).unwrap();
    let go = world.engine(KATAGO);
    serve(&mut wb, &world, go);
    open(&mut wb, &RENJU_GAME.replace("Renju", "Freestyle"));
    let mismatch = wb.view(false).engine.mismatch.unwrap();
    assert_eq!(mismatch.default_name.as_deref(), Some("KataGomo"));
    wb.switch_engine(mismatch.default_index.unwrap()).unwrap();
    serve(&mut wb, &world, world.engine(KATAGOMO));
    assert!(wb.view(false).engine.mismatch.is_none());
    assert_eq!(wb.config().engine.default_index(), Some(1));
}

#[test]
fn a_go_engine_without_rules_conflicts_with_a_gomoku_record_as_soon_as_identified() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let leela = EngineProfile { command: format!("{LEELA} gtp"), ..katago() };
    wb.save_engine_settings(vec![leela], EngineStartup::Empty).unwrap();
    open(&mut wb, RENJU_GAME);
    assert!(wb.switch_engine(0).unwrap());
    let id = world.engine(LEELA);
    let starting = wb.view(false).engine;
    assert!(!starting.foreground.unwrap().ready);
    assert_eq!(starting.mismatch, None);

    // Leela's list_commands identifies it as Go before the initial position is synced.
    serve_until(&mut wb, &world, id, |wb| wb.config().engine.engines[0].category.is_some());
    let identified = wb.view(false).engine;
    assert!(!identified.foreground.unwrap().ready);
    let conflict = identified.mismatch.unwrap();
    assert_eq!((conflict.record, conflict.engine, conflict.weight.as_deref()), (EngineCategory::Gomoku, EngineCategory::Go, None));

    serve(&mut wb, &world, id);
    let ready = wb.view(false).engine;
    assert!(ready.foreground.unwrap().ready);
    assert_eq!(ready.mismatch, Some(conflict));
    assert_eq!(wb.toggle_analysis().unwrap_err().message, "product.categoryMismatchPaused");
    assert!(!world.log(id).iter().any(|c| c.starts_with("lz-analyze")));

    open(&mut wb, "(;SZ[19];B[pd];W[dp])");
    serve(&mut wb, &world, id);
    assert_eq!(wb.view(false).engine.mismatch, None);
    assert!(world.log(id).iter().any(|c| c.starts_with("lz-analyze")));
}

#[test]
fn a_record_of_another_category_pauses_the_analysis_until_the_default_engine_takes_over() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let gomo = EngineProfile { category: gomoku(CategorySource::Basicrule), width: 15, height: 15, ..katagomo() };
    wb.save_engine_settings(vec![katago(), gomo], EngineStartup::Default).unwrap();
    wb.start_engines();
    let go = world.engine(KATAGO);
    serve(&mut wb, &world, go);
    assert!(analyses(&world.log(go)) > 0);
    assert_eq!(wb.view(false).engine.mismatch, None);

    open(&mut wb, RENJU_GAME);
    serve(&mut wb, &world, go);
    let before = world.log(go).len();
    serve(&mut wb, &world, go);
    let v = wb.view(false);
    assert_eq!(
        v.engine.mismatch,
        Some(CategoryMismatchView {
            record: EngineCategory::Gomoku,
            engine: EngineCategory::Go,
            default_index: Some(1),
            default_name: Some("KataGomo".into()),
            weight: None,
        })
    );
    assert!(!v.engine.analysing);
    let log = world.log(go);
    let since_open = log.iter().rposition(|c| c.starts_with("boardsize 15")).unwrap_or_else(|| panic!("{log:?}"));
    assert_eq!(analyses(&log[since_open..]), 0, "no analysis of the Gomoku record: {log:?}");
    assert_eq!(log.len(), before);
    let refused = wb.toggle_analysis().unwrap_err();
    assert_eq!(refused.message, "product.categoryMismatchPaused", "继续分析 is refused");
    assert_eq!(record(&wb), (GameType::Gomoku, Some(GomokuRule::Renju), 15, 15, 3), "the record stays");

    // 换用「KataGomo」: it analyses the record, which is still as it was.
    assert!(wb.switch_engine(1).unwrap());
    let gomo = world.engine(KATAGOMO);
    serve(&mut wb, &world, gomo);
    let v = wb.view(false);
    assert_eq!(v.engine.mismatch, None);
    assert!(analyses(&world.log(gomo)) > 0);
    assert_eq!(v.record_followed, None);
    assert_eq!(record(&wb), (GameType::Gomoku, Some(GomokuRule::Renju), 15, 15, 3));

    // Back to a Go record with the Go engine: it analyses again.
    assert!(wb.switch_engine(0).unwrap());
    let analysed = analyses(&world.log(go));
    open(&mut wb, "(;SZ[19];B[pd];W[dp])");
    serve(&mut wb, &world, go);
    assert_eq!(wb.view(false).engine.mismatch, None);
    assert!(analyses(&world.log(go)) > analysed, "{:?}", world.log(go));
}

#[test]
fn in_double_engine_mode_only_the_engine_of_another_category_stops() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    let gomo = EngineProfile { category: gomoku(CategorySource::Basicrule), width: 15, height: 15, ..katagomo() };
    wb.save_engine_settings(vec![katago(), gomo], EngineStartup::Empty).unwrap();
    open(&mut wb, RENJU_GAME);
    assert!(wb.switch_engine(1).unwrap());
    let gomo = world.engine(KATAGOMO);
    serve(&mut wb, &world, gomo);
    assert!(wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap());
    assert!(wb.switch_secondary_engine(0).unwrap());
    let go = world.engine(KATAGO);
    for _ in 0..3 {
        serve(&mut wb, &world, go);
        serve(&mut wb, &world, gomo);
    }
    let v = wb.view(false);
    assert_eq!(v.engine.mismatch, None, "the foreground engine matches");
    assert!(v.engine.analysing);
    let secondary = v.engine.secondary.unwrap();
    assert_eq!((secondary.mismatch, secondary.analysing), (Some(lizzie_core::api::MismatchReason::Category), false));
    assert_eq!(analyses(&world.log(go)), 0, "{:?}", world.log(go));
    let analysed = analyses(&world.log(gomo));
    wb.edit(EditCommand::Play { point: Point { x: 9, y: 9 }, color: None }).unwrap();
    serve(&mut wb, &world, gomo);
    serve(&mut wb, &world, go);
    assert!(analyses(&world.log(gomo)) > analysed, "the foreground engine goes on");
    assert_eq!(analyses(&world.log(go)), 0);
}

#[test]
fn an_empty_record_follows_an_engine_of_another_category_once_it_is_ready_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.save_engine_settings(vec![katago(), katagomo()], EngineStartup::Default).unwrap();
    wb.start_engines();
    let go = world.engine(KATAGO);
    serve(&mut wb, &world, go);
    assert_eq!(record(&wb), (GameType::Go, None, 19, 19, 0));
    wb.view(false);

    // A KataGomo entry not identified yet: the record stays until it is ready, then becomes a
    // Gomoku record under the engine's rule at the size the entry has after identification.
    assert!(wb.switch_engine(1).unwrap());
    assert_eq!(record(&wb).0, GameType::Go);
    let gomo = world.engine(KATAGOMO);
    serve(&mut wb, &world, gomo);
    assert_eq!(wb.config().engine.engines[1].category, gomoku(CategorySource::Basicrule));
    assert_eq!(record(&wb), (GameType::Gomoku, Some(GomokuRule::Renju), 15, 15, 0), "{:?}", world.log(gomo));
    let v = wb.view(false);
    assert_eq!(
        v.record_followed,
        Some(RecordFollowedView {
            game_type: GameType::Gomoku,
            gomoku_rule: Some(GomokuRule::Renju),
            width: 15,
            height: 15,
            engine: "KataGomo".into(),
        })
    );
    assert_eq!(v.engine.mismatch, None);
    assert_eq!(wb.view(false).record_followed, None, "told once");
    serve(&mut wb, &world, gomo);
    assert!(analyses(&world.log(gomo)) > 0);

    // Back to the running Go engine: a Go record at once.
    assert!(wb.switch_engine(0).unwrap());
    assert_eq!(record(&wb), (GameType::Go, None, 19, 19, 0));
    assert_eq!(
        wb.view(false).record_followed,
        Some(RecordFollowedView { game_type: GameType::Go, gomoku_rule: None, width: 19, height: 19, engine: "KataGo".into() })
    );
}

#[test]
fn a_reported_category_is_in_the_settings_file_once_its_engine_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.save_engine_settings(vec![katagomo()], EngineStartup::Default).unwrap();
    wb.start_engines();
    let gomo = world.engine(KATAGOMO);
    serve(&mut wb, &world, gomo);
    let reloaded = workbench(dir.path(), &World::default());
    let entry = &reloaded.config().engine.engines[0];
    assert_eq!((entry.category, entry.width, entry.height), (gomoku(CategorySource::Basicrule), 15, 15));
}

#[test]
fn a_record_changed_before_the_engine_is_ready_does_not_follow_it() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.save_engine_settings(vec![katago(), katagomo()], EngineStartup::Default).unwrap();
    wb.start_engines();
    let go = world.engine(KATAGO);
    serve(&mut wb, &world, go);
    assert!(wb.switch_engine(1).unwrap());
    wb.edit(EditCommand::Play { point: Point { x: 3, y: 3 }, color: None }).unwrap();
    let gomo = world.engine(KATAGOMO);
    serve(&mut wb, &world, gomo);
    assert_eq!(record(&wb), (GameType::Go, None, 19, 19, 1));
    let v = wb.view(false);
    assert_eq!(v.record_followed, None);
    assert_eq!(v.engine.mismatch.map(|m| (m.record, m.engine)), Some((EngineCategory::Go, EngineCategory::Gomoku)));
    assert_eq!(analyses(&world.log(gomo)), 0, "{:?}", world.log(gomo));
}

#[test]
fn the_groups_keep_the_order_the_user_gives_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path(), &World::default());
    let gomo = |id: &str| EngineProfile { id: id.into(), category: gomoku(CategorySource::User), ..katagomo() };
    let go = |id: &str| EngineProfile { id: id.into(), ..katago() };
    let ids = |wb: &Workbench| wb.config().engine.engines.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    wb.save_engine_settings(vec![go("a"), go("b"), gomo("c"), gomo("d")], EngineStartup::Empty).unwrap();

    let order = CategoryOrder::new(&[EngineCategory::Gomoku, EngineCategory::Go, EngineCategory::Caro]);
    assert!(wb.set_engine_category_order(order).unwrap());
    assert_eq!(ids(&wb), ["c", "d", "a", "b"], "the groups move, the entries keep their order in them");
    assert!(!wb.set_engine_category_order(order).unwrap(), "nothing to change");

    // The first entry becoming a Go one joins that group; the groups stay where they are.
    wb.save_engine_settings(vec![go("c"), gomo("d"), go("a"), go("b")], EngineStartup::Empty).unwrap();
    assert_eq!(ids(&wb), ["d", "c", "a", "b"]);
    assert_eq!(ids(&workbench(dir.path(), &World::default())), ["d", "c", "a", "b"], "kept in the settings file");
}

#[test]
fn a_damaged_group_order_reads_as_the_nearest_whole_one() {
    use EngineCategory::{Caro, Go, Gomoku};
    for (stored, order) in [
        (r#"["Gomoku","Chess","Gomoku"]"#, [Gomoku, Go, Caro]),
        ("[]", [Go, Gomoku, Caro]),
        ("3", [Go, Gomoku, Caro]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), &format!(r#"{{"engine":{{"categoryOrder":{stored},"engines":[{{"id":"go","command":"/opt/katago gtp"}}]}}}}"#));
        let wb = workbench(dir.path(), &World::default());
        assert_eq!(wb.config().engine.category_order, CategoryOrder::new(&order), "{stored}");
        assert_eq!(wb.config().engine.engines.len(), 1, "{stored}: the engines stay");
    }
}

/// 自动识别 follows the engine: an entry whose command now starts another engine takes what that one
/// reports, with the board size when it was the old category's default; the user's choice stays.
#[test]
fn each_start_identifies_an_entry_the_user_has_not_set() {
    use CategorySource::{Basicrule, Rules, User};
    use EngineCategory::{Go, Gomoku};
    let choice = |category, source| Some(CategoryChoice { category, source });
    for (program, saved, size, expected, board) in [
        (KATAGOMO, choice(Go, Rules), 19, choice(Gomoku, Basicrule), 15),
        (KATAGOMO, choice(Go, Rules), 13, choice(Gomoku, Basicrule), 13),
        (KATAGOMO, choice(Go, User), 19, choice(Go, User), 19),
        (KATAGO, choice(Gomoku, Basicrule), 15, choice(Go, Rules), 19),
        (KATAGO, choice(Gomoku, User), 15, choice(Gomoku, User), 15),
        (LEELA, None, 19, choice(Go, Rules), 19),
        (LEELA, choice(Gomoku, Basicrule), 15, choice(Go, Rules), 19),
    ] {
        let case = format!("{program} saved as {saved:?} at {size}");
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let mut wb = workbench(dir.path(), &world);
        let entry = EngineProfile { command: format!("{program} gtp"), category: saved, width: size, height: size, ..katago() };
        wb.save_engine_settings(vec![entry], EngineStartup::Default).unwrap();
        wb.start_engines();
        let id = world.engine(program);
        serve(&mut wb, &world, id);
        for wb in [&wb, &workbench(dir.path(), &World::default())] {
            let entry = &wb.config().engine.engines[0];
            assert_eq!((entry.category, entry.width, entry.height), (expected, board, board), "{case}");
        }
        // The empty record is one the engine plays, and it analyses it.
        let game = if expected.unwrap().category == Go { GameType::Go } else { GameType::Gomoku };
        assert_eq!(record(&wb).0, game, "{case}");
        assert_eq!(wb.view(false).engine.mismatch, None, "{case}");
        let log = world.log(id);
        assert!(analyses(&log) > 0 || log.iter().any(|c| c.starts_with("lz-analyze")), "{case}: {log:?}");
    }
}

/// An entry saved as Gomoku whose engine turns out to play Go is spoken to as any Go engine from
/// its report on: it gets the start-up rules then, before it is ready.
#[test]
fn an_engine_that_reports_go_again_gets_the_go_start_up_rules() {
    let dir = tempfile::tempdir().unwrap();
    write_config(
        dir.path(),
        r#"{"engine":{"kataRules":"japanese","autoLoadKataRules":true,"engines":[{"id":"go","name":"KataGo","command":"/opt/katago gtp",
            "width":15,"height":15,"category":{"category":"Gomoku","source":"Basicrule"}}]}}"#,
    );
    let world = World::default();
    let mut wb = workbench(dir.path(), &world);
    wb.start_engines();
    let go = world.engine(KATAGO);
    serve(&mut wb, &world, go);
    let log = world.log(go);
    let at = |command: &str| log.iter().position(|c| c.starts_with(command)).unwrap_or_else(|| panic!("no {command}: {log:?}"));
    assert!(at("kata-get-rules") < at("kata-set-rules"), "{log:?}");
    assert!(at("kata-set-rules") < at("kata-analyze B"), "{log:?}");
}

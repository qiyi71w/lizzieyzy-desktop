//! Analysis information beside the candidates through the public `Workbench` operations with a
//! controlled KataGo: Kata形势 (ownership requests, projection, menu state and what is
//! remembered), each move's evaluation and AI总评分, and 终局点目.

use std::sync::{Arc, Mutex};

use lizzie_core::api::{KataEstimateMode, ScoreCommand};
use lizzie_core::browse::Navigation;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::{AnalysisSettings, EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::sgf;
use lizzie_core::record::{Point, RecordFormat, Stone};
use lizzie_core::settings::{DisplaySettings, EstimateStyle, KataEstimateState, Storage};
use lizzie_core::workbench::{OpenOrigin, Workbench};

/// Commands each instance was sent and not yet answered.
type Sent = Vec<(InstanceId, Vec<String>)>;

#[derive(Clone, Default)]
struct World(Arc<Mutex<Sent>>);

impl World {
    fn take(&self, id: InstanceId) -> Vec<String> {
        let mut w = self.0.lock().unwrap();
        w.iter_mut()
            .find(|p| p.0 == id)
            .map(|p| std::mem::take(&mut p.1))
            .unwrap_or_default()
    }
}

struct FakeIo(InstanceId, World);

impl EngineIo for FakeIo {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut w = (self.1).0.lock().unwrap();
        w.iter_mut().find(|p| p.0 == self.0).unwrap().1.push(line.to_string());
        Ok(())
    }
    fn terminate(self: Box<Self>) {}
}

struct FakeLauncher(World);

impl Launcher for FakeLauncher {
    fn launch(&self, id: InstanceId, _spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0 .0.lock().unwrap().push((id, Vec::new()));
        Ok(Box::new(FakeIo(id, self.0.clone())))
    }
}

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\nstop";

fn out(wb: &mut Workbench, id: InstanceId, line: &str) {
    wb.engine_input(id, EngineInput::Stdout(line.to_string()));
}

/// Answers every outstanding command; analysis requests get only their header. Returns them.
fn answer_all(wb: &mut Workbench, world: &World, id: InstanceId) -> Vec<String> {
    let mut done = Vec::new();
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return done;
        }
        for line in pending {
            out(wb, id, "");
            let (n, cmd) = line.split_once(' ').unwrap();
            let reply = match cmd.split(' ').next().unwrap() {
                "name" => Some("KataGo"),
                "version" => Some("1.16.4"),
                "list_commands" => Some(KATA),
                "kata-get-rules" => Some(
                    r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#,
                ),
                "kata-analyze" => None,
                _ => Some(""),
            };
            match reply {
                Some(text) => {
                    out(wb, id, &format!("={n} {text}"));
                    out(wb, id, "");
                }
                None => out(wb, id, &format!("={n}")),
            }
            done.push(cmd.to_string());
        }
    }
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

fn started(dir: &std::path::Path, world: &World) -> (Workbench, InstanceId) {
    let mut wb = Workbench::new(storage(dir), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    // About the foreground engine; automatic quick analysis has its own tests.
    wb.set_auto_quick_analyze(false).unwrap();
    let profile = EngineProfile {
        name: "KataGo".into(),
        command: "/opt/katago gtp".into(),
        ..EngineProfile::default()
    };
    wb.save_engine_settings(vec![profile], EngineStartup::Default).unwrap();
    wb.start_engines();
    let id = world.0.lock().unwrap()[0].0;
    answer_all(&mut wb, world, id);
    (wb, id)
}

fn open(wb: &mut Workbench, text: &str) {
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: lizzie_core::api::OpenSource::Drop,
    });
    assert!(wb.complete_open(t, Ok((RecordFormat::Sgf, sgf::read(text).unwrap()))));
}

fn numbers(values: &[f64]) -> String {
    values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")
}

fn analyse(wb: &mut Workbench, world: &World, id: InstanceId, line: &str) -> Vec<String> {
    let sent = answer_all(wb, world, id);
    out(wb, id, line);
    sent
}

/// Kata形势 asks KataGo for the root and per-move ownership; the view gives Black-positive
/// values for the current node, else its parent's, and a candidate's own only while
/// 按选点显示评估 is on. Turned off, nothing is requested or shown.
#[test]
fn kata_estimate_requests_and_shows_black_positive_ownership() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
    wb.navigate(Navigation::Forward(1));
    let sent = answer_all(&mut wb, &world, id);
    assert!(
        sent.iter()
            .any(|c| c.starts_with("kata-analyze") && !c.contains("ownership")),
        "{sent:?}"
    );

    assert!(wb.toggle_kata_estimate().unwrap());
    let state = wb.view(false).kata_estimate.state;
    assert_eq!(
        state,
        KataEstimateState {
            shown: true,
            on_main: true,
            on_sub: true
        }
    );
    let sent = answer_all(&mut wb, &world, id);
    let analyze = sent
        .iter()
        .find(|c| c.starts_with("kata-analyze"))
        .expect("analysis requested again");
    assert!(
        analyze.contains(" ownership true") && analyze.contains(" movesOwnership true"),
        "{analyze}"
    );

    // White to move: KataGo reports ownership for White.
    let own: Vec<f64> = (0..25).map(|k| if k < 10 { 0.8 } else { -0.25 }).collect();
    let moves: Vec<f64> = (0..25).map(|k| if k == 0 { 1.0 } else { 0.0 }).collect();
    out(
        &mut wb,
        id,
        &format!(
            "info move B2 visits 30 winrate 0.6 scoreLead 2 prior 0.2 order 0 pv B2 movesOwnership {} ownership {}",
            numbers(&moves),
            numbers(&own)
        ),
    );
    let v = wb.view(false);
    let shown = v.kata_estimate.ownership.expect("current node's ownership");
    assert_eq!(shown[0], -0.8);
    assert_eq!(shown[24], 0.25);
    assert_eq!(v.analysis.unwrap().candidates[0].ownership.as_ref().unwrap()[0], -1.0);

    // A node without its own estimate shows its parent's.
    wb.navigate(Navigation::Forward(1));
    assert_eq!(wb.view(false).kata_estimate.ownership.unwrap()[0], -0.8);

    // 按选点显示评估 off: no candidate ownership, the stream asks for root ownership only.
    wb.navigate(Navigation::Back(1));
    answer_all(&mut wb, &world, id);
    let display = DisplaySettings {
        use_moves_ownership: false,
        ..wb.config().display.clone()
    };
    wb.set_display_settings(display).unwrap();
    assert!(wb.view(false).analysis.unwrap().candidates[0].ownership.is_none());
    let sent = answer_all(&mut wb, &world, id);
    let analyze = sent
        .iter()
        .find(|c| c.starts_with("kata-analyze"))
        .expect("restreamed with the new options");
    assert!(
        analyze.contains(" ownership true") && !analyze.contains("movesOwnership"),
        "{analyze}"
    );

    wb.set_kata_estimate(KataEstimateMode::Close).unwrap();
    assert!(wb.view(false).kata_estimate.ownership.is_none());
    let sent = answer_all(&mut wb, &world, id);
    assert!(
        sent.iter()
            .any(|c| c.starts_with("kata-analyze") && !c.contains("ownership")),
        "{sent:?}"
    );
}

fn boards(shown: bool, on_main: bool, on_sub: bool) -> KataEstimateState {
    KataEstimateState { shown, on_main, on_sub }
}

/// Every Kata形势 choice of the user — the menu's, `.` / the bottom bar's, a square style that
/// opens it — is saved at once and is what the next start begins with, off as well as on. A
/// start with the estimate on and no board begins hidden, and `.` then toggles the boards.
#[test]
fn every_kata_estimate_choice_is_what_the_next_start_shows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, _) = started(dir.path(), &World::default());
    assert!(!wb.view(false).kata_estimate.state.shown, "off until chosen");
    let restarted = |wb: Workbench| {
        drop(wb);
        let (mut wb, _) = started(dir.path(), &World::default());
        let v = wb.view(false).kata_estimate;
        (wb, v.state, v.hidden)
    };

    wb.set_kata_estimate(KataEstimateMode::Main).unwrap();
    let (mut wb, state, hidden) = restarted(wb);
    assert_eq!((state, hidden), (boards(true, true, false), false), "the menu's board");

    // Shown at the start, closed from the bottom bar: closed at the next start.
    assert!(wb.toggle_kata_estimate().unwrap());
    let (mut wb, state, _) = restarted(wb);
    assert!(!state.shown, "closed from the bottom bar");

    assert!(wb.toggle_kata_estimate().unwrap());
    let (mut wb, state, _) = restarted(wb);
    assert!(state.shown, "opened from the bottom bar");

    wb.set_kata_estimate(KataEstimateMode::Close).unwrap();
    let style = DisplaySettings { kata_estimate_style: EstimateStyle::BySize, ..wb.config().display.clone() };
    wb.set_display_settings(style).unwrap();
    assert!(wb.view(false).kata_estimate.state.shown, "a square style opens it");
    let (mut wb, state, _) = restarted(wb);
    assert!(state.shown, "opened by a square style");

    wb.set_kata_estimate(KataEstimateMode::Hide).unwrap();
    let (mut wb, state, hidden) = restarted(wb);
    assert_eq!((state, hidden), (boards(true, false, false), true));
    assert!(wb.toggle_kata_estimate().unwrap());
    let v = wb.view(false).kata_estimate;
    assert_eq!((v.state, v.hidden), (boards(true, true, true), true));
    assert!(wb.toggle_kata_estimate().unwrap());
    assert_eq!(wb.view(false).kata_estimate.state, boards(true, false, false));
}

/// A settings page that was opened before Kata形势 changed saves its own values, not the
/// Kata形势 choice it still holds.
#[test]
fn saving_display_settings_keeps_a_newer_kata_estimate_choice() {
    let dir = tempfile::tempdir().unwrap();
    let (mut wb, _) = started(dir.path(), &World::default());
    wb.set_kata_estimate(KataEstimateMode::Both).unwrap();
    let older = DisplaySettings { blunder_bar: true, ..wb.config().display.clone() };
    assert!(wb.toggle_kata_estimate().unwrap());
    wb.set_display_settings(older).unwrap();
    assert!(wb.config().display.blunder_bar);
    assert!(!wb.view(false).kata_estimate.state.shown);
    assert!(!wb.config().display.kata_estimate.shown);
}

/// Settings of a version with 记忆评估显示状态 and 切换到此引擎时显示Kata形势 are read: the saved
/// choice applies and the two switches no longer do anything.
#[test]
fn settings_with_the_former_kata_estimate_switches_keep_the_saved_choice() {
    for shown in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        drop(started(dir.path(), &World::default()));
        let path = dir.path().join("config/config.json");
        let mut config: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        config["display"]["kataEstimateSaveStatus"] = (!shown).into();
        config["display"]["kataEstimate"] = serde_json::json!({"shown": shown, "onMain": true, "onSub": false});
        config["engine"]["engines"][0]["kataEstimateOnSwitch"] = true.into();
        std::fs::write(&path, config.to_string()).unwrap();

        let world = World::default();
        let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
        wb.start_engines();
        let id = world.0.lock().unwrap()[0].0;
        answer_all(&mut wb, &world, id);
        assert!(wb.view(false).engine.foreground.is_some_and(|f| f.ready));
        assert_eq!(wb.view(false).kata_estimate.state, boards(shown, true, false));
    }
}

/// A Kata形势 choice that cannot be saved is refused and changes nothing.
#[cfg(unix)]
#[test]
fn a_kata_estimate_choice_that_cannot_be_saved_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    let config_dir = dir.path().join("config");
    let writable = |yes: bool| {
        let mode = if yes { 0o755 } else { 0o555 };
        std::fs::set_permissions(&config_dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    wb.set_kata_estimate(KataEstimateMode::Both).unwrap();
    writable(false);
    let toggled = wb.toggle_kata_estimate();
    let chosen = wb.set_kata_estimate(KataEstimateMode::Hide);
    writable(true);
    assert!(toggled.is_err() && chosen.is_err());
    let v = wb.view(false).kata_estimate;
    assert_eq!((v.state, v.hidden), (boards(true, true, true), false));

    // A square style that would open it.
    wb.set_kata_estimate(KataEstimateMode::Close).unwrap();
    answer_all(&mut wb, &world, id);
    let before = wb.config().display.clone();
    assert_ne!(before.kata_estimate_style, EstimateStyle::BySize);
    writable(false);
    let styled = wb.set_display_settings(DisplaySettings { kata_estimate_style: EstimateStyle::BySize, ..before.clone() });
    writable(true);
    assert!(styled.is_err());
    assert_eq!(wb.config().display, before);
    assert!(!wb.view(false).kata_estimate.state.shown);
    assert_eq!(analyses_with_ownership(&answer_all(&mut wb, &world, id)), 0);
}

fn estimate_line(visits: u64) -> String {
    let own = numbers(&[0.5; 25]);
    format!("info move B2 visits {visits} winrate 0.6 scoreLead 2 prior 0.2 order 0 pv B2 ownership {own}")
}

fn analyses_with_ownership(sent: &[String]) -> usize {
    analyses(sent).filter(|c| c.contains(" ownership true")).count()
}

/// The analysis requests among `sent`, KataGo's and Leela Zero's.
fn analyses(sent: &[String]) -> impl Iterator<Item = &String> {
    sent.iter().filter(|c| c.starts_with("kata-analyze") || c.starts_with("lz-analyze"))
}

/// Kata形势 turned on while the user paused the analysis: KataGo searches the position at once
/// for the estimate, stops at its first output with ownership, and the pause stays. Turned off
/// before it arrives, that search stops; another position drops it too.
#[test]
fn kata_estimate_turned_on_while_paused_fetches_the_estimate_and_stays_paused() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
    answer_all(&mut wb, &world, id);
    wb.toggle_analysis().unwrap();
    assert!(answer_all(&mut wb, &world, id).iter().any(|c| c == "stop"));
    assert!(wb.view(false).engine.paused);

    assert!(wb.toggle_kata_estimate().unwrap());
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    assert!(wb.view(false).engine.analysing);
    out(&mut wb, id, &estimate_line(4));
    let v = wb.view(false);
    assert_eq!(v.kata_estimate.ownership.as_ref().map(Vec::len), Some(25));
    assert!(v.engine.paused && !v.engine.analysing, "the pause stays");
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(sent, ["stop"]);

    // Off and on again where the estimate is already stored: nothing to search.
    assert!(wb.toggle_kata_estimate().unwrap());
    assert!(wb.toggle_kata_estimate().unwrap());
    assert_eq!(analyses_with_ownership(&answer_all(&mut wb, &world, id)), 0);

    // Turned off before the estimate arrives: the search stops.
    wb.navigate(Navigation::Forward(1));
    assert!(wb.toggle_kata_estimate().unwrap());
    answer_all(&mut wb, &world, id);
    assert!(wb.toggle_kata_estimate().unwrap());
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    assert!(wb.toggle_kata_estimate().unwrap());
    assert!(answer_all(&mut wb, &world, id).iter().any(|c| c == "stop"));
    assert!(!wb.view(false).engine.analysing);

    // Browsing away before it arrives: the paused engine does not follow.
    assert!(wb.toggle_kata_estimate().unwrap());
    answer_all(&mut wb, &world, id);
    wb.navigate(Navigation::Back(1));
    answer_all(&mut wb, &world, id);
    let v = wb.view(false);
    assert!(v.engine.paused && !v.engine.analysing);

    // While the engine is held it does not search; given back, it fetches the estimate.
    assert!(wb.toggle_kata_estimate().unwrap());
    assert!(wb.hold_analysis(true));
    wb.navigate(Navigation::Forward(1));
    assert!(wb.toggle_kata_estimate().unwrap());
    assert_eq!(analyses_with_ownership(&answer_all(&mut wb, &world, id)), 0);
    assert!(wb.hold_analysis(false));
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    out(&mut wb, id, &estimate_line(2));
    assert!(wb.view(false).kata_estimate.ownership.is_some());
    assert_eq!(answer_all(&mut wb, &world, id), ["stop"]);
}

const LZ: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nlz-analyze\nstop";

/// Answers every outstanding command of `id` as engine `name` listing `list`; analysis requests
/// get only their header. Returns them.
fn serve_as(wb: &mut Workbench, world: &World, id: InstanceId, name: &str, list: &str) -> Vec<String> {
    let mut done = Vec::new();
    loop {
        let pending = world.take(id);
        if pending.is_empty() {
            return done;
        }
        for line in pending {
            done.push(reply(wb, id, &line, name, list));
        }
    }
}

/// Answers one command `line` of `id` as [`serve_as`] does; returns the command.
fn reply(wb: &mut Workbench, id: InstanceId, line: &str, name: &str, list: &str) -> String {
    out(wb, id, "");
    let (n, cmd) = line.split_once(' ').unwrap();
    match cmd.split(' ').next().unwrap() {
        "kata-analyze" | "lz-analyze" => out(wb, id, &format!("={n}")),
        word => {
            let text = match word {
                "name" => name,
                "version" => "1.16.4",
                "list_commands" => list,
                "kata-get-rules" => r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#,
                _ => "",
            };
            out(wb, id, &format!("={n} {text}"));
            out(wb, id, "");
        }
    }
    cmd.to_string()
}

/// Paused, Kata形势 turned on: the KataGo's fetch is under way when the user switches the
/// foreground engine at the same position. The fetch asked that KataGo; the replacement — Leela
/// Zero, which never reports ownership, or another KataGo — does not analyse for it while
/// paused, and the pause holds: resuming analyses, pausing again stops.
#[test]
fn a_pending_estimate_fetch_does_not_make_a_replacement_engine_analyse_while_paused() {
    for (name, command, list) in [("LeelaZero", "/opt/leelaz --gtp", LZ), ("KataGo", "/opt/katago2 gtp", KATA)] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::default();
        let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
        wb.set_auto_quick_analyze(false).unwrap();
        let profile = |name: &str, command: &str| EngineProfile { name: name.into(), command: command.into(), ..EngineProfile::default() };
        wb.save_engine_settings(vec![profile("KataGo", "/opt/katago gtp"), profile(name, command)], EngineStartup::Default)
            .unwrap();
        wb.start_engines();
        let k = world.0.lock().unwrap()[0].0;
        serve_as(&mut wb, &world, k, "KataGo", KATA);
        open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
        serve_as(&mut wb, &world, k, "KataGo", KATA);
        wb.toggle_analysis().unwrap();
        serve_as(&mut wb, &world, k, "KataGo", KATA);
        assert!(wb.toggle_kata_estimate().unwrap());
        assert_eq!(analyses_with_ownership(&serve_as(&mut wb, &world, k, "KataGo", KATA)), 1);

        assert!(wb.switch_engine(1).unwrap());
        serve_as(&mut wb, &world, k, "KataGo", KATA);
        let l = world.0.lock().unwrap().last().unwrap().0;
        assert_ne!(l, k);
        // Analysis of the position (not KataGo's start-up `kata-analyze … focus` probe).
        let analyses = |sent: &[String]| sent.iter().filter(|c| c.contains("analyze B ") || c.contains("analyze W ")).count();
        let sent = serve_as(&mut wb, &world, l, name, list);
        assert_eq!(analyses(&sent), 0, "{name}: {sent:?}");
        let v = wb.view(false);
        assert!(v.engine.paused && !v.engine.analysing, "{name}: the pause holds");

        wb.toggle_analysis().unwrap();
        let sent = serve_as(&mut wb, &world, l, name, list);
        assert_eq!(analyses(&sent), 1, "{name} resumes: {sent:?}");
        wb.toggle_analysis().unwrap();
        let sent = serve_as(&mut wb, &world, l, name, list);
        assert!(sent.iter().any(|c| c == "stop" || c == "name"), "{name} pauses again: {sent:?}");
        assert!(!wb.view(false).engine.analysing, "{name}");
    }
}

fn ownership_line(value: f64) -> String {
    let own = numbers(&[value; 25]);
    format!("info move B2 visits 3 winrate 0.6 scoreLead 2 prior 0.2 order 0 pv B2 ownership {own}")
}

/// Paused, Kata形势 brought from 隐藏 onto a board (the menu's 主棋盘 / 两者, or `.` while
/// hidden) at a position without ownership: KataGo searches it once for its own estimate, and
/// meanwhile no other position's estimate stands in for it.
#[test]
fn kata_estimate_brought_from_hidden_onto_a_board_fetches_this_positions_estimate() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd];B[bb];W[ee])");
    answer_all(&mut wb, &world, id);
    wb.toggle_analysis().unwrap();
    answer_all(&mut wb, &world, id);
    assert!(wb.set_kata_estimate(KataEstimateMode::Hide).unwrap());
    answer_all(&mut wb, &world, id);
    out(&mut wb, id, &ownership_line(0.5));
    answer_all(&mut wb, &world, id);

    wb.navigate(Navigation::Forward(1));
    answer_all(&mut wb, &world, id);
    assert!(wb.set_kata_estimate(KataEstimateMode::Main).unwrap());
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    assert_eq!(wb.view(false).kata_estimate.ownership, None, "not the previous position's");
    out(&mut wb, id, &ownership_line(0.25));
    let v = wb.view(false);
    assert_eq!(v.kata_estimate.ownership.map(|o| o[0].abs()), Some(0.25), "this position's");
    assert!(v.engine.paused && !v.engine.analysing);
    assert_eq!(answer_all(&mut wb, &world, id), ["stop"]);
    // 两者 next: it already has its estimate, nothing is searched.
    assert!(wb.set_kata_estimate(KataEstimateMode::Both).unwrap());
    assert_eq!(analyses_with_ownership(&answer_all(&mut wb, &world, id)), 0);

    // `.` while hidden brings the boards back: the same at a position without ownership.
    assert!(wb.set_kata_estimate(KataEstimateMode::Hide).unwrap());
    wb.navigate(Navigation::Forward(1));
    answer_all(&mut wb, &world, id);
    assert!(wb.toggle_kata_estimate().unwrap());
    assert!(wb.view(false).kata_estimate.hidden);
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    assert_eq!(wb.view(false).kata_estimate.ownership, None);
    out(&mut wb, id, &ownership_line(0.75));
    assert_eq!(wb.view(false).kata_estimate.ownership.map(|o| o[0].abs()), Some(0.75));
    assert_eq!(answer_all(&mut wb, &world, id), ["stop"]);
}

/// After a limit stopped the analysis, Kata形势 turned on searches again for the estimate.
/// KataGo restarts its search when asked for ownership, so the new output has fewer visits
/// than the stored result: like Java's `OWNERSHIP_ONLY` its ownership is shown at once and
/// the stored candidates stay. The limit stop stays as well.
#[test]
fn kata_estimate_after_a_limit_stop_is_fetched_beside_the_deeper_result() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    let mut settings = wb.config().engine.analysis.clone();
    settings.limit_playout = true;
    settings.limit_playouts = 100;
    wb.set_analysis_settings(settings).unwrap();
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
    answer_all(&mut wb, &world, id);
    out(&mut wb, id, "info move B2 visits 101 winrate 0.6 scoreLead 2 prior 0.2 order 0 pv B2");
    assert!(wb.view(false).engine.stopped_by_limit);
    assert!(answer_all(&mut wb, &world, id).iter().any(|c| c == "stop"));

    assert!(wb.toggle_kata_estimate().unwrap());
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    out(&mut wb, id, &estimate_line(3));
    let v = wb.view(false);
    assert_eq!(v.kata_estimate.ownership.as_ref().map(Vec::len), Some(25));
    assert_eq!(v.analysis.unwrap().visits, 101, "the deeper result stays");
    assert!(v.engine.stopped_by_limit && !v.engine.analysing);
    assert_eq!(answer_all(&mut wb, &world, id), ["stop"]);
}

/// With the analysis running, Kata形势 turned on asks the running search for ownership; the
/// first output brings the estimate although it has fewer visits than the stored result, and
/// the analysis goes on.
#[test]
fn kata_estimate_turned_on_while_analysing_shows_the_next_output() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
    answer_all(&mut wb, &world, id);
    out(&mut wb, id, "info move B2 visits 500 winrate 0.6 scoreLead 2 prior 0.2 order 0 pv B2");

    assert!(wb.toggle_kata_estimate().unwrap());
    let sent = answer_all(&mut wb, &world, id);
    assert_eq!(analyses_with_ownership(&sent), 1, "{sent:?}");
    out(&mut wb, id, &estimate_line(20));
    let v = wb.view(false);
    assert_eq!(v.kata_estimate.ownership.as_ref().map(Vec::len), Some(25));
    assert_eq!(v.analysis.unwrap().visits, 500);
    assert!(v.engine.analysing);
    assert!(answer_all(&mut wb, &world, id).is_empty(), "the analysis goes on");
}

/// `.` and the bottom-bar toggle need a KataGo foreground engine.
#[test]
fn kata_estimate_toggle_needs_katago() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world)), Vec::new());
    assert!(!wb.toggle_kata_estimate().unwrap());
    assert!(!wb.view(false).kata_estimate.state.shown);
}

/// 记录选点信息到评论中: while an engine analyses, the comment pane shows the move's comment
/// with its analysis summary, before its own result the previous move's; turned off, or for
/// the root, the comment alone. The document is not changed by showing it.
#[test]
fn the_comment_pane_shows_the_analysis_summary_like_java() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[19]KM[7.5]C[root];B[pd]C[first];W[dp])");
    analyse(
        &mut wb,
        &world,
        id,
        "info move D4 visits 30 winrate 0.55 scoreLead 2 prior 0.2 order 0 pv D4",
    );
    assert_eq!(wb.view(false).comment_with_analysis, None, "not for the root");
    wb.navigate(Navigation::Forward(1));
    analyse(
        &mut wb,
        &world,
        id,
        "info move D4 visits 40 winrate 0.52 scoreLead 0.5 prior 0.2 order 0 pv D4",
    );
    let shown = wb.view(false).comment_with_analysis.expect("summary while analysing");
    assert!(shown.starts_with("first\n") && shown.contains("KataGo / 40"), "{shown}");
    // Move 2 has no comment and no result yet: the previous move's is shown meanwhile.
    wb.navigate(Navigation::Forward(1));
    answer_all(&mut wb, &world, id);
    assert_eq!(wb.view(false).comment_with_analysis.as_deref(), Some(shown.as_str()));
    let revision = wb.document().revision;
    let node = wb.view(false).position.node;
    assert_eq!(wb.document().record.node(node).comment, "");
    wb.set_append_winrate_to_comment(false).unwrap();
    assert_eq!(wb.view(false).comment_with_analysis, None);
    assert_eq!(wb.document().revision, revision);
}

/// Each move is evaluated against the analysis of the position it was played in (match rank,
/// share, AI match, the mover's win-rate and score change), and AI总评分 averages the shares of
/// each side's evaluated moves up to here and the move played from here.
#[test]
fn moves_are_evaluated_against_the_analysis_before_them() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[19]KM[7.5];B[pd];W[dp];B[pp])");
    // Root: Black to move; Q16 (pd) is the second candidate with half the most visits.
    analyse(&mut wb, &world, id, "info move D4 visits 100 winrate 0.55 scoreLead 2 prior 0.2 order 0 pv D4 info move Q16 visits 50 winrate 0.5 scoreLead 1 prior 0.1 order 1 pv Q16");
    wb.navigate(Navigation::Forward(1));
    // After B Q16, White to move: 52 % and +0.5 for White.
    analyse(
        &mut wb,
        &world,
        id,
        "info move D4 visits 80 winrate 0.52 scoreLead 0.5 prior 0.2 order 0 pv D4",
    );
    wb.navigate(Navigation::Forward(1));
    // After W D4 (White's best), Black to move; D4 is now occupied, so not analysed further.

    let v = wb.view(false);
    let stats = v.statistics;
    let first = stats.moves.iter().find(|e| e.move_number == 1).unwrap();
    assert_eq!(
        (first.mover, first.matched, first.share, first.match_ai, first.best),
        (Stone::Black, Some(2), 0.5, true, false)
    );
    // Black had 55 %; White now has 52 %, so Black kept 48 %: -7 points. Score: +2 → -0.5.
    assert!((first.winrate_change.unwrap() - -7.0).abs() < 1e-9);
    assert!((first.score_change.unwrap() - -2.5).abs() < 1e-9);
    let second = stats.moves.iter().find(|e| e.move_number == 2).unwrap();
    assert_eq!(
        (second.mover, second.matched, second.share, second.best),
        (Stone::White, Some(1), 1.0, true)
    );
    assert_eq!(second.winrate_change, None, "the position after it has no analysis");
    assert!(
        stats.moves.iter().all(|e| e.move_number != 3),
        "move 3's position has no analysis"
    );
    assert_eq!((stats.ai_score_black, stats.ai_score_white), (Some(50.0), Some(100.0)));

    // Back at the root only the move played from here counts.
    wb.navigate(Navigation::First);
    let stats = wb.view(false).statistics;
    assert_eq!((stats.ai_score_black, stats.ai_score_white), (Some(50.0), None));

    // Fewer than 20 % of the most visits is no AI match, whatever the rank.
    let strict = DisplaySettings {
        match_ai_percents_playouts: 60.0,
        ..wb.config().display.clone()
    };
    wb.set_display_settings(strict).unwrap();
    let first = wb
        .view(false)
        .statistics
        .moves
        .into_iter()
        .find(|e| e.move_number == 1)
        .unwrap();
    assert!(!first.match_ai);

    // 统计 上一手: against the parent's analysis, else two moves back.
    wb.navigate(Navigation::Forward(1));
    let last = wb.view(false).statistics.last_move.unwrap();
    assert!((last.winrate - -7.0).abs() < 1e-9 && (last.score.unwrap() - -2.5).abs() < 1e-9);
    wb.navigate(Navigation::Forward(1));
    assert_eq!(
        wb.view(false).statistics.last_move,
        None,
        "the current position is not analysed"
    );
    wb.navigate(Navigation::Forward(1));
    // After B Q4 (move 3), White to move: 45 % and -1 for White; move 2's position has none.
    analyse(
        &mut wb,
        &world,
        id,
        "info move C3 visits 40 winrate 0.45 scoreLead -1 prior 0.2 order 0 pv C3",
    );
    let last = wb.view(false).statistics.last_move.unwrap();
    assert!((last.winrate - 7.0).abs() < 1e-9 && (last.score.unwrap() - 1.5).abs() < 1e-9);
}

/// The win-rate reading the statistics bar, 黑白胜率大字 and the players' names share: Black's
/// win rate from the current position's analysis, turned round when White is to move; while that
/// is missing, from the previous position, then the one before (and then marked as not the
/// current position's own); further back, none.
#[test]
fn the_win_rate_reading_falls_back_two_positions_and_is_blacks() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    open(&mut wb, "(;SZ[19]KM[7.5];B[pd];W[dp];B[pp];W[dd])");
    let reading = |wb: &mut Workbench| wb.view(false).statistics.reading;
    let node = |wb: &mut Workbench| wb.view(false).position.node;
    assert_eq!(reading(&mut wb), None, "nothing analysed");

    // Root, Black to move: 55 %.
    analyse(&mut wb, &world, id, "info move D4 visits 100 winrate 0.55 scoreLead 2 prior 0.2 order 0 pv D4");
    let root = node(&mut wb);
    let r = reading(&mut wb).unwrap();
    assert_eq!((r.node, r.current), (root, true));
    assert!((r.black - 55.0).abs() < 1e-9);

    // After B Q16, not analysed yet: the root's, not current.
    wb.navigate(Navigation::Forward(1));
    answer_all(&mut wb, &world, id);
    let r = reading(&mut wb).unwrap();
    assert_eq!((r.node, r.current), (root, false));
    assert!((r.black - 55.0).abs() < 1e-9);
    // White to move with 52 %: Black has 48 %.
    analyse(&mut wb, &world, id, "info move D4 visits 80 winrate 0.52 scoreLead 0.5 prior 0.2 order 0 pv D4");
    let first = node(&mut wb);
    let r = reading(&mut wb).unwrap();
    assert_eq!((r.node, r.current), (first, true));
    assert!((r.black - 48.0).abs() < 1e-9);

    // One and two positions on without analysis: still move 1's.
    for _ in 0..2 {
        wb.navigate(Navigation::Forward(1));
        answer_all(&mut wb, &world, id);
        let r = reading(&mut wb).unwrap();
        assert_eq!((r.node, r.current), (first, false));
        assert!((r.black - 48.0).abs() < 1e-9);
    }
    // Three on: none.
    wb.navigate(Navigation::Forward(1));
    answer_all(&mut wb, &world, id);
    assert_eq!(reading(&mut wb), None);

    // Back to an analysed position: its own again.
    wb.navigate(Navigation::First);
    assert_eq!(reading(&mut wb).map(|r| (r.node, r.current)), Some((root, true)));
}

/// 终局点目 pauses analysis while scoring, counts areas with the user's dead-stone and 不计入
/// marks (a stone toggles its colour's stones reachable through empty points), follows the
/// rules choice and komi, writes the result into RE, and resumes analysis when it ends.
#[test]
fn scoring_counts_marked_positions_and_returns_analysis() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let (mut wb, id) = started(dir.path(), &world);
    // 5x5: Black owns columns a-b, White columns d-e, c is the border; a White stone sits in
    // Black's area at aa and a Black one in White's at ee.
    open(
        &mut wb,
        "(;SZ[5]KM[0.5]AB[ba][bb][bc][bd][be][ee]AW[da][db][dc][dd][de][aa])",
    );
    answer_all(&mut wb, &world, id);
    assert!(!wb.view(false).engine.paused);

    wb.score(ScoreCommand::Toggle).unwrap();
    let v = wb.view(false);
    assert!(v.engine.paused, "scoring pauses analysis");
    let s = v.score.expect("scoring");
    // Nothing marked: the c column touches both colours, as do a1..a5 and e1..e5 next to the
    // intruders, so only the regions bordered by one colour count.
    let at = |s: &lizzie_core::api::ScoreView, x: u16, y: u16| s.points[y as usize * 5 + x as usize];
    assert_eq!(at(&s, 2, 2).owner, None);
    assert_eq!((s.black_alive, s.white_alive), (6, 6));

    // White aa is dead, Black ee is dead.
    wb.score(ScoreCommand::Point {
        point: Point { x: 0, y: 0 },
    })
    .unwrap();
    wb.score(ScoreCommand::Point {
        point: Point { x: 4, y: 4 },
    })
    .unwrap();
    let s = wb.view(false).score.unwrap();
    assert!(at(&s, 0, 0).dead && at(&s, 4, 4).dead);
    assert_eq!(at(&s, 0, 2).owner, Some(Stone::Black));
    assert_eq!(at(&s, 4, 2).owner, Some(Stone::White));
    // Area: Black 5 stones + 5 points (a column incl. the dead White stone), White likewise
    // plus komi 0.5.
    assert_eq!(
        (s.black_alive, s.black_points, s.white_alive, s.white_points),
        (5, 5, 5, 5)
    );
    assert_eq!((s.black_captures, s.white_captures), (1, 1));
    assert_eq!((s.black_total, s.white_total, s.result.as_str()), (10.0, 10.5, "W+0.5"));

    // 不计入 on a1 (an empty Black point) leaves it out.
    wb.score(ScoreCommand::Point {
        point: Point { x: 0, y: 4 },
    })
    .unwrap();
    let s = wb.view(false).score.unwrap();
    assert!(at(&s, 0, 4).excluded);
    assert_eq!(s.black_points, 4);

    // Territory: points less the prisoners the other side took.
    let territory = DisplaySettings {
        territory_scoring: true,
        ..wb.config().display.clone()
    };
    wb.set_display_settings(territory).unwrap();
    let s = wb.view(false).score.unwrap();
    assert_eq!((s.black_total, s.white_total), (4.0 - 1.0, 5.0 - 1.0 + 0.5));

    wb.score(ScoreCommand::Confirm).unwrap();
    let v = wb.view(false);
    assert_eq!(wb.document().record.info.result, "W+1.5");
    assert!(v.document.unsaved, "the result is a content change");

    wb.score(ScoreCommand::Recalculate).unwrap();
    let s = wb.view(false).score.unwrap();
    assert!(!at(&s, 0, 0).dead, "recalculating starts from the stones again");

    wb.score(ScoreCommand::Toggle).unwrap();
    let v = wb.view(false);
    assert!(
        v.score.is_none() && !v.engine.paused,
        "leaving scoring resumes analysis"
    );
}

/// Kata形势 is one choice for all engines: a switch, a restart, a retry after a failed start and
/// an engine that cannot report ownership leave it as it is, on or off, and the next KataGo is
/// asked for ownership again.
#[test]
fn changing_the_engine_keeps_the_kata_estimate_choice() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::default();
    let mut wb = Workbench::new(storage(dir.path()), None, Box::new(FakeLauncher(world.clone())), Vec::new());
    wb.set_auto_quick_analyze(false).unwrap();
    // Every switch starts its engine anew, so the one served is the one started last.
    let analysis = AnalysisSettings { fast_engine_change: false, ..wb.config().engine.analysis.clone() };
    wb.set_analysis_settings(analysis).unwrap();
    let profile = |name: &str, command: &str| EngineProfile { name: name.into(), command: command.into(), ..EngineProfile::default() };
    let entries = vec![profile("A", "/opt/katago gtp"), profile("B", "/opt/katago2 gtp"), profile("C", "/opt/leelaz --gtp")];
    wb.save_engine_settings(entries, EngineStartup::Default).unwrap();
    let serve_latest = |wb: &mut Workbench, name: &str, list: &str| {
        let id = world.0.lock().unwrap().last().unwrap().0;
        serve_as(wb, &world, id, name, list)
    };
    wb.start_engines();
    serve_latest(&mut wb, "KataGo", KATA);
    open(&mut wb, "(;SZ[5]KM[7.5];B[cc];W[dd])");
    serve_latest(&mut wb, "KataGo", KATA);

    let check = |wb: &mut Workbench, index: u32, name: &str, list: &str, shown: bool| {
        let sent = serve_latest(wb, name, list);
        let v = wb.view(false);
        let seat = v.engine.foreground.expect("an engine in the seat");
        assert_eq!((seat.index, seat.ready), (index, true));
        assert_eq!(v.kata_estimate.state.shown, shown, "engine {index}");
        assert!(analyses(&sent).count() > 0, "engine {index} analyses: {sent:?}");
        let asked = analyses_with_ownership(&sent) > 0;
        assert_eq!(asked, shown && name == "KataGo", "engine {index}: {sent:?}");
    };
    for shown in [true, false] {
        assert!(wb.toggle_kata_estimate().unwrap());
        serve_latest(&mut wb, "KataGo", KATA);
        for (index, name, list) in [(1, "KataGo", KATA), (2, "LeelaZero", LZ), (0, "KataGo", KATA)] {
            assert!(wb.switch_engine(index).unwrap());
            check(&mut wb, index, name, list, shown);
        }
        assert!(wb.restart_engine().unwrap());
        check(&mut wb, 0, "KataGo", KATA, shown);

        // B ends while it starts; the failure dialog's retry switches to it again.
        assert!(wb.switch_engine(1).unwrap());
        let failed = world.0.lock().unwrap().last().unwrap().0;
        wb.engine_input(failed, EngineInput::Exited(Some(1)));
        assert_eq!(wb.view(false).kata_estimate.state.shown, shown, "B failed");
        assert!(wb.switch_engine(1).unwrap());
        assert_ne!(world.0.lock().unwrap().last().unwrap().0, failed, "started anew");
        check(&mut wb, 1, "KataGo", KATA, shown);
        assert!(wb.switch_engine(0).unwrap());
        check(&mut wb, 0, "KataGo", KATA, shown);
    }
}

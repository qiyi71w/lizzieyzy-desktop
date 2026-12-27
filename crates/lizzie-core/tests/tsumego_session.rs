//! Integration tests for the reversible 死活分析 (tsumego analysis) session core:
//! 1. Atomic snapshot isolation & restoration across primary/secondary engines, branches, comments,
//!    marks, metadata, cursor, komi, komi_changed, rules, pause state, search region and caches.
//! 2. 改题 editing commands, declarative engine pause and smart entry routing.
//! 3. The wall derived from pure 原题面, repeated frame updates without accumulating prior wall
//!    stones, `allow_box_only` (default off, covers problem + ko threats when on), and 改题 round-trips.
//! 4. 保留到主棋盘 (试下 & 改题 + undo/unsaved), 另存为 SGF, and 仅导出原题面 SGF.
//! 5. Five mutual-exclusion refusals, and every way of leaving: none asks about the problem, a
//!    question or failure about the record keeps the session, and 回到上一题 brings the problem back.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lizzie_core::api::*;
use lizzie_core::browse::Navigation;
use lizzie_core::engine::gtp::{self, LaunchSpec};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::{self, sgf};
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::record::{BoardSize, GameRecord, GameType, MarkKind, NodeId, NodeKind, Point, RecordFormat, Stone, StoneChange, ROOT};
use lizzie_core::settings::{
    self, Config, GameSettings, HumanSlTrainingSettings, MatchSettings, Storage, TsumegoFrameSettings,
};
use lizzie_core::online::HttpReply;
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::{build_frame, FrameOptions, TsumegoAttacker, TsumegoKoThreat};
use lizzie_core::workbench::{OpenOrigin, Workbench};

// ---------------------------------------------------------------------------- scripted GTP world

#[derive(Default)]
struct Process {
    id: InstanceId,
    sent: Vec<String>,
    dead: bool,
    rules: String,
}

#[derive(Clone, Default)]
struct World(Arc<Mutex<Vec<Process>>>);

struct Io(World, InstanceId);

impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.0
             .0
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.id == self.1)
            .unwrap()
            .sent
            .push(line.into());
        Ok(())
    }

    fn terminate(self: Box<Self>) {
        self.0
             .0
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.id == self.1)
            .unwrap()
            .dead = true;
    }
}

impl Launcher for World {
    fn launch(&self, id: InstanceId, _spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        self.0.lock().unwrap().push(Process {
            id,
            rules: KATA_RULES.into(),
            ..Process::default()
        });
        Ok(Box::new(Io(self.clone(), id)))
    }
}

impl World {
    fn set_rules(&self, id: InstanceId, rules: String) {
        self.0
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap()
            .rules = rules;
    }

    fn rules(&self, id: InstanceId) -> String {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .rules
            .clone()
    }
    fn take(&self, id: InstanceId) -> Vec<String> {
        std::mem::take(
            &mut self
                .0
                .lock()
                .unwrap()
                .iter_mut()
                .find(|p| p.id == id)
                .unwrap()
                .sent,
        )
    }

    fn launched(&self) -> Vec<InstanceId> {
        self.0.lock().unwrap().iter().map(|p| p.id).collect()
    }

    fn dead(&self, id: InstanceId) -> bool {
        self.0.lock().unwrap().iter().find(|p| p.id == id).unwrap().dead
    }
}

const KATA_COMMANDS: &str = "name\nversion\nlist_commands\nkomi\nget_komi\nboardsize\nclear_board\nplay\nundo\nset_position\n\
kata-analyze\nkata-set-rules\nkata-get-rules\nkata-get-param\nkata-set-param\nkata-time_settings\ngenmove\n\
fixed_handicap\nplace_free_handicap\nrectangular_boardsize\nstop";
const LZ_COMMANDS: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nlz-analyze\ngenmove\nstop";
const KATA_RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;

fn info_line(mv: &str, visits: u64, winrate: f64, score_lead: f64) -> String {
    format!(
        "info move {mv} visits {visits} winrate {winrate} scoreMean {score_lead} scoreLead {score_lead} prior 0.2 order 0 pv {mv} D4 rootInfo visits {visits}"
    )
}

struct Harness {
    wb: Workbench,
    world: World,
    dir: tempfile::TempDir,
    clock: Instant,
    /// What the scripted engines answer to `name`.
    engine_name: &'static str,
    /// What the scripted engines answer to `version`.
    engine_version: &'static str,
    /// The second engine launched answers as Leela Zero (no rules commands).
    leela_secondary: bool,
    /// What the next `kata-analyze` is refused with.
    reject_next_kata_analysis: Option<&'static str>,
    komi: String,
}

impl Harness {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data"));
        let mut config = Config::default();
        let analysis = dir.path().join("katago");
        std::fs::write(&analysis, b"stand-in").unwrap();
        config.analysis_engine.command = format!(
            "\"{}\" analysis -config /fake/analysis.cfg -model /fake/main.bin.gz",
            analysis.display()
        );
        config.analysis_engine.command_customized = true;
        let human = dir.path().join("human.bin.gz");
        std::fs::File::create(&human).unwrap().set_len(1024 * 1024 + 1).unwrap();
        config.human_sl.model_path = Some(human.to_string_lossy().into_owned());
        settings::save_json(&storage.config_file, &config).unwrap();

        let world = World::default();
        let mut wb = Workbench::new(storage, None, Box::new(world.clone()), vec![]);
        wb.set_auto_quick_analyze(false).unwrap();
        wb.set_edit_settings(lizzie_core::settings::EditSettings {
            show_new_board_hint: false,
            ..wb.config().edit.clone()
        })
        .unwrap();
        let kata = format!("/opt/katago gtp -config {}", dir.path().join("gtp.cfg").display());
        wb.save_engine_settings(
            vec![
                EngineProfile {
                    id: "kata-1".into(),
                    name: "KataPrimary".into(),
                    command: kata.clone(),
                    ..EngineProfile::default()
                },
                EngineProfile {
                    id: "kata-2".into(),
                    name: "KataSecondary".into(),
                    command: kata,
                    ..EngineProfile::default()
                },
            ],
            EngineStartup::Default,
        )
        .unwrap();
        Harness {
            wb,
            world,
            dir,
            clock: Instant::now(),
            engine_name: "KataGo",
            engine_version: "1.16.4",
            leela_secondary: false,
            reject_next_kata_analysis: None,
            komi: String::new(),
        }
    }

    fn start_primary(&mut self) -> InstanceId {
        self.wb.start_engines();
        let id = self.world.launched()[0];
        self.serve_gtp(id);
        id
    }

    fn enable_double_engine(&mut self) -> InstanceId {
        self.wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
        self.wb.switch_secondary_engine(1).unwrap();
        let id = *self.world.launched().last().unwrap();
        self.serve_gtp(id);
        id
    }

    /// Answers all queued GTP commands for `id` (matching `tests/engine.rs`) and returns the
    /// command strings without their GTP numeric ids.
    fn serve_gtp(&mut self, id: InstanceId) -> Vec<String> {
        let mut seen = Vec::new();
        loop {
            let lines = self.world.take(id);
            if lines.is_empty() {
                return seen;
            }
            for line in lines {
                // Reading a new command closes any open analysis stream with a blank line.
                self.feed(id, "");
                let (gtp_id, cmd) = match line.split_once(' ') {
                    Some((tok, rest)) if !tok.is_empty() && tok.chars().all(|c| c.is_ascii_digit()) => {
                        (Some(tok.to_string()), rest.trim().to_string())
                    }
                    _ => (None, line.trim().to_string()),
                };
                let name = cmd.split_whitespace().next().unwrap_or("");
                let leela = self.leela_secondary && self.world.launched().get(1) == Some(&id);
                match name {
                    "kata-analyze" if self.reject_next_kata_analysis.is_some() => {
                        let reason = self.reject_next_kata_analysis.take().unwrap();
                        self.feed(id, &format!("?{} {reason}", gtp_id.unwrap()));
                        self.feed(id, "");
                    }
                    "kata-analyze" | "lz-analyze" => {
                        if let Some(gid) = gtp_id {
                            self.feed(id, &format!("={gid}"));
                        }
                    }
                    _ => {
                        let rules_reply;
                        let body = match name {
                            "name" if leela => "Leela Zero",
                            "name" => self.engine_name,
                            "version" => self.engine_version,
                            "list_commands" if leela || self.engine_name == "Leela Zero" => LZ_COMMANDS,
                            "list_commands" => KATA_COMMANDS,
                            "kata-set-rules" => {
                                if let Some(arg) = cmd.strip_prefix("kata-set-rules ") {
                                    self.world.set_rules(id, arg.trim().to_string());
                                }
                                ""
                            }
                            "kata-get-rules" => {
                                rules_reply = self.world.rules(id);
                                &rules_reply
                            }
                            "kata-get-param" if cmd.ends_with("analysisIgnorePreRootHistory") => "true",
                            "komi" => {
                                self.komi = cmd[5..].to_string();
                                ""
                            }
                            "get_komi" => self.komi.as_str(),
                            "genmove" => "D4",
                            _ => "",
                        };
                        match gtp_id {
                            Some(gid) => self.feed(id, &format!("={gid} {body}")),
                            None => self.feed(id, &format!("= {body}")),
                        }
                        self.feed(id, "");
                    }
                }
                seen.push(cmd);
            }
        }
    }

    fn feed(&mut self, id: InstanceId, line: &str) {
        self.clock += Duration::from_millis(5);
        self.wb
            .engine_input_at(id, EngineInput::Stdout(line.to_string()), self.clock);
    }

    fn open_sgf(&mut self, sgf_text: &str) {
        let path = self.dir.path().join("record.sgf");
        std::fs::write(&path, sgf_text).unwrap();
        let ticket = self.wb.begin_open(OpenOrigin::File {
            path: path.to_string_lossy().into_owned(),
            source: OpenSource::Chooser,
        });
        let parsed = formats::parse(RecordFormat::Sgf, sgf_text).map(|r| (RecordFormat::Sgf, r));
        assert!(self.wb.complete_open(ticket, parsed));
    }

    /// Runs a command through `game_gate` then the workbench handler, mirroring `src-tauri/src/lib.rs`.
    fn dispatch(&mut self, command: Command) -> CommandResult {
        if let Some(gated) = self.wb.game_gate(&command) {
            return gated;
        }
        match command {
            Command::Tsumego { op } => self.wb.tsumego(op).unwrap(),
            Command::Edit { op } => self.wb.edit(op).unwrap(),
            Command::ToggleAnalysis => {
                if self.wb.toggle_analysis().unwrap() {
                    CommandResult::Done
                } else {
                    CommandResult::Unchanged
                }
            }
            Command::Game { op } => self.wb.game(op).unwrap(),
            Command::Match { op } => self.wb.engine_match(op).unwrap(),
            Command::HumanSl { op } => self.wb.human_sl(op).unwrap(),
            Command::Region { op } => {
                if self.wb.region(op).unwrap() {
                    CommandResult::Done
                } else {
                    CommandResult::Unchanged
                }
            }
            Command::OpenRecord { path, source } => {
                let ticket = self.wb.begin_open(OpenOrigin::File { path: path.clone(), source });
                let text = std::fs::read_to_string(&path).unwrap();
                let parsed = formats::parse(RecordFormat::Sgf, &text).map(|r| (RecordFormat::Sgf, r));
                self.wb.complete_open(ticket, parsed);
                CommandResult::OpenStarted { ticket }
            }
            Command::ChooseAndOpenRecord => CommandResult::OpenStarted { ticket: 999 },
            Command::PasteRecord { confirmed } => match self.wb.begin_paste("(;GM[1]SZ[19];B[dd])", confirmed) {
                Ok(ticket) => {
                    let parsed = Workbench::read_clipboard_record("(;GM[1]SZ[19];B[dd])");
                    self.wb.complete_open(ticket, parsed);
                    CommandResult::OpenStarted { ticket }
                }
                Err(res) => res,
            },
            Command::StartWholeGameAnalysis { visits } => match self.wb.start_whole_game_analysis(visits).unwrap() {
                Ok(true) => CommandResult::Done,
                Ok(false) => CommandResult::Unchanged,
                Err(message_key) => CommandResult::Refused { message_key },
            },
            Command::StartAutoAnalysis { settings } => match self.wb.start_auto_analysis(settings).unwrap() {
                Ok(true) => CommandResult::Done,
                Ok(false) => CommandResult::Unchanged,
                Err(message_key) => CommandResult::Refused {
                    message_key: message_key.into(),
                },
            },
            Command::SetKomi { komi } => {
                if self.wb.set_komi(komi).unwrap() {
                    CommandResult::Done
                } else {
                    CommandResult::Unchanged
                }
            }
            other => panic!("unhandled test command: {other:?}"),
        }
    }
}

fn node_stamps(rec: &GameRecord) -> HashMap<NodeId, u64> {
    rec.nodes().map(|(id, n)| (id, n.stamp)).collect()
}

fn frame_settings(wall_distance: i32, allow_box_only: bool) -> TsumegoFrameSettings {
    TsumegoFrameSettings {
        attacker: TsumegoAttacker::Auto,
        ko_threat: TsumegoKoThreat::Both,
        wall_distance,
        allow_box_only,
    }
}

// ---------------------------------------------------------------------------- 1. Atomic restoration

const RICH_RECORD: &str = "(;GM[1]SZ[19]KM[5.5]RU[japanese]PB[Alpha]PW[Beta]RE[B+2.5]DT[2026-12-11]C[root note]\
    AB[cc][dc][ec][cd][ed][ce]AW[dd][de]\
    ;B[ee]C[branch junction]TR[dd]LB[ee:A]\
    (;W[df]C[main line];B[ef])\
    (;W[fd]C[side variation];B[fe]))";

/// 返回原谱.
fn back(h: &mut Harness) -> CommandResult {
    study_op(h, TsumegoCommand::Exit)
}

#[test]
fn exit_atomically_restores_record_stamps_komi_rules_pause_region_and_dual_caches() {
    for start_paused in [false, true] {
        let mut h = Harness::new();
        h.open_sgf(RICH_RECORD);
        let fg = h.start_primary();
        let sec = h.enable_double_engine();

        // After enabling double engine, serve both engines so both confirm `RU[japanese]`.
        h.serve_gtp(fg);
        h.serve_gtp(sec);

        // Navigate to the branch junction (move 1, has comments, marks and 2 child branches).
        assert!(h.wb.navigate(Navigation::Forward(1)));
        let origin_cursor = h.wb.cursor();
        assert_ne!(origin_cursor, ROOT);

        // Apply manual komi (sets komi_changed = true) and a kept allow search region.
        assert!(h.wb.set_komi(8.5).unwrap());
        let region_from = Point { x: 2, y: 2 };
        let region_to = Point { x: 4, y: 4 };
        assert!(h
            .wb
            .region(RegionCommand::Select {
                allow: true,
                from: region_from,
                to: region_to,
            })
            .unwrap());
        h.serve_gtp(fg);
        h.serve_gtp(sec);

        // Populate both primary and secondary engine analysis caches on the origin position.
        h.feed(fg, &info_line("D14", 120, 0.63, 4.2));
        h.feed(sec, &info_line("F16", 85, 0.58, 2.7));

        // Also cache analysis on a side-variation node to verify multi-node cache preservation.
        let side_branch = h.wb.document().record.node(origin_cursor).children[1];
        assert!(h.wb.goto_node(side_branch).unwrap());
        h.serve_gtp(fg);
        h.serve_gtp(sec);
        h.feed(fg, &info_line("G15", 77, 0.44, -1.5));
        h.feed(sec, &info_line("H15", 66, 0.46, -1.1));
        assert!(h.wb.goto_node(origin_cursor).unwrap());
        h.serve_gtp(fg);
        h.serve_gtp(sec);

        if start_paused {
            assert!(h.wb.toggle_analysis().unwrap());
            h.serve_gtp(fg);
            h.serve_gtp(sec);
        }

        // Snapshot everything before entering 死活分析.
        let before_view = h.wb.view(true);
        let before_doc_id = h.wb.document().id;
        let before_rev = h.wb.document().revision;
        let before_path = h.wb.document().path.clone();
        let before_stamps = node_stamps(&h.wb.document().record);
        let before_rules = before_view.engine.session_rules.clone();
        let before_region = before_view.region.clone();
        let before_primary_visits = before_view.analysis.as_ref().unwrap().visits;
        let before_secondary_visits = before_view
            .secondary
            .as_ref()
            .unwrap()
            .analysis
            .as_ref()
            .unwrap()
            .visits;
        assert_eq!(before_primary_visits, 120);
        assert_eq!(before_secondary_visits, 85);
        assert_eq!(before_view.engine.paused, start_paused);
        let before_secondary_rules = h.world.rules(sec);
        assert!(!before_region.points.is_empty());

        // Enter 死活分析 → edit problem → start analysis → play trial moves → change komi/rules →
        // produce live engine outputs on the session document.
        let entered = h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter });
        assert_eq!(
            entered,
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::Trial
            }
        );
        assert!(h.wb.tsumego_active());
        assert_ne!(h.wb.document().id, before_doc_id);
        h.serve_gtp(fg);
        let mut second = h.serve_gtp(sec);
        assert_eq!(study_op(&mut h, TsumegoCommand::EditProblem), CommandResult::Done);

        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: Point { x: 1, y: 1 },
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
        let applied = wall_up(&mut h);
        assert!(matches!(applied, CommandResult::TsumegoFrameApplied { .. }));
        h.serve_gtp(fg);
        second.extend(h.serve_gtp(sec));
        // Feed live analysis on the session doc (different doc id!).
        h.feed(fg, &info_line("C15", 999, 0.91, 20.0));
        h.feed(sec, &info_line("C15", 888, 0.89, 18.0));
        // Change rules inside 试下 to verify `rules_changed_in_session` restoration on Exit.
        assert!(matches!(
            h.wb.set_kata_rules("chinese", 7.5, None, false).unwrap(),
            CommandResult::RulesApplied { .. }
        ));
        h.serve_gtp(fg);
        second.extend(h.serve_gtp(sec));
        // Play a trial move and flush its GTP commands before testing Exit.
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::Play {
                    point: Point { x: 1, y: 2 },
                    color: None,
                }
            }),
            CommandResult::Done
        );
        h.serve_gtp(fg);
        second.extend(h.serve_gtp(sec));
        assert!(!second.iter().any(|c| c.contains("analyze")), "only the foreground engine computes: {second:?}");
        assert_eq!(back(&mut h), CommandResult::Done);
        assert!(!h.wb.tsumego_active());

        // Late engine output from the closed session must not corrupt restored caches.
        h.feed(fg, &info_line("A19", 5000, 0.01, -99.0));
        h.feed(sec, &info_line("A19", 5000, 0.01, -99.0));

        let mut fg_cmds = h.serve_gtp(fg);
        let resumed = h.serve_gtp(sec);
        // Once both engines confirm the restored Japanese rules, the foreground engine resumes.
        fg_cmds.extend(h.serve_gtp(fg));
        let after_view = h.wb.view(true);

        assert!(
            fg_cmds.iter().any(|c| c.starts_with("kata-set-rules ")),
            "foreground engine must re-apply original record rules after in-session rule change: {fg_cmds:?}"
        );
        assert_eq!(h.world.rules(sec), before_secondary_rules, "the session's rules never reach the second engine");
        assert_eq!(resumed.iter().any(|c| c.starts_with("kata-analyze")), !start_paused, "{resumed:?}");

        assert_eq!(h.wb.document().id, before_doc_id);
        assert_eq!(h.wb.document().revision, before_rev);
        assert_eq!(h.wb.document().path, before_path);
        assert_eq!(h.wb.cursor(), origin_cursor);
        assert_eq!(node_stamps(&h.wb.document().record), before_stamps);
        assert_eq!(after_view.document.info.black, "Alpha");
        assert_eq!(after_view.document.info.white, "Beta");
        assert_eq!(after_view.document.info.result, "B+2.5");
        assert_eq!(after_view.position.comment, "branch junction");
        assert_eq!(after_view.position.marks.len(), 2);
        assert!(after_view
            .position
            .marks
            .iter()
            .any(|m| m.mark == MarkKind::Triangle));
        assert_eq!(h.wb.document().record.node(origin_cursor).children.len(), 2);
        assert_eq!(after_view.komi, 8.5);
        assert_eq!(after_view.engine.session_rules, before_rules);
        assert_eq!(after_view.engine.paused, start_paused);
        assert_eq!(after_view.region, before_region);
        assert_eq!(after_view.analysis.as_ref().unwrap().visits, 120);
        assert_eq!(
            after_view.secondary.as_ref().unwrap().analysis.as_ref().unwrap().visits,
            85
        );

        // Engine processes stayed alive throughout (no restarts/weight reloads).
        assert!(!h.world.dead(fg));
        assert!(!h.world.dead(sec));
        assert_eq!(h.world.launched().len(), 2);

        if !start_paused {
            assert!(
                fg_cmds.iter().any(|c| c.starts_with("kata-analyze ") && c.contains(" allow b ")),
                "restored unpaused session must resume with original search region: {fg_cmds:?}"
            );
        } else {
            assert!(
                !fg_cmds.iter().any(|c| c.starts_with("kata-analyze ")),
                "restored paused session must stay paused: {fg_cmds:?}"
            );
        }

        // Verify side variation's primary & secondary caches are intact too.
        assert!(h.wb.goto_node(side_branch).unwrap());
        let side_view = h.wb.view(false);
        assert_eq!(side_view.analysis.as_ref().unwrap().visits, 77);
        assert_eq!(
            side_view.secondary.as_ref().unwrap().analysis.as_ref().unwrap().visits,
            66
        );
    }
}

#[test]
fn undo_after_keeping_brings_the_record_back_with_both_engines_results() {
    // The rules chosen in the session, and whether the results made before it still count then.
    for (declared, analysed, chosen, counts) in [
        (true, false, None, true),
        (true, true, None, true),
        (true, true, Some("chinese"), true),
        (false, true, None, true),
        (false, true, Some("chinese"), false),
    ] {
        let case = format!("declared {declared}, analysed {analysed}, chosen {chosen:?}");
        let mut h = Harness::new();
        h.open_sgf(&if declared { RICH_RECORD.to_string() } else { RICH_RECORD.replace("RU[japanese]", "") });
        let fg = h.start_primary();
        let sec = h.enable_double_engine();
        let serve = |h: &mut Harness| {
            h.serve_gtp(fg);
            h.serve_gtp(sec);
            h.serve_gtp(fg)
        };
        serve(&mut h);
        assert!(h.wb.navigate(Navigation::Forward(1)));
        let junction = h.wb.cursor();
        let side = h.wb.document().record.node(junction).children[1];
        for (node, first, second) in [(side, 77, 66), (junction, 120, 85)] {
            assert!(h.wb.goto_node(node).unwrap());
            serve(&mut h);
            h.feed(fg, &info_line("G15", first, 0.44, -1.5));
            h.feed(sec, &info_line("H15", second, 0.46, -1.1));
        }
        assert!(h.wb.toggle_analysis().unwrap());
        serve(&mut h);
        let before = h.wb.record_text("LizzieYzy Next");
        let visits = |h: &mut Harness| {
            let v = h.wb.view(false);
            (v.analysis.map_or(0, |a| a.visits), v.secondary.and_then(|s| s.analysis).map_or(0, |a| a.visits))
        };
        assert_eq!(visits(&mut h), (120, 85), "{case}");

        study_op(&mut h, TsumegoCommand::Enter);
        study_op(&mut h, TsumegoCommand::EditProblem);
        study_op(&mut h, TsumegoCommand::ToggleProblemStone { point: Point { x: 1, y: 1 }, color: Stone::Black });
        if analysed {
            wall_up(&mut h);
            serve(&mut h);
            h.feed(fg, &info_line("C15", 999, 0.91, 20.0));
        }
        if let Some(rules) = chosen {
            assert!(matches!(h.wb.set_kata_rules(rules, 5.5, None, false).unwrap(), CommandResult::RulesApplied { .. }));
            serve(&mut h);
        }
        assert_eq!(study_op(&mut h, TsumegoCommand::KeepOnMainBoard), CommandResult::Done);
        serve(&mut h);
        let kept = visits(&mut h);
        let edit = |h: &mut Harness, op| assert_eq!(h.dispatch(Command::Edit { op }), CommandResult::Done, "{case}");
        edit(&mut h, EditCommand::UndoEdit);
        h.feed(fg, &info_line("A19", 5000, 0.01, -99.0));
        serve(&mut h);
        let undone = visits(&mut h);
        if !counts {
            assert!(undone.0 != 120 && undone.1 != 85, "{case}: {undone:?}");
            continue;
        }
        assert_eq!(h.wb.cursor(), junction, "{case}");
        assert_eq!(undone, (120, 85), "{case}");
        assert!(h.wb.goto_node(side).unwrap());
        assert_eq!(visits(&mut h), (77, 66), "{case}");
        assert!(h.wb.goto_node(junction).unwrap());
        assert_eq!(h.wb.record_text("LizzieYzy Next"), before, "{case}");

        // Redo shows nothing of the record's analysis on the kept problem, and undo works again.
        edit(&mut h, EditCommand::RedoEdit);
        let redone = visits(&mut h);
        assert!(redone == (0, 0) || redone == kept, "{case}: {redone:?}");
        edit(&mut h, EditCommand::UndoEdit);
        assert_eq!(h.wb.record_text("LizzieYzy Next"), before, "{case}");
    }
}

// ---------------------------------------------------------------------------- 2. 改题 editing & pause

#[test]
fn editing_phase_supports_all_commands_and_keeps_engines_paused() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    h.feed(fg, &info_line("Q16", 50, 0.5, 0.0));
    h.feed(sec, &info_line("Q16", 40, 0.5, 0.0));

    // Smart entry on empty board → 改题 (EditingEmpty), both engines paused without terminating.
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingEmpty
        }
    );
    let fg_enter = h.serve_gtp(fg);
    let sec_enter = h.serve_gtp(sec);
    assert!(fg_enter.iter().any(|c| c == "stop"), "{fg_enter:?}");
    assert!(sec_enter.iter().any(|c| c == "stop"), "{sec_enter:?}");
    assert!(!h.world.dead(fg));
    assert!(!h.world.dead(sec));

    let v0 = h.wb.view(false);
    let ts0 = v0.tsumego.as_ref().unwrap();
    assert_eq!(ts0.phase, TsumegoPhase::Editing);
    assert!(!v0.engine.analysing);

    // 1. Place black on empty, overwrite with white, place another black, delete same-color white.
    let p1 = Point { x: 2, y: 2 };
    let p2 = Point { x: 3, y: 2 };
    let p3 = Point { x: 2, y: 3 };
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone { point: p1, color: Stone::Black }
        }),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().record.position(ROOT).at(p1), Some(Stone::Black));
    // Opposite color overwrites.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone { point: p1, color: Stone::White }
        }),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().record.position(ROOT).at(p1), Some(Stone::White));
    // Same color deletes.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone { point: p1, color: Stone::White }
        }),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().record.position(ROOT).at(p1), None);

    // Build an asymmetric 3-stone L-shape to verify alignment & nudging.
    for (pt, color) in [(p1, Stone::Black), (p2, Stone::Black), (p3, Stone::White)] {
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone { point: pt, color }
            }),
            CommandResult::Done
        );
    }

    // Only the problem is on the board.
    let v1 = h.wb.view(false);
    let ts1 = v1.tsumego.as_ref().unwrap();
    assert_eq!(ts1.problem_stone_count, 3);
    assert_eq!(
        v1.position.stones.iter().filter(|s| s.is_some()).count(),
        3,
        "displayed board in 改题 must contain only pure 原题面 stones"
    );

    // Set side to play.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SetProblemToPlay { color: Stone::White }
        }),
        CommandResult::Done
    );
    let v_side = h.wb.view(false);
    assert_eq!(v_side.tsumego.as_ref().unwrap().problem_to_play, Stone::White);
    assert_eq!(v_side.position.to_play, Stone::White);

    // All 5 anchor alignments preserve relative geometry & exact stone count.
    let expected_origins = [
        (TsumegoAnchor::TopLeft, (0u16, 0u16)),
        (TsumegoAnchor::TopRight, (17, 0)),
        (TsumegoAnchor::BottomLeft, (0, 17)),
        (TsumegoAnchor::BottomRight, (17, 17)),
        (TsumegoAnchor::Center, (8, 8)),
    ];
    for (anchor, (ox, oy)) in expected_origins {
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::AlignProblem { anchor }
            }),
            CommandResult::Done,
            "anchor {anchor:?}"
        );
        let pos = h.wb.document().record.position(ROOT);
        assert_eq!(pos.stones.iter().filter(|s| s.is_some()).count(), 3);
        assert_eq!(pos.at(Point { x: ox, y: oy }), Some(Stone::Black));
        assert_eq!(pos.at(Point { x: ox + 1, y: oy }), Some(Stone::Black));
        assert_eq!(pos.at(Point { x: ox, y: oy + 1 }), Some(Stone::White));
    }

    // Single-step nudge works in bounds and refuses out-of-bounds without truncating stones.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::AlignProblem {
                anchor: TsumegoAnchor::TopLeft
            }
        }),
        CommandResult::Done
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::NudgeProblem { dx: -1, dy: 0 }
        }),
        CommandResult::Unchanged,
        "nudging past left edge must refuse without dropping stones"
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::NudgeProblem { dx: 1, dy: 2 }
        }),
        CommandResult::Done
    );
    let nudged = h.wb.document().record.position(ROOT);
    assert_eq!(nudged.at(Point { x: 1, y: 2 }), Some(Stone::Black));
    assert_eq!(nudged.at(Point { x: 2, y: 2 }), Some(Stone::Black));
    assert_eq!(nudged.at(Point { x: 1, y: 3 }), Some(Stone::White));

    // The wall's parameters are 试下's.
    assert_eq!(
        study_op(&mut h, TsumegoCommand::SetFrameSettings { settings: frame_settings(2, false) }),
        CommandResult::Unchanged
    );

    // ClearProblem empties 原题面.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ClearProblem
        }),
        CommandResult::Done
    );
    let cleared = h.wb.view(false);
    assert_eq!(cleared.tsumego.as_ref().unwrap().problem_stone_count, 0);

    // Neither engine analysed a single time during all 改题 edits.
    let fg_during = h.serve_gtp(fg);
    let sec_during = h.serve_gtp(sec);
    assert!(!fg_during.iter().any(|c| c.starts_with("kata-analyze")), "{fg_during:?}");
    assert!(!sec_during.iter().any(|c| c.starts_with("kata-analyze")), "{sec_during:?}");
}

#[test]
fn smart_entry_routes_all_edges_to_local_study_and_captured_preserves_outer_snapshot() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]AB[aj][sj][ja]AW[js];B[dd])");
    let before_doc = h.wb.document().id;
    let res = h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter });
    assert_eq!(
        res,
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::LocalStudy
        },
        "a full-board position touching all four edges goes to 局部研究"
    );
    assert_eq!(h.wb.view(false).tsumego.unwrap().mode, TsumegoMode::LocalStudy);
    assert_ne!(h.wb.document().id, before_doc);
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::Exit
        }),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().id, before_doc);

    // Tall captured problem (4×12 on a 9×9 board) expands to 12×12 without truncating bottom rows
    // and preserves outer snapshot on a second capture inside the session.
    h.open_sgf("(;GM[1]SZ[9]PB[OrigB]PW[OrigW];B[ee])");
    let orig_doc_id = h.wb.document().id;
    let mut tall_stones = vec![0u8; 4 * 12];
    tall_stones[0] = 1; // top-left
    tall_stones[11 * 4 + 3] = 2; // bottom-right (row 11)
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::EnterCaptured {
                problem: CapturedProblem {
                    whole_board: false,
                    size: BoardSize { width: 12, height: 12 },
                    x: Some(0),
                    y: Some(0),
                    width: 4,
                    height: 12,
                    stones: tall_stones,
                },
            },
        }),
        CommandResult::Done
    );
    assert!(h.wb.tsumego_active());
    assert_eq!(
        h.wb.document().record.size,
        BoardSize { width: 12, height: 12 }
    );
    assert_eq!(
        h.wb.document().record.position(ROOT).at(Point { x: 3, y: 11 }),
        Some(Stone::White),
        "bottom stone of tall capture must not be truncated"
    );

    // Capturing again inside the session replaces 原题面, preserving the original outer record.
    assert_eq!(
        capture(&mut h, CapturedProblem { whole_board: false, size: BoardSize { width: 12, height: 12 }, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] }),
        CommandResult::Done
    );
    assert_eq!(back(&mut h), CommandResult::Done);
    assert_eq!(h.wb.document().id, orig_doc_id);
    assert_eq!(h.wb.document().record.info.black, "OrigB");
    assert_eq!(h.wb.document().record.size, BoardSize { width: 9, height: 9 });
}

#[test]
fn pictures_imported_one_after_another_in_a_session_keep_the_outermost_record() {
    let mut h = Harness::new();
    h.open_sgf(RICH_RECORD);
    let fg = h.start_primary();
    h.serve_gtp(fg);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D14", 120, 0.63, 4.2));
    let origin_cursor = h.wb.cursor();
    let doc = h.wb.document().id;
    let revision = h.wb.document().revision;
    let stamps = node_stamps(&h.wb.document().record);
    let check = || Command::Tsumego { op: TsumegoCommand::CheckImport };
    let picture = |x, y, width, height, stones| CapturedProblem {
        whole_board: false,
        size: BoardSize::STANDARD,
        x: Some(x),
        y: Some(y),
        width,
        height,
        stones,
    };

    assert_eq!(h.dispatch(check()), CommandResult::Done, "nothing stops a picture coming in");
    assert_eq!((h.wb.document().id, h.wb.tsumego_active()), (doc, false), "asking changes nothing");
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    // A first picture replaces the record's position as 原题面, then its analysis runs.
    assert_eq!(capture(&mut h, picture(0, 0, 3, 3, vec![1, 1, 2, 0, 2, 1, 2, 2, 0])), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.mode, s.phase, s.problem_stone_count), (TsumegoMode::Frame, TsumegoPhase::Analyzing, 7));
    assert!(matches!(
        wall_up(&mut h),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    h.serve_gtp(fg);
    // A second, tall picture while analysing: it takes the wall's place, in the lower right corner.
    assert_eq!(h.dispatch(check()), CommandResult::Done, "nor inside a session");
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 2;
    tall[11 * 4 + 3] = 1;
    assert_eq!(capture(&mut h, picture(15, 7, 4, 12, tall)), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.phase, s.problem_stone_count), (TsumegoPhase::Analyzing, 2));
    let position = h.wb.document().record.position(ROOT);
    assert_eq!(position.at(Point { x: 18, y: 18 }), Some(Stone::Black), "the last row of the tall picture");
    assert_eq!(position.at(Point { x: 15, y: 7 }), Some(Stone::White));
    // A third picture, then back to the record: the record from before the session, whole.
    assert_eq!(capture(&mut h, picture(17, 0, 2, 2, vec![0, 1, 2, 0])), CommandResult::Done);
    assert_eq!(back(&mut h), CommandResult::Done);
    h.serve_gtp(fg);
    assert_eq!(h.wb.document().id, doc);
    assert_eq!(h.wb.document().revision, revision);
    assert_eq!(h.wb.cursor(), origin_cursor);
    assert_eq!(node_stamps(&h.wb.document().record), stamps);
    let view = h.wb.view(false);
    assert_eq!(view.position.comment, "branch junction");
    assert_eq!(h.wb.document().record.node(origin_cursor).children.len(), 2);
    assert_eq!(view.analysis.as_ref().unwrap().visits, 120);
}

/// Enters a captured or pictured `problem`.
fn capture(h: &mut Harness, problem: CapturedProblem) -> CommandResult {
    study_op(h, TsumegoCommand::EnterCaptured { problem })
}

// ---------------------------------------------------------------------------- 3. The wall, allow_box_only & round-trip

#[test]
fn framed_best_move_stays_inside_even_when_a_ko_threat_leads() {
    for restricted in [false, true] {
        let mut h = Harness::new();
        let fg = h.start_primary();
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter });
        for (x, color) in [(16, Stone::Black), (17, Stone::White)] {
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone { point: Point { x, y: 2 }, color },
            });
        }
        study_op(&mut h, TsumegoCommand::FinishProblem);
        study_op(&mut h, TsumegoCommand::SetFrameSettings { settings: frame_settings(1, restricted) });
        wall_up(&mut h);
        h.serve_gtp(fg);
        let version = target(&mut h).version;
        assert!(h.wb.view(false).engine.analysing);
        let frame = h.wb.view(false).tsumego.unwrap().applied.unwrap();
        let ko = frame.ko_threat_points.iter().find(|p| {
            p.x < 9 && p.y > 9 && h.wb.view(false).position.stones[BoardSize::STANDARD.index(**p)].is_none()
        }).unwrap();
        let outside = vertex(ko.x, ko.y);
        let local = Point { x: 17, y: 1 };
        let lead = format!("info move {outside} visits 500 winrate 0.7 order 0 pv {outside} S18");
        h.feed(fg, &format!("{lead} info move R17 visits 90 winrate 0.6 order 1 pv R17 info move S18 visits 80 winrate 0.5 order 2 pv S18 T18"));
        let analysis = h.wb.view(false).analysis.unwrap();
        let moves = analysis.candidates;
        assert_eq!(moves.iter().map(|c| (c.point, c.order)).collect::<Vec<_>>(), [(Some(local), 0)]);
        assert_eq!(moves[0].pv, [Some(local), Some(Point { x: 18, y: 1 })]);
        let click = |point| TsumegoCommand::PlayCandidate { version: version.clone(), point };
        assert_eq!(study_op(&mut h, click(*ko)), CommandResult::Unchanged);
        let result = if restricted {
            study_op(&mut h, click(local))
        } else {
            h.dispatch(Command::Edit { op: EditCommand::PlayBestMove })
        };
        assert_eq!(result, CommandResult::Done);
        h.feed(fg, &lead);
        assert!(h.wb.view(false).analysis.is_none());
        h.serve_gtp(fg);
        h.feed(fg, &lead);
        let v = h.wb.view(false);
        assert!(v.tsumego.unwrap().nothing_to_offer);
        assert!(v.analysis.unwrap().candidates.is_empty());
        assert_eq!(v.position.stones[36], Some(frame.to_play));
        h.dispatch(Command::Edit { op: EditCommand::PlayBestMove });
        assert_eq!(h.wb.view(false).position, v.position);
    }
}

#[test]
fn framed_best_move_works_with_leela_even_after_playing_an_external_threat() {
    let mut h = Harness::new();
    h.engine_name = "Leela Zero";
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AW[ra][rb]AB[rc][qa])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.wb.tsumego(TsumegoCommand::SetFrameSettings { settings: frame_settings(2, false) }).unwrap();
    pick_only(&mut h, Point { x: 17, y: 0 });
    wall_up(&mut h);
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd.starts_with("lz-analyze ")));
    let local = Point { x: 16, y: 1 };
    let snapshot = h.wb.view(false);
    let threat = snapshot.tsumego.unwrap().applied.unwrap().ko_threat_points.into_iter()
        .find(|p| snapshot.position.stones[BoardSize::STANDARD.index(*p)].is_none()).unwrap();
    let vertex = vertex(local.x, local.y);
    let line = format!("info move {vertex} visits 80 winrate 5400 order 0 pv {vertex}");
    for status in [TsumegoTargetStatus::Ready, TsumegoTargetStatus::Outside] {
        if status == TsumegoTargetStatus::Outside {
            assert!(h.wb.navigate(Navigation::Back(1)));
            play(&mut h, threat.x, threat.y);
            h.serve_gtp(fg);
        }
        assert_eq!(target(&mut h).status, status);
        h.feed(fg, &line);
        let analysis = h.wb.view(false).analysis.unwrap();
        assert_eq!(analysis.candidates[0].point, Some(local));
        assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Done);
        assert_eq!(h.wb.document().record.position(h.wb.cursor()).at(local), Some(analysis.to_play));
    }
}

#[test]
fn clearing_framed_lizzie_cache_keeps_display_but_releases_replacement_protection() {
    let mut h = Harness::new();
    let mut settings = h.wb.config().engine.analysis.clone();
    settings.enable_lizzie_cache = true;
    h.wb.set_analysis_settings(settings).unwrap();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[qc]AW[rc])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.wb.tsumego(TsumegoCommand::SetFrameSettings { settings: frame_settings(1, false) }).unwrap();
    wall_up(&mut h);
    h.serve_gtp(fg);
    for scope in [AnalysisScope::Current, AnalysisScope::All] {
        h.feed(fg, &info_line("S18", 800, 0.7, 3.0));
        assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
        h.serve_gtp(fg);
        let before = h.wb.view(false).analysis.unwrap();
        assert_eq!(before.visits, 800);
        assert!(!before.candidates[0].pv.is_empty());
        h.wb.clear_analysis_cache(scope);
        assert_eq!(h.wb.view(false).analysis, Some(before));
        assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
        h.serve_gtp(fg);
        h.feed(fg, &info_line("S18", 30, 0.4, -1.0));
        assert_eq!(h.wb.view(false).analysis.unwrap().visits, 30);
    }
    h.wb.clear_analysis_info(AnalysisScope::All);
    assert!(h.wb.view(false).analysis.is_none());
}

#[test]
fn analyzing_phase_rebuilds_from_pure_problem_manages_allow_box_only_and_round_trips_to_editing() {
    let mut h = Harness::new();
    let fg = h.start_primary();

    // Start from an empty 19×19 board, enter 改题, place a corner problem.
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingEmpty
        }
    );
    h.serve_gtp(fg);

    let problem_stones = [
        (Point { x: 2, y: 0 }, Stone::Black),
        (Point { x: 2, y: 1 }, Stone::Black),
        (Point { x: 2, y: 2 }, Stone::Black),
        (Point { x: 1, y: 2 }, Stone::Black),
        (Point { x: 0, y: 2 }, Stone::Black),
        (Point { x: 0, y: 0 }, Stone::White),
        (Point { x: 1, y: 0 }, Stone::White),
        (Point { x: 1, y: 1 }, Stone::White),
    ];
    for (point, color) in problem_stones {
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone { point, color }
            }),
            CommandResult::Done
        );
    }

    // Default `allow_box_only` is false.
    let v_edit = h.wb.view(false);
    assert!(!v_edit.tsumego.as_ref().unwrap().frame.allow_box_only);
    let pure_stones = v_edit.position.stones.clone();

    // Start analysis with `allow_box_only = false`.
    let started = wall_up(&mut h);
    let expected_1 = build_frame(
        BoardSize::STANDARD,
        &pure_stones,
        true,
        &FrameOptions {
            attacker: TsumegoAttacker::Auto,
            ko_threat: TsumegoKoThreat::Both,
            wall_distance: 1,
        },
    )
    .into_frame()
    .unwrap();
    assert_eq!(
        started,
        CommandResult::TsumegoFrameApplied {
            attacker: expected_1.attacker,
            komi: expected_1.komi,
            no_room: expected_1.no_room.clone(),
            variations_reset: false,
        }
    );
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_1.stones);
    assert_eq!(h.wb.view(false).komi, expected_1.komi);

    let cmds_no_box = h.serve_gtp(fg);
    let analyze_no_box = cmds_no_box
        .iter()
        .rev()
        .find(|c| c.starts_with("kata-analyze "))
        .expect("engine must resume analysing in 试下");
    assert!(
        !analyze_no_box.contains(" allow "),
        "allow_box_only=false must not send allow restriction: {analyze_no_box}"
    );

    // Play trial moves and create a variation branch.
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::Play {
                point: Point { x: 0, y: 1 },
                color: None,
            }
        }),
        CommandResult::Done
    );
    assert!(h.wb.view(false).tsumego.unwrap().has_variations);

    // Toggle `allow_box_only = true`: keeps existing trial variation intact and sends `allow`
    // covering BOTH problem_points and placed ko_threat_points without altering global config.region.
    let global_region_before = h.wb.config().region;
    let toggled_box = h.dispatch(Command::Tsumego {
        op: TsumegoCommand::SetFrameSettings {
            settings: frame_settings(1, true),
        },
    });
    assert_eq!(
        toggled_box,
        CommandResult::TsumegoFrameApplied {
            attacker: expected_1.attacker,
            komi: expected_1.komi,
            no_room: expected_1.no_room.clone(),
            variations_reset: false,
        }
    );
    assert!(
        h.wb.view(false).tsumego.unwrap().has_variations,
        "toggling only allow_box_only must not discard trial variations"
    );
    let cmds_with_box = h.serve_gtp(fg);
    let analyze_box = cmds_with_box
        .iter()
        .rev()
        .find(|c| c.starts_with("kata-analyze "))
        .expect("engine must re-send kata-analyze with allow");
    assert!(analyze_box.contains(" allow b "), "{analyze_box}");
    assert!(analyze_box.contains(" allow w "), "{analyze_box}");
    // Verify every problem point and every placed ko-threat point is in the allow list.
    assert!(!expected_1.ko_threat_points.is_empty());
    let expected_vertices: HashSet<String> = expected_1
        .allow_points()
        .into_iter()
        .map(|p| gtp::vertex(BoardSize::STANDARD, p))
        .collect();
    let allow_b_arg = analyze_box
        .split(" allow b ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let sent_vertices: HashSet<String> = allow_b_arg.split(',').map(String::from).collect();
    assert_eq!(sent_vertices, expected_vertices);
    assert_eq!(h.wb.config().region, global_region_before);

    // Change wall_distance 1 → 3 → 2 and attacker Black → White repeatedly: each rebuild derives
    // strictly from pure 原题面 (never accumulating prior walls), and the moves go on.
    let s3 = TsumegoFrameSettings {
        attacker: TsumegoAttacker::White,
        ko_threat: TsumegoKoThreat::None,
        wall_distance: 3,
        allow_box_only: true,
    };
    let expected_3 = build_frame(
        BoardSize::STANDARD,
        &pure_stones,
        true,
        &FrameOptions {
            attacker: s3.attacker,
            ko_threat: s3.ko_threat,
            wall_distance: s3.wall_distance,
        },
    )
    .into_frame()
    .unwrap();
    let res_3 = h.dispatch(Command::Tsumego {
        op: TsumegoCommand::SetFrameSettings { settings: s3 },
    });
    assert_eq!(
        res_3,
        CommandResult::TsumegoFrameApplied {
            attacker: expected_3.attacker,
            komi: expected_3.komi,
            no_room: expected_3.no_room.clone(),
            variations_reset: false,
        }
    );
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_3.stones);
    assert!(h.wb.view(false).tsumego.unwrap().has_variations);

    let s2 = TsumegoFrameSettings {
        attacker: TsumegoAttacker::Black,
        ko_threat: TsumegoKoThreat::Attacker,
        wall_distance: 2,
        allow_box_only: false,
    };
    let expected_2 = build_frame(
        BoardSize::STANDARD,
        &pure_stones,
        true,
        &FrameOptions {
            attacker: s2.attacker,
            ko_threat: s2.ko_threat,
            wall_distance: s2.wall_distance,
        },
    )
    .into_frame()
    .unwrap();
    let res_2 = h.dispatch(Command::Tsumego {
        op: TsumegoCommand::SetFrameSettings { settings: s2 },
    });
    assert_eq!(
        res_2,
        CommandResult::TsumegoFrameApplied {
            attacker: expected_2.attacker,
            komi: expected_2.komi,
            no_room: expected_2.no_room.clone(),
            variations_reset: false,
        }
    );
    assert_eq!(
        h.wb.document().record.position(ROOT).stones,
        expected_2.stones,
        "repeated frame changes must match pure build_frame with zero accumulated old wall stones"
    );

    // Invalid wall distance in 试下 is rejected without disturbing current framed board.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SetFrameSettings {
                settings: frame_settings(0, false)
            }
        }),
        CommandResult::TsumegoNotFramed {
            reason: TsumegoFrameFailure::InvalidWallDistance { min: 1, max: 16 }
        }
    );
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_2.stones);

    // Switch back to 改题: engine pauses, board returns to pure 原题面, edit a stone and re-analyse.
    h.serve_gtp(fg);
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::EditProblem
        }),
        CommandResult::Done
    );
    let stop_cmds = h.serve_gtp(fg);
    assert!(stop_cmds.iter().any(|c| c == "stop"), "{stop_cmds:?}");
    assert_eq!(h.wb.document().record.position(ROOT).stones, pure_stones);

    // Add one extra stone in 改题 and go back to 试下.
    let extra = Point { x: 3, y: 1 };
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: extra,
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
    let updated_pure = h.wb.document().record.position(ROOT).stones;
    let expected_updated = build_frame(
        BoardSize::STANDARD,
        &updated_pure,
        true,
        &FrameOptions {
            attacker: s2.attacker,
            ko_threat: s2.ko_threat,
            wall_distance: s2.wall_distance,
        },
    )
    .into_frame()
    .unwrap();
    // The problem had a wall: it is inside one again.
    assert!(matches!(study_op(&mut h, TsumegoCommand::FinishProblem), CommandResult::TsumegoFrameApplied { .. }));
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_updated.stones);
    let resumed_cmds = h.serve_gtp(fg);
    assert!(
        resumed_cmds.iter().any(|c| c.starts_with("kata-analyze ")),
        "finishing 改题 must resume engine analysis: {resumed_cmds:?}"
    );
}

// ---------------------------------------------------------------------------- 4. Keep on main board & SGF export

#[test]
fn keep_on_main_board_and_sgf_exports_cover_both_editing_and_analyzing_phases() {
    // Part A: 改题 KeepOnMainBoard + SGF exports.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19]KM[6.5]PB[OrigB]PW[OrigW];B[dd];W[pp])");
        assert!(h.wb.navigate(Navigation::Last));
        let fg = h.start_primary();
        // Pause before entering to check pause restoration when keeping from 改题.
        assert!(h.wb.toggle_analysis().unwrap());
        h.serve_gtp(fg);

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::Trial
            }
        );
        // Edit in 改题.
        assert_eq!(study_op(&mut h, TsumegoCommand::EditProblem), CommandResult::Done);
        let added = Point { x: 4, y: 4 };
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: added,
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
        let pure_stones = h.wb.document().record.position(ROOT).stones;

        // Save-as in 改题 writes pure 原题面 SGF; ExportProblemSgf writes identical pure 原题面.
        let edit_save_sgf = h.wb.record_text("LizzieYzy Next");
        let edit_problem_sgf = h.wb.tsumego_problem_sgf("LizzieYzy Next").unwrap();
        let parsed_save = sgf::read(&edit_save_sgf).unwrap();
        let parsed_prob = sgf::read(&edit_problem_sgf).unwrap();
        assert_eq!(parsed_save.position(ROOT).stones, pure_stones);
        assert_eq!(parsed_prob.position(ROOT).stones, pure_stones);
        assert!(!parsed_save.has_children_of_root());
        assert!(!parsed_prob.has_children_of_root());

        // KeepOnMainBoard in 改题 adopts pure 原题面, marks unsaved, pushes original onto undo stack.
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::KeepOnMainBoard
            }),
            CommandResult::Done
        );
        assert!(!h.wb.tsumego_active());
        let kept_view = h.wb.view(true);
        assert!(kept_view.document.unsaved);
        assert!(kept_view.document.path.is_none());
        assert!(kept_view.editing.can_undo);
        assert!(kept_view.engine.paused, "pre-session pause state preserved");
        assert_eq!(kept_view.position.stones, pure_stones);
        assert_eq!(kept_view.komi, 6.5);

        // Standard UndoEdit recovers the original pre-session record.
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::UndoEdit
            }),
            CommandResult::Done
        );
        let undone_view = h.wb.view(true);
        assert_eq!(undone_view.document.info.black, "OrigB");
        assert_eq!(undone_view.komi, 6.5);
        assert!(h.wb.document().record.has_children_of_root());
    }

    // Part B: 试下 KeepOnMainBoard + Save-as vs ExportProblemSgf.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19]KM[6.5]PB[OrigB]PW[OrigW]AB[cc][dc][cd]AW[dd];B[ee])");
        let _fg = h.start_primary();

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::Trial
            }
        );
        assert_eq!(study_op(&mut h, TsumegoCommand::EditProblem), CommandResult::Done);
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: Point { x: 4, y: 2 },
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::SetProblemToPlay { color: Stone::White }
            }),
            CommandResult::Done
        );
        let pure_stones = h.wb.document().record.position(ROOT).stones;

        assert!(matches!(
            wall_up(&mut h),
            CommandResult::TsumegoFrameApplied { .. }
        ));
        let framed_stones = h.wb.document().record.position(ROOT).stones;
        assert_ne!(framed_stones, pure_stones);
        let frame_komi = h.wb.view(false).komi;

        // Play a trial move.
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::Play {
                    point: Point { x: 1, y: 1 },
                    color: None,
                }
            }),
            CommandResult::Done
        );
        assert!(h.wb.document().record.has_children_of_root());

        // 另存为 SGF in 试下 contains the framed stones, frame komi AND trial variation.
        let full_sgf = h.wb.record_text("LizzieYzy Next");
        let parsed_full = sgf::read(&full_sgf).unwrap();
        assert_eq!(parsed_full.position(ROOT).stones, framed_stones);
        assert_eq!(parsed_full.info.komi, frame_komi);
        assert!(parsed_full.has_children_of_root());

        // 仅导出原题面 SGF in 试下 exports ONLY the pure 原题面 without wall stones or trial moves.
        let export_path = h.dir.path().join("pure_problem.sgf");
        let job = h
            .wb
            .begin_export_tsumego_problem(&export_path.to_string_lossy(), "LizzieYzy Next")
            .unwrap();
        let parsed_pure = sgf::read(&job.text).unwrap();
        assert_eq!(parsed_pure.position(ROOT).stones, pure_stones);
        assert_eq!(parsed_pure.node(ROOT).to_play, Stone::White);
        assert!(!parsed_pure.has_children_of_root());
        // The export does not become the record's file.
        assert!(h.wb.complete_save(job.ticket, Ok(())));
        assert!(h.wb.document().path.is_none());

        // KeepOnMainBoard in 试下 adopts framed record + trial variations + frame komi, unsaved,
        // with original record on the undo stack.
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::KeepOnMainBoard
            }),
            CommandResult::Done
        );
        assert!(!h.wb.tsumego_active());
        let kept = h.wb.view(true);
        assert!(kept.document.unsaved);
        assert!(kept.document.path.is_none());
        assert!(kept.editing.can_undo);
        assert_eq!(kept.komi, frame_komi);
        assert_eq!(h.wb.document().record.position(ROOT).stones, framed_stones);
        assert!(h.wb.document().record.has_children_of_root());

        // UndoEdit restores the pre-session original record.
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::UndoEdit
            }),
            CommandResult::Done
        );
        assert_eq!(h.wb.document().record.info.black, "OrigB");
        assert_eq!(h.wb.view(false).komi, 6.5);
    }
}

// ---------------------------------------------------------------------------- 5. Five refusals

/// Every way into 死活分析 (the smart entry, 局部研究, a picture's problem) and asking whether a
/// picture could come in give the same refusal.
fn refuses_entry(h: &mut Harness, key: &str) {
    let picture = CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 0, 0, 2] };
    for op in [
        TsumegoCommand::Enter,
        TsumegoCommand::EnterLocalStudy,
        TsumegoCommand::EnterCaptured { problem: picture },
        TsumegoCommand::CheckImport,
    ] {
        assert_eq!(
            h.dispatch(Command::Tsumego { op: op.clone() }),
            CommandResult::Refused { message_key: key.into() },
            "{op:?}"
        );
    }
    assert!(!h.wb.tsumego_active());
}

#[test]
fn five_mutual_exclusion_guards_refuse_entering_tsumego() {
    // 1. Gomoku record (via 功能可用性表).
    {
        let mut h = Harness::new();
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::SetGameType {
                    game_type: GameType::Gomoku
                }
            }),
            CommandResult::Done
        );
        refuses_entry(&mut h, "product.gomokuUnavailableTsumego");
        assert_eq!(
            h.wb.tsumego(TsumegoCommand::Enter).unwrap(),
            CommandResult::Refused {
                message_key: "product.gomokuUnavailableTsumego".into()
            }
        );
    }

    // 2. Active human-AI game.
    {
        let mut h = Harness::new();
        let fg = h.start_primary();
        assert_eq!(
            h.dispatch(Command::Game {
                op: GameCommand::Start {
                    kind: GameKind::Genmove,
                    settings: GameSettings::default(),
                    autoplay: None,
                    engine: Some("kata-1".into()),
                }
            }),
            CommandResult::Done
        );
        h.serve_gtp(fg);
        assert!(h.wb.view(false).game.is_some());
        refuses_entry(&mut h, "AnalysisSettings.reuseStatus.play_mode");
    }

    // 3. Active engine match.
    {
        let mut h = Harness::new();
        let _fg = h.start_primary();
        let res = h.dispatch(Command::Match {
            op: MatchCommand::Start {
                settings: MatchSettings::default(),
                session: MatchSessionSettings {
                    kind: GameKind::Genmove,
                    ..MatchSessionSettings::default()
                },
                first_engine: "kata-1".into(),
                second_engine: "kata-2".into(),
            },
        });
        assert_eq!(res, CommandResult::Done);
        assert!(h.wb.view(false).engine_match.is_some());
        refuses_entry(&mut h, "LizzieFrame.engineGameStopFirstHint");
    }

    // 4. Active AI coach (HumanSL).
    {
        let mut h = Harness::new();
        let _fg = h.start_primary();
        let res = h.dispatch(Command::HumanSl {
            op: HumanSlCommand::Start {
                settings: HumanSlTrainingSettings::default(),
                from_current: false,
                advanced_visible: false,
                stop_batch: false,
                engine: Some("kata-1".into()),
            },
        });
        assert_eq!(res, CommandResult::Done);
        assert!(h.wb.human_sl_active());
        refuses_entry(&mut h, "AnalysisSettings.reuseStatus.human_sl_game");
    }

    // 5. Active whole-game analysis (整盘精析).
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19];B[dd];W[pp])");
        let _fg = h.start_primary();
        let res = h.dispatch(Command::StartWholeGameAnalysis { visits: 500 });
        assert_eq!(res, CommandResult::Done);
        assert_ne!(h.wb.view(false).whole_game.state, WholeGameState::Idle);
        refuses_entry(&mut h, "WholeGameAnalysis.conflict.analysis");
    }
}

// ---------------------------------------------------------------------------- Review blocker regressions (REV-01..REV-04)

#[test]
fn rev01_a_read_begun_before_the_session_does_not_replace_it_and_online_opens_are_let_through() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]PB[Origin]PW[Game]AB[cc][dc]AW[dd])");

    // 1. In-flight read started before entering 死活分析 must not overwrite the session document.
    let pending_ticket = h.wb.begin_open(OpenOrigin::File {
        path: "/tmp/late.sgf".into(),
        source: OpenSource::Chooser,
    });
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::Trial
        }
    );
    let session_doc_id = h.wb.document().id;
    let parsed = formats::parse(RecordFormat::Sgf, "(;GM[1]SZ[9]PB[Late]PW[Record];B[ee])")
        .map(|r| (RecordFormat::Sgf, r));
    assert!(h.wb.complete_open(pending_ticket, parsed));
    assert!(h.wb.tsumego_active());
    assert_eq!(h.wb.document().id, session_doc_id);
    assert_eq!(h.wb.document().record.size, BoardSize::STANDARD);

    // 2. Fox, Tencent, OGS and online opens go through: the session goes once their game is read.
    let online_kifu_cmds = [
        Command::FoxKifu {
            op: FoxKifuCommand::OpenGame { chessid: "g1".into() },
        },
        Command::TencentKifu {
            op: TencentKifuCommand::OpenGame { chessid: "g2".into() },
        },
        Command::OgsKifu {
            op: OgsKifuCommand::OpenGame { id: 42 },
        },
        Command::Online {
            op: OnlineCommand::Open {
                url: "https://example.com/a.sgf".into(),
                refresh_seconds: 10,
            },
        },
        Command::Online {
            op: OnlineCommand::FollowLive {
                url: "https://yike.example/live/1".into(),
            },
        },
        Command::Online {
            op: OnlineCommand::BrowserLoad {
                url: "https://yike.example/room/1".into(),
            },
        },
    ];
    for cmd in &online_kifu_cmds {
        assert_eq!(h.wb.game_gate(cmd), None, "{cmd:?}");
        assert!(h.wb.tsumego_active(), "{cmd:?} has nothing to show yet");
    }
}

#[test]
fn rev02_root_delete_in_analyzing_phase_preserves_frame_while_trial_moves_remain_deletable() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]AB[cc][dc][cd]AW[dd])");
    let _fg = h.start_primary();

    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::Trial
        }
    );
    assert!(matches!(
        wall_up(&mut h),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    let framed_stones = h.wb.document().record.position(ROOT).stones;
    let frame_komi = h.wb.view(false).komi;
    let applied_before = h.wb.view(false).tsumego.unwrap().applied;

    // At ROOT with no children: DeleteMove, DeleteMoveNoHint and DeleteBranch must be no-ops.
    for op in [
        EditCommand::DeleteMove { confirmed: None },
        EditCommand::DeleteMoveNoHint,
        EditCommand::DeleteBranch { confirmed: None },
    ] {
        assert_eq!(
            h.dispatch(Command::Edit { op: op.clone() }),
            CommandResult::Unchanged,
            "root {op:?} must not wipe framed position"
        );
        assert!(h.wb.tsumego_active());
        assert_eq!(h.wb.document().record.position(ROOT).stones, framed_stones);
        assert_eq!(h.wb.view(false).komi, frame_komi);
        assert_eq!(h.wb.view(false).tsumego.unwrap().applied, applied_before);
    }

    // Play two trial moves, navigate back to ROOT, verify ROOT deletes are still blocked.
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::Play {
                point: Point { x: 1, y: 1 },
                color: None,
            }
        }),
        CommandResult::Done
    );
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::Play {
                point: Point { x: 1, y: 2 },
                color: None,
            }
        }),
        CommandResult::Done
    );
    let trial_depth_2 = h.wb.cursor();
    assert_ne!(trial_depth_2, ROOT);

    // Deleting a trial move at depth >= 1 still works normally.
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::DeleteMoveNoHint
        }),
        CommandResult::Done
    );
    assert_ne!(h.wb.cursor(), trial_depth_2);
    assert_ne!(h.wb.cursor(), ROOT);

    // Back at ROOT with a remaining trial child: root delete still refuses to clear the frame.
    assert!(h.wb.navigate(Navigation::First));
    assert_eq!(h.wb.cursor(), ROOT);
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::DeleteMoveNoHint
        }),
        CommandResult::Unchanged
    );
    assert_eq!(h.wb.document().record.position(ROOT).stones, framed_stones);
    assert_eq!(h.wb.view(false).komi, frame_komi);
}

#[test]
fn rev03_switching_engines_during_editing_empty_does_not_resize_switch_game_type_or_overwrite_komi() {
    use lizzie_core::engine::dialect::{CategoryChoice, CategorySource, EngineCategory};
    use lizzie_core::engine::profile::EngineKomi;

    let mut h = Harness::new();
    let kata = format!("/opt/katago gtp -config {}", h.dir.path().join("gtp.cfg").display());
    h.wb.save_engine_settings(
        vec![
            EngineProfile {
                id: "go-19".into(),
                name: "Go19".into(),
                command: kata.clone(),
                width: 19,
                height: 19,
                komi: EngineKomi::Fixed(7.5),
                ..EngineProfile::default()
            },
            EngineProfile {
                id: "go-9".into(),
                name: "Go9".into(),
                command: kata.clone(),
                width: 9,
                height: 9,
                komi: EngineKomi::Fixed(5.5),
                ..EngineProfile::default()
            },
            EngineProfile {
                id: "gomoku".into(),
                name: "Gomoku".into(),
                command: kata,
                width: 15,
                height: 15,
                category: Some(CategoryChoice {
                    category: EngineCategory::Gomoku,
                    source: CategorySource::User,
                }),
                ..EngineProfile::default()
            },
        ],
        EngineStartup::Default,
    )
    .unwrap();
    let fg = h.start_primary();
    assert!(h.wb.set_komi(6.5).unwrap());
    h.serve_gtp(fg);

    // Enter 死活分析 on empty 19×19 board (`EditingEmpty`).
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingEmpty
        }
    );
    h.serve_gtp(fg);

    // Switch to a 9×9 Go engine with different default komi: session board size, game type & komi stay intact.
    h.wb.switch_engine(1).unwrap();
    let go9 = *h.world.launched().last().unwrap();
    h.serve_gtp(go9);
    assert_eq!(h.wb.document().record.size, BoardSize::STANDARD);
    assert_eq!(h.wb.document().record.game_type(), GameType::Go);
    assert_eq!(h.wb.view(false).komi, 6.5);

    // Switch to a Gomoku engine (now becomes ready): session stays Go 19×19 and editing still works.
    h.wb.switch_engine(2).unwrap();
    let gomoku = *h.world.launched().last().unwrap();
    h.serve_gtp(gomoku);
    assert_eq!(h.wb.document().record.size, BoardSize::STANDARD);
    assert_eq!(h.wb.document().record.game_type(), GameType::Go);

    // Switch back to Go 19×19 and verify stone editing succeeds with no size mismatch error.
    h.wb.switch_engine(0).unwrap();
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 15, y: 15 },
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().record.size, BoardSize::STANDARD);
    assert_eq!(
        h.wb.document().record.position(ROOT).at(Point { x: 15, y: 15 }),
        Some(Stone::Black)
    );
}

#[test]
fn rev04_quick_analysis_scoring_and_auto_analysis_are_isolated_from_tsumego_session() {
    // 1. Default auto_quick_analyze_on_load = true must not block 死活分析 or start on its trial tree.
    {
        let mut h = Harness::new();
        h.wb.set_auto_quick_analyze(true).unwrap();
        let fg = h.start_primary();
        h.open_sgf("(;GM[1]SZ[19]AB[cc][dc][cd]AW[dd];B[ee];W[fe])");
        h.serve_gtp(fg);
        assert!(h.wb.navigate(Navigation::Last));
        h.serve_gtp(fg);

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::Trial
            }
        );
        h.serve_gtp(fg);

        assert!(matches!(
            wall_up(&mut h),
            CommandResult::TsumegoFrameApplied { .. }
        ));
        let cmds = h.serve_gtp(fg);
        assert!(
            cmds.iter().any(|c| c.starts_with("kata-analyze ")),
            "auto quick analysis from pre-session record must not block 试下: {cmds:?}"
        );

        // Play trial moves & navigate inside 试下, advance clock past quick debounce (700 ms).
        assert_eq!(
            h.dispatch(Command::Edit {
                op: EditCommand::Play {
                    point: Point { x: 1, y: 1 },
                    color: None,
                }
            }),
            CommandResult::Done
        );
        assert!(h.wb.navigate(Navigation::Back(1)));
        h.clock += Duration::from_secs(2);
        h.wb.engine_tick(h.clock);
        assert!(
            !h.wb.view(false).quick.running,
            "quick analysis must not start on 死活分析 trial variations"
        );
    }

    // 2. Active Scoring overlay is stashed on entry and restored on Exit.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19]AB[cc][dc][cd]AW[dd])");
        let fg = h.start_primary();
        assert!(h.wb.score(ScoreCommand::Toggle).unwrap());
        h.serve_gtp(fg);
        assert!(h.wb.view(false).score.is_some());

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::Trial
            }
        );
        assert!(
            h.wb.view(false).score.is_none(),
            "scoring overlay must be hidden during 死活分析"
        );

        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::Exit
            }),
            CommandResult::Done
        );
        assert!(
            h.wb.view(false).score.is_some(),
            "scoring overlay restored on 返回原谱"
        );
    }

    // 3. Running automatic analysis refuses entering 死活分析.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19];B[dd];W[pp])");
        let fg = h.start_primary();
        let mut auto_settings = h.wb.config().auto_analysis.clone();
        auto_settings.black = true;
        auto_settings.white = true;
        auto_settings.visits_enabled = true;
        auto_settings.visits = 50;
        assert_eq!(
            h.dispatch(Command::StartAutoAnalysis {
                settings: auto_settings
            }),
            CommandResult::Done
        );
        h.serve_gtp(fg);
        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::Refused {
                message_key: "AutoAnalyze.conflict".into()
            }
        );
    }
}

// ---------------------------------------------------------------------------- 6. 局部研究 & 平衡贴目

/// A real game position whose stones reach all four edges (no 死活围墙 fits the whole board): the
/// position after `W[pd]` has two continuations, Black to play.
const FULL_BOARD: &str = "(;GM[1]SZ[19]KM[7.5]RU[chinese]PB[Real]PW[Game]AB[aj][ja][cc][dc]AW[sj][js][pp][qp]\
    ;B[dp]C[first];W[pd](;B[cf]C[actual])(;B[qf]C[side]))";

fn study_op(h: &mut Harness, op: TsumegoCommand) -> CommandResult {
    h.dispatch(Command::Tsumego { op })
}

/// 加围墙, after 完成 when 改题 is open.
fn wall_up(h: &mut Harness) -> CommandResult {
    if h.wb.tsumego_editing() {
        let finished = study_op(h, TsumegoCommand::FinishProblem);
        if matches!(finished, CommandResult::TsumegoFrameApplied { .. }) {
            return finished;
        }
        assert!(matches!(finished, CommandResult::Done | CommandResult::TsumegoRestarted { .. }), "{finished:?}");
    }
    study_op(h, TsumegoCommand::SetWall { on: true })
}

fn study_view(h: &mut Harness) -> TsumegoStudyView {
    h.wb.view(false).tsumego.and_then(|s| s.study).expect("局部研究")
}

/// The last `kata-analyze` among `cmds`.
fn last_analyze(cmds: &[String]) -> String {
    cmds.iter()
        .rev()
        .find(|c| c.starts_with("kata-analyze "))
        .unwrap_or_else(|| panic!("no kata-analyze in {cmds:?}"))
        .clone()
}

/// The `allow` vertices and move depth `analyze` sends for Black, which White's must equal.
fn allow_of(analyze: &str) -> Option<(Vec<String>, u32)> {
    let tokens: Vec<&str> = analyze.split_whitespace().collect();
    let side = |color: &str| {
        let at = tokens.windows(2).position(|w| w == ["allow", color])?;
        let list: Vec<String> = tokens[at + 2].split(',').map(String::from).collect();
        Some((list, tokens[at + 3].parse::<u32>().unwrap()))
    };
    let black = side("b");
    assert_eq!(black, side("w"), "both colours are bound alike: {analyze}");
    black
}

fn vertex(x: u16, y: u16) -> String {
    gtp::vertex(BoardSize { width: 19, height: 19 }, Point { x, y })
}

fn play(h: &mut Harness, x: u16, y: u16) {
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::Play {
                point: Point { x, y },
                color: None,
            }
        }),
        CommandResult::Done
    );
}

#[test]
fn local_study_accumulates_regions_and_sends_each_depth_without_touching_the_region_defaults() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    // The record's own kept 强制计算区域 before the session.
    assert!(h
        .wb
        .region(RegionCommand::Select {
            allow: true,
            from: Point { x: 15, y: 15 },
            to: Point { x: 16, y: 16 },
        })
        .unwrap());
    h.serve_gtp(fg);
    let before_region = h.wb.view(false).region;
    let defaults = h.wb.config().region;
    let origin_position = h.wb.document().record.position(h.wb.cursor());

    assert_eq!(
        study_op(&mut h, TsumegoCommand::Enter),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::LocalStudy
        }
    );
    let v = h.wb.view(false);
    let session = v.tsumego.as_ref().unwrap();
    assert_eq!((session.mode, session.phase), (TsumegoMode::LocalStudy, TsumegoPhase::Analyzing));
    let study = session.study.as_ref().unwrap();
    assert!(study.regions.is_empty());
    assert_eq!(study.depth, defaults.until_move(true));
    assert!(v.region.points.is_empty(), "the record's region stays with the record");
    // The study is the shown position, reached by replaying the record's last move (so a ko it
    // took stays a ko), with what followed it in the record as its tree.
    let rec = &h.wb.document().record;
    let start = h.wb.cursor();
    assert_eq!(rec.parent(start), Some(ROOT));
    assert_eq!(rec.position(start).stones, origin_position.stones);
    assert_eq!(rec.node(start).to_play, Stone::Black);
    let next: Vec<&str> = rec.node(start).children.iter().map(|&c| rec.node(c).comment.as_str()).collect();
    assert_eq!(next, ["actual", "side"]);
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))), None, "no region yet: the whole board");

    // The fight (corners given backwards), then a ko-threat area through Alt+drag's command.
    assert_eq!(
        study_op(
            &mut h,
            TsumegoCommand::AddStudyRegion {
                from: Point { x: 4, y: 3 },
                to: Point { x: 2, y: 2 },
            }
        ),
        CommandResult::Done
    );
    let (points, depth) = allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap();
    assert_eq!((points.len(), depth), (6, defaults.until_move(true)));
    assert_eq!(
        h.dispatch(Command::Region {
            op: RegionCommand::Select {
                allow: true,
                from: Point { x: 14, y: 2 },
                to: Point { x: 15, y: 2 },
            }
        }),
        CommandResult::Done
    );
    let (points, _) = allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap();
    assert_eq!(points.len(), 8);
    assert!(points.contains(&vertex(2, 2)) && points.contains(&vertex(15, 2)), "{points:?}");
    assert_eq!(
        study_view(&mut h).regions,
        [
            TsumegoStudyRegion {
                from: Point { x: 2, y: 2 },
                to: Point { x: 4, y: 3 }
            },
            TsumegoStudyRegion {
                from: Point { x: 14, y: 2 },
                to: Point { x: 15, y: 2 }
            },
        ]
    );
    // Avoided regions have no place in a study.
    assert_eq!(
        h.dispatch(Command::Region {
            op: RegionCommand::AvoidPoint {
                point: Point { x: 9, y: 9 }
            }
        }),
        CommandResult::Unchanged
    );

    // Each depth preset and a custom one reach the engine as the regions' move depth.
    for depth in [1, 4, 8, 999, 13] {
        assert_eq!(study_op(&mut h, TsumegoCommand::SetStudyDepth { depth }), CommandResult::Done);
        assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap().1, depth);
        assert_eq!(study_view(&mut h).depth, depth);
    }
    for depth in [0, 1000] {
        assert!(h.wb.tsumego(TsumegoCommand::SetStudyDepth { depth }).is_err(), "{depth}");
    }

    // 撤回上一块区域 takes the ko-threat area back; 清除区域 takes the rest.
    assert_eq!(study_op(&mut h, TsumegoCommand::UndoStudyRegion), CommandResult::Done);
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap(), (points[..6].to_vec(), 13));
    assert_eq!(h.dispatch(Command::Region { op: RegionCommand::Clear }), CommandResult::Done);
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))), None);
    assert_eq!(study_op(&mut h, TsumegoCommand::UndoStudyRegion), CommandResult::Unchanged);
    assert_eq!(study_op(&mut h, TsumegoCommand::ClearStudyRegions), CommandResult::Unchanged);
    assert_eq!(h.wb.config().region, defaults, "the study never changes the region defaults");

    // A region again, then back to the record: its own region and depth are as they were.
    study_op(
        &mut h,
        TsumegoCommand::AddStudyRegion {
            from: Point { x: 2, y: 2 },
            to: Point { x: 3, y: 3 },
        },
    );
    h.serve_gtp(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert_eq!(h.wb.view(false).region, before_region);
    assert_eq!(h.wb.config().region, defaults);
    let (points, depth) = allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap();
    assert_eq!((points.len(), depth), (4, defaults.until_move(true)));
    assert!(points.contains(&vertex(16, 16)));
}

#[test]
fn balanced_komi_waits_for_the_first_lead_locks_rounds_rebalances_and_never_reaches_the_record() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    h.serve_gtp(fg);
    assert!(matches!(
        study_op(&mut h, TsumegoCommand::Enter),
        CommandResult::TsumegoEntered { .. }
    ));
    h.serve_gtp(fg);
    let komi = |h: &mut Harness| {
        let v = h.wb.view(false);
        let s = v.tsumego.unwrap().study.unwrap();
        (v.komi, s.komi_locked, s.balancing)
    };
    assert_eq!(komi(&mut h), (7.5, false, false));
    assert_eq!(study_view(&mut h).balance_unavailable, None);

    // No lead here yet: 平衡贴目 analyses until the first one arrives, even when paused.
    assert!(h.wb.toggle_analysis().unwrap());
    h.serve_gtp(fg);
    assert!(h.wb.view(false).engine.paused);
    assert_eq!(study_op(&mut h, TsumegoCommand::BalanceKomi), CommandResult::Done);
    assert!(!h.wb.view(false).engine.paused);
    assert_eq!(komi(&mut h), (7.5, false, true));
    // 取消: nothing changes and the pause comes back.
    assert_eq!(study_op(&mut h, TsumegoCommand::CancelBalanceKomi), CommandResult::Done);
    assert!(h.wb.view(false).engine.paused);
    assert_eq!(komi(&mut h), (7.5, false, false));
    // Again; Black to play leads by 19: the komi becomes 26.5 and the pause comes back.
    assert_eq!(study_op(&mut h, TsumegoCommand::BalanceKomi), CommandResult::Done);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D10", 40, 0.97, 19.0));
    assert_eq!(komi(&mut h), (26.5, true, false));
    assert!(h.wb.view(false).engine.paused);
    assert_eq!(h.wb.document().record.info.komi, 7.5, "the record keeps the game komi");
    assert!(h.wb.toggle_analysis().unwrap());
    let cmds = h.serve_gtp(fg);
    assert!(cmds.iter().any(|c| c == "komi 26.5"), "{cmds:?}");

    // Consecutive trial moves keep the locked komi whatever their leads; no komi is sent again.
    for (point, lead) in [((10, 10), 3.0), ((10, 12), -6.5), ((12, 12), 11.0)] {
        play(&mut h, point.0, point.1);
        let cmds = h.serve_gtp(fg);
        assert!(!cmds.iter().any(|c| c.starts_with("komi ")), "{cmds:?}");
        h.feed(fg, &info_line("D10", 50, 0.7, lead));
        assert_eq!(komi(&mut h), (26.5, true, false), "{point:?}");
    }
    h.wb.navigate(Navigation::Back(2));
    h.serve_gtp(fg);
    // 重新平衡 at once from the lead here: White to play leads by 3.
    assert_eq!(
        study_op(&mut h, TsumegoCommand::BalanceKomi),
        CommandResult::TsumegoKomiBalanced { komi: 23.5 }
    );
    // Rounded to the nearest half point (never a whole one), within the legal range.
    for (lead, balanced) in [(3.2, 20.5), (-3.6, 24.5), (-400.0, 149.5)] {
        h.serve_gtp(fg);
        h.feed(fg, &info_line("D10", 60, 0.6, lead));
        assert_eq!(
            study_op(&mut h, TsumegoCommand::BalanceKomi),
            CommandResult::TsumegoKomiBalanced { komi: balanced },
            "{lead}"
        );
    }

    // A typed komi locks the same way; the komi field sets it too; the record keeps 7.5.
    assert_eq!(study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 10.0 }), CommandResult::Done);
    assert_eq!(komi(&mut h), (10.0, true, false));
    assert_eq!(h.dispatch(Command::SetKomi { komi: 12.5 }), CommandResult::Done);
    assert_eq!(komi(&mut h), (12.5, true, false));
    assert!(h.wb.tsumego(TsumegoCommand::SetStudyKomi { komi: 151.0 }).is_err());
    assert_eq!(h.wb.document().record.info.komi, 7.5);
    // 关闭: the game komi again.
    assert_eq!(study_op(&mut h, TsumegoCommand::ResetStudyKomi), CommandResult::Done);
    assert_eq!(komi(&mut h), (7.5, false, false));
    assert_eq!(study_op(&mut h, TsumegoCommand::ResetStudyKomi), CommandResult::Unchanged);

    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 30.5 });
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert_eq!(h.wb.view(false).komi, 7.5);
    assert_eq!(h.wb.document().record.info.komi, 7.5);
}

#[test]
fn balanced_komi_is_greyed_with_its_reason_without_a_kata_go_and_a_typed_komi_still_works() {
    let mut h = Harness::new();
    h.engine_name = "Leela Zero";
    h.open_sgf(FULL_BOARD);
    assert_eq!(
        study_op(&mut h, TsumegoCommand::EnterLocalStudy),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::LocalStudy
        }
    );
    assert_eq!(
        study_view(&mut h).balance_unavailable,
        Some(TsumegoBalanceUnavailable::NoEngine)
    );
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);

    let fg = h.start_primary();
    h.serve_gtp(fg);
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    h.serve_gtp(fg);
    assert_eq!(
        study_view(&mut h).balance_unavailable,
        Some(TsumegoBalanceUnavailable::NotKataGo)
    );
    assert_eq!(
        study_op(&mut h, TsumegoCommand::BalanceKomi),
        CommandResult::Refused {
            message_key: "product.tsumegoBalanceNotKataGo".into()
        }
    );
    assert!(!study_view(&mut h).balancing);
    assert_eq!(study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 20.5 }), CommandResult::Done);
    assert_eq!(h.wb.view(false).komi, 20.5);
    assert!(study_view(&mut h).komi_locked);
}

#[test]
fn restarting_the_study_engine_does_not_replace_a_stronger_cached_result() {
    let mut h = Harness::new();
    let mut settings = h.wb.config().engine.analysis.clone();
    settings.enable_lizzie_cache = true;
    h.wb.set_analysis_settings(settings).unwrap();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D4", 800, 0.7, 4.0));
    let strong = h.wb.view(false).analysis.unwrap();
    assert_eq!(strong.visits, 800);
    assert!(h.wb.restart_engine().unwrap());
    let next = *h.world.launched().last().unwrap();
    assert_ne!(next, fg);
    assert!(h.serve_gtp(next).iter().any(|cmd| cmd.starts_with("kata-analyze ")));
    h.feed(next, &info_line("D4", 30, 0.4, -2.0));
    assert_eq!(h.wb.view(false).analysis, Some(strong));
    h.feed(next, &info_line("D4", 900, 0.4, -2.0));
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 900);
}

#[test]
fn flipped_side_mode_switches_and_the_nested_frame_come_back_whole_and_the_record_without_a_question() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    h.serve_gtp(fg);
    h.feed(fg, &info_line("Q10", 321, 0.55, 1.5));
    let origin_doc = h.wb.document().id;
    let origin_cursor = h.wb.cursor();
    let origin_stamps = node_stamps(&h.wb.document().record);
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 321);

    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    // 切换先手: the study starts again with White to play, without the record's continuation.
    assert_eq!(
        study_op(&mut h, TsumegoCommand::FlipStudyToPlay),
        CommandResult::TsumegoRestarted { variations_reset: true }
    );
    // The study's start (where 切换先手 puts the cursor): its side to play and continuations.
    let root = |h: &Harness| {
        let (rec, at) = (&h.wb.document().record, h.wb.cursor());
        (rec.node(at).to_play, rec.node(at).children.len())
    };
    assert_eq!(root(&h), (Stone::White, 0));
    let s = study_view(&mut h);
    assert_eq!((s.to_play, s.origin_to_play), (Stone::White, Stone::Black));
    assert_eq!(
        study_op(&mut h, TsumegoCommand::FlipStudyToPlay),
        CommandResult::TsumegoRestarted { variations_reset: false }
    );
    assert_eq!(root(&h), (Stone::Black, 2), "the record's side to play brings its continuation back");
    study_op(&mut h, TsumegoCommand::FlipStudyToPlay);
    assert_eq!(root(&h), (Stone::White, 0));

    // On this full board a problem needs a chosen region.
    assert_eq!(study_op(&mut h, TsumegoCommand::IsolateProblem), CommandResult::TsumegoStudyNeedsRegion);
    assert_eq!(h.wb.view(false).tsumego.unwrap().mode, TsumegoMode::LocalStudy);

    // Region, depth, typed komi and a trial move with its analysis; then 隔离为死活题.
    let region = TsumegoStudyRegion {
        from: Point { x: 0, y: 0 },
        to: Point { x: 5, y: 5 },
    };
    study_op(
        &mut h,
        TsumegoCommand::AddStudyRegion {
            from: region.from,
            to: region.to,
        },
    );
    study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 4 });
    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 20.5 });
    play(&mut h, 10, 10);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("C3", 77, 0.5, 0.5));
    let study_doc = h.wb.document().id;
    let study_cursor = h.wb.cursor();
    assert_eq!(study_op(&mut h, TsumegoCommand::IsolateProblem), CommandResult::Done);
    let v = h.wb.view(false);
    let session = v.tsumego.as_ref().unwrap();
    assert_eq!((session.mode, session.phase), (TsumegoMode::Frame, TsumegoPhase::Analyzing));
    assert!(session.study_kept && session.study.is_none());
    // Only the stones inside the region (Black's C3 and D3), Black to play after White's move.
    assert_eq!(session.problem_stone_count, 2);
    assert_eq!(session.problem_to_play, Stone::Black);
    assert_eq!(v.komi, 7.5);
    let cmds = h.serve_gtp(fg);
    assert_eq!(allow_of(&last_analyze(&cmds)).unwrap().1, 7, "the isolated problem is analysed in its range");

    // The study comes back over an edited 原题面.
    study_op(&mut h, TsumegoCommand::EditProblem);
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 4, y: 4 },
            color: Stone::White,
        },
    );
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    let v = h.wb.view(false);
    let s = v.tsumego.as_ref().unwrap().study.as_ref().unwrap();
    assert_eq!(s.regions, [region]);
    assert_eq!((s.depth, s.komi, s.komi_locked, s.to_play), (4, 20.5, true, Stone::White));
    assert_eq!((h.wb.document().id, h.wb.cursor()), (study_doc, study_cursor));
    assert_eq!(v.analysis.as_ref().unwrap().visits, 77, "the study's analysis comes back with it");
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap().1, 4);

    // 返回原谱: no question, and the record is as it was.
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
    assert_eq!((h.wb.document().id, h.wb.cursor()), (origin_doc, origin_cursor));
    assert_eq!(node_stamps(&h.wb.document().record), origin_stamps);
    let v = h.wb.view(false);
    assert_eq!(v.komi, 7.5);
    assert_eq!(v.analysis.unwrap().visits, 321);
}

#[test]
fn keeping_or_saving_a_study_writes_the_game_komi_and_never_the_balanced_one() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    let origin_stones = h.wb.document().record.position(h.wb.cursor()).stones;
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 30.5 });
    play(&mut h, 10, 10);

    // 另存为 SGF in the study: the start position, its continuations and the game komi.
    let path = h.dir.path().join("study.sgf");
    let job = h.wb.begin_save(&path.to_string_lossy(), "test");
    assert!(job.text.contains("KM[7.5]") && !job.text.contains("30.5"), "{}", job.text);
    assert!(job.text.contains("B[kk]") && job.text.contains("C[actual]"), "{}", job.text);
    let saved = sgf::read(&job.text).unwrap();
    let first = saved.node(ROOT).children[0];
    assert_eq!(saved.position(first).stones, origin_stones);
    assert!(h.wb.complete_save(job.ticket, Ok(())));

    // 保留到主棋盘: the study becomes the record, with the game komi.
    assert_eq!(study_op(&mut h, TsumegoCommand::KeepOnMainBoard), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
    assert_eq!(h.wb.view(false).komi, 7.5);
    let rec = &h.wb.document().record;
    assert_eq!(rec.info.komi, 7.5);
    let start = rec.node(ROOT).children[0];
    assert_eq!(rec.position(start).stones, origin_stones);
    assert_eq!(rec.node(start).children.len(), 3, "the record's two continuations and the trial move");
    let job = h.wb.begin_save(&path.to_string_lossy(), "test");
    assert!(job.text.contains("KM[7.5]") && !job.text.contains("30.5"), "{}", job.text);
}

#[test]
fn leaving_the_frame_for_a_study_studies_the_record_position_or_the_problem_set_up_in_the_session() {
    let mut h = Harness::new();
    // Begun on a local shape of the record: the study is of the record's position.
    h.open_sgf("(;GM[1]SZ[19]KM[6.5];B[dd];W[pp];B[dp])");
    assert!(h.wb.navigate(Navigation::Forward(3)));
    let origin_stones = h.wb.document().record.position(h.wb.cursor()).stones;
    assert_eq!(
        study_op(&mut h, TsumegoCommand::Enter),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::Trial
        }
    );
    study_op(&mut h, TsumegoCommand::EditProblem);
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 9, y: 9 },
            color: Stone::Black,
        },
    );
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).stones, origin_stones);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);

    // Begun on an empty board: the problem set up is studied and stays the session's, unsaved.
    h.open_sgf("(;GM[1]SZ[19]KM[6.5])");
    assert_eq!(
        study_op(&mut h, TsumegoCommand::Enter),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingEmpty
        }
    );
    for (x, color) in [(3, Stone::Black), (4, Stone::White)] {
        study_op(
            &mut h,
            TsumegoCommand::ToggleProblemStone {
                point: Point { x, y: 3 },
                color,
            },
        );
    }
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    let rec = &h.wb.document().record;
    assert_eq!(rec.position(ROOT).at(Point { x: 3, y: 3 }), Some(Stone::Black));
    assert_eq!(rec.position(ROOT).at(Point { x: 4, y: 3 }), Some(Stone::White));
    // A frame fits this position as a whole, so it is isolated without a region.
    assert_eq!(study_op(&mut h, TsumegoCommand::IsolateProblem), CommandResult::Done);
    let v = h.wb.view(false).tsumego.unwrap();
    assert_eq!((v.mode, v.problem_stone_count), (TsumegoMode::Frame, 2));
    assert_eq!(back(&mut h), CommandResult::Done);

    // 返回原谱 from 局部研究 of a problem set up in the session.
    h.open_sgf("(;GM[1]SZ[19]KM[6.5])");
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 3, y: 3 },
            color: Stone::Black,
        },
    );
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
}

#[test]
fn what_a_study_refuses_names_the_session() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]KM[6.5])");
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 3, y: 3 },
            color: Stone::Black,
        },
    );
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    // What the session refuses says 死活分析 is on, not 摆子模式.
    let session = CommandResult::Refused {
        message_key: "product.tsumegoActionUnavailable".into(),
    };
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::TryPlay }), session);
    assert_eq!(h.dispatch(Command::StartWholeGameAnalysis { visits: 500 }), session);
    assert_eq!(
        h.wb.start_whole_game_analysis(500).unwrap(),
        Err("product.tsumegoActionUnavailable".to_string())
    );
    assert!(h.wb.tsumego_active());
}

#[test]
fn a_study_begun_right_after_a_ko_capture_keeps_the_ko_for_the_board_and_the_engine() {
    let mut h = Harness::new();
    // Black's last move takes the ko at (1,1) from (2,1).
    h.open_sgf("(;GM[1]SZ[19]KM[7.5]AB[ba][ab][bc]AW[ca][bb][db][cc];B[cb])");
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Last));
    h.serve_gtp(fg);
    assert!(matches!(
        study_op(&mut h, TsumegoCommand::EnterLocalStudy),
        CommandResult::TsumegoEntered { .. }
    ));
    let cmds = h.serve_gtp(fg);
    let capture = format!("play B {}", vertex(2, 1));
    assert!(cmds.iter().any(|c| c.eq_ignore_ascii_case(&capture)), "the engine replays the capture: {cmds:?}");
    let v = h.wb.view(false);
    assert_eq!((v.position.stones[19 + 1], v.position.to_play), (None, Stone::White));
    // White's immediate recapture is the ko; elsewhere White plays as usual.
    let retake = h.wb.edit(EditCommand::Play {
        point: Point { x: 1, y: 1 },
        color: None,
    });
    assert!(!matches!(retake, Ok(CommandResult::Done)), "{retake:?}");
    // The replayed capture is not part of the study: browsing back stops at its start.
    let start = h.wb.cursor();
    let start_stones = h.wb.view(false).position.stones;
    h.wb.navigate(Navigation::Back(1));
    h.wb.navigate(Navigation::First);
    assert_eq!((h.wb.cursor(), h.wb.view(false).position.stones), (start, start_stones.clone()));
    play(&mut h, 10, 10);
    h.wb.navigate(Navigation::Back(5));
    assert_eq!(h.wb.cursor(), start);
    // Nor can the start be deleted or rewritten from under the study: not the replayed capture,
    // not a stone of the position before it, from the start or from a trial move.
    let stone_edit = |point: Point, change: StoneChange| Command::Edit {
        op: EditCommand::EditStone { point, change },
    };
    let start_edits = || {
        [
            Command::Edit { op: EditCommand::DeleteMoveNoHint },
            Command::Edit { op: EditCommand::DeleteMove { confirmed: None } },
            stone_edit(Point { x: 2, y: 1 }, StoneChange::Delete),
            stone_edit(Point { x: 2, y: 1 }, StoneChange::Switch),
            stone_edit(Point { x: 1, y: 0 }, StoneChange::MoveTo { point: Point { x: 9, y: 9 } }),
        ]
    };
    for command in start_edits() {
        assert_eq!(h.dispatch(command.clone()), CommandResult::Unchanged, "{command:?}");
    }
    assert_eq!((h.wb.cursor(), h.wb.view(false).position.stones), (start, start_stones.clone()));
    h.wb.navigate(Navigation::Forward(1));
    let trial = h.wb.cursor();
    for command in start_edits().into_iter().skip(2) {
        assert_eq!(h.dispatch(command.clone()), CommandResult::Unchanged, "{command:?}");
    }
    h.wb.navigate(Navigation::First);
    assert_eq!((h.wb.cursor(), h.wb.view(false).position.stones), (start, start_stones));
    // The trial's own stone stays editable.
    assert!(h.wb.goto_node(trial).unwrap());
    assert_eq!(h.dispatch(stone_edit(Point { x: 10, y: 10 }, StoneChange::Delete)), CommandResult::Done);
    assert_eq!(h.wb.cursor(), start);
    // Switching the first trial stone's colour leaves White to play at the start, the ko intact.
    play(&mut h, 10, 10);
    assert_eq!(h.dispatch(stone_edit(Point { x: 10, y: 10 }, StoneChange::Switch)), CommandResult::Done);
    h.wb.navigate(Navigation::First);
    let v = h.wb.view(false);
    assert_eq!((h.wb.cursor(), v.position.to_play), (start, Stone::White));
    let retake = h.wb.edit(EditCommand::Play {
        point: Point { x: 1, y: 1 },
        color: None,
    });
    assert!(!matches!(retake, Ok(CommandResult::Done)), "{retake:?}");
}

#[test]
fn a_balance_locks_even_the_game_komi_and_drops_a_wait_outlived_by_its_position_or_results() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    // An even position balances to the game komi itself: still a locked baseline.
    h.feed(fg, &info_line("D10", 40, 0.5, 0.2));
    assert_eq!(
        study_op(&mut h, TsumegoCommand::BalanceKomi),
        CommandResult::TsumegoKomiBalanced { komi: 7.5 }
    );
    let s = study_view(&mut h);
    assert!(s.komi_locked && s.komi == 7.5, "{s:?}");
    assert_eq!(study_op(&mut h, TsumegoCommand::ResetStudyKomi), CommandResult::Done);
    assert!(!study_view(&mut h).komi_locked);

    // A result the regions made stale is no lead for the restricted search: the balance waits.
    h.feed(fg, &info_line("D10", 80, 0.9, 19.0));
    study_op(
        &mut h,
        TsumegoCommand::AddStudyRegion {
            from: Point { x: 2, y: 2 },
            to: Point { x: 6, y: 6 },
        },
    );
    h.serve_gtp(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::BalanceKomi), CommandResult::Done);
    assert!(study_view(&mut h).balancing);
    // The position changes before the lead arrives: the wait ends and nothing is locked.
    play(&mut h, 10, 10);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D10", 50, 0.7, 3.0));
    let s = study_view(&mut h);
    assert!(!s.balancing && !s.komi_locked && s.komi == 7.5, "{s:?}");
}

#[test]
fn every_komi_entry_in_a_study_sets_its_komi_and_saves_no_results_made_for_it() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    // 编辑棋局信息's komi is the study's komi; the record keeps the game komi.
    assert_eq!(
        h.dispatch(Command::Edit {
            op: EditCommand::SetGameInfo {
                black: "Real".into(),
                white: "Game".into(),
                komi: Some(12.5),
            }
        }),
        CommandResult::Done
    );
    let v = h.wb.view(false);
    assert_eq!((v.komi, v.tsumego.unwrap().study.unwrap().komi_locked), (12.5, true));
    assert_eq!(h.wb.document().record.info.komi, 7.5);

    // Results made with that komi are not saved as the game komi's.
    play(&mut h, 10, 10);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D10", 70, 0.6, 2.0));
    let path = h.dir.path().join("study.sgf");
    let job = h.wb.begin_save(&path.to_string_lossy(), "test");
    assert!(job.text.contains("KM[7.5]") && !job.text.contains("LZ["), "{}", job.text);
    assert!(h.wb.complete_save(job.ticket, Ok(())));
    // With the game komi again, the study's results are saved as usual.
    study_op(&mut h, TsumegoCommand::ResetStudyKomi);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D10", 70, 0.6, 2.0));
    let job = h.wb.begin_save(&path.to_string_lossy(), "test");
    assert!(job.text.contains("LZ["), "{}", job.text);
    assert!(h.wb.complete_save(job.ticket, Ok(())));

    // Kept on the main board, the record and the engine agree on the game komi.
    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 20.5 });
    assert_eq!(study_op(&mut h, TsumegoCommand::KeepOnMainBoard), CommandResult::Done);
    assert_eq!((h.wb.view(false).komi, h.wb.document().record.info.komi), (7.5, 7.5));
}

#[test]
fn the_second_engines_results_at_a_study_komi_are_not_saved_after_the_layout_and_komi_change_back() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 12.5 });
    play(&mut h, 10, 10);
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    h.feed(sec, &info_line("D10", 70, 0.6, 2.0));
    assert_eq!(h.wb.view(false).secondary.unwrap().analysis.unwrap().visits, 70);
    // Out of 双引擎模式 the second engine's results stay (and are saved); made at 12.5, they must
    // not be saved under the game komi once it is back.
    h.wb.apply_layout(LayoutId::BuiltIn(Format::Default)).unwrap();
    study_op(&mut h, TsumegoCommand::ResetStudyKomi);
    let job = h.wb.begin_save(&h.dir.path().join("study.sgf").to_string_lossy(), "test");
    assert!(job.text.contains("KM[7.5]") && !job.text.contains("LZ2["), "{}", job.text);
    assert!(!h.wb.record_text("test").contains("LZ2["));
}

#[test]
fn a_study_back_from_a_picture_keeps_its_board_for_the_next_picture() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[9]KM[7.5])");
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    // A tall picture takes a 12×12 board; it is left for the study again.
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 1;
    let picture = CapturedProblem { whole_board: false, size: BoardSize { width: 12, height: 12 }, x: Some(0), y: Some(0), width: 4, height: 12, stones: tall };
    assert_eq!(capture(&mut h, picture), CommandResult::Done);
    assert_eq!(h.wb.document().record.size, BoardSize { width: 12, height: 12 });
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    let nine = BoardSize { width: 9, height: 9 };
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    // The next picture goes by the study's board: its lower right corner is 9×9's.
    let corner = CapturedProblem { whole_board: false, size: nine, x: Some(7), y: Some(7), width: 2, height: 2, stones: vec![0, 0, 0, 1] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.document().record.position(ROOT).at(Point { x: 8, y: 8 }), Some(Stone::Black));
}

#[test]
fn rules_chosen_in_an_isolated_frame_stay_there_when_the_study_comes_back() {
    // A record declaring its rules, and one declaring none (studied with the engine's rules).
    let records = [(FULL_BOARD.to_string(), Some("chinese")), (FULL_BOARD.replace("RU[chinese]", ""), None)];
    for (sgf, declared) in records {
        let mut h = Harness::new();
        h.open_sgf(&sgf);
        let fg = h.start_primary();
        assert!(h.wb.navigate(Navigation::Forward(2)));
        h.serve_gtp(fg);
        study_op(&mut h, TsumegoCommand::Enter);
        let region = TsumegoCommand::AddStudyRegion { from: Point { x: 0, y: 0 }, to: Point { x: 5, y: 5 } };
        study_op(&mut h, region);
        h.serve_gtp(fg);
        h.feed(fg, &info_line("C3", 77, 0.5, 0.5));
        let study_rules = h.world.rules(fg);
        assert_eq!(study_op(&mut h, TsumegoCommand::IsolateProblem), CommandResult::Done);
        assert!(matches!(
            wall_up(&mut h),
            CommandResult::TsumegoFrameApplied { .. }
        ));
        h.serve_gtp(fg);
        assert!(matches!(
            h.wb.set_kata_rules("japanese", 7.5, None, false).unwrap(),
            CommandResult::RulesApplied { .. }
        ));
        h.serve_gtp(fg);
        let frame_rules = h.world.rules(fg);
        assert_ne!(frame_rules, study_rules, "{declared:?}");
        assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
        let shown = h.wb.view(false).analysis.map(|a| a.visits);
        let mut cmds = h.serve_gtp(fg);
        cmds.extend(h.serve_gtp(fg));
        assert!(cmds.iter().any(|c| c.starts_with("kata-analyze")), "{declared:?} {cmds:?}");
        if declared.is_some() {
            // Its declared rules go to the engine again before it searches, with its analysis
            // made under them.
            assert_eq!(shown, Some(77));
            assert_eq!(h.world.rules(fg), study_rules, "{cmds:?}");
            let rules_at = cmds.iter().position(|c| c.starts_with("kata-set-rules"));
            let search_at = cmds.iter().position(|c| c.starts_with("kata-analyze"));
            assert!(rules_at.is_some() && rules_at < search_at, "{cmds:?}");
        } else {
            // Declaring none, it keeps the rules chosen, as the engine does, and nothing analysed
            // under the earlier ones is shown.
            assert_eq!(shown, None);
            assert_eq!(h.world.rules(fg), frame_rules, "{cmds:?}");
            assert!(!h.wb.record_text("test").contains("C3"), "no stale result is saved");
        }
        assert_eq!(h.wb.document().record.info.rules.as_deref(), declared);
        assert_eq!(h.wb.record_text("test").contains("RU["), declared.is_some());
    }
}

#[test]
fn a_study_of_the_record_back_from_a_picture_takes_the_records_board() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[9]KM[7.5]AB[cc][dc]AW[cd];B[ee])");
    assert!(h.wb.navigate(Navigation::Forward(1)));
    let origin = h.wb.document().id;
    // A frame of the record's position, then a tall picture replaces it.
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::Trial }
    ));
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 1;
    assert_eq!(
        capture(&mut h, CapturedProblem { whole_board: false, size: BoardSize { width: 12, height: 12 }, x: Some(0), y: Some(0), width: 4, height: 12, stones: tall.clone() }),
        CommandResult::Done
    );
    // The picture is left for a study of the record's position, on the record's board.
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    let nine = BoardSize { width: 9, height: 9 };
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    // A second picture, left too, back to the kept study: still the record's board.
    let picture = CapturedProblem { whole_board: false, size: BoardSize { width: 12, height: 12 }, x: Some(0), y: Some(0), width: 4, height: 12, stones: tall };
    assert_eq!(capture(&mut h, picture), CommandResult::Done);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    let corner = CapturedProblem { whole_board: false, size: nine, x: Some(7), y: Some(7), width: 2, height: 2, stones: vec![0, 0, 0, 1] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.document().record.position(ROOT).at(Point { x: 8, y: 8 }), Some(Stone::Black));
    assert_eq!(back(&mut h), CommandResult::Done);
    assert_eq!(h.wb.document().id, origin);
}

#[test]
fn balance_komi_ends_a_raw_network_display_to_search_for_its_lead() {
    let mut h = Harness::new();
    h.open_sgf(FULL_BOARD);
    let fg = h.start_primary();
    assert!(h.wb.navigate(Navigation::Forward(2)));
    h.serve_gtp(fg);
    assert!(h.wb.toggle_raw_net());
    h.serve_gtp(fg);
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::BalanceKomi), CommandResult::Done);
    assert!(h.wb.view(false).raw_net.is_none());
    let cmds = h.serve_gtp(fg);
    assert!(cmds.iter().any(|c| c.starts_with("kata-analyze")), "{cmds:?}");
    h.feed(fg, &info_line("D10", 40, 0.97, 19.0));
    let v = h.wb.view(false);
    let study = v.tsumego.unwrap().study.unwrap();
    assert_eq!((v.komi, study.komi_locked, study.balancing), (26.5, true, false));
}

#[test]
fn undo_after_keeping_a_study_brings_back_the_record_without_the_studys_analysis() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.serve_gtp(fg);
    // One setup stone on the empty record: its root is stamped once, like the study's below.
    let setup = |enabled| Command::Edit { op: EditCommand::SetSetupMode { enabled, confirmed: None } };
    assert_eq!(h.dispatch(setup(true)), CommandResult::Done);
    h.dispatch(Command::Edit {
        op: EditCommand::SetupStone { point: Point { x: 3, y: 3 }, stone: Some(Stone::Black) },
    });
    h.dispatch(setup(false));
    h.serve_gtp(fg);
    let origin_stones = h.wb.document().record.position(h.wb.cursor()).stones;
    let corner = CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 3, height: 3, stones: vec![2, 2, 0, 0, 0, 0, 0, 0, 0] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("Q10", 321, 0.55, 1.5));
    assert_eq!(study_op(&mut h, TsumegoCommand::KeepOnMainBoard), CommandResult::Done);
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 321, "the kept study keeps its analysis");
    // Undo: the record from before, with nothing the study's engine said about another position.
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::UndoEdit }), CommandResult::Done);
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).stones, origin_stones);
    assert!(h.wb.view(false).analysis.is_none_or(|a| a.visits != 321));
    // A late result of the study's search does not land on it either.
    h.feed(fg, &info_line("Q10", 500, 0.55, 1.5));
    assert!(h.wb.view(false).analysis.is_none_or(|a| a.visits != 500));
}

#[test]
fn back_to_a_record_without_rules_lets_a_leela_second_engine_analyse_without_a_question() {
    let mut h = Harness::new();
    h.leela_secondary = true;
    h.open_sgf("(;GM[1]SZ[19]KM[7.5]AB[cc][dc][ec]AW[cd][dd][ed];B[pp])");
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.serve_gtp(fg);
    let before = h.serve_gtp(sec);
    assert!(before.iter().any(|c| c.starts_with("lz-analyze")), "{before:?}");
    assert!(h.wb.view(false).rules_prompt.is_none());
    h.feed(fg, &info_line("C3", 77, 0.5, 0.5));
    assert_eq!(h.wb.view(false).analysis.map(|a| a.visits), Some(77));
    let engine_rules = h.world.rules(fg);
    // A frame of the corner, analysed under other rules; any question about them is answered.
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::Trial }
    ));
    assert!(matches!(
        wall_up(&mut h),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    assert!(matches!(
        h.wb.set_kata_rules("japanese", 7.5, None, false).unwrap(),
        CommandResult::RulesApplied { .. }
    ));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    if let Some(prompt) = h.wb.view(false).rules_prompt {
        assert!(h.wb.answer_rules_prompt(prompt.prompt, true));
    }
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    let chosen = h.world.rules(fg);
    assert_ne!(chosen, engine_rules);
    // Back: the record declares no rules, so it keeps the ones chosen, as the engine does; what
    // was analysed under the earlier ones is dropped, and both engines analyse, unasked.
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert_eq!(h.wb.view(false).analysis.map(|a| a.visits), None);
    let mut fg_cmds = h.serve_gtp(fg);
    let mut sec_cmds = h.serve_gtp(sec);
    fg_cmds.extend(h.serve_gtp(fg));
    sec_cmds.extend(h.serve_gtp(sec));
    assert!(h.wb.view(false).rules_prompt.is_none(), "{fg_cmds:?} {sec_cmds:?}");
    assert_eq!(h.world.rules(fg), chosen, "{fg_cmds:?}");
    assert!(fg_cmds.iter().any(|c| c.starts_with("kata-analyze")), "{fg_cmds:?}");
    assert!(sec_cmds.iter().any(|c| c.starts_with("lz-analyze")), "{sec_cmds:?}");
    assert!(!h.wb.record_text("test").contains("RU["));
    assert!(!h.wb.record_text("test").contains("C3"), "no stale result is saved");
}

/// Enters a frame of the corner, analyses it and changes KataGo's rules there, answering any
/// question about them.
fn frame_with_other_rules(h: &mut Harness, engines: &[InstanceId]) {
    let fg = engines[0];
    let before = h.world.rules(fg);
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::Trial }
    ));
    assert!(matches!(
        wall_up(h),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    engines.iter().for_each(|&id| drop(h.serve_gtp(id)));
    assert!(matches!(
        h.wb.set_kata_rules("japanese", 7.5, None, false).unwrap(),
        CommandResult::RulesApplied { .. }
    ));
    engines.iter().for_each(|&id| drop(h.serve_gtp(id)));
    if let Some(prompt) = h.wb.view(false).rules_prompt {
        assert!(h.wb.answer_rules_prompt(prompt.prompt, true));
    }
    engines.iter().for_each(|&id| drop(h.serve_gtp(id)));
    assert_ne!(h.world.rules(fg), before);
}

#[test]
fn back_to_a_record_analysed_with_the_engines_rules_drops_what_they_made_before_the_change() {
    // The record declares rules a Leela second engine cannot use; the user goes on with the
    // engines' rules.
    let mut h = Harness::new();
    h.leela_secondary = true;
    h.open_sgf("(;GM[1]SZ[19]KM[7.5]RU[chinese]AB[cc][dc][ec]AW[cd][dd][ed];B[pp])");
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    let prompt = h.wb.view(false).rules_prompt.expect("Leela cannot use the record's rules");
    assert!(h.wb.answer_rules_prompt(prompt.prompt, true));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    h.feed(fg, &info_line("C3", 77, 0.5, 0.5));
    assert_eq!(h.wb.view(false).analysis.map(|a| a.visits), Some(77));
    frame_with_other_rules(&mut h, &[fg, sec]);
    let chosen = h.world.rules(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    // Still with the engines' rules, now the ones chosen: nothing made under the earlier ones.
    assert_eq!(h.wb.view(false).analysis.map(|a| a.visits), None);
    let mut fg_cmds = h.serve_gtp(fg);
    fg_cmds.extend(h.serve_gtp(fg));
    h.serve_gtp(sec);
    assert!(h.wb.view(false).rules_prompt.is_none(), "{fg_cmds:?}");
    assert_eq!(h.world.rules(fg), chosen, "{fg_cmds:?}");
    assert!(fg_cmds.iter().any(|c| c.starts_with("kata-analyze")), "{fg_cmds:?}");
    assert!(!h.wb.record_text("test").contains("C3"), "no stale result is saved");
}

#[test]
fn back_to_a_record_without_rules_out_of_double_engine_mode_drops_the_second_engines_results() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]KM[7.5]AB[cc][dc][ec]AW[cd][dd][ed];B[pp])");
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    h.feed(sec, &info_line("D10", 70, 0.6, 2.0));
    assert_eq!(h.wb.view(false).secondary.unwrap().analysis.unwrap().visits, 70);
    frame_with_other_rules(&mut h, &[fg, sec]);
    // Out of 双引擎模式 the second engine's results are kept and saved, so they must go too.
    h.wb.apply_layout(LayoutId::BuiltIn(Format::Default)).unwrap();
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert!(!h.wb.record_text("test").contains("LZ2["), "{}", h.wb.record_text("test"));
    h.wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    assert!(h.wb.view(false).secondary.and_then(|s| s.analysis).is_none());
}

fn target(h: &mut Harness) -> TsumegoTargetView {
    h.wb.view(false).tsumego.unwrap().target.unwrap()
}

fn picking(h: &mut Harness, picking: bool) -> CommandResult {
    let version = target(h).version;
    h.wb.tsumego(TsumegoCommand::PickTarget { picking, version }).unwrap()
}

fn click(h: &mut Harness, x: u16, y: u16) -> CommandResult {
    let version = target(h).version;
    h.wb.tsumego(TsumegoCommand::SelectTarget { point: Point { x, y }, version }).unwrap()
}

/// 选棋块, a click on `point`, 选好了.
fn pick(h: &mut Harness, point: Point) {
    picking(h, true);
    click(h, point.x, point.y);
    picking(h, false);
}

/// As [`pick`], with what was selected dropped first.
fn pick_only(h: &mut Harness, point: Point) {
    picking(h, true);
    for p in target(h).anchors {
        click(h, p.x, p.y);
    }
    pick(h, point);
}

/// Colour, chains and stones selected on the shown position.
fn selected(h: &mut Harness) -> (Option<Stone>, usize, usize) {
    let t = target(h);
    (t.color, t.anchors.len(), t.stones.len())
}

fn finish_proof(h: &mut Harness) -> TsumegoProofView {
    start_proof(h);
    let job = h.wb.take_proof_job().expect("supported setup");
    h.wb.finish_proof(job.run(|_, _| {}));
    target(h).proof.unwrap()
}

fn verify_corner(h: &mut Harness) -> TsumegoCommand {
    pick_only(h, Point { x: 0, y: 0 });
    let v = start_proof(h);
    let job = h.wb.take_proof_job().expect("supported setup");
    h.wb.finish_proof(job.run(|_, _| {}));
    let proof = target(h).proof.unwrap();
    assert_eq!(proof.first, Some(Point { x: 0, y: 1 }));
    TsumegoCommand::TryProof { version: v.version, task: proof.task }
}

#[test]
fn proof_snapshot_below_root_is_a_complete_setup() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]RU[japanese];AB[aa]AW[ba]PL[W])");
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    verify_corner(&mut h);
}

#[test]
fn proof_trial_honors_color_over_main_branch() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    wall_up(&mut h);
    let point = Point { x: 0, y: 1 };
    h.wb.edit(EditCommand::Play { point, color: Some(Stone::Black) }).unwrap();
    assert!(h.wb.navigate(Navigation::Back(1)));
    let play = verify_corner(&mut h);
    assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Done);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
}

#[test]
fn proof_rule_override_invalidates_existing_and_pending_results() {
    for pending in [false, true] {
        let mut h = Harness::new();
        h.engine_name = "Leela Zero";
        h.open_sgf("(;SZ[19]RU[japanese]AB[aa]AW[ba]PL[W])");
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        wall_up(&mut h);
        let fg = h.start_primary();
        h.serve_gtp(fg);
        let prompt = h.wb.view(false).rules_prompt.unwrap();
        let play = verify_corner(&mut h);
        if pending { start_proof(&mut h); }
        let job = h.wb.take_proof_job();
        assert!(h.wb.answer_rules_prompt(prompt.prompt, true));
        if let Some(job) = job { h.wb.finish_proof(job.run(|_, _| {})); }
        assert!(target(&mut h).proof.is_none());
        assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Unchanged);
    }
}

#[test]
fn proof_root_turn_must_match_the_setup() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W])");
    let fg = h.start_primary();
    h.serve_gtp(fg);
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let play = verify_corner(&mut h);
    h.wb.tsumego(play).unwrap();
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(h.wb.edit(EditCommand::ChangeTurn).unwrap(), CommandResult::Done);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
}

#[test]
fn proof_requires_boolean_suicide_rule() {
    for value in [r#""true""#, "1"] {
        let mut h = Harness::new();
        let rules = r#"{"ko":"SIMPLE","scoring":"AREA","tax":"NONE","suicide":VALUE,"hasButton":false,"whiteHandicapBonus":"0","friendlyPassOk":false}"#.replace("VALUE", value);
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[aa]AW[ba]PL[W])"));
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        pick_only(&mut h, Point { x: 0, y: 0 });
        assert_eq!(start_proof(&mut h).proof.unwrap().status, TsumegoProofStatus::Rules);
    }
}


fn start_proof(h: &mut Harness) -> TsumegoTargetView {
    let v = target(h);
    let task = v.proof.map(|p| p.task).unwrap_or_default();
    let op = TsumegoCommand::StartProof { version: v.version, task, limit: 10_000 };
    assert_eq!(h.wb.tsumego(op).unwrap(), CommandResult::Done);
    target(h)
}

#[test]
fn stopping_freezes_actual_usage_and_only_a_new_request_can_resume() {
    use TsumegoProofStatus::*;
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick_only(&mut h, Point { x: 0, y: 0 });
    let version = target(&mut h).version;
    let start = |task, limit| TsumegoCommand::StartProof { version: version.clone(), task, limit };
    assert!(h.wb.tsumego(start(String::new(), 1_000_001)).is_err());
    assert!(h.wb.take_proof_job().is_none());
    h.wb.tsumego(start(String::new(), 100_000)).unwrap();
    let job = h.wb.take_proof_job().unwrap();
    let mut stopped = None;
    let late = job.run(|id, nodes| {
        if nodes == 0 { return; }
        assert!(stopped.is_none());
        h.wb.tsumego(TsumegoCommand::StopProof { version: version.clone(), task: id.to_string() }).unwrap();
        assert!(!h.wb.proof_progress(id, nodes + 1));
        stopped = Some(nodes);
    });
    h.wb.finish_proof(late);
    assert!(h.wb.take_proof_job().is_none());
    let proof = target(&mut h).proof.unwrap();
    assert_eq!((proof.status, proof.used, proof.limit), (Stopped, stopped.unwrap(), 100_000));
    let resume = start(proof.task, 1_000_000);
    h.wb.tsumego(resume.clone()).unwrap();
    let job = h.wb.take_proof_job().unwrap();
    let reply = job.run(|_, n| assert!(n <= 1_000_000));
    h.wb.finish_proof(reply);
    let proof = target(&mut h).proof.unwrap();
    assert_eq!((proof.status, proof.limit), (Dead, 1_000_000));
    assert_eq!(h.wb.tsumego(resume).unwrap(), CommandResult::Unchanged);
}

#[test]
fn trial_and_back_isolate_running_proofs_in_both_directions() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa][ab][ca]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick_only(&mut h, Point { x: 0, y: 0 });
    wall_up(&mut h);
    let root = start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    play(&mut h, 1, 0);
    let trial = start_proof(&mut h);
    assert_eq!(trial.to_play, Stone::White);
    assert!(h.wb.take_proof_job().is_none());
    h.wb.finish_proof(job.run(|_, _| panic!("cancelled root published progress")));
    assert_eq!(target(&mut h).proof, trial.proof);
    let job = h.wb.take_proof_job().unwrap();
    assert!(h.wb.navigate(Navigation::Back(1)));
    let back = start_proof(&mut h);
    assert_eq!(back.stones, root.stones);
    assert_eq!(back.to_play, root.to_play);
    h.wb.finish_proof(job.run(|_, _| panic!("cancelled trial published progress")));
    assert_eq!(target(&mut h).proof, back.proof);
    assert!(h.wb.take_proof_job().is_some());
}

#[test]
fn proof_jobs_cannot_commit_across_stop_selection_revision_or_session() {
    use TsumegoProofStatus::*;
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W])");
    let enter = |h: &mut Harness| {
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        pick_only(h, Point { x: 0, y: 0 });
    };
    enter(&mut h);
    let first = start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    let late = job.run(|_, _| {});
    let stop = TsumegoCommand::StopProof { version: first.version, task: first.proof.unwrap().task };
    h.wb.tsumego(stop.clone()).unwrap();
    h.wb.finish_proof(late);
    assert_eq!(target(&mut h).proof.unwrap().status, Stopped);
    start_proof(&mut h);
    assert_eq!(h.wb.tsumego(stop).unwrap(), CommandResult::Unchanged);
    let job = h.wb.take_proof_job().unwrap();
    pick_only(&mut h, Point { x: 1, y: 0 });
    start_proof(&mut h);
    assert!(h.wb.take_proof_job().is_none());
    h.wb.finish_proof(job.failure());
    assert_eq!(target(&mut h).proof.unwrap().status, Running);
    let job = h.wb.take_proof_job().unwrap();
    h.wb.finish_proof(job.failure());
    let failed = target(&mut h).proof.unwrap();
    assert_eq!((failed.status, failed.first), (Failed, None));
    start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    h.wb.tsumego(TsumegoCommand::SetProblemToPlay { color: Stone::Black }).unwrap();
    h.wb.finish_proof(job.failure());
    assert!(target(&mut h).proof.is_none());
    pick_only(&mut h, Point { x: 0, y: 0 });
    start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    back(&mut h);
    enter(&mut h);
    start_proof(&mut h);
    h.wb.finish_proof(job.failure());
    assert_eq!(target(&mut h).proof.unwrap().status, Running);
}

#[test]
fn proof_threats_version_the_conditions_without_changing_the_target_or_record() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W])");
    let origin = h.wb.document().id;
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let try_initial = verify_corner(&mut h);
    let initial = target(&mut h);
    let setup = h.wb.tsumego_problem_sgf("test");
    let set = |v: &TsumegoTargetView, black, white| TsumegoCommand::SetProofThreats {
        version: v.version.clone(), black, white,
    };
    assert_eq!((initial.black_threats, initial.white_threats), (0, 0));
    assert_eq!(h.wb.tsumego(set(&initial, 0, 0)).unwrap(), CommandResult::Unchanged);
    assert_eq!(target(&mut h).proof.unwrap().task, initial.proof.as_ref().unwrap().task);
    assert!(h.wb.tsumego(set(&initial, 10, 0)).is_err());
    assert_eq!(h.wb.record_gate(&Command::Tsumego { op: set(&initial, 1, 0) }, Some(origin)), Some(CommandResult::Unchanged));

    assert_eq!(h.wb.tsumego(set(&initial, 9, 1)).unwrap(), CommandResult::Done);
    let changed = target(&mut h);
    assert_eq!((changed.black_threats, changed.white_threats), (9, 1));
    assert_eq!(changed.anchors, initial.anchors);
    assert_eq!(changed.stones, initial.stones);
    assert_eq!(changed.to_play, initial.to_play);
    assert_eq!(changed.status, TsumegoTargetStatus::Ready);
    assert_ne!(changed.version, initial.version);
    assert!(changed.proof.is_none());
    assert_eq!(h.wb.tsumego(try_initial).unwrap(), CommandResult::Unchanged);
    assert_eq!(h.wb.tsumego(set(&initial, 0, 0)).unwrap(), CommandResult::Unchanged);
    assert_eq!(h.wb.tsumego_problem_sgf("test"), setup);

    let running = start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    let mut running_id = None;
    let late = job.run(|id, _| running_id = Some(id));
    assert_eq!(h.wb.tsumego(set(&running, 1, 0)).unwrap(), CommandResult::Done);
    assert!(!h.wb.proof_progress(running_id.unwrap(), 1));
    let replacement = start_proof(&mut h).proof.unwrap();
    assert!(h.wb.take_proof_job().is_none());
    h.wb.finish_proof(late);
    let current = target(&mut h).proof.unwrap();
    assert_eq!((current.task, current.status, current.used), (replacement.task, TsumegoProofStatus::Running, 0));
    let job = h.wb.take_proof_job().unwrap();
    h.wb.finish_proof(job.run(|_, _| {}));
    assert_eq!(target(&mut h).proof.unwrap().status, TsumegoProofStatus::Dead);
    assert_eq!(back(&mut h), CommandResult::Done);
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let reopened = target(&mut h);
    assert_eq!((reopened.black_threats, reopened.white_threats), (0, 0));
}

#[test]
fn edited_superko_setup_starts_a_new_history() {
    for rules in ["chinese-ogs", "aga"] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[aa]AW[ba]PL[W])"));
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        h.wb.tsumego(TsumegoCommand::ToggleProblemStone {
            point: Point { x: 2, y: 0 }, color: Stone::Black,
        }).unwrap();
        verify_corner(&mut h);
    }
}

#[test]
fn superko_forbidden_snapback_does_not_block_remaining_target() {
    for rules in ["chinese-ogs", "aga"] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[10:13]RU[{rules}]AB[aa][ca][ea][ga][ja][cb][db][eb][fb][gb][ac][bc][cc]AW[ia][ib][jc]PL[W];W[ba];B[];W[bb];B[])"));
        assert!(h.wb.navigate(Navigation::Last));
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        wall_up(&mut h);
        pick_only(&mut h, Point { x: 0, y: 0 });
        pick(&mut h, Point { x: 9, y: 0 });
        play(&mut h, 0, 1);
        // Black aa would recreate the root with White to play.
        assert_eq!(start_proof(&mut h).proof.unwrap().status, TsumegoProofStatus::Running);
        assert!(h.wb.take_proof_job().is_some());
    }
}

#[test]
fn intervening_capture_cannot_drop_a_recoverable_target_from_the_proof() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[10:13]AB[aa][ca][ea][ga][ja][cb][db][eb][fb][gb][ac][bc][cc]AW[ba][bb][ia][ib][jc]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    wall_up(&mut h);
    pick_only(&mut h, Point { x: 0, y: 0 });
    pick(&mut h, Point { x: 9, y: 0 });
    play(&mut h, 0, 1);
    start_proof(&mut h);
    if let Some(job) = h.wb.take_proof_job() {
        h.wb.finish_proof(job.run(|_, _| {}));
    }
    assert_ne!(target(&mut h).proof.unwrap().status, TsumegoProofStatus::Dead);
    play(&mut h, 0, 0);
    assert_eq!(target(&mut h).anchors.len(), 2);
}

#[test]
fn verification_accepts_non_suicide_superko_with_complete_history() {
    for rules in ["chinese-ogs", "aga"] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[aa]AW[ba]PL[B];B[ca])"));
        assert!(h.wb.navigate(Navigation::Last));
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        verify_corner(&mut h);
    }
}

#[test]
fn situational_proof_rejects_source_history_with_non_alternating_turns() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]RU[aga]AB[aa]AW[ba]PL[W];B[ca])");
    assert!(h.wb.navigate(Navigation::Last));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick_only(&mut h, Point { x: 0, y: 0 });
    assert_eq!(start_proof(&mut h).proof.unwrap().status, TsumegoProofStatus::History);
    assert!(h.wb.take_proof_job().is_none());
}

#[test]
fn proof_rejects_superko_repetition_already_present_in_the_source() {
    for rules in ["chinese-ogs", "aga"] {
        let mut h = Harness::new();
        // The recapture after two passes passes the SGF importer's simple ko check,
        // but it repeats the root board with Black to play under both superko rules.
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc];W[];B[];W[bb])"));
        assert!(h.wb.navigate(Navigation::Last));
        assert_eq!(h.wb.document().record.node(h.wb.cursor()).to_play, Stone::Black);
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        pick_only(&mut h, Point { x: 0, y: 1 });
        assert_eq!(start_proof(&mut h).proof.unwrap().status, TsumegoProofStatus::History);
        assert!(h.wb.take_proof_job().is_none());
    }
}

#[test]
fn verification_requires_supported_rules_and_counts_trial_passes() {
    for (rules, expected) in [
        ("tromp-taylor", TsumegoProofStatus::Rules),
        ("japanese", TsumegoProofStatus::Unsettled),
        ("chinese-ogs", TsumegoProofStatus::Unsettled),
        ("aga", TsumegoProofStatus::Unsettled),
    ] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[aa]AW[ba]PL[W])"));
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        wall_up(&mut h);
        pick_only(&mut h, Point { x: 0, y: 0 });
        h.wb.edit(EditCommand::Pass).unwrap();
        h.wb.edit(EditCommand::Pass).unwrap();
        start_proof(&mut h);
        if let Some(job) = h.wb.take_proof_job() {
            h.wb.finish_proof(job.run(|_, _| {}));
        }
        let proof = target(&mut h).proof.unwrap();
        assert_eq!((proof.status, proof.first), (expected, None));
    }
}


#[test]
fn proof_preview_is_read_only_and_trials_require_the_current_path() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W]C[original])");
    let original = h.wb.record_text("test");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    verify_corner(&mut h);
    let setup = h.wb.record_text("test");
    let v = target(&mut h);
    let task = v.proof.unwrap().task;
    let browse = |path| TsumegoCommand::BrowseProof { version: v.version.clone(), task: task.clone(), path: Some(path) };
    let play = TsumegoCommand::TryBranch { version: v.version.clone(), task: task.clone(), path: vec![0] };
    assert_eq!(h.wb.tsumego(browse(vec![0])).unwrap(), CommandResult::Done);
    assert_eq!(target(&mut h).proof.unwrap().branch.unwrap().kind, ProofNodeKind::Captured);
    h.wb.tsumego(browse(vec![])).unwrap();
    assert_eq!(h.wb.tsumego(play.clone()).unwrap(), CommandResult::Unchanged);
    assert_eq!(h.wb.record_text("test"), setup);
    h.wb.tsumego(browse(vec![0])).unwrap();
    assert_eq!(h.wb.tsumego(play.clone()).unwrap(), CommandResult::Done);
    assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Unchanged);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    h.wb.tsumego(TsumegoCommand::Exit).unwrap();
    assert_eq!(h.wb.record_text("test"), original);
}

#[test]
fn offline_capture_tries_only_the_certified_move_and_restores_original() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W]C[original])");
    let original = h.wb.document().id;
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick_only(&mut h, Point { x: 0, y: 0 });
    let setup = h.wb.tsumego_problem_sgf("test");
    let v = start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    let result = job.run(|_, _| {});
    h.wb.finish_proof(result);
    let proof = target(&mut h).proof.unwrap();
    assert_eq!(proof.status, TsumegoProofStatus::Dead);
    assert_eq!(proof.first, Some(Point { x: 0, y: 1 }));
    let play = TsumegoCommand::TryProof { version: v.version, task: proof.task };
    assert_eq!(h.wb.tsumego(play.clone()).unwrap(), CommandResult::Done);
    assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Unchanged);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    assert!(target(&mut h).proof.is_none());
    assert_eq!(h.wb.tsumego_problem_sgf("test"), setup);
    h.wb.tsumego(TsumegoCommand::Exit).unwrap();
    assert_eq!(h.wb.document().id, original);
}


#[test]
fn targets_follow_only_matching_pure_variations() {
    use TsumegoTargetRefusal::*;
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa][ab][ca]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    assert_eq!(target(&mut h).color, None);
    let corner = Point { x: 0, y: 0 };
    pick(&mut h, corner);
    assert_eq!(target(&mut h).stones.len(), 2);
    assert_eq!(target(&mut h).liberties.len(), 3);
    picking(&mut h, true);
    let other = CommandResult::TsumegoTargetRefused { reason: OtherColor };
    assert_eq!(click(&mut h, 4, 0), other);
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 2));
    let stale = target(&mut h).version;
    click(&mut h, 2, 0);
    let again = TsumegoCommand::SelectTarget { point: Point { x: 2, y: 0 }, version: stale };
    assert_eq!(h.wb.tsumego(again).unwrap(), CommandResult::Unchanged);
    picking(&mut h, false);
    assert_eq!(selected(&mut h), (Some(Stone::Black), 2, 3));
    assert_eq!(target(&mut h).liberties.len(), 5);
    wall_up(&mut h);
    play(&mut h, 1, 0);
    // Joined: one chain, dropped by one click.
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 4));
    assert_eq!(target(&mut h).to_play, Stone::White);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(selected(&mut h), (Some(Stone::Black), 2, 3));
    pick_only(&mut h, Point { x: 4, y: 0 });
    assert_eq!(target(&mut h).color, Some(Stone::White));
    assert_eq!(target(&mut h).to_play, Stone::Black);
    h.wb.tsumego(TsumegoCommand::EditProblem).unwrap();
    let extra = TsumegoCommand::SetProblemStone { point: Point { x: 6, y: 4 }, stone: Some(Stone::Black) };
    h.wb.tsumego(extra).unwrap();
    h.wb.tsumego(TsumegoCommand::FinishProblem).unwrap();
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Changed);
    assert!(target(&mut h).stones.is_empty());
}

#[test]
fn target_replay_respects_the_record_ko_and_passes() {
    for (rules, expected) in [("japanese", TsumegoTargetStatus::Captured), ("tromp-taylor", TsumegoTargetStatus::Outside)] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]RU[{rules}]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])"));
        h.wb.navigate(Navigation::Last);
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        pick_only(&mut h, Point { x: 1, y: 2 });
        wall_up(&mut h);
        // The artificial record starts at a setup; only the original knows this recapture is illegal.
        play(&mut h, 1, 1);
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
        assert!(h.wb.navigate(Navigation::Back(1)));
        for _ in 0..2 {
            h.dispatch(Command::Edit { op: EditCommand::Pass });
        }
        play(&mut h, 1, 1);
        assert_eq!(target(&mut h).status, expected);
        assert!(target(&mut h).stones.is_empty());
    }
}

#[test]
fn trial_snapback_restores_identity_at_another_point_in_the_lost_chain_only_immediately() {
    let anchor = Point { x: 0, y: 0 };
    let recovery = Point { x: 0, y: 1 };
    let mut h = Harness::new();
    // White ac captures aa and ab. Black ab captures only White ac; aa stays empty.
    h.open_sgf("(;SZ[19]AB[aa][ab][bc][ad]AW[ba][bb]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    wall_up(&mut h);
    pick_only(&mut h, anchor);
    play(&mut h, 0, 2);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    play(&mut h, recovery.x, recovery.y);
    let restored = target(&mut h);
    assert_eq!(restored.status, TsumegoTargetStatus::Ready);
    assert_eq!(restored.anchors, [recovery]);
    assert_eq!(restored.stones, [recovery]);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    for _ in 0..2 {
        h.dispatch(Command::Edit { op: EditCommand::Pass });
    }
    play(&mut h, recovery.x, recovery.y);
    let delayed = target(&mut h);
    assert_eq!(delayed.status, TsumegoTargetStatus::Captured);
    assert!(delayed.stones.is_empty());
}

#[test]
fn targets_exclude_artificial_stones_and_external_threats() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AW[ra][rb]AB[rc][qa])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.wb.tsumego(TsumegoCommand::SetFrameSettings { settings: frame_settings(2, false) }).unwrap();
    wall_up(&mut h);
    let v = h.wb.view(false);
    let frame = v.tsumego.unwrap().applied.unwrap();
    let stone = |p: &Point| v.position.stones[BoardSize::STANDARD.index(*p)];
    let threats = frame.ko_threat_points;
    let wall = (0..19).flat_map(|x| (0..19).map(move |y| Point { x, y }))
        .find(|p| !frame.problem_points.contains(p) && stone(p).is_some()).unwrap();
    picking(&mut h, true);
    let refused = CommandResult::TsumegoTargetRefused { reason: TsumegoTargetRefusal::Wall };
    assert_eq!(click(&mut h, wall.x, wall.y), refused);
    assert_eq!(target(&mut h).color, None);
    pick_only(&mut h, Point { x: 17, y: 0 });
    let p = threats.iter().find(|p| stone(p).is_none()).unwrap();
    play(&mut h, p.x, p.y);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).stones.len(), 2);
}

#[test]
fn picking_owns_play_and_different_trial_branches_do_not_inherit_targets() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa][ab]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let anchor = Point { x: 0, y: 0 };
    pick_only(&mut h, anchor);
    wall_up(&mut h);
    let trial = Point { x: 2, y: 0 };
    picking(&mut h, true);
    for op in [EditCommand::Play { point: trial, color: None }, EditCommand::Pass,
               EditCommand::PlayBestMove, EditCommand::PlayVariation { moves: vec![Some(trial)] }] {
        assert_eq!(h.dispatch(Command::Edit { op }), CommandResult::Unchanged);
    }
    assert_eq!(click(&mut h, trial.x, trial.y), CommandResult::Unchanged);
    assert_eq!(h.wb.view(false).position.move_number, 0);
    picking(&mut h, false);
    play(&mut h, trial.x, trial.y);
    pick(&mut h, trial);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Unplayed);
    assert_eq!(target(&mut h).anchors, [anchor]);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    assert_eq!(target(&mut h).anchors, [anchor, trial]);
    let there = h.wb.view(false).position.node;
    assert!(h.wb.navigate(Navigation::Back(1)));
    play(&mut h, 3, 1);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Unplayed);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert!(h.wb.goto_node(there).unwrap());
    picking(&mut h, true);
    click(&mut h, trial.x, trial.y);
    picking(&mut h, false);
    assert!(h.wb.navigate(Navigation::Back(1)));
    for change in [StoneChange::Delete, StoneChange::Switch, StoneChange::MoveTo { point: Point { x: 1, y: 1 } }] {
        h.dispatch(Command::Edit { op: EditCommand::EditStone { point: anchor, change } });
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
        h.dispatch(Command::Edit { op: EditCommand::UndoEdit });
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Ready);
    }
}

#[test]
fn a_click_selects_the_whole_chain_and_another_anywhere_on_it_drops_it() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa][ab][ca]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    assert_eq!(click(&mut h, 0, 0), CommandResult::Unchanged);
    picking(&mut h, true);
    click(&mut h, 0, 0);
    click(&mut h, 2, 0);
    click(&mut h, 0, 1);
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 1));
    // With nothing selected the other colour can be.
    click(&mut h, 2, 0);
    assert_eq!(selected(&mut h), (None, 0, 0));
    click(&mut h, 4, 0);
    assert_eq!(selected(&mut h), (Some(Stone::White), 1, 1));
    click(&mut h, 4, 0);
    picking(&mut h, false);
    // The stone clicked may be a trial stone: the chain is still selected before it was played.
    play(&mut h, 1, 0);
    pick(&mut h, Point { x: 1, y: 0 });
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 4));
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Ready);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    // Both chains selected before they join are dropped together after.
    picking(&mut h, true);
    click(&mut h, 0, 0);
    assert!(h.wb.navigate(Navigation::Back(1)));
    click(&mut h, 0, 0);
    click(&mut h, 2, 0);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 4));
    click(&mut h, 1, 0);
    assert_eq!(selected(&mut h), (None, 0, 0));
}

/// `rows` in the top left corner of an empty 19x19 board, `X` Black, White to play.
fn corner_sgf(rows: &[&str]) -> String {
    let stones = |of: u8| -> String {
        rows.iter()
            .enumerate()
            .flat_map(|(y, row)| row.bytes().enumerate().filter(move |&(_, c)| c == of).map(move |(x, _)| (x as u8, y as u8)))
            .map(|(x, y)| format!("[{}{}]", (b'a' + x) as char, (b'a' + y) as char))
            .collect()
    };
    format!("(;SZ[19]AB{}AW{}PL[W])", stones(b'X'), stones(b'O'))
}

#[test]
fn two_selected_chains_live_with_one_and_die_only_together() {
    use TsumegoProofStatus::*;
    let mut h = Harness::new();
    // The left chain has two eyes, the right one is captured at once.
    h.open_sgf(&corner_sgf(&["OOOOOOOOOOO", "OXXXXXOX.OO", "OX.X.XOOOOO", "OXXXXXOOOOO", "OOOOOOOOOOO"]));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, Point { x: 7, y: 1 });
    let proof = finish_proof(&mut h);
    assert_eq!((proof.status, proof.first), (Dead, Some(Point { x: 8, y: 1 })));
    pick(&mut h, Point { x: 1, y: 1 });
    assert!(target(&mut h).proof.is_none());
    assert_eq!(selected(&mut h), (Some(Stone::Black), 2, 14));
    assert_eq!(finish_proof(&mut h).status, Alive);
    // Capturing the one leaves the other's mark; going back restores both.
    play(&mut h, 8, 1);
    assert!(target(&mut h).proof.is_none());
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 13));
    assert_eq!(finish_proof(&mut h).status, Alive);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(selected(&mut h), (Some(Stone::Black), 2, 14));

    let mut h = Harness::new();
    h.open_sgf(&corner_sgf(&["OOOOOOOO", "X.OOO.XO", "OOOOOOOO"]));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, Point { x: 0, y: 1 });
    pick(&mut h, Point { x: 6, y: 1 });
    let proof = finish_proof(&mut h);
    assert_eq!(proof.status, Dead);
    let v = target(&mut h).version;
    assert_eq!(h.wb.tsumego(TsumegoCommand::TryProof { version: v, task: proof.task }).unwrap(), CommandResult::Done);
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 1));
    assert_eq!(finish_proof(&mut h).status, Dead);
}

#[test]
fn a_selected_trial_chain_keeps_its_colour_where_it_is_not_played_yet() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa][ab]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, Point { x: 0, y: 0 });
    play(&mut h, 2, 0);
    pick(&mut h, Point { x: 2, y: 0 });
    assert!(h.wb.navigate(Navigation::Back(1)));
    picking(&mut h, true);
    let refused = CommandResult::TsumegoTargetRefused { reason: TsumegoTargetRefusal::OtherColor };
    assert_eq!(click(&mut h, 4, 0), refused);
    // The chain of 原题面 keeps its mark here, so a click visibly drops or selects it.
    assert_eq!((target(&mut h).status, selected(&mut h)), (TsumegoTargetStatus::Unplayed, (Some(Stone::Black), 1, 2)));
    assert!(h.wb.navigate(Navigation::Forward(1)));
    assert_eq!(selected(&mut h), (Some(Stone::Black), 2, 3));
    // The wall leaves the move, and the chain made of it; once deleted, the move takes it along.
    click(&mut h, 0, 0);
    picking(&mut h, false);
    wall_up(&mut h);
    assert_eq!((target(&mut h).status, selected(&mut h)), (TsumegoTargetStatus::Ready, (Some(Stone::Black), 1, 1)));
    h.dispatch(Command::Edit { op: EditCommand::DeleteMoveNoHint });
    assert_eq!((target(&mut h).status, selected(&mut h)), (TsumegoTargetStatus::Ready, (None, 0, 0)));
    picking(&mut h, true);
    assert_eq!(click(&mut h, 4, 0), CommandResult::Done);
    assert_eq!(selected(&mut h), (Some(Stone::White), 1, 1));
}

#[test]
fn dropping_the_last_chain_shown_keeps_the_captured_one() {
    let mut h = Harness::new();
    h.open_sgf(&corner_sgf(&["OOOOOOOOOOO", "OXXXXXOX.OO", "OX.X.XOOOOO", "OXXXXXOOOOO", "OOOOOOOOOOO"]));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, Point { x: 7, y: 1 });
    pick(&mut h, Point { x: 1, y: 1 });
    play(&mut h, 8, 1);
    picking(&mut h, true);
    click(&mut h, 1, 1);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    let refused = CommandResult::TsumegoTargetRefused { reason: TsumegoTargetRefusal::OtherColor };
    assert_eq!(click(&mut h, 0, 0), refused);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 1));
    // Dropped where it stands, it leaves the other colour free.
    click(&mut h, 7, 1);
    assert_eq!(click(&mut h, 0, 0), CommandResult::Done);
    assert_eq!(target(&mut h).color, Some(Stone::White));
}

#[test]
fn choosing_again_keeps_the_proof_until_the_selection_changes_and_starting_ends_it() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let play = verify_corner(&mut h);
    let proof = target(&mut h).proof;
    picking(&mut h, true);
    assert_eq!(h.wb.tsumego(play.clone()).unwrap(), CommandResult::Unchanged);
    assert_eq!(click(&mut h, 5, 5), CommandResult::Unchanged);
    picking(&mut h, false);
    assert_eq!(target(&mut h).proof, proof);
    picking(&mut h, true);
    click(&mut h, 0, 0);
    click(&mut h, 0, 0);
    assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Unchanged);
    assert!(target(&mut h).proof.is_none());
    let running = start_proof(&mut h);
    assert!(!running.picking);
    assert_eq!(running.proof.unwrap().status, TsumegoProofStatus::Running);
}

#[test]
fn the_engine_and_the_verification_stop_without_each_other() {
    let (mut h, fg, _) = trying("9", CORNER);
    pick(&mut h, Point { x: 0, y: 1 });
    start_proof(&mut h);
    h.dispatch(Command::ToggleAnalysis);
    h.serve_gtp(fg);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Stopped);
    assert_eq!(target(&mut h).proof.unwrap().status, TsumegoProofStatus::Running);
    h.dispatch(Command::ToggleAnalysis);
    h.serve_gtp(fg);
    let v = target(&mut h);
    let stop = TsumegoCommand::StopProof { version: v.version, task: v.proof.unwrap().task };
    assert_eq!(study_op(&mut h, stop), CommandResult::Done);
    assert_eq!(target(&mut h).proof.unwrap().status, TsumegoProofStatus::Stopped);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
    assert!(!h.serve_gtp(fg).iter().any(|c| c == "stop"));
}

// ---------------------------------------------------------------------------- 试下

/// White's three-point eye space in the corner inside Black's stones, Black first.
const CORNER: &str = "RU[japanese]AW[da][ab][bb][cb][db]AB[ea][eb][ac][bc][cc][dc][ec]PL[B]";
/// A black and a white stone in the open.
const OPEN: &str = "RU[japanese]AB[cc]AW[ec]PL[B]";

/// Opens `problem` on a `size` board and enters it; what the engine is sent then.
fn try_problem(h: &mut Harness, fg: InstanceId, size: &str, problem: &str) -> Vec<String> {
    h.open_sgf(&format!("(;SZ[{size}]{problem})"));
    h.serve_gtp(fg);
    assert_eq!(
        study_op(h, TsumegoCommand::Enter),
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::Trial }
    );
    h.serve_gtp(fg)
}

fn trying(size: &str, problem: &str) -> (Harness, InstanceId, Vec<String>) {
    let mut h = Harness::new();
    let fg = h.start_primary();
    let cmds = try_problem(&mut h, fg, size, problem);
    (h, fg, cmds)
}

fn analysis_state(h: &mut Harness) -> TsumegoAnalysis {
    h.wb.view(false).tsumego.unwrap().analysis.unwrap()
}

fn starts_analysis(cmds: &[String]) -> bool {
    cmds.iter().any(|c| c.contains("-analyze"))
}

/// Asserts that the last analysis keeps both sides' first seven moves to the points drawn `#`,
/// rows top to bottom; rows left out hold none.
fn assert_range(what: &str, cmds: &[String], (width, height): (u16, u16), drawn: &[&str]) {
    let size = BoardSize { width, height };
    let (points, depth) = allow_of(&last_analyze(cmds)).unwrap_or_else(|| panic!("{what}: not restricted"));
    let rows: Vec<String> = (0..height)
        .map(|y| {
            let mark = |x| if points.contains(&gtp::vertex(size, Point { x, y })) { '#' } else { '.' };
            (0..width).map(mark).collect()
        })
        .collect();
    let mut expected: Vec<String> = drawn.iter().map(|row| row.to_string()).collect();
    expected.resize(usize::from(height), ".".repeat(usize::from(width)));
    assert_eq!((rows, depth), (expected, 7), "{what}");
}

#[test]
fn both_sides_first_seven_moves_keep_to_the_problems_range() {
    let nine = (9, 9);
    let (_, _, cmds) = trying("9", CORNER);
    assert_range("eye space of one colour", &cmds, nine, &["#####....", "#####....", "#####...."]);
    let (_, _, cmds) = trying("9", OPEN);
    assert_range("open problem", &cmds, nine, &[".........", ".#####...", ".#####...", ".#####..."]);
    let edge = [".........", ".........", ".........", ".........", ".........", ".........", ".....####", ".....####", ".....####"];
    let (_, _, cmds) = trying("9", "RU[japanese]AB[hi]AW[gh]PL[B]");
    assert_range("at the edges", &cmds, nine, &edge);
    // Everything empty around a lone stone is outside it: the rectangle itself is used.
    let (_, _, cmds) = trying("9", "RU[japanese]AB[ee]PL[W]");
    assert_range("nothing empty left", &cmds, nine, &[".........", ".........", ".........", "...###...", "...###...", "...###..."]);

    let (mut h, fg, cmds) = trying("9", "RU[japanese]AW[aa]AB[ba]PL[B]");
    assert_range("before the capture", &cmds, nine, &["###......", "###......"]);
    play(&mut h, 0, 1);
    assert_eq!(h.wb.view(false).position.stones[0], None);
    assert_range("a captured stone's point", &h.serve_gtp(fg), nine, &["###......", "###......", "###......"]);
}

#[test]
fn an_edge_cut_belongs_to_the_fight_even_when_the_first_line_opens_to_the_outside() {
    // B9 cuts C9 from B8 against Black's C8. F9 is just open ground.
    let (mut h, fg, cmds) = trying("9", "AB[cb][db]AW[ca][ea][bb][eb][bc][cc][dc][ec]PL[B]");
    let (points, depth) = allow_of(&last_analyze(&cmds)).unwrap();
    assert_eq!(depth, 7);
    assert!(points.iter().any(|p| p == "B9"));
    assert!(!points.iter().any(|p| p == "F9"));
    h.feed(fg, "info move F9 visits 60 winrate 0.7 order 0 pv F9 info move B9 visits 40 winrate 0.6 order 1 pv B9 rootInfo visits 100");
    let view = h.wb.view(false);
    assert_eq!(view.analysis.unwrap().candidates[0].point, Some(Point { x: 1, y: 0 }));
}

#[test]
fn a_trial_exchange_opens_short_extensions_but_not_the_whole_side() {
    let (mut h, fg, cmds) = trying("13:9", "AB[ib]AW[jd]PL[B]");
    let initial = allow_of(&last_analyze(&cmds)).unwrap();
    assert!(!initial.0.iter().any(|p| p == "E8"));
    play(&mut h, 8, 2);
    h.serve_gtp(fg);
    play(&mut h, 9, 2);
    let (points, depth) = allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap();
    assert_eq!(depth, 7);
    // J8 has room for a three-space extension towards E8, but no farther.
    assert!(points.iter().any(|p| p == "E8"));
    assert!(!points.iter().any(|p| p == "D8"));
    assert!(!points.iter().any(|p| p == "E9"));
    assert!(h.wb.navigate(Navigation::Back(2)));
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap(), initial);
}

#[test]
fn capturing_a_trial_stone_does_not_close_the_extension_on_that_line_of_play() {
    let (mut h, fg, cmds) = trying("13:9", "RU[japanese]AB[jb][kc][jd]AW[id]PL[B]");
    let allows_e6 = |cmds: &[String]| allow_of(&last_analyze(cmds)).unwrap().0.iter().any(|v| v == "E6");
    assert!(!allows_e6(&cmds));
    play(&mut h, 8, 0);
    h.serve_gtp(fg);
    play(&mut h, 9, 2);
    assert!(allows_e6(&h.serve_gtp(fg)));
    play(&mut h, 8, 2); // J7 captures K7, leaving J6 free to extend.
    assert_eq!(h.wb.view(false).position.stones[2 * 13 + 9], None);
    assert!(allows_e6(&h.serve_gtp(fg)));
    h.feed(fg, "info move E6 visits 40 winrate 0.6 order 0 pv E6 rootInfo visits 40");
    assert_eq!(h.wb.view(false).analysis.unwrap().candidates[0].point, Some(Point { x: 4, y: 3 }));
    assert!(h.wb.navigate(Navigation::Back(3)));
    assert!(!allows_e6(&h.serve_gtp(fg)));
}

#[test]
fn the_range_follows_the_moves_on_the_current_path() {
    let board = (13, 7);
    let problem = ["#####........", "#####........", "#####........"];
    let (mut h, fg, cmds) = trying("13:7", CORNER);
    assert_range("the problem", &cmds, board, &problem);
    // Out into the open ground outside: placed, and the range takes that ground in.
    play(&mut h, 8, 4);
    let wide = ["##########..."; 6];
    assert_range("after a move outside", &h.serve_gtp(fg), board, &wide);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_range("back", &h.serve_gtp(fg), board, &problem);
    // Neither a pass nor the other branch counts.
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::Pass }), CommandResult::Done);
    assert_range("after a pass", &h.serve_gtp(fg), board, &problem);
}

#[test]
fn a_range_without_a_legal_move_is_explained_and_not_analysed() {
    // Black's two eyes, White first: both are suicide.
    let (mut h, _, cmds) = trying("9", "RU[japanese]AB[ba][da][ab][bb][cb][db]PL[W]");
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::NoMoves);
    assert!(!starts_analysis(&cmds), "{cmds:?}");
}

#[test]
fn each_limit_is_sent_only_to_an_engine_that_keeps_to_it() {
    for (version, able) in [("1.16.4", true), ("1.5.2", false), ("custom build", false)] {
        let mut h = Harness::new();
        h.engine_version = version;
        let fg = h.start_primary();
        let expected = if able { TsumegoAnalysis::Running } else { TsumegoAnalysis::Unrestricted };

        let bare = try_problem(&mut h, fg, "19", CORNER);
        assert_eq!((analysis_state(&mut h), starts_analysis(&bare)), (expected, able), "{version}: {bare:?}");

        // Inside a wall without 仅限框内搜索 the whole board is analysed, by any engine.
        study_op(&mut h, TsumegoCommand::SetFrameSettings { settings: frame_settings(1, false) });
        wall_up(&mut h);
        let whole = last_analyze(&h.serve_gtp(fg));
        assert_eq!(allow_of(&whole), None, "{version}");
        assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);

        study_op(&mut h, TsumegoCommand::SetFrameSettings { settings: frame_settings(1, true) });
        let boxed = h.serve_gtp(fg);
        assert_eq!((analysis_state(&mut h), starts_analysis(&boxed)), (expected, able), "{version}: {boxed:?}");
        if able {
            let applied = h.wb.view(false).tsumego.unwrap().applied.unwrap();
            assert!(!applied.ko_threat_points.is_empty());
            let frame: HashSet<String> = applied.problem_points.iter().chain(&applied.ko_threat_points)
                .map(|p| vertex(p.x, p.y)).collect();
            let (points, depth) = allow_of(&last_analyze(&boxed)).unwrap();
            assert_eq!((points.into_iter().collect::<HashSet<_>>(), depth), (frame, 999));
        } else {
            assert!(boxed.iter().any(|c| c == "stop"), "{version}: {boxed:?}");
        }
    }
}

#[test]
fn a_refused_limit_is_not_replaced_by_the_whole_board() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[9]{CORNER})"));
    h.serve_gtp(fg);
    h.reject_next_kata_analysis = Some("Could not parse analyze arguments or arguments out of range: 'allow'");
    study_op(&mut h, TsumegoCommand::Enter);
    let sent = h.serve_gtp(fg);
    assert_eq!(sent.iter().filter(|c| c.starts_with("kata-analyze")).count(), 1, "{sent:?}");
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Unrestricted);
    play(&mut h, 1, 0);
    assert!(!starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Unrestricted);

    // A refusal of the position itself is that position's.
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[9]{CORNER})"));
    h.serve_gtp(fg);
    h.reject_next_kata_analysis = Some("cannot analyse this position");
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Rejected);
    play(&mut h, 1, 0);
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
}

#[test]
fn a_trial_shows_each_positions_own_results() {
    let (mut h, fg, _) = trying("9", CORNER);
    let visits = |h: &mut Harness| h.wb.view(false).analysis.map(|a| a.visits);
    h.feed(fg, &info_line("B9", 40, 0.6, 1.0));
    assert_eq!(visits(&mut h), Some(40));
    play(&mut h, 1, 0);
    assert_eq!(visits(&mut h), None);
    h.feed(fg, &info_line("A9", 50, 0.6, 1.0)); // Still the earlier position's stream.
    assert_eq!(visits(&mut h), None);
    let sent = h.serve_gtp(fg);
    assert!(sent.iter().any(|c| c == "play B B9"), "{sent:?}");
    h.feed(fg, &info_line("A9", 60, 0.4, -1.0));
    assert_eq!(visits(&mut h), Some(60));
    // Another branch from the start: White answers there, after Black's other move.
    assert!(h.wb.navigate(Navigation::Back(1)));
    play(&mut h, 0, 0);
    assert_eq!(visits(&mut h), None);
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(h.wb.view(false).position.to_play, Stone::White);
}

#[test]
fn a_stop_lasts_until_the_next_start_problem_or_finished_edit() {
    let (mut h, fg, _) = trying("9", CORNER);
    let stop = |h: &mut Harness| {
        assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
        assert!(h.serve_gtp(fg).iter().any(|c| c == "stop"));
        assert_eq!(analysis_state(h), TsumegoAnalysis::Stopped);
    };
    stop(&mut h);
    play(&mut h, 1, 0);
    assert!(!starts_analysis(&h.serve_gtp(fg)));
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert!(!starts_analysis(&h.serve_gtp(fg)));
    for on in [true, false] {
        study_op(&mut h, TsumegoCommand::SetWall { on });
        assert!(!starts_analysis(&h.serve_gtp(fg)));
    }
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Stopped);
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
    assert!(starts_analysis(&h.serve_gtp(fg)));

    stop(&mut h);
    study_op(&mut h, TsumegoCommand::EditProblem);
    assert_eq!(h.wb.view(false).tsumego.unwrap().analysis, None);
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Unchanged);
    assert!(!starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(study_op(&mut h, TsumegoCommand::FinishProblem), CommandResult::Done);
    assert!(starts_analysis(&h.serve_gtp(fg)));

    stop(&mut h);
    let picture = CapturedProblem { whole_board: false, size: BoardSize { width: 9, height: 9 }, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] };
    assert_eq!(capture(&mut h, picture), CommandResult::Done);
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
}

#[test]
fn a_limit_stops_only_the_position_it_was_reached_in() {
    let (mut h, fg, _) = trying("9", CORNER);
    let mut settings = h.wb.config().engine.analysis.clone();
    settings.limit_playout = true;
    settings.limit_playouts = 30;
    h.wb.set_analysis_settings(settings).unwrap();
    h.feed(fg, &info_line("B9", 40, 0.6, 1.0));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Limit);
    assert!(h.serve_gtp(fg).iter().any(|c| c == "stop"));
    play(&mut h, 1, 0);
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
}

/// 手顺 as the panel lists it: the moves of the selected line, a pass as `-`, each with its 另试
/// in brackets, and `*` after the shown one (first of all for the problem itself).
fn trail(h: &mut Harness) -> String {
    let view = h.wb.view(false);
    let trail = view.tsumego.unwrap().trail.expect("试下");
    let size = view.document.size;
    let name = |m: &TsumegoTrailMove| m.point.map_or("-".into(), |p| gtp::vertex(size, p));
    let mut text = String::from(if trail.shown == 0 { "*" } else { "" });
    for (i, step) in trail.steps.iter().enumerate() {
        let others: Vec<_> = step.others.iter().map(name).collect();
        let others = if others.is_empty() { String::new() } else { format!("({})", others.join(" ")) };
        text += &format!(" {}{others}{}", name(&step.played), if trail.shown as usize == i + 1 { "*" } else { "" });
    }
    text.trim_start().into()
}

#[test]
fn going_back_keeps_the_later_moves_and_another_move_becomes_the_line() {
    // No engine runs: the moves are the session's own.
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[9]{CORNER})"));
    study_op(&mut h, TsumegoCommand::Enter);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::NoEngine);
    assert_eq!(trail(&mut h), "*");
    play(&mut h, 1, 0);
    play(&mut h, 0, 0);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::Pass }), CommandResult::Done);
    assert_eq!(trail(&mut h), "B9 A9 -*");
    assert!(h.wb.navigate(Navigation::Back(2)));
    assert_eq!(trail(&mut h), "B9* A9 -");

    // Another answer midway: the earlier ones wait beside it.
    play(&mut h, 6, 6);
    play(&mut h, 7, 7);
    assert_eq!(trail(&mut h), "B9 G3(A9) H2*");
    // Browsing forward goes along the line in use, not the record's first variation.
    for (nav, shown) in [
        (Navigation::First, "* B9 G3(A9) H2"),
        (Navigation::Forward(2), "B9 G3(A9)* H2"),
        (Navigation::Back(1), "B9* G3(A9) H2"),
        (Navigation::Last, "B9 G3(A9) H2*"),
    ] {
        assert!(h.wb.navigate(nav));
        assert_eq!(trail(&mut h), shown);
    }
    assert!(h.wb.goto_move_number(1) && h.wb.goto_move_number(3));
    assert_eq!(trail(&mut h), "B9 G3(A9) H2*");
    assert!(h.wb.navigate(Navigation::Back(2)));
    let line_end = h.wb.view(false).position.line_end;

    // 另试 goes to that move, with what followed it; a second first move is found from the problem.
    let other = h.wb.view(false).tsumego.unwrap().trail.unwrap().steps[1].others[0].node;
    assert!(h.wb.goto_node(other).unwrap());
    assert_eq!(trail(&mut h), "B9 A9(G3)* -");
    assert!(h.wb.goto_node(line_end).unwrap());
    assert_eq!(trail(&mut h), "B9 G3(A9) H2*");
    assert!(h.wb.navigate(Navigation::First));
    play(&mut h, 0, 0);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(trail(&mut h), "* A9(B9)");
    assert_eq!(h.wb.view(false).position.next_moves, [Point { x: 0, y: 0 }, Point { x: 1, y: 0 }], "the board marks the line's own next move first");

    // 改题 without a change brings the line back with the position.
    study_op(&mut h, TsumegoCommand::EditProblem);
    assert_eq!(h.wb.view(false).tsumego.unwrap().trail, None);
    study_op(&mut h, TsumegoCommand::FinishProblem);
    assert_eq!(trail(&mut h), "* A9(B9)");

    // A deleted move takes its line with it.
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.dispatch(Command::Edit { op: EditCommand::DeleteMoveNoHint });
    assert_eq!(trail(&mut h), "* B9 A9(G3) -");
    study_op(&mut h, TsumegoCommand::SetProblemToPlay { color: Stone::White });
    assert_eq!(trail(&mut h), "*");
}

#[test]
fn finishing_an_edit_keeps_the_moves_only_when_the_problem_is_what_it_was() {
    let (mut h, fg, _) = trying("9", CORNER);
    play(&mut h, 1, 0);
    play(&mut h, 0, 0);
    assert!(h.wb.navigate(Navigation::Back(1)));
    h.serve_gtp(fg);
    let (doc, cursor) = (h.wb.document().id, h.wb.cursor());
    let extra = TsumegoCommand::ToggleProblemStone { point: Point { x: 6, y: 6 }, color: Stone::Black };

    study_op(&mut h, TsumegoCommand::EditProblem);
    assert_eq!(h.wb.view(false).position.stones[1], None, "改题 shows the problem alone");
    for _ in 0..2 {
        study_op(&mut h, extra.clone());
    }
    assert_eq!(study_op(&mut h, TsumegoCommand::FinishProblem), CommandResult::Done);
    assert_eq!((h.wb.document().id, h.wb.cursor()), (doc, cursor));
    assert_eq!(h.wb.document().record.node(cursor).children.len(), 1);
    assert_eq!(h.wb.view(false).position.stones[1], Some(Stone::Black));

    let reset = CommandResult::TsumegoRestarted { variations_reset: true };
    let first = |color| TsumegoCommand::SetProblemToPlay { color };
    for change in [extra, first(Stone::White)] {
        study_op(&mut h, TsumegoCommand::EditProblem);
        study_op(&mut h, change);
        assert_eq!(study_op(&mut h, TsumegoCommand::FinishProblem), reset);
        assert_eq!(h.wb.cursor(), ROOT);
        assert!(h.wb.document().record.node(ROOT).children.is_empty());
        play(&mut h, 1, 0);
    }
    // In 试下 the same change begins it again at once.
    assert_eq!(study_op(&mut h, first(Stone::Black)), reset);
    assert!(h.wb.document().record.node(ROOT).children.is_empty());
    assert!(last_analyze(&h.serve_gtp(fg)).starts_with("kata-analyze B "));
}

#[test]
fn the_list_a_click_and_the_best_move_offer_the_same_three_moves() {
    let (mut h, fg, _) = trying("9", OPEN);
    let click = |h: &mut Harness, x, y| {
        let version = target(h).version;
        study_op(h, TsumegoCommand::PlayCandidate { version, point: Point { x, y } })
    };
    // A point outside leads and a pass follows; then four moves in the problem.
    h.feed(fg, "info move J1 visits 500 winrate 0.9 order 0 pv J1 D7 info move pass visits 90 winrate 0.5 order 1 pv pass \
        info move D7 visits 80 edgeVisits 30 winrate 0.7 order 2 pv D7 C8 J1 E8 info move C8 visits 60 winrate 0.6 order 3 pv C8 \
        info move E8 visits 40 winrate 0.5 order 4 pv E8 info move B7 visits 20 winrate 0.4 order 5 pv B7 rootInfo visits 800");
    let view = h.wb.view(false);
    assert!(!view.tsumego.unwrap().nothing_to_offer);
    let analysis = view.analysis.unwrap();
    let (best, second, third) = (Point { x: 3, y: 2 }, Point { x: 2, y: 1 }, Point { x: 4, y: 1 });
    assert_eq!(
        analysis.candidates.iter().map(|c| (c.point, c.order, c.visits)).collect::<Vec<_>>(),
        [(Some(best), 0, 80), (Some(second), 1, 60), (Some(third), 2, 40)]
    );
    assert_eq!(analysis.candidates[0].pv, [Some(best), Some(second)], "the line ends where it leaves the problem");
    assert_eq!(analysis.visits, 790, "shares are of everything the engine reported");
    assert!(analysis.candidates.iter().all(|c| c.allocation_visits == c.visits), "one share everywhere");
    assert!(analysis.candidates.iter().all(|c| c.kept), "no display limit hides an offered move");
    for (x, y) in [(8, 8), (1, 2)] {
        assert_eq!(click(&mut h, x, y), CommandResult::Unchanged);
    }
    let stale = target(&mut h).version;
    assert_eq!(click(&mut h, second.x, second.y), CommandResult::Done);
    assert_eq!(h.wb.view(false).position.stones[11], Some(Stone::Black));
    let late = TsumegoCommand::PlayCandidate { version: stale, point: best };
    assert_eq!(study_op(&mut h, late), CommandResult::Unchanged);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Done);
    assert_eq!(h.wb.view(false).position.stones[21], Some(Stone::Black));

    // Only moves that cannot be offered.
    let (mut h, fg, _) = trying("9", OPEN);
    h.feed(fg, "info move J1 visits 500 winrate 0.9 order 0 pv J1 D7 info move pass visits 90 winrate 0.5 order 1 pv pass rootInfo visits 600");
    let view = h.wb.view(false);
    assert!(view.tsumego.unwrap().nothing_to_offer && view.analysis.unwrap().candidates.is_empty());
    assert_eq!(click(&mut h, 8, 8), CommandResult::Unchanged);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Unchanged);
    assert_eq!(h.wb.cursor(), ROOT);
}

#[test]
fn a_trial_keeps_the_ko_the_records_last_move_took() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    assert!(h.wb.navigate(Navigation::Last));
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("B18", 60, 0.5, 0.0));
    assert!(h.wb.view(false).tsumego.unwrap().nothing_to_offer);
    let recapture = Command::Edit { op: EditCommand::Play { point: Point { x: 1, y: 1 }, color: None } };
    assert_eq!(h.dispatch(recapture.clone()), CommandResult::Unchanged);
    play(&mut h, 2, 0);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(h.dispatch(recapture), CommandResult::Unchanged);
}

#[test]
fn a_wall_offers_the_retake_its_board_allows() {
    for box_only in [false, true] {
        let mut h = Harness::new();
        let fg = h.start_primary();
        h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
        assert!(h.wb.navigate(Navigation::Last));
        study_op(&mut h, TsumegoCommand::Enter);
        set_wall(&mut h, 1, box_only);
        wall_up(&mut h);
        h.serve_gtp(fg);
        h.feed(fg, &info_line("B18", 60, 0.5, 0.0));
        let point = Point { x: 1, y: 1 };
        let offered: Vec<_> = h.wb.view(false).analysis.unwrap().candidates.iter().map(|c| c.point).collect();
        assert_eq!(offered, [Some(point)], "in-frame search only: {box_only}");
        let play = TsumegoCommand::PlayCandidate { version: target(&mut h).version, point };
        assert_eq!(h.wb.tsumego(play).unwrap(), CommandResult::Done);
        assert_eq!(trail(&mut h), "B18*");
        // The verification goes by the record, where the ko bars it.
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
    }
}

// ---------------------------------------------------------------------------- 围墙与手顺

/// The problem on a full board without an engine, and a wall one line away without ko threats set
/// for it: the wall takes K10, F19 stands between it and the problem.
fn unwalled(problem: &str) -> Harness {
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[19]{problem})"));
    study_op(&mut h, TsumegoCommand::Enter);
    set_wall(&mut h, 1, false);
    h
}

fn set_wall(h: &mut Harness, wall_distance: i32, allow_box_only: bool) -> CommandResult {
    let settings = TsumegoFrameSettings { ko_threat: TsumegoKoThreat::None, ..frame_settings(wall_distance, allow_box_only) };
    study_op(h, TsumegoCommand::SetFrameSettings { settings })
}

fn wall_down(h: &mut Harness) {
    assert_eq!(study_op(h, TsumegoCommand::SetWall { on: false }), CommandResult::Done);
}

fn hidden(h: &mut Harness) -> u32 {
    h.wb.view(false).tsumego.unwrap().trail.unwrap().hidden
}

fn pass(h: &mut Harness) {
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::Pass }), CommandResult::Done);
}

/// Two answers to B19: K10, where the wall will stand, then A19; and A19, then F16. The first is shown.
fn two_answers(h: &mut Harness) {
    play(h, 1, 0);
    play(h, 9, 9);
    play(h, 0, 0);
    let conflicting = h.wb.cursor();
    assert!(h.wb.navigate(Navigation::Back(2)));
    play(h, 0, 0);
    play(h, 5, 3);
    assert!(h.wb.goto_node(conflicting).unwrap());
    assert_eq!(trail(h), "B19 K10(A19) A19*");
}

/// What follows B19, in the record's order.
fn replies(h: &Harness) -> Vec<String> {
    let record = &h.wb.document().record;
    let at = record.main_child(ROOT).unwrap();
    let name = |&n: &NodeId| match record.node(n).kind {
        NodeKind::Move { point, .. } => gtp::vertex(record.size, point),
        _ => "-".into(),
    };
    record.node(at).children.iter().map(name).collect()
}

#[test]
fn moves_hidden_at_several_depths_all_come_back() {
    let hidden_twice = || {
        let mut h = unwalled(CORNER);
        play(&mut h, 6, 0);
        play(&mut h, 7, 0);
        set_wall(&mut h, 2, false);
        wall_up(&mut h);
        assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("G19*", 1));
        set_wall(&mut h, 1, false);
        assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 2));
        h
    };
    let mut h = hidden_twice();
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("* G19 H19", 0));
    let mut h = hidden_twice();
    set_wall(&mut h, 2, false);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("* G19", 1));
    set_wall(&mut h, 1, false);
    // 改题 left without a change and an edit beside them leave them as they are.
    study_op(&mut h, TsumegoCommand::EditProblem);
    study_op(&mut h, TsumegoCommand::FinishProblem);
    let insert = EditCommand::Insert { point: Point { x: 5, y: 1 }, color: Stone::White };
    assert_eq!(h.dispatch(Command::Edit { op: insert }), CommandResult::Done);
    assert_eq!(hidden(&mut h), 2);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::UndoEdit }), CommandResult::Done);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 2));
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("* G19 H19", 0));
    assert!(h.wb.navigate(Navigation::Last));
    assert_eq!(h.wb.view(false).position.move_number, 2);
}

#[test]
fn a_hidden_variation_keeps_its_place_among_the_others() {
    // Three replies to B19, then an edit while the wall hides K10, then the wall goes.
    let edited = |order: [(u16, u16); 3], at: (u16, u16), op: EditCommand| {
        let mut h = unwalled(CORNER);
        play(&mut h, 1, 0);
        for (x, y) in order {
            play(&mut h, x, y);
            assert!(h.wb.navigate(Navigation::Back(1)));
        }
        play(&mut h, at.0, at.1);
        wall_up(&mut h);
        assert_eq!(hidden(&mut h), 1);
        assert_eq!(h.dispatch(Command::Edit { op }), CommandResult::Done);
        h
    };
    let (a19, k10, f16) = ((0, 0), (9, 9), (5, 3));
    let mut h = edited([a19, k10, f16], a19, EditCommand::DeleteMoveNoHint);
    wall_down(&mut h);
    assert_eq!(replies(&h), ["K10", "F16"]);
    let text = h.wb.record_text("test");
    assert!(text.find(";W[jj]").unwrap() < text.find(";W[fd]").unwrap(), "{text}");
    // Undone, all three are where they were.
    let mut h = edited([a19, k10, f16], a19, EditCommand::DeleteMoveNoHint);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::UndoEdit }), CommandResult::Done);
    wall_down(&mut h);
    assert_eq!(replies(&h), ["A19", "K10", "F16"]);
    // The variation made the main one stays so, whether the hidden one stood first or between.
    let mut h = edited([k10, a19, f16], f16, EditCommand::SetAsMain);
    wall_down(&mut h);
    assert_eq!(replies(&h), ["F16", "K10", "A19"]);
    let mut h = edited([a19, k10, f16], f16, EditCommand::SetAsMain);
    wall_down(&mut h);
    assert_eq!(replies(&h), ["F16", "K10", "A19"]);
    let mut h = edited([a19, k10, f16], f16, EditCommand::MoveBranch { up: true });
    wall_down(&mut h);
    assert_eq!(replies(&h), ["F16", "K10", "A19"]);
    // A stone moved to another point is in the place of the one it was.
    let change = StoneChange::MoveTo { point: Point { x: 5, y: 2 } };
    let mut h = edited([k10, a19, f16], a19, EditCommand::EditStone { point: Point { x: 0, y: 0 }, change });
    wall_down(&mut h);
    assert_eq!(replies(&h), ["K10", "F17", "F16"]);
    // A new variation comes last.
    let mut h = edited([a19, f16, k10], f16, EditCommand::SetAsMain);
    assert!(h.wb.navigate(Navigation::Back(1)));
    play(&mut h, 5, 2);
    wall_down(&mut h);
    assert_eq!(replies(&h), ["F16", "A19", "K10", "F17"]);
}

#[test]
fn a_chosen_trial_stone_waits_while_its_move_is_hidden() {
    let mut h = unwalled(CORNER);
    set_wall(&mut h, 2, false);
    play(&mut h, 6, 0);
    pick(&mut h, Point { x: 6, y: 0 });
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 1));
    wall_up(&mut h);
    set_wall(&mut h, 1, false);
    assert_eq!(selected(&mut h), (None, 0, 0));
    pick(&mut h, Point { x: 4, y: 0 });
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 7));
    set_wall(&mut h, 2, false);
    assert!(h.wb.navigate(Navigation::Last));
    let both = (TsumegoTargetStatus::Ready, (Some(Stone::Black), 2, 8));
    assert_eq!((target(&mut h).status, selected(&mut h)), both);
    // Dropped, the one shown leaves the one that waits, and so the colour.
    set_wall(&mut h, 1, false);
    pick(&mut h, Point { x: 4, y: 0 });
    assert_eq!(selected(&mut h), (None, 0, 0));
    picking(&mut h, true);
    let waits = CommandResult::TsumegoTargetRefused { reason: TsumegoTargetRefusal::OtherColorHidden };
    assert_eq!(click(&mut h, 1, 1), waits);
    click(&mut h, 4, 0);
    picking(&mut h, false);
    wall_down(&mut h);
    set_wall(&mut h, 2, false);
    assert!(h.wb.navigate(Navigation::Last));
    assert_eq!((target(&mut h).status, selected(&mut h)), both);

    // A hidden move deleted with the one it follows takes its choice along.
    let mut h = unwalled(CORNER);
    set_wall(&mut h, 2, false);
    play(&mut h, 1, 0);
    play(&mut h, 6, 0);
    pick(&mut h, Point { x: 6, y: 0 });
    assert_eq!(selected(&mut h), (Some(Stone::White), 1, 1));
    set_wall(&mut h, 1, false);
    wall_up(&mut h);
    picking(&mut h, true);
    assert_eq!(click(&mut h, 4, 0), waits);
    picking(&mut h, false);
    h.dispatch(Command::Edit { op: EditCommand::DeleteMoveNoHint });
    assert_eq!(hidden(&mut h), 0);
    picking(&mut h, true);
    assert_eq!(click(&mut h, 4, 0), CommandResult::Done);
    assert_eq!(selected(&mut h), (Some(Stone::Black), 1, 7));
}

#[test]
fn a_chosen_trial_stone_is_kept_when_the_side_to_play_after_it_changes() {
    let mut h = unwalled(CORNER);
    play(&mut h, 1, 0);
    pick(&mut h, Point { x: 1, y: 0 });
    play(&mut h, 9, 9);
    assert!(h.wb.navigate(Navigation::Back(1)));
    let black = EditCommand::Play { point: Point { x: 5, y: 3 }, color: Some(Stone::Black) };
    assert_eq!(h.dispatch(Command::Edit { op: black }), CommandResult::Done);
    assert!(h.wb.navigate(Navigation::Back(1)));
    let before = (target(&mut h).status, selected(&mut h));
    assert_eq!(before, (TsumegoTargetStatus::Ready, (Some(Stone::Black), 1, 1)));
    let proof = finish_proof(&mut h);
    // With K10 hidden Black plays on after B19: no position of the problem, and no proof holds.
    wall_up(&mut h);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
    assert!(target(&mut h).proof.is_none());
    wall_down(&mut h);
    assert_eq!((target(&mut h).status, selected(&mut h)), before);
    assert!(target(&mut h).proof.is_none(), "{proof:?} was for another document");
    h.dispatch(Command::Edit { op: EditCommand::DeleteMoveNoHint });
    assert_eq!(selected(&mut h), (None, 0, 0));
}

#[test]
fn a_wall_hides_the_moves_it_leaves_no_room_for_and_they_come_back_without_it() {
    let mut h = unwalled(CORNER);
    two_answers(&mut h);
    wall_up(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19* A19 F16", 2), "the other answer holds");
    assert_eq!(h.wb.view(false).position.stones[1], Some(Stone::Black));
    assert!(!h.wb.record_text("test").contains(";W[jj]"), "{}", h.wb.record_text("test"));
    // Untouched, the line comes back as it was selected.
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19* K10(A19) A19", 0));

    // Another line gone into is the selected one from then on, with what is played on it.
    wall_up(&mut h);
    assert!(h.wb.navigate(Navigation::Last));
    play(&mut h, 5, 0);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19 A19 F16 F19*", 2));
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19 A19(K10) F16 F19*", 0));
    let other = h.wb.view(false).tsumego.unwrap().trail.unwrap().steps[1].others[0].node;
    assert!(h.wb.goto_node(other).unwrap());
    assert_eq!(trail(&mut h), "B19 K10(A19)* A19");

    // A move put in before those not shown keeps them behind it.
    wall_up(&mut h);
    assert_eq!(trail(&mut h), "B19* A19 F16 F19");
    let insert = EditCommand::Insert { point: Point { x: 5, y: 1 }, color: Stone::White };
    assert_eq!(h.dispatch(Command::Edit { op: insert }), CommandResult::Done);
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19 F18* K10(A19) A19", 0));
    // Deleting asks about them as about any move that follows.
    wall_up(&mut h);
    let last = h.wb.view(false).position.line_end;
    assert!(h.wb.goto_node(last).unwrap());
    play(&mut h, 5, 2);
    wall_down(&mut h);
    play(&mut h, 9, 9);
    wall_up(&mut h);
    let delete = Command::Edit { op: EditCommand::DeleteMove { confirmed: None } };
    assert!(matches!(h.dispatch(delete), CommandResult::NeedsEditConfirmation { .. }));
}

#[test]
fn captures_and_passes_are_replayed_on_the_board_shown() {
    let mut h = unwalled(CORNER);
    let board = |h: &mut Harness| {
        let position = h.wb.view(false).position;
        (position.stones[5], position.black_captures)
    };
    play(&mut h, 5, 3);
    play(&mut h, 5, 0);
    play(&mut h, 5, 1);
    assert_eq!(board(&mut h), (Some(Stone::White), 0), "F19 has a liberty at G19");
    wall_up(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("F16 F19 F18*", 0));
    assert_eq!(board(&mut h), (None, 1), "the wall takes that liberty");
    pass(&mut h);
    play(&mut h, 5, 0);
    assert_eq!(trail(&mut h), "F16 F19 F18 - F19*");
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("F16 F19 F18 -*", 1), "White's stone is still there");
    assert_eq!(board(&mut h), (Some(Stone::White), 0));
    wall_up(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("F16 F19 F18 -* F19", 0));
}

#[test]
fn a_ko_is_replayed_by_the_rules_of_each_board() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    assert!(h.wb.navigate(Navigation::Last));
    study_op(&mut h, TsumegoCommand::Enter);
    set_wall(&mut h, 1, false);
    // After an exchange White takes the ko back on either board, and Black may not at once.
    let ko = Point { x: 1, y: 2 };
    for walled in [false, true, false] {
        if walled {
            wall_up(&mut h);
        } else if h.wb.cursor() != ROOT {
            wall_down(&mut h);
        } else {
            for (x, y) in [(3, 0), (3, 3), (1, 1)] {
                play(&mut h, x, y);
            }
        }
        assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("D19 D16 B18*", 0), "{walled}");
        assert_eq!(h.wb.document().record.position(h.wb.cursor()).at(ko), None);
        let retake = Command::Edit { op: EditCommand::Play { point: ko, color: None } };
        assert_eq!(h.dispatch(retake), CommandResult::Unchanged, "{walled}");
    }
    // The wall's board begins as a setup, where the retake is a first move like another; the
    // problem as the record left it still has the ko.
    wall_up(&mut h);
    assert!(h.wb.navigate(Navigation::First));
    play(&mut h, 1, 1);
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("* D19 D16 B18", 1));
    wall_up(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("* B18(D19)", 0));
}

#[test]
fn a_wall_that_does_not_fit_changes_nothing() {
    let mut h = unwalled(CORNER);
    two_answers(&mut h);
    let state = |h: &mut Harness| {
        let view = h.wb.view(false);
        let session = view.tsumego.unwrap();
        (view.position, view.komi, session.frame, session.applied, session.trail, h.wb.config().tsumego.frame)
    };
    // First with none in place: a distance that leaves no line for the wall is known when it is added.
    let all_edges = CommandResult::TsumegoNotFramed { reason: TsumegoFrameFailure::AllEdgesTouched };
    let distance = CommandResult::TsumegoNotFramed { reason: TsumegoFrameFailure::InvalidWallDistance { min: 1, max: 16 } };
    assert_eq!(set_wall(&mut h, 16, false), CommandResult::Done);
    let before = state(&mut h);
    assert_eq!(study_op(&mut h, TsumegoCommand::SetWall { on: true }), all_edges);
    assert_eq!(set_wall(&mut h, 17, false), distance);
    assert_eq!(state(&mut h), before);
    assert!(before.3.is_none());

    set_wall(&mut h, 2, true);
    wall_up(&mut h);
    let before = state(&mut h);
    assert!(before.3.is_some());
    assert_eq!(before.4.as_ref().unwrap().hidden, 2);
    for (wall_distance, failure) in [(16, &all_edges), (0, &distance), (17, &distance)] {
        assert_eq!(&set_wall(&mut h, wall_distance, true), failure);
        assert_eq!(state(&mut h), before);
    }
    wall_down(&mut h);
    assert_eq!(trail(&mut h), "B19* K10(A19) A19");
}

#[test]
fn an_edit_keeps_the_moves_not_shown_unless_the_problem_changes() {
    let mut h = unwalled(CORNER);
    two_answers(&mut h);
    wall_up(&mut h);
    study_op(&mut h, TsumegoCommand::EditProblem);
    assert!(h.wb.view(false).tsumego.unwrap().has_variations);
    assert_eq!(study_op(&mut h, TsumegoCommand::FinishProblem), CommandResult::Done);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19* A19 F16", 2));
    wall_down(&mut h);
    assert_eq!(trail(&mut h), "B19* K10(A19) A19");

    wall_up(&mut h);
    study_op(&mut h, TsumegoCommand::EditProblem);
    study_op(&mut h, TsumegoCommand::ToggleProblemStone { point: Point { x: 5, y: 3 }, color: Stone::Black });
    let finished = study_op(&mut h, TsumegoCommand::FinishProblem);
    assert!(matches!(finished, CommandResult::TsumegoFrameApplied { variations_reset: true, .. }), "{finished:?}");
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 0));
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 0));

    // Moves that are all out of sight go with the first player too, and that is said.
    play(&mut h, 9, 9);
    wall_up(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 1));
    let switched = study_op(&mut h, TsumegoCommand::SetProblemToPlay { color: Stone::White });
    assert!(matches!(switched, CommandResult::TsumegoFrameApplied { variations_reset: true, .. }), "{switched:?}");
    wall_down(&mut h);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("*", 0));
}

#[test]
fn wall_changes_in_a_row_leave_the_last_board_analysed_and_no_answer_for_another() {
    let (mut h, fg, _) = trying("19", CORNER);
    set_wall(&mut h, 1, false);
    two_answers(&mut h);
    h.serve_gtp(fg);
    let answer = info_line("F19", 700, 0.6, 1.0);
    h.feed(fg, &answer);
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 700);

    // The engine still answers for the board it was given while the board changes under it.
    wall_up(&mut h);
    h.feed(fg, &answer);
    assert!(h.wb.view(false).analysis.is_none());
    set_wall(&mut h, 2, false);
    set_wall(&mut h, 2, true);
    wall_down(&mut h);
    set_wall(&mut h, 1, true);
    wall_up(&mut h);
    h.feed(fg, &answer);
    assert!(h.wb.view(false).analysis.is_none());
    let cmds = h.serve_gtp(fg);
    let (points, depth) = allow_of(&last_analyze(&cmds)).unwrap();
    assert_eq!((points.len(), depth), (24, 999), "the frame of the last wall: {points:?}");
    h.feed(fg, &answer);
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 700);
    assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("B19* A19 F16", 2));

    // Stopped, it stays stopped on every board until the user starts it.
    h.dispatch(Command::ToggleAnalysis);
    h.serve_gtp(fg);
    wall_down(&mut h);
    wall_up(&mut h);
    set_wall(&mut h, 2, false);
    let cmds = h.serve_gtp(fg);
    assert!(!starts_analysis(&cmds), "{cmds:?}");
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Stopped);
    h.dispatch(Command::ToggleAnalysis);
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))), None);
}

#[test]
fn an_analysis_that_cannot_run_says_why() {
    let record = format!("(;SZ[9]{CORNER})");
    let mut h = Harness::new();
    h.open_sgf(&record);
    study_op(&mut h, TsumegoCommand::Enter);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::NoEngine);
    assert!(h.world.launched().is_empty(), "no engine is started for the session");
    h.wb.start_engines();
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Starting);
    let fg = h.world.launched()[0];
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
    // An engine that worked is started again once, as outside the session; then it has failed.
    h.wb.engine_input(fg, EngineInput::Exited(Some(1)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Starting);
    let again = *h.world.launched().last().unwrap();
    h.wb.engine_input(again, EngineInput::Exited(Some(1)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Failed);
    assert_eq!(h.world.launched(), [fg, again]);

    // Leela Zero cannot be given the record's rules: nothing starts until the user goes on.
    let mut h = Harness::new();
    h.engine_name = "Leela Zero";
    h.open_sgf(&record);
    study_op(&mut h, TsumegoCommand::Enter);
    h.wb.start_engines();
    let fg = h.world.launched()[0];
    assert!(!starts_analysis(&h.serve_gtp(fg)));
    let view = h.wb.view(false);
    assert_eq!(view.tsumego.unwrap().analysis, Some(TsumegoAnalysis::Rules));
    assert!(h.wb.answer_rules_prompt(view.rules_prompt.unwrap().prompt, true));
    assert!(starts_analysis(&h.serve_gtp(fg)));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
}

#[test]
fn a_users_search_region_waits_for_the_session_to_end() {
    let (mut h, fg, _) = trying("9", CORNER);
    let (from, to) = (Point { x: 5, y: 5 }, Point { x: 7, y: 7 });
    assert_eq!(
        h.dispatch(Command::Region { op: RegionCommand::Select { allow: true, from, to } }),
        CommandResult::Refused { message_key: "product.tsumegoActionUnavailable".into() }
    );
    assert!(!starts_analysis(&h.serve_gtp(fg)));
}

#[test]
fn an_offered_move_is_played_in_the_side_to_plays_color_beside_an_older_variation() {
    let point = Point { x: 3, y: 2 };
    for best in [false, true] {
        let (mut h, fg, _) = trying("9", OPEN);
        h.wb.edit(EditCommand::Play { point, color: Some(Stone::White) }).unwrap();
        assert!(h.wb.navigate(Navigation::Back(1)));
        h.serve_gtp(fg);
        h.feed(fg, "info move D7 visits 80 winrate 0.7 order 0 pv D7 rootInfo visits 80");
        let play = if best {
            Command::Edit { op: EditCommand::PlayBestMove }
        } else {
            Command::Tsumego { op: TsumegoCommand::PlayCandidate { version: target(&mut h).version, point } }
        };
        assert_eq!(h.dispatch(play), CommandResult::Done);
        assert_eq!(h.wb.view(false).position.stones[21], Some(Stone::Black), "best move: {best}");
        assert!(h.wb.navigate(Navigation::Back(1)));
        assert_eq!(h.wb.view(false).position.next_moves.len(), 2, "the older variation stays");
    }
}

#[test]
fn the_gtp_console_starts_no_search_while_a_problem_is_solved() {
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[9]{CORNER})"));
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    study_op(&mut h, TsumegoCommand::Enter);
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    for command in [
        "kata-analyze B 10", "lz-analyze 10", "kata-raw-nn 0", "kata-search B", "kata-search_cancellable B", "search_debug B",
        "kata-benchmark 100", "final_score", "time_left b 0 0",
    ] {
        assert_eq!(h.wb.send_gtp(command).unwrap(), Some("product.tsumegoActionUnavailable"), "{command}");
    }
    for command in ["kata-get-param maxVisits", "kata-set-param maxVisits 50", "showboard"] {
        assert_eq!(h.wb.send_gtp(command).unwrap(), None, "{command}");
        assert!(h.serve_gtp(fg).iter().any(|c| c == command), "{command}");
    }
    assert!(h.serve_gtp(sec).is_empty(), "the secondary engine rests");
}

#[test]
fn the_engine_plays_no_move_of_its_own_into_a_problem() {
    let engine_move = || Command::Game { op: GameCommand::EngineMove };
    // Asked for on the record: the problem waits for it.
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[9]{OPEN})"));
    h.serve_gtp(fg);
    assert_eq!(h.dispatch(engine_move()), CommandResult::Done);
    assert_eq!(
        study_op(&mut h, TsumegoCommand::Enter),
        CommandResult::Refused { message_key: "product.tsumegoEngineMoving".into() }
    );
    assert!(h.serve_gtp(fg).iter().any(|c| c.starts_with("genmove")));
    h.serve_gtp(fg);
    assert_eq!(h.wb.view(false).position.move_number, 1, "the record got it");
    assert!(matches!(study_op(&mut h, TsumegoCommand::Enter), CommandResult::TsumegoEntered { .. }));
    h.serve_gtp(fg);
    // Asked for in the problem: refused, and the analysis goes on.
    assert_eq!(h.dispatch(engine_move()), CommandResult::Refused { message_key: "product.tsumegoActionUnavailable".into() });
    assert!(!h.serve_gtp(fg).iter().any(|c| c.starts_with("genmove")));
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
}

#[test]
fn both_engines_of_a_local_study_keep_to_its_areas() {
    let area = TsumegoCommand::AddStudyRegion { from: Point { x: 0, y: 0 }, to: Point { x: 1, y: 1 } };
    let limit = " allow b A19,B19,A18,B18 5 allow w A19,B19,A18,B18 5";
    for able in [true, false] {
        let mut h = Harness::new();
        h.leela_secondary = true;
        h.open_sgf("(;GM[1]SZ[19]KM[7.5]AB[cc][dc][ec]AW[cd][dd][ed];B[pp])");
        let fg = h.start_primary();
        if !able {
            h.engine_version = "0.16";
        }
        let sec = h.enable_double_engine();
        study_op(&mut h, TsumegoCommand::EnterLocalStudy);
        h.serve_gtp(fg);
        assert!(starts_analysis(&h.serve_gtp(sec)), "without an area the whole board is searched");
        h.feed(sec, "info move Q16 visits 70 winrate 5000 order 0 pv Q16");
        assert!(h.wb.view(false).secondary.unwrap().analysis.is_some());
        study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 5 });
        h.serve_gtp(fg);
        h.serve_gtp(sec);

        study_op(&mut h, area.clone());
        assert!(h.serve_gtp(fg).iter().any(|c| c.starts_with("kata-analyze") && c.contains(limit)));
        let sent = h.serve_gtp(sec);
        let searches: Vec<_> = sent.iter().filter(|c| c.starts_with("lz-analyze")).collect();
        if able {
            assert!(!searches.is_empty() && searches.iter().all(|c| c.ends_with(limit)), "{sent:?}");
            assert!(h.wb.view(false).secondary.unwrap().analysis.is_none(), "the whole board's result goes with the area");
            h.feed(sec, "info move A19 visits 5 winrate 5000 order 0 pv A19");
            // Back from a problem the study is as it was, the second engine's results with it.
            study_op(&mut h, TsumegoCommand::IsolateProblem);
            study_op(&mut h, TsumegoCommand::EnterLocalStudy);
            assert_eq!(h.wb.view(false).secondary.unwrap().analysis.unwrap().visits, 5);
            study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 4 });
            assert!(h.wb.view(false).secondary.unwrap().analysis.is_none(), "nor is it one of another depth");
            study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 5 });
            h.serve_gtp(fg);
            h.serve_gtp(sec);
            h.feed(sec, "info move A19 visits 5 winrate 5000 order 0 pv A19");
            let shown = h.wb.view(false).secondary.unwrap().analysis.unwrap();
            assert_eq!((shown.visits, shown.candidates[0].point), (5, Some(Point { x: 0, y: 0 })));
            // What a search stopped before the areas went still sends is not the whole board's.
            assert!(h.wb.toggle_analysis().unwrap());
            study_op(&mut h, TsumegoCommand::ClearStudyRegions);
            h.feed(sec, "info move A19 visits 9 winrate 5000 order 0 pv A19");
            assert!(h.wb.view(false).secondary.unwrap().analysis.is_none(), "a late line of the areas");
            study_op(&mut h, area.clone());
            h.serve_gtp(fg);
            h.serve_gtp(sec);
            // Nor what one says that had not been answered when it was to stop.
            study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 6 });
            let mut held = None;
            for line in h.world.take(sec) {
                let (id, command) = line.split_once(' ').unwrap();
                h.feed(sec, "");
                if command.starts_with("lz-analyze") {
                    held = Some(id.to_string());
                } else {
                    h.feed(sec, &format!("={id}"));
                    h.feed(sec, "");
                }
            }
            assert!(h.wb.toggle_analysis().unwrap());
            study_op(&mut h, TsumegoCommand::ClearStudyRegions);
            h.feed(sec, &format!("={}", held.expect("a search of the new depth")));
            h.feed(sec, "info move A19 visits 9 winrate 5000 order 0 pv A19");
            assert!(h.wb.view(false).secondary.unwrap().analysis.is_none(), "a late line of an unanswered search");
            study_op(&mut h, area.clone());
            h.serve_gtp(fg);
            h.serve_gtp(sec);
        } else {
            assert!(searches.is_empty() && !sent.is_empty(), "its search ends: {sent:?}");
            assert!(h.wb.view(false).secondary.unwrap().analysis.is_none(), "nor is the whole board's result shown");
            assert!(!h.wb.view(false).engine.secondary.unwrap().analysing);
            assert!(h.wb.toggle_raw_net());
            let view = h.wb.view(false);
            assert!(view.raw_net.is_some());
            assert!(view.secondary.unwrap().raw_net.is_none(), "nor its pure network");
            assert!(!h.serve_gtp(sec).iter().any(|c| c == "heatmap"));
            assert!(h.wb.stop_raw_net());
            h.serve_gtp(fg);
            h.serve_gtp(sec);
        }

        study_op(&mut h, TsumegoCommand::ClearStudyRegions);
        let sent = h.serve_gtp(sec);
        assert!(sent.iter().any(|c| c.starts_with("lz-analyze") && !c.contains("allow")), "{sent:?}");
    }
}

#[test]
fn a_running_engine_taken_in_a_trial_reports_nothing_before_the_rules() {
    let mut h = Harness::new();
    let mut settings = h.wb.config().engine.analysis.clone();
    settings.fast_engine_change = true;
    h.wb.set_analysis_settings(settings).unwrap();
    let fg = h.start_primary();
    h.engine_name = "Leela Zero";
    h.wb.switch_engine(1).unwrap();
    let leela = *h.world.launched().last().unwrap();
    h.serve_gtp(leela);
    h.engine_name = "KataGo";
    h.wb.switch_engine(0).unwrap();
    h.serve_gtp(fg);
    try_problem(&mut h, fg, "9", CORNER);
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Running);
    h.serve_gtp(leela);
    h.wb.switch_engine(1).unwrap();
    let sent = h.serve_gtp(leela);
    h.feed(leela, "info move A9 visits 50 winrate 5000 order 0 pv A9");
    assert_eq!(analysis_state(&mut h), TsumegoAnalysis::Rules);
    assert!(h.wb.view(false).analysis.is_none());
    assert!(!starts_analysis(&sent), "{sent:?}");
}

// ---------------------------------------------------------------------------- 离开与回到上一题

/// A game with comments, two branches and an unsaved change around [`CORNER`], and a problem taken
/// from it left where only the wall lets it stand: F19 played again at its captured stone, K10
/// hidden by the wall as a variation.
fn walled_trial() -> (Harness, InstanceId) {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]PB[Alpha]C[root note]{CORNER}(;B[pp]C[main])(;B[dp]C[side]))"));
    h.serve_gtp(fg);
    study_op(&mut h, TsumegoCommand::Enter);
    walled_moves(&mut h);
    h.serve_gtp(fg);
    (h, fg)
}

fn walled_moves(h: &mut Harness) {
    set_wall(h, 1, false);
    play(h, 5, 3);
    play(h, 5, 0);
    play(h, 5, 1);
    play(h, 9, 9);
    assert!(h.wb.navigate(Navigation::Back(1)));
    wall_up(h);
    pass(h);
    play(h, 5, 0);
    assert_eq!((trail(h).as_str(), hidden(h)), ("F16 F19 F18 - F19*", 1));
}

/// The record as saved, without `DZ`, which names the kind of the engine in front.
fn record_text(h: &Harness) -> String {
    let text = h.wb.record_text("t");
    match text.split_once("DZ[") {
        Some((before, rest)) => format!("{before}{}", rest.split_once(']').unwrap().1),
        None => text,
    }
}

/// Everything 回到上一题 brings back.
fn problem_shown(h: &mut Harness) -> String {
    let v = h.wb.view(false);
    let t = v.tsumego.expect("a session");
    format!(
        "{:?}",
        (t.mode, t.phase, t.frame, t.applied, t.problem_to_play, t.problem_stone_count, t.trail, v.position.stones, v.komi, h.wb.cursor(), record_text(h))
    )
}

/// The record's own state, which a session and what is asked in it leave alone.
fn record_shown(h: &mut Harness) -> String {
    let v = h.wb.view(false);
    let stamps: std::collections::BTreeMap<_, _> = node_stamps(&h.wb.document().record).into_iter().collect();
    format!("{:?}", (v.document.id, v.document.revision, v.document.unsaved, v.komi, h.wb.cursor(), stamps, record_text(h)))
}

/// Serves every engine that still runs, those an answer launches included.
fn serve_all(h: &mut Harness) -> Vec<String> {
    let mut sent = Vec::new();
    loop {
        let before = sent.len();
        for id in h.world.launched() {
            if !h.world.dead(id) {
                sent.extend(h.serve_gtp(id));
            }
        }
        if sent.len() == before {
            return sent;
        }
    }
}

fn can_go_back(h: &mut Harness) -> bool {
    h.wb.view(false).previous_problem
}

fn go_back(h: &mut Harness) -> CommandResult {
    study_op(h, TsumegoCommand::PreviousProblem)
}

fn new_board(confirmed: Option<EditTarget>) -> Command {
    Command::Edit { op: EditCommand::NewBoard { confirmed } }
}

fn open_file(h: &Harness, name: &str, text: &str) -> Command {
    let path = h.dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    Command::OpenRecord { path: path.to_string_lossy().into_owned(), source: OpenSource::Chooser }
}

fn set_game_type(game_type: GameType) -> Command {
    Command::Edit { op: EditCommand::SetGameType { game_type } }
}

fn new_record(game_type: GameType) -> Command {
    Command::Edit { op: EditCommand::NewRecord { game_type, gomoku_rule: Default::default(), size: None, confirmed: None } }
}

fn start_game() -> Command {
    Command::Game {
        op: GameCommand::Start { kind: GameKind::Genmove, settings: GameSettings::default(), autoplay: None, engine: Some("kata-1".into()) },
    }
}

fn start_match() -> Command {
    Command::Match {
        op: MatchCommand::Start {
            settings: MatchSettings::default(),
            session: MatchSessionSettings { kind: GameKind::Genmove, ..MatchSessionSettings::default() },
            first_engine: "kata-1".into(),
            second_engine: "kata-2".into(),
        },
    }
}

#[test]
fn every_way_of_leaving_is_free_of_questions_about_the_problem_and_it_comes_back_as_it_was() {
    // What leaves, and what makes 死活分析 possible again after it.
    #[allow(clippy::type_complexity)]
    let ways: Vec<(&str, Box<dyn Fn(&Harness) -> Command>, Vec<Command>)> = vec![
        ("返回原谱", Box::new(|_| Command::Tsumego { op: TsumegoCommand::Exit }), vec![]),
        ("a file", Box::new(|h| open_file(h, "other.sgf", "(;SZ[13]KM[7.5]PB[Other];B[cc])")), vec![]),
        ("粘贴", Box::new(|_| Command::PasteRecord { confirmed: true }), vec![]),
        ("another size", Box::new(|_| Command::Edit { op: EditCommand::SetBoardSize { width: 9, height: 9 } }), vec![]),
        ("新建五子棋", Box::new(|_| new_record(GameType::Gomoku)), vec![new_record(GameType::Go)]),
        ("人机对局", Box::new(|_| start_game()), vec![Command::Game { op: GameCommand::End }]),
        ("引擎对战", Box::new(|_| start_match()), vec![Command::Match { op: MatchCommand::Stop }]),
        (
            "another problem",
            Box::new(|_| Command::Tsumego {
                op: TsumegoCommand::EnterCaptured { problem: CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] } },
            }),
            vec![],
        ),
    ];
    for (name, way, after) in ways {
        let (mut h, _) = walled_trial();
        let left = problem_shown(&mut h);
        let command = way(&h);
        let answer = h.dispatch(command);
        assert!(matches!(answer, CommandResult::Done | CommandResult::OpenStarted { .. }), "{name}: {answer:?}");
        assert_eq!(h.wb.tsumego_active(), name == "another problem", "{name}");
        serve_all(&mut h);
        let v = h.wb.view(false);
        let (size, black) = (h.wb.document().record.size.width, v.document.info.black.as_str());
        assert!(
            match name {
                "返回原谱" => black == "Alpha",
                "a file" => (size, black) == (13, "Other"),
                "粘贴" => black.is_empty() && h.wb.document().record.has_children_of_root(),
                "another size" => size == 9,
                "新建五子棋" => h.wb.document().record.game_type() == GameType::Gomoku,
                "人机对局" => v.game.is_some(),
                "引擎对战" => v.engine_match.is_some() || v.match_outcome.is_some(),
                _ => v.tsumego.is_some_and(|t| t.problem_stone_count == 2),
            },
            "{name}: it happened"
        );
        for command in after {
            h.dispatch(command);
            serve_all(&mut h);
        }
        assert!(can_go_back(&mut h), "{name}");
        assert_eq!(go_back(&mut h), CommandResult::Done, "{name}");
        assert_eq!(problem_shown(&mut h), left, "{name}");
        let sent = serve_all(&mut h);
        assert!(starts_analysis(&sent), "{name}: it is analysed again: {sent:?} {:?} {:?}", analysis_state(&mut h), h.wb.view(false).engine);
        // The wall gone, the hidden variation is there too.
        wall_down(&mut h);
        assert_eq!((trail(&mut h).as_str(), hidden(&mut h)), ("F16 F19 F18 -(K10)*", 1), "{name}");
    }
}

#[test]
fn a_question_or_failure_about_the_record_keeps_the_problem_the_kept_one_and_the_record() {
    // The record has moves; a move more makes it unsaved.
    let mut h = Harness::new();
    h.wb.set_edit_settings(settings::EditSettings { show_new_board_hint: true, ..h.wb.config().edit.clone() }).unwrap();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]PB[Alpha]{CORNER}(;B[pp]C[main])(;B[dp]C[side]))"));
    play(&mut h, 15, 3);
    assert!(h.wb.navigate(Navigation::First));
    let record = record_shown(&mut h);
    assert!(h.wb.view(false).document.unsaved);
    // B is left, then A is the one at work.
    study_op(&mut h, TsumegoCommand::Enter);
    play(&mut h, 0, 0);
    let b = problem_shown(&mut h);
    back(&mut h);
    study_op(&mut h, TsumegoCommand::Enter);
    walled_moves(&mut h);
    let a = problem_shown(&mut h);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("T19", 90, 0.6, 1.0));
    let analysed = problem_shown(&mut h);

    // Questions about the record, not answered.
    let CommandResult::NeedsEditConfirmation { target } = h.dispatch(new_board(None)) else { panic!("the record's question") };
    assert_eq!(h.dispatch(Command::PasteRecord { confirmed: false }), CommandResult::NeedsConfirmation);
    // An unreadable file.
    let damaged = open_file(&h, "damaged.sgf", "no record");
    assert!(matches!(h.dispatch(damaged), CommandResult::OpenStarted { .. }));
    // Refusals: a game with an engine that is gone.
    let gone = GameCommand::Start { kind: GameKind::Genmove, settings: GameSettings::default(), autoplay: None, engine: Some("gone".into()) };
    assert!(matches!(h.dispatch(Command::Game { op: gone }), CommandResult::Refused { .. }));
    assert_eq!(problem_shown(&mut h), analysed, "A is as it was");
    assert_eq!(h.wb.view(false).analysis.unwrap().visits, 90, "with its analysis");
    assert!(!starts_analysis(&h.serve_gtp(fg)), "which nothing interrupted");
    go_back(&mut h);
    assert_eq!(problem_shown(&mut h), b, "B is still the kept one");
    go_back(&mut h);
    assert_eq!(problem_shown(&mut h), a);
    back(&mut h);
    assert_eq!(record_shown(&mut h), record);

    // Answered, the record is replaced and A is the kept one.
    go_back(&mut h);
    assert_eq!(h.dispatch(new_board(Some(target))), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
    assert!(!h.wb.document().record.has_children_of_root());
    go_back(&mut h);
    assert_eq!(problem_shown(&mut h), a);
}

#[test]
fn problems_are_gone_back_to_in_turn_and_only_problems_are_kept() {
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER};B[pp])"));
    let record = record_shown(&mut h);
    assert!(!can_go_back(&mut h));
    assert_eq!(go_back(&mut h), CommandResult::Unchanged);
    assert!(!h.wb.tsumego_active());

    // 局部研究 is not kept, and neither is a board that never had a stone.
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    play(&mut h, 9, 9);
    back(&mut h);
    assert!(!can_go_back(&mut h));
    study_op(&mut h, TsumegoCommand::Enter);
    play(&mut h, 0, 0);
    let first = problem_shown(&mut h);
    back(&mut h);
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    back(&mut h);
    assert_eq!(record_shown(&mut h), record);
    h.dispatch(new_board(None));
    h.open_sgf("(;SZ[19]KM[6.5])");
    assert_eq!(study_op(&mut h, TsumegoCommand::Enter), CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::EditingEmpty });
    back(&mut h);

    // Neither took the first problem's place. Another one does, and the two change places.
    let corner = CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    play(&mut h, 4, 4);
    let second = problem_shown(&mut h);
    // Each time the interface is told that another problem is there, not only another board.
    let turn = |h: &mut Harness| h.wb.view(false).tsumego.unwrap().turn;
    let mut last = turn(&mut h);
    for shown in [&first, &second, &first, &second] {
        assert_eq!(go_back(&mut h), CommandResult::Done);
        assert_eq!(problem_shown(&mut h), *shown);
        let now = turn(&mut h);
        assert_ne!(now, last);
        last = now;
    }
    // From a study of the record the study is kept to come back to.
    back(&mut h);
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), second);
    assert!(h.wb.view(false).tsumego.unwrap().study_kept);
    // Kept for this run of the program only.
    back(&mut h);
    assert!(can_go_back(&mut h));
    let storage = Storage::in_dirs(&h.dir.path().join("config"), &h.dir.path().join("data"));
    h.wb = Workbench::new(storage, None, Box::new(h.world.clone()), vec![]);
    assert!(!can_go_back(&mut h));
}

/// What a 局部研究 is: its areas, depth, side to play and komi, its record with the shown position,
/// and the result there.
fn study_shown(h: &mut Harness) -> String {
    let study = study_view(h);
    let v = h.wb.view(false);
    format!("{:?}", (study, v.document.id, h.wb.cursor(), v.position.stones, v.komi, v.analysis.map(|a| a.visits), record_text(h)))
}

/// A 局部研究 of [`FULL_BOARD`] with an area holding stones, White to start, a locked komi, two
/// trial moves and a result.
fn marked_study() -> (Harness, InstanceId, String, String) {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf(FULL_BOARD);
    assert!(h.wb.navigate(Navigation::Forward(2)));
    h.serve_gtp(fg);
    let record = record_shown(&mut h);
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(&mut h, TsumegoCommand::AddStudyRegion { from: Point { x: 2, y: 2 }, to: Point { x: 5, y: 3 } });
    study_op(&mut h, TsumegoCommand::SetStudyDepth { depth: 4 });
    study_op(&mut h, TsumegoCommand::FlipStudyToPlay);
    study_op(&mut h, TsumegoCommand::SetStudyKomi { komi: 20.5 });
    play(&mut h, 4, 3);
    play(&mut h, 4, 2);
    assert!(h.wb.navigate(Navigation::Back(1)));
    h.serve_gtp(fg);
    h.feed(fg, &info_line("E17", 77, 0.5, 0.5));
    let study = study_shown(&mut h);
    (h, fg, record, study)
}

/// Back in the study the engine searches its areas to its depth, with its komi.
fn assert_study_searched(what: &str, h: &mut Harness, fg: InstanceId) {
    let sent = h.serve_gtp(fg);
    let (mut points, depth) = allow_of(&last_analyze(&sent)).unwrap_or_else(|| panic!("{what}: {sent:?}"));
    let mut area: Vec<String> = (2..=3).flat_map(|y| (2..=5).map(move |x| vertex(x, y))).collect();
    points.sort();
    area.sort();
    assert_eq!((points, depth), (area, 4), "{what}");
    assert_eq!(sent.iter().rfind(|c| c.starts_with("komi ")).map(String::as_str), Some("komi 20.5"), "{what}: {sent:?}");
}

#[test]
fn a_study_waits_behind_every_problem_of_its_session_and_comes_back_whole() {
    let (mut h, fg, record, study) = marked_study();
    assert_eq!(study_op(&mut h, TsumegoCommand::IsolateProblem), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.phase, s.problem_stone_count, s.problem_to_play, s.study_kept), (TsumegoPhase::Analyzing, 3, Stone::Black, true));
    let sent = h.serve_gtp(fg);
    assert_eq!(allow_of(&last_analyze(&sent)).unwrap().1, 7, "searched as a problem: {sent:?}");
    assert!(sent.iter().any(|c| c == "komi 7.5"), "with the game komi: {sent:?}");
    // It is played, with other rules and in a wall.
    play(&mut h, 3, 3);
    assert!(matches!(h.wb.set_kata_rules("japanese", 7.5, None, false).unwrap(), CommandResult::RulesApplied { .. }));
    h.serve_gtp(fg);
    let turn = h.wb.view(false).tsumego.unwrap().turn;
    assert!(matches!(wall_up(&mut h), CommandResult::TsumegoFrameApplied { .. }));
    assert_eq!(h.wb.view(false).tsumego.unwrap().turn, turn, "a wall leaves the problem the same");
    let isolated = problem_shown(&mut h);
    h.serve_gtp(fg);
    let rules = h.world.rules(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(study_shown(&mut h), study, "back from the isolated problem");
    assert!(!h.wb.view(false).tsumego.unwrap().study_kept);
    assert_study_searched("isolated", &mut h, fg);
    assert_ne!(h.world.rules(fg), rules, "under the record's rules again");

    // The isolated problem is 上一题 now. Recalled here, the study waits behind it.
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), isolated);
    assert!(h.wb.view(false).tsumego.unwrap().study_kept);
    h.serve_gtp(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(study_shown(&mut h), study, "back from the problem recalled");
    assert_study_searched("recalled", &mut h, fg);

    // As behind one that takes the isolated problem's place.
    study_op(&mut h, TsumegoCommand::IsolateProblem);
    let corner = CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.problem_stone_count, s.study_kept), (2, true));
    h.serve_gtp(fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(study_shown(&mut h), study, "back from the problem that replaced it");
    assert_study_searched("replaced", &mut h, fg);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert_eq!(record_shown(&mut h), record);
}

#[test]
fn closing_an_isolated_problem_goes_to_the_record_and_the_problem_comes_back_without_the_study() {
    let (mut h, _, record, _) = marked_study();
    study_op(&mut h, TsumegoCommand::IsolateProblem);
    play(&mut h, 3, 3);
    let isolated = problem_shown(&mut h);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit), CommandResult::Done);
    assert_eq!(record_shown(&mut h), record);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), isolated);
    let left_behind = |h: &mut Harness| {
        assert!(!h.wb.view(false).tsumego.unwrap().study_kept);
        study_op(h, TsumegoCommand::EnterLocalStudy);
        assert!(study_view(h).regions.is_empty() && !study_view(h).komi_locked, "a study of its own");
    };
    left_behind(&mut h);
    // Nor does it come with a problem brought back into another session.
    study_op(&mut h, TsumegoCommand::Exit);
    assert_eq!(record_shown(&mut h), record);
    let corner = CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] };
    assert_eq!(capture(&mut h, corner), CommandResult::Done);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), isolated);
    left_behind(&mut h);
}

#[test]
fn without_an_area_only_a_position_a_wall_fits_is_isolated_whole() {
    for (sgf, fits) in [
        ("(;GM[1]SZ[3]KM[6.5]AB[bb]PL[W])", false),
        ("(;GM[1]SZ[2]KM[6.5]AB[aa])", false),
        ("(;GM[1]SZ[3]KM[6.5])", false),
        ("(;GM[1]SZ[19]KM[6.5]AB[aj][sj]AW[ja][js])", false),
        ("(;GM[1]SZ[4]KM[6.5]AB[aa])", true),
        ("(;GM[1]SZ[19]KM[6.5]AB[cc][dc]AW[cd])", true),
    ] {
        let mut h = Harness::new();
        h.open_sgf(sgf);
        study_op(&mut h, TsumegoCommand::EnterLocalStudy);
        let study = study_shown(&mut h);
        let answer = study_op(&mut h, TsumegoCommand::IsolateProblem);
        if fits {
            assert_eq!(answer, CommandResult::Done, "{sgf}");
            let s = h.wb.view(false).tsumego.unwrap();
            assert_eq!((s.mode, s.phase, s.study_kept), (TsumegoMode::Frame, TsumegoPhase::Analyzing, true), "{sgf}");
        } else {
            assert_eq!(answer, CommandResult::TsumegoStudyNeedsRegion, "{sgf}");
            assert_eq!(study_shown(&mut h), study, "{sgf}");
        }
    }
}

#[test]
fn an_empty_area_is_isolated_into_editing_and_only_a_problem_with_stones_is_kept() {
    let (mut h, _, record, _) = marked_study();
    let empty = TsumegoCommand::AddStudyRegion { from: Point { x: 9, y: 9 }, to: Point { x: 11, y: 11 } };
    study_op(&mut h, TsumegoCommand::ClearStudyRegions);
    study_op(&mut h, empty.clone());
    let study = study_shown(&mut h);
    let isolate = |h: &mut Harness| {
        assert_eq!(study_op(h, TsumegoCommand::IsolateProblem), CommandResult::Done);
        let s = h.wb.view(false).tsumego.unwrap();
        assert_eq!((s.phase, s.problem_stone_count, s.study_kept), (TsumegoPhase::Editing, 0, true));
    };
    isolate(&mut h);
    assert_eq!(study_op(&mut h, TsumegoCommand::EnterLocalStudy), CommandResult::Done);
    assert_eq!(study_shown(&mut h), study);
    assert!(!can_go_back(&mut h));
    isolate(&mut h);
    study_op(&mut h, TsumegoCommand::Exit);
    assert_eq!(record_shown(&mut h), record);
    assert!(!can_go_back(&mut h));
    // With a stone placed it is a problem.
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(&mut h, empty);
    isolate(&mut h);
    study_op(&mut h, TsumegoCommand::SetProblemStone { point: Point { x: 9, y: 9 }, stone: Some(Stone::Black) });
    let edited = problem_shown(&mut h);
    study_op(&mut h, TsumegoCommand::EnterLocalStudy);
    study_op(&mut h, TsumegoCommand::Exit);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), edited);
}

#[test]
fn leaving_halfway_through_editing_comes_back_to_the_editing() {
    let start = || {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER};B[pp])"));
        study_op(&mut h, TsumegoCommand::Enter);
        play(&mut h, 1, 0);
        play(&mut h, 0, 0);
        assert_eq!(study_op(&mut h, TsumegoCommand::EditProblem), CommandResult::Done);
        h
    };
    let toggle = TsumegoCommand::ToggleProblemStone { point: Point { x: 8, y: 8 }, color: Stone::Black };
    // Nothing changed when it is finished: the moves stay.
    let mut h = start();
    study_op(&mut h, toggle.clone());
    let left = problem_shown(&mut h);
    back(&mut h);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), left);
    study_op(&mut h, toggle.clone());
    assert_eq!(study_op(&mut h, TsumegoCommand::FinishProblem), CommandResult::Done);
    assert_eq!(trail(&mut h), "B19 A19*");
    // Changed: they go.
    let mut h = start();
    study_op(&mut h, toggle);
    back(&mut h);
    go_back(&mut h);
    study_op(&mut h, TsumegoCommand::FinishProblem);
    assert_eq!(trail(&mut h), "*");
    // Emptied: still a problem, and undoing the emptying by hand is possible after coming back.
    let mut h = start();
    assert_eq!(study_op(&mut h, TsumegoCommand::ClearProblem), CommandResult::Done);
    assert!(matches!(h.dispatch(open_file(&h, "o.sgf", "(;SZ[9])")), CommandResult::OpenStarted { .. }));
    assert_eq!(go_back(&mut h), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.phase, s.problem_stone_count, s.board_size), (TsumegoPhase::Editing, 0, BoardSize::STANDARD));
}

#[test]
fn after_going_back_the_record_is_as_before_with_its_branches_pause_and_both_results() {
    let mut h = Harness::new();
    h.open_sgf(RICH_RECORD);
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    h.feed(fg, &info_line("D14", 120, 0.63, 4.2));
    h.feed(sec, &info_line("E15", 80, 0.58, 3.1));
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
    let results = |h: &mut Harness| {
        let v = h.wb.view(false);
        (v.analysis.map(|a| a.visits), v.secondary.and_then(|s| s.analysis).map(|a| a.visits), v.engine.analysing)
    };
    let before = (record_shown(&mut h), results(&mut h));
    assert_eq!(before.1, (Some(120), Some(80), false));
    study_op(&mut h, TsumegoCommand::Enter);
    wall_up(&mut h);
    play(&mut h, 1, 1);
    back(&mut h);
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    assert_eq!(go_back(&mut h), CommandResult::Done);
    play(&mut h, 0, 1);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("A17", 33, 0.5, 0.0));
    assert_eq!(back(&mut h), CommandResult::Done);
    h.serve_gtp(fg);
    h.serve_gtp(sec);
    assert_eq!((record_shown(&mut h), results(&mut h)), before);
}

#[test]
fn a_problem_kept_on_the_main_board_can_be_gone_back_to_and_undone() {
    let (mut h, _) = walled_trial();
    let left = problem_shown(&mut h);
    let text = h.wb.record_text("t");
    // A save that fails leaves the session as it is.
    let job = h.wb.begin_save(&h.dir.path().join("no/where.sgf").to_string_lossy(), "t");
    h.wb.complete_save(job.ticket, Err("no such folder".into()));
    assert_eq!(problem_shown(&mut h), left);
    assert_eq!(study_op(&mut h, TsumegoCommand::KeepOnMainBoard), CommandResult::Done);
    assert_eq!(h.wb.record_text("t"), text);
    assert!(can_go_back(&mut h));
    assert_eq!(go_back(&mut h), CommandResult::Done);
    assert_eq!(problem_shown(&mut h), left);
    back(&mut h);
    assert_eq!(h.wb.record_text("t"), text);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::UndoEdit }), CommandResult::Done);
    assert_eq!(h.wb.document().record.info.black, "Alpha");
    assert_eq!(h.wb.document().record.node(ROOT).children.len(), 2);
}

#[test]
fn a_problem_without_a_wall_takes_the_komi_of_the_record_it_comes_back_on() {
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER})"));
    study_op(&mut h, TsumegoCommand::Enter);
    back(&mut h);
    h.open_sgf("(;SZ[19]KM[0.5];B[dd])");
    go_back(&mut h);
    assert_eq!(h.wb.view(false).komi, 0.5);
    back(&mut h);
    assert_eq!(h.wb.view(false).komi, 0.5);
}

#[test]
fn coach_continuation_follows_the_saved_cursor_even_when_the_same_problem_returns() {
    let mut h = Harness::new();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER};B[fd];W[fa])"));
    h.wb.navigate(Navigation::First);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    study_op(&mut h, TsumegoCommand::Enter);
    wall_up(&mut h);
    let check = |h: &mut Harness, moves, can_continue: bool| {
        let view = h.wb.view(false);
        let session = view.tsumego.unwrap();
        assert_eq!(view.position.move_number, moves);
        assert_ne!(view.komi, 6.5);
        assert_eq!(session.origin_komi, 6.5);
        assert_eq!(view.settings.human_sl.continuation_komi, can_continue.then_some(6.5));
    };
    check(&mut h, 0, true);
    pass(&mut h);
    back(&mut h);
    assert!(h.wb.navigate(Navigation::First));
    go_back(&mut h);
    check(&mut h, 1, false);
    back(&mut h);
    assert!(h.wb.navigate(Navigation::Forward(1)));
    go_back(&mut h);
    check(&mut h, 1, true);
}

#[test]
fn an_online_game_asked_for_in_a_session_ends_it_once_it_is_read() {
    let ask = |h: &mut Harness| {
        let open = OnlineCommand::Open { url: "https://example.com/a.sgf".into(), refresh_seconds: 0 };
        h.wb.online(open).unwrap();
        match h.wb.take_online_jobs().as_slice() {
            [OnlineJob::Get { request, .. }] => *request,
            other => panic!("{other:?}"),
        }
    };
    let (mut h, _) = walled_trial();
    let left = problem_shown(&mut h);
    let request = ask(&mut h);
    h.wb.online_http(request, HttpReply::Ok { status: 200, body: "nothing here".into() });
    assert_eq!(problem_shown(&mut h), left, "what is not a record changes nothing");
    let request = ask(&mut h);
    h.wb.online_http(request, HttpReply::Ok { status: 200, body: "(;SZ[13];B[gg])".into() });
    assert!(!h.wb.tsumego_active());
    assert_eq!(h.wb.document().record.size.width, 13);
    go_back(&mut h);
    assert_eq!(problem_shown(&mut h), left);
}

/// The page is told which record took the session's place, so that what it sends next is for it.
#[test]
fn a_command_that_ends_a_session_names_the_record_it_leaves_open() {
    for (command, same_record) in [(set_game_type(GameType::Gomoku), true), (new_board(None), false)] {
        let mut h = Harness::new();
        let origin = h.wb.document().id;
        study_op(&mut h, TsumegoCommand::Enter);
        let session = h.wb.document().id;
        let record = Workbench::command_record(&command, Some(session));
        let result = h.dispatch(command);
        let reply = h.wb.reply(result, record, session);
        assert!(!reply.other_record);
        let now = h.wb.document().id;
        assert_eq!((reply.replaced.map(|r| r.document), now == origin), (Some(now), same_record));
    }
}

/// An unsaved record with moves, B kept and A at work on it.
struct TwoProblems {
    h: Harness,
    fg: InstanceId,
    record: String,
    a: String,
    b: String,
}

fn two_problems(engine_name: &'static str) -> TwoProblems {
    let mut h = Harness::new();
    h.engine_name = engine_name;
    h.wb.set_edit_settings(settings::EditSettings { show_new_board_hint: true, ..h.wb.config().edit.clone() }).unwrap();
    let fg = h.start_primary();
    h.open_sgf(&format!("(;SZ[19]KM[6.5]PB[Alpha]{CORNER}(;B[pp]C[main])(;B[dp]C[side]))"));
    play(&mut h, 15, 3);
    assert!(h.wb.navigate(Navigation::First));
    let record = record_shown(&mut h);
    study_op(&mut h, TsumegoCommand::Enter);
    play(&mut h, 0, 0);
    let b = problem_shown(&mut h);
    back(&mut h);
    study_op(&mut h, TsumegoCommand::Enter);
    walled_moves(&mut h);
    h.serve_gtp(fg);
    let a = problem_shown(&mut h);
    TwoProblems { h, fg, record, a, b }
}

/// A at work, B kept and the record are what they were.
fn nothing_was_left(t: &mut TwoProblems, what: &str) {
    let h = &mut t.h;
    assert!(h.wb.tsumego_active(), "{what}: the problem is back");
    assert_eq!(problem_shown(h), t.a, "{what}: A");
    serve_all(h);
    assert_eq!(go_back(h), CommandResult::Done, "{what}");
    assert_eq!(problem_shown(h), t.b, "{what}: B");
    go_back(h);
    assert_eq!(problem_shown(h), t.a, "{what}: A again");
    back(h);
    assert_eq!(record_shown(h), t.record, "{what}: the record");
}

fn exited(h: &mut Harness, id: InstanceId) {
    h.wb.engine_input(id, EngineInput::Exited(Some(1)));
}

fn match_view(h: &mut Harness) -> MatchView {
    h.wb.view(false).engine_match.expect("a match")
}

#[test]
fn declined_match_rules_put_the_problem_the_kept_one_and_the_record_back() {
    // The board comes back at once, not when the engines are.
    let mut t = two_problems("Leela Zero");
    let analysed = analysis_state(&mut t.h);
    assert_eq!(t.h.dispatch(start_match()), CommandResult::Done);
    serve_all(&mut t.h);
    let m = match_view(&mut t.h);
    assert!(m.phase == MatchPhase::Starting && m.rules_consent_required, "{m:?}");
    let no = MatchCommand::ConfirmRules { game: m.game, allow: false };
    assert_eq!(t.h.dispatch(Command::Match { op: no }), CommandResult::Done);
    assert!(t.h.wb.view(false).engine_match.is_some(), "the engines are not back yet");
    assert_eq!(problem_shown(&mut t.h), t.a);
    let sent = serve_all(&mut t.h);
    assert!(t.h.wb.view(false).engine_match.is_none());
    assert_eq!(analysis_state(&mut t.h), analysed, "{sent:?}");
    nothing_was_left(&mut t, "rules declined");
}

#[test]
fn a_match_that_ends_before_play_puts_the_problem_the_kept_one_and_the_record_back() {
    for stop in [true, false] {
        let mut t = two_problems("KataGo");
        assert_eq!(analysis_state(&mut t.h), TsumegoAnalysis::Running);
        assert_eq!(t.h.dispatch(start_match()), CommandResult::Done);
        assert_eq!(match_view(&mut t.h).phase, MatchPhase::Starting);
        if stop {
            t.h.dispatch(Command::Match { op: MatchCommand::Stop });
        } else {
            let second = *t.h.world.launched().last().unwrap();
            exited(&mut t.h, second);
        }
        assert_eq!(problem_shown(&mut t.h), t.a, "at once");
        serve_all(&mut t.h);
        assert_eq!(analysis_state(&mut t.h), TsumegoAnalysis::Running, "stopped: {stop}");
        nothing_was_left(&mut t, if stop { "match stopped" } else { "match engine gone" });
    }
}

#[test]
fn a_game_whose_engine_goes_before_it_is_ready_puts_the_problem_the_kept_one_and_the_record_back() {
    // A new game, and one going on from the record.
    for continue_play in [false, true] {
        for kind in [GameKind::Genmove, GameKind::Analysis] {
            let mut t = two_problems("KataGo");
            let settings = GameSettings { continue_play, pure_net: true, ..GameSettings::default() };
            let start = GameCommand::Start { kind, settings, autoplay: None, engine: Some("kata-2".into()) };
            assert_eq!(t.h.dispatch(Command::Game { op: start }), CommandResult::Done);
            assert_eq!(t.h.wb.view(false).game.map(|g| g.phase), Some(GamePhase::Starting));
            let engine = *t.h.world.launched().last().unwrap();
            assert_ne!(engine, t.fg);
            // The board may not be replaced before the game has it.
            assert!(matches!(t.h.dispatch(new_board(None)), CommandResult::Refused { .. }));
            exited(&mut t.h, engine);
            nothing_was_left(&mut t, &format!("{kind:?} continuing {continue_play}"));

            // Ended by the user before the engine answers.
            let mut t = two_problems("KataGo");
            let settings = GameSettings { continue_play, pure_net: true, ..GameSettings::default() };
            let start = GameCommand::Start { kind, settings, autoplay: None, engine: Some("kata-2".into()) };
            t.h.dispatch(Command::Game { op: start });
            assert_eq!(t.h.dispatch(Command::Game { op: GameCommand::End }), CommandResult::Done);
            serve_all(&mut t.h);
            assert_eq!(analysis_state(&mut t.h), TsumegoAnalysis::Running);
            nothing_was_left(&mut t, "ended by the user");
        }
    }
}

#[test]
fn a_match_or_game_that_begins_keeps_the_problem_it_left_once() {
    let begun = |t: &mut TwoProblems, end: Command| {
        assert!(!t.h.wb.tsumego_active());
        t.h.dispatch(end);
        serve_all(&mut t.h);
        assert_eq!(go_back(&mut t.h), CommandResult::Done);
        assert_eq!(problem_shown(&mut t.h), t.a);
        assert!(!can_go_back(&mut t.h), "kept once");
    };
    let mut t = two_problems("Leela Zero");
    t.h.dispatch(start_match());
    serve_all(&mut t.h);
    let game = match_view(&mut t.h).game;
    assert_eq!(t.h.dispatch(Command::Match { op: MatchCommand::ConfirmRules { game, allow: true } }), CommandResult::Done);
    assert_eq!(match_view(&mut t.h).phase, MatchPhase::Playing);
    begun(&mut t, Command::Match { op: MatchCommand::Stop });

    let mut t = two_problems("KataGo");
    t.h.dispatch(start_game());
    serve_all(&mut t.h);
    assert_eq!(t.h.wb.view(false).game.map(|g| g.phase), Some(GamePhase::Playing));
    begun(&mut t, Command::Game { op: GameCommand::End });
}

/// The next poll of the followed 弈客 room.
fn next_poll(h: &mut Harness) -> u64 {
    for _ in 0..50 {
        let due = h.wb.engine_timer().expect("the room is polled");
        h.wb.engine_tick(due.max(Instant::now()));
        for job in h.wb.take_online_jobs() {
            if let OnlineJob::Get { request, .. } = job {
                return request;
            }
        }
    }
    panic!("no poll");
}

const ROOM: &str = "https://home.yikeweiqi.com/#/live/new-room/186031/0/0";

fn live(h: &mut Harness, request: u64, komi: &str, moves: &str) {
    let sgf = format!("(;GM[1]SZ[19]KM[{komi}]PB[Shin]PW[Ke]{moves})");
    let body = serde_json::json!({ "status": 0, "message": "", "result": { "sgf": sgf, "status": 2, "game_result": "" } });
    h.wb.online_http(request, HttpReply::Ok { status: 200, body: body.to_string() });
}

#[test]
fn a_live_game_takes_the_same_komi_with_a_problem_open_as_without() {
    // By hand on the record; in the session: none, without a wall, walled.
    for by_hand in [false, true] {
        let mut seen = Vec::new();
        for session in 0..3 {
            let mut h = Harness::new();
            h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER};B[pp])"));
            if by_hand {
                h.wb.set_komi(3.5).unwrap();
            }
            if session > 0 {
                study_op(&mut h, TsumegoCommand::Enter);
            }
            if session == 2 {
                wall_up(&mut h);
            }
            h.wb.online(OnlineCommand::FollowLive { url: ROOM.into() }).unwrap();
            let mut komi = Vec::new();
            for (source, moves) in [("7.5", ";B[pd]"), ("0.5", ";B[pd];W[dp]")] {
                let request = next_poll(&mut h);
                live(&mut h, request, source, moves);
                assert!(!h.wb.tsumego_active());
                komi.push((h.wb.view(false).komi, h.wb.document().record.info.komi));
            }
            seen.push(komi);
        }
        let expected = if by_hand { vec![(3.5, 3.5), (3.5, 3.5)] } else { vec![(7.5, 7.5), (0.5, 0.5)] };
        assert_eq!(seen, vec![expected; 3], "set by hand: {by_hand}");
    }
}

#[test]
fn an_address_that_is_no_room_leaves_an_earlier_follow_what_it_was() {
    let ask = |h: &mut Harness, command| {
        h.wb.online(command).unwrap();
        h.wb.take_online_jobs().into_iter().find_map(|j| match j {
            OnlineJob::Get { request, .. } => Some(request),
            _ => None,
        })
    };
    let plain = || OnlineCommand::Open { url: "https://example.com/a.sgf".into(), refresh_seconds: 0 };
    for load in [false, true] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER};B[pp])"));
        study_op(&mut h, TsumegoCommand::Enter);
        play(&mut h, 0, 0);
        let b = problem_shown(&mut h);
        back(&mut h);
        let record = record_shown(&mut h);
        let request = ask(&mut h, plain()).unwrap();
        study_op(&mut h, TsumegoCommand::Enter);
        play(&mut h, 1, 0);
        let a = problem_shown(&mut h);
        if load {
            assert_eq!(ask(&mut h, OnlineCommand::BrowserLoad { url: "https://home.yikeweiqi.com/#/live".into() }), None);
        }
        h.wb.online_http(request, HttpReply::Ok { status: 200, body: "(;SZ[13];B[gg])".into() });
        assert!(h.wb.tsumego_active(), "load: {load}");
        assert_eq!(problem_shown(&mut h), a);
        go_back(&mut h);
        assert_eq!(problem_shown(&mut h), b);
        back(&mut h);
        assert_eq!(record_shown(&mut h), record);
    }
    // A room is still the user's own request.
    let (mut h, _) = walled_trial();
    h.wb.online(OnlineCommand::BrowserLoad { url: ROOM.into() }).unwrap();
    let request = next_poll(&mut h);
    live(&mut h, request, "7.5", ";B[pd]");
    assert!(!h.wb.tsumego_active() && can_go_back(&mut h));
}

/// AI 陪练 as a new game, with the first engine.
fn start_coach() -> Command {
    Command::HumanSl {
        op: HumanSlCommand::Start {
            settings: HumanSlTrainingSettings::default(),
            from_current: false,
            advanced_visible: false,
            stop_batch: false,
            engine: Some("kata-1".into()),
        },
    }
}

/// A corner to verify under rules chosen in the session, other than those the record had.
fn problem_under_other_rules() -> (Harness, InstanceId) {
    let mut h = Harness::new();
    h.wb.set_edit_settings(settings::EditSettings { show_new_board_hint: true, ..h.wb.config().edit.clone() }).unwrap();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[chinese]AB[aa]AW[ba]PL[W];B[pp])");
    h.serve_gtp(fg);
    study_op(&mut h, TsumegoCommand::Enter);
    assert!(matches!(h.wb.set_kata_rules("japanese", 7.5, None, false).unwrap(), CommandResult::RulesApplied { .. }));
    h.serve_gtp(fg);
    assert!(h.wb.view(false).rules_prompt.is_none());
    (h, fg)
}

#[test]
fn a_verification_outlives_what_came_to_nothing_and_not_a_change_of_rules() {
    // What comes to nothing: a question, a refusal, a preparation cancelled, a match without play.
    let nothing: [(&str, fn(&mut Harness)); 4] = [
        ("question", |h| assert!(matches!(h.dispatch(new_board(None)), CommandResult::NeedsEditConfirmation { .. }))),
        ("refusal", |h| {
            let gone = GameCommand::Start { kind: GameKind::Genmove, settings: GameSettings::default(), autoplay: None, engine: Some("gone".into()) };
            assert!(matches!(h.dispatch(Command::Game { op: gone }), CommandResult::Refused { .. }));
        }),
        ("AI 陪练", |h| {
            assert_eq!(h.dispatch(start_coach()), CommandResult::Done);
            assert_eq!(h.dispatch(Command::HumanSl { op: HumanSlCommand::CancelPreparation }), CommandResult::Done);
        }),
        ("match", |h| {
            assert_eq!(h.dispatch(start_match()), CommandResult::Done);
            assert_eq!(h.dispatch(Command::Match { op: MatchCommand::Stop }), CommandResult::Done);
        }),
    ];
    for (what, run) in nothing {
        // Finished before.
        let (mut h, _) = problem_under_other_rules();
        let play = verify_corner(&mut h);
        let before = (target(&mut h), problem_shown(&mut h), h.wb.document().id);
        run(&mut h);
        assert_eq!((target(&mut h), problem_shown(&mut h), h.wb.document().id), before, "{what}");
        serve_all(&mut h);
        assert_eq!(h.dispatch(Command::Tsumego { op: play }), CommandResult::Done, "{what}: the proved move is played");

        // Running: it goes on.
        let (mut h, _) = problem_under_other_rules();
        pick_only(&mut h, Point { x: 0, y: 0 });
        start_proof(&mut h);
        let job = h.wb.take_proof_job().unwrap();
        run(&mut h);
        assert_eq!(target(&mut h).proof.unwrap().status, TsumegoProofStatus::Running, "{what}");
        h.wb.finish_proof(job.run(|_, _| {}));
        assert_eq!(target(&mut h).proof.unwrap().first, Some(Point { x: 0, y: 1 }), "{what}");
    }
    // Finished while AI 陪练 gets ready: known once the problem is back, dropped when the game begins.
    let (mut h, _) = problem_under_other_rules();
    pick_only(&mut h, Point { x: 0, y: 0 });
    start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    assert_eq!(h.dispatch(start_coach()), CommandResult::Done);
    h.wb.finish_proof(job.run(|_, _| {}));
    h.dispatch(Command::HumanSl { op: HumanSlCommand::CancelPreparation });
    assert_eq!(target(&mut h).proof.unwrap().first, Some(Point { x: 0, y: 1 }));
    // Other rules: the result is about the old ones.
    serve_all(&mut h);
    h.wb.set_kata_rules("chinese", 7.5, None, false).unwrap();
    assert!(target(&mut h).proof.is_none());
}

#[test]
fn a_saved_problem_that_takes_another_komi_is_not_said_to_be_saved() {
    for editing in [false, true] {
        let mut h = Harness::new();
        h.open_sgf(&format!("(;SZ[19]KM[6.5]{CORNER})"));
        study_op(&mut h, TsumegoCommand::Enter);
        play(&mut h, 0, 0);
        let path = h.dir.path().join("trial.sgf").to_string_lossy().into_owned();
        let job = h.wb.begin_save(&path, "t");
        std::fs::write(&path, &job.text).unwrap();
        assert!(h.wb.complete_save(job.ticket, Ok(())));
        let saved = |h: &mut Harness| (h.wb.view(false).document.path == Some(path.clone()), h.wb.view(false).document.unsaved);
        assert_eq!(saved(&mut h), (true, false), "a trial is saved to a file of its own");
        if editing {
            study_op(&mut h, TsumegoCommand::EditProblem);
        }
        // The same komi: still what the file holds.
        back(&mut h);
        go_back(&mut h);
        if editing {
            study_op(&mut h, TsumegoCommand::FinishProblem);
        }
        assert_eq!(saved(&mut h), (true, false), "editing: {editing}");
        assert_eq!(h.wb.record_text("t"), std::fs::read_to_string(&path).unwrap());
        if editing {
            study_op(&mut h, TsumegoCommand::EditProblem);
        }
        back(&mut h);
        h.open_sgf("(;SZ[19]KM[0.5];B[dd])");
        go_back(&mut h);
        if editing {
            study_op(&mut h, TsumegoCommand::FinishProblem);
        }
        assert_eq!(h.wb.document().record.info.komi, 0.5);
        assert_eq!(saved(&mut h), (true, true), "editing: {editing}");
    }
}

#[test]
fn a_record_asked_for_in_one_problem_does_not_replace_the_next() {
    let read = |h: &mut Harness, ticket| {
        let record = formats::parse(RecordFormat::Sgf, "(;SZ[13];B[gg])").map(|r| (RecordFormat::Sgf, r));
        assert!(h.wb.complete_open(ticket, record));
    };
    let file = || OpenOrigin::File { path: "/tmp/late.sgf".into(), source: OpenSource::Drop };
    let corner = || CapturedProblem { whole_board: false, size: BoardSize::STANDARD, x: Some(0), y: Some(0), width: 2, height: 2, stones: vec![1, 2, 0, 0] };
    // Not switched: adopted, wherever the board is.
    let mut t = two_problems("KataGo");
    let ticket = t.h.wb.begin_open(file());
    assert!(t.h.wb.navigate(Navigation::Back(1)));
    read(&mut t.h, ticket);
    assert!(!t.h.wb.tsumego_active());

    let switches: [(&str, fn(&mut Harness)); 3] = [
        ("previous", |h| drop(go_back(h))),
        ("study", |h| {
            study_op(h, TsumegoCommand::EnterLocalStudy);
            study_op(h, TsumegoCommand::IsolateProblem);
        }),
        ("picture", |_| {}),
    ];
    for (name, switch) in switches {
        for online in [false, true] {
            let mut t = two_problems("KataGo");
            let ticket = if online {
                t.h.wb.online(OnlineCommand::FollowLive { url: ROOM.into() }).unwrap();
                next_poll(&mut t.h)
            } else {
                t.h.wb.begin_open(file())
            };
            switch(&mut t.h);
            if name == "picture" {
                capture(&mut t.h, corner());
            }
            let shown = problem_shown(&mut t.h);
            if online {
                live(&mut t.h, ticket, "7.5", ";B[pd]");
            } else {
                read(&mut t.h, ticket);
            }
            assert!(t.h.wb.tsumego_active(), "{name}, online: {online}");
            assert_eq!(problem_shown(&mut t.h), shown, "{name}");
            go_back(&mut t.h);
            assert_eq!(problem_shown(&mut t.h), t.a, "{name}: A with its branches");
        }
    }
}

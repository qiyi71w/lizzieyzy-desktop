//! Integration tests for the reversible 死活分析 (tsumego analysis) session core:
//! 1. Atomic snapshot isolation & restoration across primary/secondary engines, branches, comments,
//!    marks, metadata, cursor, komi, komi_changed, rules, pause state, search region and caches.
//! 2. 编题态 editing commands, declarative engine pause, live preview projection without
//!    contaminating 原题面, and smart entry routing.
//! 3. 分析态 derivation from pure 原题面, repeated frame updates without accumulating prior wall
//!    stones, `allow_box_only` (default off, covers problem + ko threats when on), and 编题态 round-trips.
//! 4. 保留到主棋盘 (分析态 & 编题态 + undo/unsaved), 另存为 SGF, and 仅导出原题面 SGF.
//! 5. Five mutual-exclusion refusals and six cross-action exit-then-continue triggers (with dirty
//!    原题面 confirmation abort vs confirm-then-continue).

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
use lizzie_core::record::{BoardSize, GameRecord, GameType, MarkKind, NodeId, Point, RecordFormat, Stone, StoneChange, ROOT};
use lizzie_core::settings::{
    self, Config, GameSettings, HumanSlTrainingSettings, MatchSettings, Storage, TsumegoFrameSettings,
};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::{build_frame, FrameOptions, TsumegoAttacker, TsumegoKoThreat, TsumegoToPlay};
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
struct World(Arc<Mutex<Vec<Process>>>, Arc<std::sync::atomic::AtomicBool>);

struct Io(World, InstanceId);

impl EngineIo for Io {
    fn verified_import_local(&self) -> bool {
        self.0.1.load(std::sync::atomic::Ordering::Relaxed)
    }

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
    /// The second engine launched answers as Leela Zero (no rules commands).
    leela_secondary: bool,
    reject_next_kata_analysis: bool,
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
            leela_secondary: false,
            reject_next_kata_analysis: false,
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
                    "kata-analyze" if std::mem::take(&mut self.reject_next_kata_analysis) => {
                        self.feed(id, &format!("?{} cannot analyse this position", gtp_id.unwrap()));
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
                            "version" => "1.16.4",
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
        to_play: TsumegoToPlay::Keep,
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

/// The discard question's problem; panics on any other answer.
fn asks(result: CommandResult) -> TsumegoProblemTag {
    match result {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem, .. } => problem,
        other => panic!("expected the discard question, got {other:?}"),
    }
}

/// 返回原谱 answered "discard" for `problem`, the problem a question was about.
fn exit_discarding(problem: TsumegoProblemTag) -> Command {
    Command::Tsumego {
        op: TsumegoCommand::Exit { discard: Some(problem) },
    }
}

/// 返回原谱 as the page sends it when the user agrees to drop unsaved 原题面: it asks, then answers
/// for the problem asked about. A session with nothing unsaved ends at the first step.
fn back_discarding(h: &mut Harness) -> CommandResult {
    match h.dispatch(Command::Tsumego {
        op: TsumegoCommand::Exit { discard: None },
    }) {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem, .. } => h.dispatch(exit_discarding(problem)),
        other => other,
    }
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
        assert!(!before_region.points.is_empty());

        // Enter 死活分析 → edit problem → start analysis → play trial moves → change komi/rules →
        // produce live engine outputs on the session document.
        let entered = h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter });
        assert_eq!(
            entered,
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
        assert!(h.wb.tsumego_active());
        assert_ne!(h.wb.document().id, before_doc_id);
        h.serve_gtp(fg);
        h.serve_gtp(sec);

        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: Point { x: 1, y: 1 },
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
        let applied = h.dispatch(Command::Tsumego {
            op: TsumegoCommand::StartAnalysis,
        });
        assert!(matches!(applied, CommandResult::TsumegoFrameApplied { .. }));
        h.serve_gtp(fg);
        h.serve_gtp(sec);
        // Feed live analysis on the session doc (different doc id!).
        h.feed(fg, &info_line("C15", 999, 0.91, 20.0));
        h.feed(sec, &info_line("C15", 888, 0.89, 18.0));
        // Change rules inside 分析态 to verify `rules_changed_in_session` restoration on Exit.
        assert!(matches!(
            h.wb.set_kata_rules("chinese", 7.5, None, false).unwrap(),
            CommandResult::RulesApplied { .. }
        ));
        h.serve_gtp(fg);
        h.serve_gtp(sec);
        // Play a trial move inside 分析态 and flush its GTP commands before testing Exit.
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
        h.serve_gtp(sec);
        // Dirty problem requires confirmation before Exit.
        let problem = asks(h.dispatch(Command::Tsumego {
            op: TsumegoCommand::Exit { discard: None },
        }));
        assert!(h.wb.tsumego_active());

        // Confirmed Exit restores everything atomically.
        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        assert!(!h.wb.tsumego_active());

        // Late engine output from the closed session must not corrupt restored caches.
        h.feed(fg, &info_line("A19", 5000, 0.01, -99.0));
        h.feed(sec, &info_line("A19", 5000, 0.01, -99.0));

        let mut fg_cmds = h.serve_gtp(fg);
        let sec_cmds = h.serve_gtp(sec);
        // Once both engines confirm the restored Japanese rules, the foreground engine resumes.
        fg_cmds.extend(h.serve_gtp(fg));
        let after_view = h.wb.view(true);

        assert!(
            fg_cmds.iter().any(|c| c.starts_with("kata-set-rules ")),
            "foreground engine must re-apply original record rules after in-session rule change: {fg_cmds:?}"
        );
        assert!(
            sec_cmds.iter().any(|c| c.starts_with("kata-set-rules ")),
            "secondary engine must re-apply original record rules after in-session rule change: {sec_cmds:?}"
        );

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
        study_op(&mut h, TsumegoCommand::ToggleProblemStone { point: Point { x: 1, y: 1 }, color: Stone::Black });
        if analysed {
            study_op(&mut h, TsumegoCommand::StartAnalysis);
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

// ---------------------------------------------------------------------------- 2. 编题态 editing, pause & preview

#[test]
fn editing_phase_supports_all_commands_keeps_engines_paused_and_updates_pure_preview() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    let sec = h.enable_double_engine();
    h.feed(fg, &info_line("Q16", 50, 0.5, 0.0));
    h.feed(sec, &info_line("Q16", 40, 0.5, 0.0));

    // Smart entry on empty board → 编题态 (EditingEmpty), both engines paused without terminating.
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
    assert!(!ts0.problem_dirty);
    assert_eq!(ts0.preview, Some(TsumegoPreviewView::EmptyBoard));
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

    // Live preview must be Ready and must NEVER contaminate the pure problem stones.
    let v1 = h.wb.view(false);
    let ts1 = v1.tsumego.as_ref().unwrap();
    assert!(ts1.problem_dirty);
    assert_eq!(ts1.problem_stone_count, 3);
    assert_eq!(
        v1.position.stones.iter().filter(|s| s.is_some()).count(),
        3,
        "displayed board in 编题态 must contain only pure 原题面 stones"
    );
    match ts1.preview.as_ref().unwrap() {
        TsumegoPreviewView::Ready {
            ghost_stones,
            attacker: _,
            to_play,
            komi,
            problem_points,
            ..
        } => {
            assert_eq!(*to_play, Stone::Black);
            assert!(komi.is_finite());
            assert!(!problem_points.is_empty());
            assert!(ghost_stones.iter().any(Option::is_some));
            // Ghost stones never overwrite problem intersections.
            let size = v1.document.size;
            for pt in [p1, p2, p3] {
                assert_eq!(ghost_stones[size.index(pt)], None);
            }
        }
        other => panic!("expected Ready preview, got {other:?}"),
    }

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

    // Invalid wall distance in 编题态 returns structured failure without overwriting saved config.
    let saved_before = h.wb.config().tsumego.frame;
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
    assert_eq!(h.wb.config().tsumego.frame, saved_before);
    assert_eq!(
        h.wb.view(false).tsumego.unwrap().preview,
        Some(TsumegoPreviewView::InvalidWallDistance { min: 1, max: 16 })
    );

    // ClearProblem empties 原题面 and updates preview to EmptyBoard.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SetFrameSettings {
                settings: frame_settings(2, false)
            }
        }),
        CommandResult::Done
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ClearProblem
        }),
        CommandResult::Done
    );
    let cleared = h.wb.view(false);
    assert_eq!(cleared.tsumego.as_ref().unwrap().problem_stone_count, 0);
    assert_eq!(
        cleared.tsumego.as_ref().unwrap().preview,
        Some(TsumegoPreviewView::EmptyBoard)
    );

    // Neither engine analysed a single time during all 编题态 edits.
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
            op: TsumegoCommand::Exit { discard: None }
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
                    direction: 1,
                    width: 4,
                    height: 12,
                    stones: tall_stones,
                },
                discard: None,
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
    assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);

    // Capturing again inside the session replaces 原题面, once its unsaved edits may go, while
    // preserving the original outer record.
    assert_eq!(
        capture_discarding(&mut h, CapturedProblem { direction: 1, width: 2, height: 2, stones: vec![1, 2, 0, 0] }),
        CommandResult::Done
    );
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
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
    let picture = |direction: u8, width: u16, height: u16, stones: Vec<u8>| CapturedProblem { direction, width, height, stones };

    assert_eq!(h.dispatch(check()), CommandResult::Done, "nothing stops a picture coming in");
    assert_eq!((h.wb.document().id, h.wb.tsumego_active()), (doc, false), "asking changes nothing");
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    // A first picture replaces the record's position as 原题面, then its analysis runs.
    assert_eq!(capture_discarding(&mut h, picture(1, 3, 3, vec![1, 1, 2, 0, 2, 1, 2, 2, 0])), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.mode, s.phase, s.problem_dirty, s.problem_stone_count), (TsumegoMode::Frame, TsumegoPhase::Editing, true, 7));
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::StartAnalysis }),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    h.serve_gtp(fg);
    // A second, tall picture while analysing: back in 编题态 with it in the lower right corner.
    assert!(matches!(h.dispatch(check()), CommandResult::TsumegoNeedsDiscardConfirmation { .. }), "inside a session unsaved 原题面 is asked about");
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 2;
    tall[11 * 4 + 3] = 1;
    assert_eq!(capture_discarding(&mut h, picture(4, 4, 12, tall)), CommandResult::Done);
    let s = h.wb.view(false).tsumego.unwrap();
    assert_eq!((s.phase, s.problem_dirty, s.problem_stone_count), (TsumegoPhase::Editing, true, 2));
    let position = h.wb.document().record.position(ROOT);
    assert_eq!(position.at(Point { x: 18, y: 18 }), Some(Stone::Black), "the last row of the tall picture");
    assert_eq!(position.at(Point { x: 15, y: 7 }), Some(Stone::White));
    // A third picture, then back to the record: the record from before the session, whole.
    assert_eq!(capture_discarding(&mut h, picture(2, 2, 2, vec![0, 1, 2, 0])), CommandResult::Done);
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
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

#[test]
fn a_picture_replaces_unsaved_edits_only_on_an_answer_about_that_revision() {
    let mut h = Harness::new();
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    let edit = |h: &mut Harness, x: u16| {
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone { point: Point { x, y: 0 }, color: Stone::Black },
        })
    };
    edit(&mut h, 0);
    let problem = CapturedProblem { direction: 1, width: 2, height: 2, stones: vec![0, 2, 2, 0] };
    let picture = |discard| Command::Tsumego {
        op: TsumegoCommand::EnterCaptured { problem: problem.clone(), discard },
    };
    let asked = |r: CommandResult| match r {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem, .. } => problem,
        other => panic!("not asked: {other:?}"),
    };
    let black_at_origin = |h: &Harness| h.wb.document().record.position(ROOT).at(Point { x: 0, y: 0 }) == Some(Stone::Black);
    // Asked before the import (CheckImport) and agreed to; then 原题面 is edited again while the
    // picture is calibrated: the answer was about the earlier problem, so it is asked about anew.
    let agreed = asked(h.dispatch(Command::Tsumego { op: TsumegoCommand::CheckImport }));
    edit(&mut h, 1);
    let again = asked(h.dispatch(picture(Some(agreed))));
    assert_ne!(again, agreed);
    assert!(black_at_origin(&h), "the edited problem stays");
    assert!(asked(h.dispatch(picture(None))) == again, "no answer: nothing changes");
    assert!(black_at_origin(&h));
    // An answer about the problem as it is now lets the picture in.
    assert_eq!(h.dispatch(picture(Some(again))), CommandResult::Done);
    assert!(!black_at_origin(&h));
    assert_eq!(h.wb.document().record.position(ROOT).at(Point { x: 1, y: 0 }), Some(Stone::White));
}

/// Enters `problem` into the session, agreeing to drop unsaved 原题面 when asked.
fn capture_discarding(h: &mut Harness, problem: CapturedProblem) -> CommandResult {
    let enter = |discard| Command::Tsumego {
        op: TsumegoCommand::EnterCaptured { problem: problem.clone(), discard },
    };
    match h.dispatch(enter(None)) {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem, .. } => h.dispatch(enter(Some(problem))),
        other => other,
    }
}

// ---------------------------------------------------------------------------- 3. 分析态 derivation, allow_box_only & round-trip

#[test]
fn framed_best_move_stays_inside_even_when_a_ko_threat_leads() {
    for restricted in [false, true] {
        let mut h = Harness::new();
        let fg = h.start_primary();
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter });
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SetFrameSettings { settings: frame_settings(1, restricted) },
        });
        for (x, color) in [(16, Stone::Black), (17, Stone::White)] {
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone { point: Point { x, y: 2 }, color },
            });
        }
        h.dispatch(Command::Tsumego { op: TsumegoCommand::StartAnalysis });
        h.serve_gtp(fg);
        let version = target(&mut h).version;
        assert_eq!(request_reference(&mut h, &version), CommandResult::Done);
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
        let result = if restricted {
            assert_eq!(try_reference(&mut h, &version, &analysis.engine, *ko), CommandResult::Refused { message_key: "product.tsumegoWaiting".into() });
            try_reference(&mut h, &version, &analysis.engine, local)
        } else {
            h.dispatch(Command::Edit { op: EditCommand::PlayBestMove })
        };
        assert_eq!(result, CommandResult::Done);
        h.feed(fg, &lead);
        assert!(h.wb.view(false).analysis.is_none());
        h.serve_gtp(fg);
        h.feed(fg, &lead);
        let v = h.wb.view(false);
        assert_eq!(v.analysis.as_ref().unwrap().ko_threats, [outside]);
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 17, y: 0 });
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd.starts_with("lz-analyze ")));
    let version = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &version), CommandResult::Refused { message_key: "product.tsumegoOffline".into() });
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
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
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

    // Start from an empty 19×19 board, enter 编题态, place a corner problem.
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
    let started = h.dispatch(Command::Tsumego {
        op: TsumegoCommand::StartAnalysis,
    });
    let expected_1 = build_frame(
        BoardSize::STANDARD,
        &pure_stones,
        true,
        &FrameOptions {
            to_play: TsumegoToPlay::Keep,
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
        .expect("engine must resume analysing in 分析态");
    assert!(
        !analyze_no_box.contains(" allow "),
        "allow_box_only=false must not send allow restriction: {analyze_no_box}"
    );

    // Play trial moves and create a variation branch in 分析态.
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

    // Change wall_distance 1 → 3 → 2 and attacker Black → White repeatedly:
    // each rebuild derives strictly from pure 原题面 (never accumulating prior walls) and signals
    // `variations_reset: true` when trial variations existed.
    let s3 = TsumegoFrameSettings {
        to_play: TsumegoToPlay::White,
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
            to_play: s3.to_play,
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
            variations_reset: true,
        }
    );
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_3.stones);
    assert!(!h.wb.view(false).tsumego.unwrap().has_variations);

    let s2 = TsumegoFrameSettings {
        to_play: TsumegoToPlay::Black,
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
            to_play: s2.to_play,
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

    // Invalid wall distance in 分析态 is rejected without disturbing current framed board.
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

    // Switch back to 编题态: engine pauses, board returns to pure 原题面, edit a stone and re-analyse.
    h.serve_gtp(fg);
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SwitchToEditing
        }),
        CommandResult::Done
    );
    let stop_cmds = h.serve_gtp(fg);
    assert!(stop_cmds.iter().any(|c| c == "stop"), "{stop_cmds:?}");
    assert_eq!(h.wb.document().record.position(ROOT).stones, pure_stones);

    // Add one extra stone in 编题态 and re-enter 分析态.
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
            to_play: s2.to_play,
            attacker: s2.attacker,
            ko_threat: s2.ko_threat,
            wall_distance: s2.wall_distance,
        },
    )
    .into_frame()
    .unwrap();
    assert!(matches!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::StartAnalysis
        }),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    assert_eq!(h.wb.document().record.position(ROOT).stones, expected_updated.stones);
    let resumed_cmds = h.serve_gtp(fg);
    assert!(
        resumed_cmds.iter().any(|c| c.starts_with("kata-analyze ")),
        "re-entering 分析态 after editing must resume engine analysis: {resumed_cmds:?}"
    );
}

// ---------------------------------------------------------------------------- 4. Keep on main board & SGF export

#[test]
fn keep_on_main_board_and_sgf_exports_cover_both_editing_and_analyzing_phases() {
    // Part A: 编题态 KeepOnMainBoard + SGF exports.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19]KM[6.5]PB[OrigB]PW[OrigW];B[dd];W[pp])");
        assert!(h.wb.navigate(Navigation::Last));
        let fg = h.start_primary();
        // Pause before entering to check pause restoration when keeping from 编题态.
        assert!(h.wb.toggle_analysis().unwrap());
        h.serve_gtp(fg);

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
        // Edit in 编题态.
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

        // Save-as in 编题态 writes pure 原题面 SGF; ExportProblemSgf writes identical pure 原题面.
        let edit_save_sgf = h.wb.record_text("LizzieYzy Next");
        let edit_problem_sgf = h.wb.tsumego_problem_sgf("LizzieYzy Next").unwrap();
        let parsed_save = sgf::read(&edit_save_sgf).unwrap();
        let parsed_prob = sgf::read(&edit_problem_sgf).unwrap();
        assert_eq!(parsed_save.position(ROOT).stones, pure_stones);
        assert_eq!(parsed_prob.position(ROOT).stones, pure_stones);
        assert!(!parsed_save.has_children_of_root());
        assert!(!parsed_prob.has_children_of_root());

        // KeepOnMainBoard in 编题态 adopts pure 原题面, marks unsaved, pushes original onto undo stack.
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

    // Part B: 分析态 KeepOnMainBoard + Save-as vs ExportProblemSgf + dirty clearing on export.
    {
        let mut h = Harness::new();
        h.open_sgf("(;GM[1]SZ[19]KM[6.5]PB[OrigB]PW[OrigW]AB[cc][dc][cd]AW[dd];B[ee])");
        let _fg = h.start_primary();

        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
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
        assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);

        assert!(matches!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::StartAnalysis
            }),
            CommandResult::TsumegoFrameApplied { .. }
        ));
        let framed_stones = h.wb.document().record.position(ROOT).stones;
        assert_ne!(framed_stones, pure_stones);
        let frame_komi = h.wb.view(false).komi;

        // Play a trial move in 分析态.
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

        // 另存为 SGF in 分析态 contains the framed stones, frame komi AND trial variation.
        let full_sgf = h.wb.record_text("LizzieYzy Next");
        let parsed_full = sgf::read(&full_sgf).unwrap();
        assert_eq!(parsed_full.position(ROOT).stones, framed_stones);
        assert_eq!(parsed_full.info.komi, frame_komi);
        assert!(parsed_full.has_children_of_root());

        // 仅导出原题面 SGF in 分析态 exports ONLY the pure 原题面 without wall stones or trial moves.
        let export_path = h.dir.path().join("pure_problem.sgf");
        let job = h
            .wb
            .begin_export_tsumego_problem(&export_path.to_string_lossy(), "LizzieYzy Next")
            .unwrap();
        let parsed_pure = sgf::read(&job.text).unwrap();
        assert_eq!(parsed_pure.position(ROOT).stones, pure_stones);
        assert_eq!(parsed_pure.node(ROOT).to_play, Stone::White);
        assert!(!parsed_pure.has_children_of_root());
        // Completing the export clears `problem_dirty` without setting `doc.path`.
        assert!(h.wb.complete_save(job.ticket, Ok(())));
        assert!(!h.wb.view(false).tsumego.unwrap().problem_dirty);
        assert!(h.wb.document().path.is_none());

        // KeepOnMainBoard in 分析态 adopts framed record + trial variations + frame komi, unsaved,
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

// ---------------------------------------------------------------------------- 5. Five refusals & six cross-action triggers

/// Every way into 死活分析 (the smart entry, 局部研究, a picture's problem) and asking whether a
/// picture could come in give the same refusal.
fn refuses_entry(h: &mut Harness, key: &str) {
    let picture = CapturedProblem { direction: 1, width: 2, height: 2, stones: vec![1, 0, 0, 2] };
    for op in [
        TsumegoCommand::Enter,
        TsumegoCommand::EnterLocalStudy,
        TsumegoCommand::EnterCaptured { problem: picture, discard: None },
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

#[test]
fn six_cross_action_triggers_guard_dirty_problem_and_auto_exit_clean_session() {
    let make_clean_session = |h: &mut Harness| {
        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::EditingEmpty
            }
        );
        assert!(h.wb.tsumego_active());
        assert!(!h.wb.view(false).tsumego.unwrap().problem_dirty);
    };
    let make_dirty_session = |h: &mut Harness| {
        make_clean_session(h);
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: Point { x: 2, y: 2 },
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
        assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);
    };

    // 1. Open new record (dirty → blocked & aborted; clean → auto-exit & open).
    {
        let mut h = Harness::new();
        let other = h.dir.path().join("other.sgf");
        std::fs::write(&other, "(;GM[1]SZ[19]PB[Opened]PW[Game];B[pd])").unwrap();
        let other_path = other.to_string_lossy().into_owned();
        let open_cmd = Command::OpenRecord {
            path: other_path.clone(),
            source: OpenSource::Chooser,
        };

        make_dirty_session(&mut h);
        let session_doc = h.wb.document().id;
        let problem = asks(h.dispatch(open_cmd.clone()));
        assert!(h.wb.tsumego_active(), "cancelling confirmation keeps session active");
        assert_eq!(h.wb.document().id, session_doc, "target open aborted");

        // Confirm discard, then retry target open.
        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        assert!(matches!(h.dispatch(open_cmd.clone()), CommandResult::OpenStarted { .. }));
        assert_eq!(h.wb.document().record.info.black, "Opened");

        // Clean session auto-exits and proceeds in one step.
        h.open_sgf("(;GM[1]SZ[19])");
        make_clean_session(&mut h);
        assert!(matches!(h.dispatch(open_cmd), CommandResult::OpenStarted { .. }));
        assert!(!h.wb.tsumego_active());
        assert_eq!(h.wb.document().record.info.black, "Opened");
    }

    // 2. New board (dirty → blocked; clean → auto-exit & new board).
    {
        let mut h = Harness::new();
        let cmd = Command::Edit {
            op: EditCommand::NewBoard { confirmed: None },
        };
        make_dirty_session(&mut h);
        let session_doc = h.wb.document().id;
        let problem = asks(h.dispatch(cmd.clone()));
        assert!(h.wb.tsumego_active());
        assert_eq!(h.wb.document().id, session_doc);

        // Clean session auto-exits and creates a new board.
        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        make_clean_session(&mut h);
        let pre_id = h.wb.document().id;
        assert_eq!(h.dispatch(cmd), CommandResult::Done);
        assert!(!h.wb.tsumego_active());
        assert_ne!(h.wb.document().id, pre_id);
    }

    // 3. Switch game type Go <-> Gomoku (dirty → blocked; clean → auto-exit & switch).
    {
        let mut h = Harness::new();
        let cmd = Command::Edit {
            op: EditCommand::SetGameType {
                game_type: GameType::Gomoku,
            },
        };
        make_dirty_session(&mut h);
        let problem = asks(h.dispatch(cmd.clone()));
        assert!(h.wb.tsumego_active());
        assert_eq!(h.wb.document().record.game_type(), GameType::Go);

        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        make_clean_session(&mut h);
        assert_eq!(h.dispatch(cmd), CommandResult::Done);
        assert!(!h.wb.tsumego_active());
        assert_eq!(h.wb.document().record.game_type(), GameType::Gomoku);
    }

    // 4. Start human-AI game (dirty → blocked; clean → auto-exit & start).
    {
        let mut h = Harness::new();
        let _fg = h.start_primary();
        let cmd = Command::Game {
            op: GameCommand::Start {
                kind: GameKind::Genmove,
                settings: GameSettings::default(),
                autoplay: None,
                engine: Some("kata-1".into()),
            },
        };
        make_dirty_session(&mut h);
        let problem = asks(h.dispatch(cmd.clone()));
        assert!(h.wb.tsumego_active());
        assert!(h.wb.view(false).game.is_none());

        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        make_clean_session(&mut h);
        assert_eq!(h.dispatch(cmd), CommandResult::Done);
        assert!(!h.wb.tsumego_active());
        assert!(h.wb.view(false).game.is_some());
    }

    // 5. Start engine match (dirty → blocked; clean → auto-exit & start).
    {
        let mut h = Harness::new();
        let _fg = h.start_primary();
        let cmd = Command::Match {
            op: MatchCommand::Start {
                settings: MatchSettings::default(),
                session: MatchSessionSettings {
                    kind: GameKind::Genmove,
                    ..MatchSessionSettings::default()
                },
                first_engine: "kata-1".into(),
                second_engine: "kata-2".into(),
            },
        };
        make_dirty_session(&mut h);
        let problem = asks(h.dispatch(cmd.clone()));
        assert!(h.wb.tsumego_active());
        assert!(h.wb.view(false).engine_match.is_none());

        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        make_clean_session(&mut h);
        assert_eq!(h.dispatch(cmd), CommandResult::Done);
        assert!(!h.wb.tsumego_active());
        assert!(h.wb.view(false).engine_match.is_some());
    }

    // 6. Start AI coach / HumanSL (dirty → blocked; clean → auto-exit & start).
    {
        let mut h = Harness::new();
        let _fg = h.start_primary();
        let cmd = Command::HumanSl {
            op: HumanSlCommand::Start {
                settings: HumanSlTrainingSettings::default(),
                from_current: false,
                advanced_visible: false,
                stop_batch: false,
                engine: Some("kata-1".into()),
            },
        };
        make_dirty_session(&mut h);
        let problem = asks(h.dispatch(cmd.clone()));
        assert!(h.wb.tsumego_active());
        assert!(!h.wb.human_sl_active());

        assert_eq!(h.dispatch(exit_discarding(problem)), CommandResult::Done);
        make_clean_session(&mut h);
        assert_eq!(h.dispatch(cmd), CommandResult::Done);
        assert!(!h.wb.tsumego_active());
        assert!(h.wb.human_sl_active());
    }
}

// ---------------------------------------------------------------------------- Review blocker regressions (REV-01..REV-04)

#[test]
fn rev01_complete_open_and_online_kifu_triggers_respect_tsumego_session_guard() {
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
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    let session_doc_id = h.wb.document().id;
    let parsed = formats::parse(RecordFormat::Sgf, "(;GM[1]SZ[9]PB[Late]PW[Record];B[ee])")
        .map(|r| (RecordFormat::Sgf, r));
    assert!(h.wb.complete_open(pending_ticket, parsed));
    assert!(h.wb.tsumego_active());
    assert_eq!(h.wb.document().id, session_doc_id);
    assert_eq!(h.wb.document().record.size, BoardSize::STANDARD);

    // 2. Dirty problem guards Fox/Tencent/OGS/Online open commands.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 1, y: 1 },
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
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
        assert!(
            matches!(h.wb.game_gate(cmd), Some(CommandResult::TsumegoNeedsDiscardConfirmation { .. })),
            "dirty session must guard {cmd:?}"
        );
        assert!(h.wb.tsumego_active());
    }

    // 3. Clean session auto-exits when any online/kifu open trigger fires.
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
    for cmd in &online_kifu_cmds {
        assert_eq!(
            h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
            CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
        assert!(h.wb.tsumego_active());
        assert_eq!(h.wb.game_gate(cmd), None, "clean session must auto-exit for {cmd:?}");
        assert!(!h.wb.tsumego_active(), "session must be closed before {cmd:?} runs");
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
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    assert!(matches!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::StartAnalysis
        }),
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
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
        h.serve_gtp(fg);

        assert!(matches!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::StartAnalysis
            }),
            CommandResult::TsumegoFrameApplied { .. }
        ));
        let cmds = h.serve_gtp(fg);
        assert!(
            cmds.iter().any(|c| c.starts_with("kata-analyze ")),
            "auto quick analysis from pre-session record must not block 分析态: {cmds:?}"
        );

        // Play trial moves & navigate inside 分析态, advance clock past quick debounce (700 ms).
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
                outcome: TsumegoEnterOutcome::EditingLocal
            }
        );
        assert!(
            h.wb.view(false).score.is_none(),
            "scoring overlay must be hidden during 死活分析"
        );

        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::Exit { discard: None }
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

#[test]
fn export_problem_sgf_clears_dirty_across_phase_switches_and_isolates_sessions() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[19]KM[6.5]AB[cc][dc][cd]AW[dd])");

    // 1. Export started in 编题态 completes after StartAnalysis swapped the working doc id.
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 4, y: 2 },
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
    assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);

    let export_path = h.dir.path().join("export_editing_to_analyzing.sgf");
    let job_edit = h
        .wb
        .begin_export_tsumego_problem(&export_path.to_string_lossy(), "LizzieYzy Next")
        .unwrap();
    let doc_before = h.wb.document().id;
    assert!(matches!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::StartAnalysis
        }),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    assert_ne!(h.wb.document().id, doc_before);
    assert!(h.wb.complete_save(job_edit.ticket, Ok(())));
    assert!(
        !h.wb.view(false).tsumego.unwrap().problem_dirty,
        "completing problem export after StartAnalysis must still clear problem_dirty"
    );

    // 2. Export started in 分析态 completes after SwitchToEditing swapped the working doc id.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SwitchToEditing
        }),
        CommandResult::Done
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 5, y: 2 },
                color: Stone::White,
            }
        }),
        CommandResult::Done
    );
    assert!(matches!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::StartAnalysis
        }),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);
    let job_ana = h
        .wb
        .begin_export_tsumego_problem(&export_path.to_string_lossy(), "LizzieYzy Next")
        .unwrap();
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::SwitchToEditing
        }),
        CommandResult::Done
    );
    assert!(h.wb.complete_save(job_ana.ticket, Ok(())));
    assert!(
        !h.wb.view(false).tsumego.unwrap().problem_dirty,
        "completing problem export after SwitchToEditing must still clear problem_dirty"
    );

    // 3. A stale export from a previous session must NOT clear problem_dirty in a newer session
    //    even if both sessions reached the same problem revision number.
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::Exit { discard: None }
        }),
        CommandResult::Done
    );
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 4, y: 2 },
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
    let stale_job = h
        .wb
        .begin_export_tsumego_problem(&export_path.to_string_lossy(), "LizzieYzy Next")
        .unwrap();
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
    assert_eq!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    assert_eq!(
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone {
                point: Point { x: 4, y: 2 },
                color: Stone::Black,
            }
        }),
        CommandResult::Done
    );
    assert!(h.wb.complete_save(stale_job.ticket, Ok(())));
    assert!(
        h.wb.view(false).tsumego.unwrap().problem_dirty,
        "stale export from a closed session must not clear a new session's dirty mark"
    );
}

#[test]
fn a_discard_answered_for_an_earlier_problem_keeps_the_newer_one() {
    let mut h = Harness::new();
    let toggle = |h: &mut Harness, x: u16| {
        assert_eq!(
            h.dispatch(Command::Tsumego {
                op: TsumegoCommand::ToggleProblemStone {
                    point: Point { x, y: 2 },
                    color: Stone::Black,
                }
            }),
            CommandResult::Done
        );
    };
    let new_board = Command::Edit {
        op: EditCommand::NewBoard { confirmed: None },
    };
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    toggle(&mut h, 2);
    let asked = asks(h.dispatch(new_board.clone()));

    // 原题面 changes before the answer arrives (the question was open in another window).
    toggle(&mut h, 3);
    let again = asks(h.dispatch(exit_discarding(asked)));
    assert_ne!(again, asked, "the question names the problem as it now stands");
    assert!(h.wb.tsumego_active(), "a stale answer keeps the session");
    assert_eq!(h.wb.view(false).tsumego.unwrap().problem_stone_count, 2, "and the newer edit");

    // A later session's problem is not the one asked about either, even at the same revision.
    assert_eq!(h.dispatch(exit_discarding(again)), CommandResult::Done);
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    toggle(&mut h, 2);
    toggle(&mut h, 3);
    let current = asks(h.dispatch(new_board.clone()));
    assert_eq!(current.revision, again.revision);
    assert!(matches!(
        h.dispatch(exit_discarding(again)),
        CommandResult::TsumegoNeedsDiscardConfirmation { .. }
    ));
    assert!(h.wb.tsumego_active());

    // The answer about the current problem drops it and the action can go on.
    assert_eq!(h.dispatch(exit_discarding(current)), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
    assert!(!matches!(h.dispatch(new_board), CommandResult::TsumegoNeedsDiscardConfirmation { .. }));
}

// ---------------------------------------------------------------------------- 6. 局部研究 & 平衡贴目

/// A real game position whose stones reach all four edges (no 死活围墙 fits the whole board): the
/// position after `W[pd]` has two continuations, Black to play.
const FULL_BOARD: &str = "(;GM[1]SZ[19]KM[7.5]RU[chinese]PB[Real]PW[Game]AB[aj][ja][cc][dc]AW[sj][js][pp][qp]\
    ;B[dp]C[first];W[pd](;B[cf]C[actual])(;B[qf]C[side]))";

fn study_op(h: &mut Harness, op: TsumegoCommand) -> CommandResult {
    h.dispatch(Command::Tsumego { op })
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);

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
        CommandResult::TsumegoStudyRestarted { variations_reset: true }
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
        CommandResult::TsumegoStudyRestarted { variations_reset: false }
    );
    assert_eq!(root(&h), (Stone::Black, 2), "the record's side to play brings its continuation back");
    study_op(&mut h, TsumegoCommand::FlipStudyToPlay);
    assert_eq!(root(&h), (Stone::White, 0));

    // On this full board 死活围墙 needs a chosen region.
    let to_frame = Command::Tsumego {
        op: TsumegoCommand::SwitchMode {
            mode: TsumegoMode::Frame,
            discard: None,
        },
    };
    assert_eq!(h.dispatch(to_frame.clone()), CommandResult::TsumegoStudyNeedsRegion);
    assert_eq!(h.wb.view(false).tsumego.unwrap().mode, TsumegoMode::LocalStudy);

    // Region, depth, typed komi and a trial move with its analysis; then 隔离为纯净死活题.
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
    assert_eq!(h.dispatch(to_frame), CommandResult::Done);
    let v = h.wb.view(false);
    let session = v.tsumego.as_ref().unwrap();
    assert_eq!((session.mode, session.phase), (TsumegoMode::Frame, TsumegoPhase::Editing));
    assert!(session.study_kept && session.study.is_none());
    // Only the stones inside the region (Black's C3 and D3), Black to play after White's move.
    assert_eq!(session.problem_stone_count, 2);
    assert_eq!(session.problem_to_play, Stone::Black);
    assert!(!session.problem_dirty);
    assert!(matches!(session.preview, Some(TsumegoPreviewView::Ready { .. })));
    assert_eq!(v.komi, 7.5);
    let cmds = h.serve_gtp(fg);
    assert!(!cmds.iter().any(|c| c.starts_with("kata-analyze")), "编题态 pauses: {cmds:?}");

    // An edited 原题面 asks before the study comes back.
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 4, y: 4 },
            color: Stone::White,
        },
    );
    let problem = asks(study_op(
        &mut h,
        TsumegoCommand::SwitchMode {
            mode: TsumegoMode::LocalStudy,
            discard: None,
        },
    ));
    assert_eq!(h.wb.view(false).tsumego.unwrap().mode, TsumegoMode::Frame);
    assert_eq!(
        study_op(
            &mut h,
            TsumegoCommand::SwitchMode {
                mode: TsumegoMode::LocalStudy,
                discard: Some(problem),
            }
        ),
        CommandResult::Done
    );
    let v = h.wb.view(false);
    let s = v.tsumego.as_ref().unwrap().study.as_ref().unwrap();
    assert_eq!(s.regions, [region]);
    assert_eq!((s.depth, s.komi, s.komi_locked, s.to_play), (4, 20.5, true, Stone::White));
    assert_eq!((h.wb.document().id, h.wb.cursor()), (study_doc, study_cursor));
    assert_eq!(v.analysis.as_ref().unwrap().visits, 77, "the study's analysis comes back with it");
    assert_eq!(allow_of(&last_analyze(&h.serve_gtp(fg))).unwrap().1, 4);

    // 返回原谱: no question, and the record is as it was.
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
            outcome: TsumegoEnterOutcome::EditingLocal
        }
    );
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 9, y: 9 },
            color: Stone::Black,
        },
    );
    let to_study = TsumegoCommand::SwitchMode {
        mode: TsumegoMode::LocalStudy,
        discard: None,
    };
    let problem = asks(study_op(&mut h, to_study.clone()));
    assert_eq!(
        study_op(
            &mut h,
            TsumegoCommand::SwitchMode {
                mode: TsumegoMode::LocalStudy,
                discard: Some(problem),
            }
        ),
        CommandResult::Done
    );
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).stones, origin_stones);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);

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
    assert_eq!(study_op(&mut h, to_study.clone()), CommandResult::Done);
    let rec = &h.wb.document().record;
    assert_eq!(rec.position(ROOT).at(Point { x: 3, y: 3 }), Some(Stone::Black));
    assert_eq!(rec.position(ROOT).at(Point { x: 4, y: 3 }), Some(Stone::White));
    // A frame fits this position as a whole, so 死活围墙 takes it without a region.
    assert_eq!(
        study_op(
            &mut h,
            TsumegoCommand::SwitchMode {
                mode: TsumegoMode::Frame,
                discard: None,
            }
        ),
        CommandResult::Done
    );
    let v = h.wb.view(false).tsumego.unwrap();
    assert_eq!((v.mode, v.problem_stone_count, v.problem_dirty), (TsumegoMode::Frame, 2, true));
    // From 死活围墙 the unsaved problem asks first.
    let problem = asks(study_op(&mut h, TsumegoCommand::Exit { discard: None }));
    assert_eq!(
        study_op(&mut h, TsumegoCommand::Exit { discard: Some(problem) }),
        CommandResult::Done
    );

    // From 局部研究 of an unsaved problem set up in the session, 返回原谱 asks nothing.
    h.open_sgf("(;GM[1]SZ[19]KM[6.5])");
    study_op(&mut h, TsumegoCommand::Enter);
    study_op(
        &mut h,
        TsumegoCommand::ToggleProblemStone {
            point: Point { x: 3, y: 3 },
            color: Stone::Black,
        },
    );
    assert_eq!(study_op(&mut h, to_study), CommandResult::Done);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
}

#[test]
fn a_discard_question_names_the_mode_it_is_asked_in_and_refusals_name_the_session() {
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
    let gomoku = Command::Edit {
        op: EditCommand::SetGameType {
            game_type: GameType::Gomoku,
        },
    };
    let question = |h: &mut Harness, command: Command| match h.dispatch(command) {
        CommandResult::TsumegoNeedsDiscardConfirmation { mode, .. } => mode,
        other => panic!("expected the discard question, got {other:?}"),
    };
    // In 死活围墙, where 仅导出原题面 is on the bar.
    assert_eq!(question(&mut h, gomoku.clone()), TsumegoMode::Frame);
    // In 局部研究 of the unsaved problem, where it is not: before another action and before a
    // picture replaces the problem.
    let to_study = TsumegoCommand::SwitchMode {
        mode: TsumegoMode::LocalStudy,
        discard: None,
    };
    assert_eq!(study_op(&mut h, to_study), CommandResult::Done);
    assert_eq!(question(&mut h, gomoku), TsumegoMode::LocalStudy);
    assert_eq!(question(&mut h, Command::Tsumego { op: TsumegoCommand::CheckImport }), TsumegoMode::LocalStudy);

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
fn a_discard_answered_before_the_problem_went_into_a_study_keeps_the_study() {
    let mut h = Harness::new();
    let toggle = |h: &mut Harness, x: u16| {
        h.dispatch(Command::Tsumego {
            op: TsumegoCommand::ToggleProblemStone { point: Point { x, y: 2 }, color: Stone::Black },
        })
    };
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    toggle(&mut h, 2);
    // A question open in another window; meanwhile 原题面 changes and goes into 局部研究.
    let asked = asks(h.dispatch(Command::Edit { op: EditCommand::NewBoard { confirmed: None } }));
    toggle(&mut h, 3);
    let to_study = TsumegoCommand::SwitchMode { mode: TsumegoMode::LocalStudy, discard: None };
    assert_eq!(study_op(&mut h, to_study), CommandResult::Done);
    let again = asks(h.dispatch(exit_discarding(asked)));
    assert_ne!(again, asked);
    let v = h.wb.view(false);
    let session = v.tsumego.unwrap();
    assert!(session.study.is_some(), "the stale answer keeps the study");
    assert_eq!(session.problem_stone_count, 2, "and the newer problem");
    // The answer about the problem as it is now goes on; 返回原谱 from the study asks nothing.
    assert_eq!(h.dispatch(exit_discarding(again)), CommandResult::Done);
    assert!(!h.wb.tsumego_active());
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    toggle(&mut h, 2);
    study_op(&mut h, TsumegoCommand::SwitchMode { mode: TsumegoMode::LocalStudy, discard: None });
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
}

#[test]
fn a_study_back_from_a_discarded_picture_keeps_its_board_for_the_next_picture() {
    let mut h = Harness::new();
    h.open_sgf("(;GM[1]SZ[9]KM[7.5])");
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    let to_study = |discard| Command::Tsumego {
        op: TsumegoCommand::SwitchMode { mode: TsumegoMode::LocalStudy, discard },
    };
    assert_eq!(h.dispatch(to_study(None)), CommandResult::Done);
    // A tall picture takes a 12×12 board; it is discarded for the study again.
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 1;
    let picture = CapturedProblem { direction: 1, width: 4, height: 12, stones: tall };
    assert_eq!(capture_discarding(&mut h, picture), CommandResult::Done);
    assert_eq!(h.wb.document().record.size, BoardSize { width: 12, height: 12 });
    let tag = asks(h.dispatch(to_study(None)));
    assert_eq!(h.dispatch(to_study(Some(tag))), CommandResult::Done);
    let nine = BoardSize { width: 9, height: 9 };
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    // The next picture goes by the study's board: its lower right corner is 9×9's.
    let corner = CapturedProblem { direction: 4, width: 2, height: 2, stones: vec![0, 0, 0, 1] };
    assert_eq!(capture_discarding(&mut h, corner), CommandResult::Done);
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
        let to = |mode| TsumegoCommand::SwitchMode { mode, discard: None };
        assert_eq!(study_op(&mut h, to(TsumegoMode::Frame)), CommandResult::Done);
        assert!(matches!(
            study_op(&mut h, TsumegoCommand::StartAnalysis),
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
        assert_eq!(study_op(&mut h, to(TsumegoMode::LocalStudy)), CommandResult::Done);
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
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::EditingLocal }
    ));
    let mut tall = vec![0u8; 4 * 12];
    tall[0] = 1;
    assert_eq!(
        capture_discarding(&mut h, CapturedProblem { direction: 1, width: 4, height: 12, stones: tall.clone() }),
        CommandResult::Done
    );
    let to_study = |discard| Command::Tsumego {
        op: TsumegoCommand::SwitchMode { mode: TsumegoMode::LocalStudy, discard },
    };
    // The picture is dropped for a study of the record's position, on the record's board.
    let tag = asks(h.dispatch(to_study(None)));
    assert_eq!(h.dispatch(to_study(Some(tag))), CommandResult::Done);
    let nine = BoardSize { width: 9, height: 9 };
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    // A second picture, dropped too, back to the kept study: still the record's board.
    let picture = CapturedProblem { direction: 1, width: 4, height: 12, stones: tall };
    assert_eq!(capture_discarding(&mut h, picture), CommandResult::Done);
    let tag = asks(h.dispatch(to_study(None)));
    assert_eq!(h.dispatch(to_study(Some(tag))), CommandResult::Done);
    assert_eq!(h.wb.view(false).tsumego.unwrap().board_size, nine);
    let corner = CapturedProblem { direction: 4, width: 2, height: 2, stones: vec![0, 0, 0, 1] };
    assert_eq!(capture_discarding(&mut h, corner), CommandResult::Done);
    assert_eq!(h.wb.document().record.size, nine);
    assert_eq!(h.wb.document().record.position(ROOT).at(Point { x: 8, y: 8 }), Some(Stone::Black));
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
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
    let corner = CapturedProblem { direction: 1, width: 3, height: 3, stones: vec![2, 2, 0, 0, 0, 0, 0, 0, 0] };
    assert_eq!(capture_discarding(&mut h, corner), CommandResult::Done);
    let to_study = TsumegoCommand::SwitchMode { mode: TsumegoMode::LocalStudy, discard: None };
    assert_eq!(study_op(&mut h, to_study), CommandResult::Done);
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
fn saving_the_framed_record_leaves_the_original_problem_unsaved() {
    let mut h = Harness::new();
    assert!(matches!(
        h.dispatch(Command::Tsumego { op: TsumegoCommand::Enter }),
        CommandResult::TsumegoEntered { .. }
    ));
    let stone = |x, color| TsumegoCommand::ToggleProblemStone { point: Point { x, y: 2 }, color };
    study_op(&mut h, stone(2, Stone::Black));
    study_op(&mut h, stone(3, Stone::White));
    study_op(&mut h, TsumegoCommand::SetProblemToPlay { color: Stone::White });
    assert!(matches!(
        study_op(&mut h, TsumegoCommand::StartAnalysis),
        CommandResult::TsumegoFrameApplied { .. }
    ));
    let path = h.dir.path().join("framed.sgf");
    let save = |h: &mut Harness| {
        let job = h.wb.begin_save(&path.to_string_lossy(), "test");
        assert!(h.wb.complete_save(job.ticket, Ok(())));
    };
    // The framed record (wall included) is saved: 原题面 is not, and leaving still asks.
    save(&mut h);
    assert!(h.wb.view(false).tsumego.unwrap().problem_dirty);
    asks(study_op(&mut h, TsumegoCommand::Exit { discard: None }));
    // Saved in 编题态, the record is 原题面 itself: leaving asks nothing.
    assert_eq!(study_op(&mut h, TsumegoCommand::SwitchToEditing), CommandResult::Done);
    save(&mut h);
    assert!(!h.wb.view(false).tsumego.unwrap().problem_dirty);
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::EditingLocal }
    ));
    assert!(matches!(
        study_op(&mut h, TsumegoCommand::StartAnalysis),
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
        CommandResult::TsumegoEntered { outcome: TsumegoEnterOutcome::EditingLocal }
    ));
    assert!(matches!(
        study_op(h, TsumegoCommand::StartAnalysis),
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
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
    assert_eq!(study_op(&mut h, TsumegoCommand::Exit { discard: None }), CommandResult::Done);
    assert!(!h.wb.record_text("test").contains("LZ2["), "{}", h.wb.record_text("test"));
    h.wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    assert!(h.wb.view(false).secondary.and_then(|s| s.analysis).is_none());
}

fn target(h: &mut Harness) -> TsumegoTargetView {
    h.wb.view(false).tsumego.unwrap().target.unwrap()
}

fn pick(h: &mut Harness, picking: TsumegoPick, point: Point) {
    let version = target(h).version;
    h.wb.tsumego(TsumegoCommand::PickTarget { picking: Some(picking), version }).unwrap();
    let version = target(h).version;
    h.wb.tsumego(TsumegoCommand::SelectTarget { point, version }).unwrap();
}

fn verify_corner(h: &mut Harness) -> TsumegoCommand {
    pick(h, TsumegoPick::Replace, Point { x: 0, y: 0 });
    let v = start_proof(h);
    let job = h.wb.take_proof_job().expect("supported setup");
    h.wb.finish_proof(job.run(|_, _| {}));
    let proof = target(h).proof.unwrap();
    assert_eq!(proof.first, Some(Point { x: 0, y: 1 }));
    TsumegoCommand::TryProof { version: v.version, task: proof.task }
}

#[test]
fn reading_without_target_previews_and_tries_only_one_move() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]KM[3.5]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    assert!(h.wb.navigate(Navigation::Last));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    let read = |h: &mut Harness| h.wb.view(false).tsumego.unwrap().reading.unwrap();
    let initial = read(&mut h);
    h.wb.tsumego(TsumegoCommand::ReadPosition { version: initial.version.clone(), confirmed: false }).unwrap();
    let cmds = h.serve_gtp(fg);
    let queries: Vec<_> = cmds.iter().filter(|c| c.starts_with("kata-analyze")).collect();
    assert_eq!(queries.len(), 1, "{cmds:?} {initial:?}");
    assert!(queries[0].contains("allow B") && queries[0].contains("allow W"));
    h.feed(fg, "info move B18 visits 50 order 0 pv B18 info move D17 visits 30 order 1 pv D17 D18 rootInfo visits 90");
    let live = read(&mut h);
    let point = Point { x: 3, y: 2 };
    assert_eq!(live.candidates[0].point, point);
    assert_eq!(live.candidates[0].pv.len(), 2);
    h.wb.tsumego(TsumegoCommand::SelectReading { version: live.version, point }).unwrap();
    assert_eq!(h.wb.view(false).tsumego.unwrap().phase, TsumegoPhase::Editing);
    let chosen = read(&mut h);
    h.wb.tsumego(TsumegoCommand::TryReading { version: chosen.version, point }).unwrap();
    h.serve_gtp(fg);
    assert_eq!(h.wb.view(false).tsumego.unwrap().phase, TsumegoPhase::Analyzing);
    assert!(read(&mut h).candidates.is_empty());
}

fn reading(h: &mut Harness) -> lizzie_core::api::ReadingView {
    h.wb.view(false).tsumego.unwrap().reading.unwrap()
}

fn begin_reading(h: &mut Harness, fg: InstanceId) -> Vec<String> {
    let version = reading(h).version;
    h.wb.tsumego(TsumegoCommand::ReadPosition { version, confirmed: false }).unwrap();
    h.serve_gtp(fg)
}

fn reading_fixture(sgf: &str) -> (Harness, InstanceId) {
    let mut h = Harness::new();
    std::fs::write(h.dir.path().join("gtp.cfg"), "reportAnalysisWinratesAs = SIDETOMOVE\n").unwrap();
    let fg = h.start_primary();
    h.open_sgf(sgf);
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    (h, fg)
}

#[test]
fn reading_switch_retires_the_child_but_leaves_local_proof_running() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[aa][gg]AW[ba]PL[W])");
    begin_reading(&mut h, fg);
    h.feed(fg, "info move C17 visits 900 order 0 pv C17 D18 info move B17 visits 100 order 1 pv B17 rootInfo visits 1000");
    h.serve_gtp(fg);
    let version = reading(&mut h).version;
    h.wb.tsumego(TsumegoCommand::SelectReading { version, point: Point { x: 2, y: 2 } }).unwrap();
    let version = reading(&mut h).version;
    h.wb.tsumego(TsumegoCommand::DeepRead { version, confirmed: false, visits: 20_000, after_first: true }).unwrap();
    h.serve_gtp(fg);
    h.feed(fg, &info_line("D18", 90, 0.45, 0.0));
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
    let proof = start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    let old = reading(&mut h);
    let stale = TsumegoCommand::SelectReply { version: old.version.clone(), point: old.replies[0].point };
    let point = Point { x: 1, y: 2 };
    h.wb.tsumego(TsumegoCommand::SelectReading { version: old.version, point }).unwrap();
    h.feed(fg, &info_line("A18", 20_001, 0.45, 0.0));
    h.serve_gtp(fg);
    assert_eq!(h.wb.tsumego(stale).unwrap(), CommandResult::Unchanged);
    let v = reading(&mut h);
    assert!(v.replies.is_empty() && v.reply.is_none());
    assert_eq!(v.selected.unwrap().point, point);
    assert_eq!(target(&mut h).proof, proof.proof);
    h.wb.finish_proof(job.run(|_, _| {}));
    assert_eq!(target(&mut h).proof.unwrap().first, Some(Point { x: 0, y: 1 }));
}

#[test]
fn reading_replies_follow_only_the_played_prefix() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb][gg]PL[B])");
    let query = begin_reading(&mut h, fg);
    h.feed(fg, "info move C18 visits 900 order 0 pv C18 D19 info move B19 visits 100 order 1 pv B19 rootInfo visits 1000");
    h.serve_gtp(fg);
    let first = Point { x: 2, y: 1 };
    let reply = Point { x: 2, y: 2 };
    let version = reading(&mut h).version;
    h.wb.tsumego(TsumegoCommand::SelectReading { version, point: first }).unwrap();
    let version = reading(&mut h).version;
    h.wb.tsumego(TsumegoCommand::ReadReplies { version, confirmed: false }).unwrap();
    let child = h.serve_gtp(fg);
    let bounds = |commands: &[String]| commands.iter().find_map(|c| c.split_once("allow B").map(|s| s.1.to_owned())).unwrap();
    assert_eq!(bounds(&query), bounds(&child));
    h.feed(fg, "info move C18 visits 800 order 0 pv C18 info move C17 visits 200 order 1 pv C17 B17 D18 A18 D19 A19 D17 rootInfo visits 1001");
    h.serve_gtp(fg);
    let v = reading(&mut h);
    assert_eq!(v.replies.iter().map(|m| m.point).collect::<Vec<_>>(), [reply]);
    h.wb.tsumego(TsumegoCommand::SelectReply { version: v.version, point: reply }).unwrap();
    let v = reading(&mut h);
    let preview = v.selected.unwrap().pv;
    assert_eq!(&preview[..2], &[first, reply]);
    assert_eq!(preview.len(), 7, "{preview:?} {:?}", v.reply);
    assert!(h.serve_gtp(fg).is_empty());
    assert_eq!(h.wb.tsumego(TsumegoCommand::ReadReplies {
        version: v.version.clone(), confirmed: false,
    }).unwrap(), CommandResult::Unchanged);
    assert!(h.serve_gtp(fg).is_empty());
    h.wb.tsumego(TsumegoCommand::TryReading { version: v.version, point: first }).unwrap();
    h.serve_gtp(fg);
    let v = reading(&mut h);
    assert_eq!(v.selected.unwrap().point, reply);
    assert!(!v.after_first);
    h.wb.tsumego(TsumegoCommand::TryReading { version: v.version, point: reply }).unwrap();
    h.serve_gtp(fg);
    assert!(reading(&mut h).candidates.is_empty());
    assert_eq!(bounds(&query), bounds(&begin_reading(&mut h, fg)));
}

#[test]
fn reading_ranks_the_entire_report_only_at_the_problem_root() {
    use lizzie_core::api::ReadingRanking;
    for (own, other) in [("B", "W"), ("W", "B")] {
        let (mut h, fg) = reading_fixture(&format!("(;SZ[19]RU[japanese]A{own}[bb][db]A{other}[dd]PL[{own}])"));
        begin_reading(&mut h, fg);
        let report = |missing: bool| {
            let mut text = String::new();
            for (order, m) in ["A19", "C19", "D17", "C18"].into_iter().enumerate() {
                let mut map = vec!["0"; 361];
                // Connecting to D18 wins only when the newly joined stone is counted.
                map[20] = if order == 0 { "0.2" } else { "0" };
                map[22] = "0.9";
                if missing && order == 2 { map.pop(); }
                text.push_str(&format!("info move {m} visits 10 order {order} pv {m} movesOwnership {} ", map.join(" ")));
            }
            text + "rootInfo visits 100"
        };
        h.feed(fg, &report(false));
        let ordinary = reading(&mut h);
        assert_eq!(ordinary.candidates[0].rank, 0);
        pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 1 });
        let ranked = reading(&mut h);
        assert_eq!(ranked.ranking, ReadingRanking::Target, "{ranked:?}");
        assert_eq!(ranked.candidates.iter().map(|m| m.rank).collect::<Vec<_>>(), [3, 0, 1]);
        pick(&mut h, TsumegoPick::Add, Point { x: 3, y: 1 });
        assert_eq!(reading(&mut h).ranking, ReadingRanking::Multiple);
        pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 1 });
        assert!(h.serve_gtp(fg).is_empty());
        h.feed(fg, &report(true).replace("visits 100", "visits 110"));
        assert_eq!(reading(&mut h).ranking, ReadingRanking::Missing);
        let v = reading(&mut h);
        assert_eq!(v.candidates[0].rank, 0);
        h.wb.tsumego(TsumegoCommand::TryReading { version: v.version, point: v.candidates[1].point }).unwrap();
        h.serve_gtp(fg);
        begin_reading(&mut h, fg);
        h.feed(fg, &report(false));
        let trial = reading(&mut h);
        assert_eq!(trial.ranking, ReadingRanking::Ordinary);
        assert_eq!(trial.candidates[0].rank, 0);
    }
}

#[test]
fn reading_stops_at_its_own_prefix_and_ignores_late_results() {
    use lizzie_core::api::{ReadingEnd, ReadingStatus};
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb][dd]PL[W])");
    begin_reading(&mut h, fg);
    h.feed(fg, "info move Q2 visits 50 order 0 pv Q2 C19 info move B19 visits 8 order 1 isSymmetryOf C19 pv B19 info move pass visits 1 order 2 pv pass info move A19 visits 9 order 3 pv A19 pass info move A19 visits 5 order 4 pv A19 D19 info move C19 visits 9 order 5 pv C19 T1 info move D19 visits 9 order 6 pv D19 B18 rootInfo visits 200");
    let v = reading(&mut h);
    assert!(v.pass);
    assert_eq!(v.candidates.iter().map(|m| (m.rank,m.end)).collect::<Vec<_>>(), [(3,ReadingEnd::Pass),(5,ReadingEnd::Outside),(6,ReadingEnd::Illegal)]);
    assert!(v.candidates.iter().all(|m| m.pv == [m.point]));
    h.wb.tsumego(TsumegoCommand::StopReading { version: v.version }).unwrap();
    h.feed(fg, &info_line("E19", 2000, 0.5, 0.));
    h.serve_gtp(fg);
    assert_eq!(reading(&mut h).status, ReadingStatus::Stopped);
    assert_eq!(reading(&mut h).visits, 200);
    assert!(h.wb.view(false).analysis.is_none());
    h.reject_next_kata_analysis = true;
    begin_reading(&mut h, fg);
    assert_eq!(reading(&mut h).status, ReadingStatus::Failed);
}

#[test]
fn reading_requires_a_replayable_nonempty_position() {
    for sgf in ["(;SZ[19]RU[japanese])", "(;SZ[19]RU[japanese]AB[bb];W[bc];AB[aa])"] {
        let mut h = Harness::new();
        let fg = h.start_primary();
        h.open_sgf(sgf);
        h.wb.navigate(Navigation::Last);
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        h.serve_gtp(fg);
        assert!(!begin_reading(&mut h, fg).iter().any(|c| c.starts_with("kata-analyze")));
    }
}

fn import_fixture(remote: bool) -> (Harness, InstanceId) {
    let mut h = Harness::new();
    if remote {
        let profiles = ["::1", "two.example"].map(|host| EngineProfile {
            id: host.into(), name: "Same".into(), command: "katago gtp".into(),
            ssh: Some(lizzie_core::engine::ssh::SshSettings {
                host: host.into(), user: "private-account".into(), use_key: true, key_path: "private-key".into(), ..Default::default()
            }), ..Default::default()
        });
        h.wb.save_engine_settings(profiles.to_vec(), EngineStartup::Default).unwrap();
    } else {
        h.world.1.store(true, std::sync::atomic::Ordering::Relaxed);
        std::fs::write(h.dir.path().join("gtp.cfg"), "reportAnalysisWinratesAs = SIDETOMOVE\n").unwrap();
    }
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[kk]C[PRIVATE])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    (h, fg)
}

fn change_grant(h: &mut Harness, remote: bool, enabled: bool) {
    let version = h.wb.view(false).import_reading.version;
    assert_eq!(h.wb.tsumego(TsumegoCommand::SetImportReading { version, remote, enabled }).unwrap(), CommandResult::Done);
}

fn import_picture(h: &mut Harness, skip: bool) {
    let version = h.wb.view(false).import_reading.version;
    let enter = |discard| TsumegoCommand::ImportProblem {
        problem: CapturedProblem { direction: 1, width: 3, height: 2, stones: vec![1,2,0,0,1,0] },
        discard, skip, version: version.clone(),
    };
    let result = match h.wb.tsumego(enter(None)).unwrap() {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem, .. } => h.wb.tsumego(enter(Some(problem))).unwrap(),
        other => other,
    };
    assert_eq!(result, CommandResult::Done);
    assert_eq!(h.wb.tsumego(enter(None)).unwrap(), CommandResult::Unchanged);
}

#[test]
fn import_reading_separates_routes_and_consumes_each_picture_once() {
    for remote in [false, true] {
        for local_on in [false, true] {
            for remote_on in [false, true] {
                if !remote && remote_on { continue; }
                let (mut h, fg) = import_fixture(remote);
                if !local_on { change_grant(&mut h, false, false); }
                if remote_on && remote { change_grant(&mut h, true, true); }
                let allowed = if remote { remote_on } else { local_on };
                let view = h.wb.view(false).import_reading;
                assert_eq!(view.automatic, allowed, "{view:?}");
                import_picture(&mut h, false);
                let commands = h.serve_gtp(fg);
                assert_eq!((view.local, view.remote), (local_on, remote_on));
                println!("remote={remote}, local_on={}, remote_on={}: {commands:?}", view.local, view.remote);
                assert_eq!(commands.iter().filter(|s| s.starts_with("kata-analyze")).count(), usize::from(allowed));
                assert!(!commands.join(" ").to_lowercase().contains("private"));
                if !allowed { assert!(!commands.iter().any(|s| s.starts_with("play ") || s.contains("set_position"))); }
            }
        }
    }
}

#[test]
fn import_reading_closing_with_a_borrow_pending_never_sends_the_picture() {
    let (mut h, fg) = import_fixture(true);
    change_grant(&mut h, true, true);
    import_picture(&mut h, false);
    h.wb.close_import_reading();
    let sent = h.serve_gtp(fg);
    println!("closing: {sent:?}");
    assert!(!sent.iter().any(|c| c.contains("set_position") || c.starts_with("play ") || c.starts_with("kata-analyze")));
    let v = h.wb.view(false).import_reading;
    assert!(!v.automatic && !v.remote);
    let command = TsumegoCommand::SetImportReading { version: v.version, remote: true, enabled: true };
    assert_eq!(h.wb.tsumego(command).unwrap(), CommandResult::Unchanged);
}

#[test]
fn import_reading_remote_corrections_need_a_new_request() {
    let (mut h, fg) = import_fixture(true);
    change_grant(&mut h, true, true);
    import_picture(&mut h, false);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("C19", 1100, 0.45, 0.0));
    h.serve_gtp(fg);
    h.wb.tsumego(TsumegoCommand::SetProblemToPlay { color: Stone::White }).unwrap();
    h.wb.engine_tick(Instant::now() + Duration::from_secs(1));
    assert!(h.wb.view(false).import_reading.changed);
    assert!(reading(&mut h).candidates.is_empty());
    assert!(!h.serve_gtp(fg).iter().any(|c| c.starts_with("kata-analyze")));
}

#[test]
fn import_reading_new_connection_needs_fresh_permission() {
    let (mut h, old) = import_fixture(true);
    let secondary = h.enable_double_engine();
    change_grant(&mut h, true, true);
    let stale = h.wb.view(false).import_reading.version;
    assert!(h.wb.restart_engine().unwrap());
    h.serve_gtp(old);
    let fg = *h.world.launched().last().unwrap();
    assert_ne!(old, fg);
    h.serve_gtp(fg);
    assert!(!h.wb.view(false).import_reading.remote);
    let enable = TsumegoCommand::SetImportReading { version: stale, remote: true, enabled: true };
    assert_eq!(h.wb.tsumego(enable).unwrap(), CommandResult::Unchanged);
    h.serve_gtp(secondary);
    import_picture(&mut h, false);
    for id in [old, fg, secondary] {
        let sent = h.serve_gtp(id);
        println!("after reconnect {id}: {sent:?}");
        assert!(!sent.iter().any(|s| s.contains("set_position") || s.starts_with("play ") || s.starts_with("kata-analyze")));
    }
}

#[test]
fn import_reading_skip_and_revoke_have_different_lifetimes() {
    let (mut h, fg) = import_fixture(true);
    change_grant(&mut h, true, true);
    import_picture(&mut h, true);
    let skipped = h.serve_gtp(fg);
    println!("skipped: {skipped:?}");
    assert!(!skipped.iter().any(|s| s.starts_with("play ") || s.contains("set_position") || s.starts_with("kata-analyze")));
    for revoke in [false, true] {
        import_picture(&mut h, false);
        let sent = h.serve_gtp(fg);
        assert!(sent.iter().any(|s| s.starts_with("kata-analyze")), "{sent:?}");
        let view = h.wb.view(false).import_reading;
        assert!(view.can_skip && view.remote);
        if revoke { change_grant(&mut h, true, false); } else {
            h.wb.tsumego(TsumegoCommand::SkipImportReading { version: view.version }).unwrap();
        }
        h.feed(fg, &info_line("C19", 1100, 0.45, 0.0));
        let returned = h.serve_gtp(fg);
        println!("revoke={revoke}: {sent:?} -> {returned:?}");
        assert!(reading(&mut h).candidates.is_empty());
        assert_eq!(h.wb.view(false).import_reading.remote, !revoke);
    }
    change_grant(&mut h, true, true);
    let stale = h.wb.view(false).import_reading.version;
    h.wb.switch_engine(1).unwrap();
    let second = *h.world.launched().last().unwrap();
    h.serve_gtp(second);
    assert_eq!(h.wb.tsumego(TsumegoCommand::SetImportReading { version: stale, remote: true, enabled: true }).unwrap(), CommandResult::Unchanged);
    assert!(!h.wb.view(false).import_reading.remote);
}

#[test]
fn import_reading_trial_return_preserves_only_the_problem_not_the_search() {
    let (mut h, fg) = import_fixture(false);
    import_picture(&mut h, false);
    h.serve_gtp(fg);
    h.feed(fg, &info_line("C19", 1100, 0.45, 0.0));
    h.serve_gtp(fg);
    let view = reading(&mut h);
    h.wb.tsumego(TsumegoCommand::TryReading { version: view.version, point: view.candidates[0].point }).unwrap();
    assert!(!h.wb.tsumego_editing());
    h.wb.tsumego(TsumegoCommand::SwitchToEditing).unwrap();
    assert!(h.wb.tsumego_editing());
    h.wb.engine_tick(Instant::now() + Duration::from_secs(1));
    assert!(!h.serve_gtp(fg).iter().any(|s| s.contains("maxmoves")));
    h.wb.tsumego(TsumegoCommand::SetProblemToPlay { color: Stone::White }).unwrap();
    h.wb.engine_tick(Instant::now() + Duration::from_millis(300));
    assert!(h.serve_gtp(fg).iter().any(|s| s.contains("maxmoves")));
}

#[test]
fn import_reading_uses_trigger_deadline_and_coalesces_local_changes() {
    let (mut h, fg) = import_fixture(false);
    let start = Instant::now();
    import_picture(&mut h, false);
    let after = Instant::now();
    h.serve_gtp(fg);
    h.wb.engine_tick(start + Duration::from_millis(29999));
    assert_eq!(reading(&mut h).status, lizzie_core::api::ReadingStatus::Running);
    h.wb.engine_tick(after + Duration::from_secs(30));
    h.serve_gtp(fg);
    assert_eq!(reading(&mut h).status, lizzie_core::api::ReadingStatus::Stopped);
    let edit = |h: &mut Harness, color| h.wb.tsumego(TsumegoCommand::SetProblemToPlay { color }).unwrap();
    edit(&mut h, Stone::White);
    let now = Instant::now();
    edit(&mut h, Stone::Black);
    h.wb.engine_tick(now + Duration::from_millis(299));
    assert!(!h.serve_gtp(fg).iter().any(|s| s.starts_with("kata-analyze")));
    h.wb.engine_tick(Instant::now() + Duration::from_millis(300));
    let sent = h.serve_gtp(fg);
    assert_eq!(sent.iter().filter(|s| s.starts_with("kata-analyze")).count(), 1, "{sent:?}");
    let version = reading(&mut h).version;
    h.wb.tsumego(TsumegoCommand::StopReading { version }).unwrap();
    h.serve_gtp(fg);
    edit(&mut h, Stone::White);
    h.wb.engine_tick(Instant::now() + Duration::from_secs(1));
    assert!(!h.serve_gtp(fg).iter().any(|s| s.starts_with("kata-analyze")));
}

#[test]
fn import_reading_requires_a_live_choice_and_never_trusts_a_process_name() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[ab])");
    let view = h.wb.view(false).import_reading;
    assert!(view.local && !view.remote && view.destination.is_none() && !view.automatic);
    let set = |enabled| TsumegoCommand::SetImportReading { version: view.version.clone(), remote: false, enabled };
    h.wb.tsumego(set(false)).unwrap();
    assert!(matches!(h.wb.tsumego(set(true)).unwrap(), CommandResult::Unchanged));
    assert!(!h.wb.view(false).import_reading.local);
    let storage = Storage::in_dirs(&h.dir.path().join("config"), &h.dir.path().join("data"));
    let mut reopened = Workbench::new(storage, None, Box::new(World::default()), vec![]);
    assert!(!reopened.view(false).import_reading.local);
    assert!(h.serve_gtp(fg).is_empty());
}

#[test]
fn reading_remote_consent_is_bound_to_one_position_and_engine() {
    let mut h = Harness::new();
    let profiles = ["first.example", "second.example"].map(|host| EngineProfile {
        id: host.into(), name: "Same".into(), command: "katago gtp".into(),
        ssh: Some(lizzie_core::engine::ssh::SshSettings {
            host: host.into(), user: "private-account".into(), use_key: true, key_path: "private-key".into(), ..Default::default()
        }), ..Default::default()
    });
    h.wb.save_engine_settings(profiles.to_vec(), EngineStartup::Default).unwrap();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba]C[PRIVATE])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    let v = reading(&mut h);
    assert_eq!(v.source, "SSH · first.example:22");
    assert!(v.remote);
    assert!(begin_reading(&mut h, fg).is_empty());
    let consent = TsumegoCommand::ReadPosition { version: v.version, confirmed: true };
    h.wb.tsumego(consent.clone()).unwrap();
    let commands = h.serve_gtp(fg);
    assert!(commands.iter().any(|c| c.starts_with("kata-analyze")), "{commands:?}");
    assert!(!commands.join(" ").to_lowercase().contains("private"));
    h.feed(fg, &info_line("C19", 1100, 0.45, 0.0));
    h.serve_gtp(fg);
    assert_eq!(reading(&mut h).visits, 1100);
    h.wb.tsumego(consent.clone()).unwrap();
    assert!(h.serve_gtp(fg).is_empty());
    let v = reading(&mut h);
    let point = v.candidates[0].point;
    h.wb.tsumego(TsumegoCommand::SelectReading { version: v.version, point }).unwrap();
    let version = reading(&mut h).version;
    for op in [
        TsumegoCommand::ReadReplies { version: version.clone(), confirmed: false },
        TsumegoCommand::DeepRead { version: version.clone(), confirmed: false, visits: 5000, after_first: true },
        TsumegoCommand::DeepRead { version: version.clone(), confirmed: true, visits: 6000, after_first: false },
    ] {
        assert_eq!(h.wb.tsumego(op).unwrap(), CommandResult::Unchanged);
        assert!(h.serve_gtp(fg).is_empty());
    }
    let deep = TsumegoCommand::DeepRead { version, confirmed: true, visits: 5000, after_first: true };
    h.wb.tsumego(deep.clone()).unwrap();
    let sent = h.serve_gtp(fg);
    assert_eq!(sent.iter().filter(|c| c.starts_with("kata-analyze")).count(), 1);
    assert!(!sent.join(" ").to_lowercase().contains("private"));
    h.feed(fg, &info_line("C18", 5100, 0.45, 0.0));
    h.serve_gtp(fg);
    assert_eq!(reading(&mut h).budget, 5000);
    h.wb.tsumego(deep).unwrap();
    assert!(h.serve_gtp(fg).is_empty());
    let stale = reading(&mut h).version;
    h.wb.switch_engine(1).unwrap();
    let second = *h.world.launched().last().unwrap();
    h.serve_gtp(second);
    assert!(reading(&mut h).candidates.is_empty());
    h.wb.tsumego(TsumegoCommand::ReadPosition { version: stale, confirmed: true }).unwrap();
    assert!(h.serve_gtp(second).is_empty());
}

#[test]
fn reading_capture_and_recapture_risk_are_not_interchangeable() {
    for (position, capture, expected) in [
        ("AB[ab][ba][cb]AW[bb]", "B17", ReadingRanking::Target),
        ("AB[ab][ba][cb]AW[bb][ac][cc][bd]", "B17", ReadingRanking::Uncertain),
    ] {
        let (mut h, fg) = reading_fixture(&format!("(;SZ[19]RU[japanese]{position}PL[B])"));
        pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 1 });
        begin_reading(&mut h, fg);
        let map = ["0";361].join(" ");
        h.feed(fg, &format!("info move D18 visits 10 order 0 pv D18 movesOwnership {map} info move {capture} visits 7 order 1 pv {capture} movesOwnership {map} rootInfo visits 25"));
        let v = reading(&mut h);
        assert_eq!(v.ranking, expected, "{v:?}");
        assert_eq!(v.candidates[0].rank, u32::from(expected == ReadingRanking::Target));
    }
}

#[test]
fn reading_geometry_survives_a_capture_on_a_rectangular_board() {
    let (mut h, fg) = reading_fixture("(;SZ[13:9]RU[japanese]KM[3.5]AB[ab][ba][cb]AW[bb][ac][cc][bd]PL[B])");
    let cmds = begin_reading(&mut h, fg);
    assert!(cmds.iter().any(|s| s=="rectangular_boardsize 13 9"), "{cmds:?}");
    assert!(cmds.iter().any(|s| s=="komi 3.5"));
    let search = cmds.iter().find(|s| s.starts_with("kata-analyze")).unwrap();
    let (_, both) = search.split_once("allow B ").unwrap();
    let (black, white) = both.split_once(" 7 allow W ").unwrap();
    assert_eq!(black, white.strip_suffix(" 7").unwrap());
    assert!(black.contains("B8") && !black.contains("F8"));
    h.feed(fg, "info move B7 visits 11 order 0 pv B7 D9 D8 B8 D6 C6 D5 A6 rootInfo visits 21");
    let v = reading(&mut h);
    assert_eq!(v.candidates[0].end, ReadingEnd::Seven, "{v:?}");
    assert_eq!(v.candidates[0].pv[3], Point { x: 1, y: 1 });
}

#[test]
fn reading_root_trials_preserve_ko_after_undo() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    h.wb.navigate(Navigation::Last);
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    begin_reading(&mut h, fg);
    h.feed(fg, &info_line("C19", 60, 0.5, 0.));
    let v = reading(&mut h);
    h.wb.tsumego(TsumegoCommand::TryReading { version: v.version, point: v.candidates[0].point }).unwrap();
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(h.wb.edit(EditCommand::Play { point: Point { x: 1, y: 1 }, color: None }).unwrap(), CommandResult::Unchanged);
}

#[test]
fn reading_outside_trial_is_explained_before_request() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb]PL[W])");
    begin_reading(&mut h, fg);
    h.feed(fg, &info_line("C19", 60, 0.5, 0.));
    let v = reading(&mut h);
    h.wb.tsumego(TsumegoCommand::TryReading { version: v.version, point: v.candidates[0].point }).unwrap();
    h.serve_gtp(fg);
    h.wb.edit(EditCommand::Play { point: Point { x: 18, y: 18 }, color: None }).unwrap();
    assert_eq!(reading(&mut h).status, ReadingStatus::Outside);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(reading(&mut h).status, ReadingStatus::Idle);
}

#[test]
fn reading_merges_leading_setup_nodes() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese];AB[bb]PL[W];W[bc])");
    h.wb.navigate(Navigation::Last);
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    let commands = begin_reading(&mut h, fg);
    assert!(commands.iter().any(|s| s == "set_position B B18"));
    assert!(commands.iter().any(|s| s == "play W B17"));
    assert!(commands.iter().any(|s| s.starts_with("kata-analyze B")));
}

#[test]
fn reading_rejects_non_rule_fields() {
    let extra = KATA_RULES.replace('{', r#"{"comment":"not-for-search","#);
    let (mut h, fg) = reading_fixture(&format!("(;SZ[19]RU[{extra}]AB[bb])"));
    let cmds = begin_reading(&mut h, fg);
    assert!(!cmds.iter().any(|s| s.starts_with("kata-analyze") || s.contains("not-for-search")), "{cmds:?}");
}

#[test]
fn reading_does_not_use_a_different_providers_address() {
    use lizzie_core::engine::cloud::{CloudLaunch, CloudProvider};
    let mut h = Harness::new();
    h.wb.save_engine_settings(vec![EngineProfile {
        id:"cloud".into(), name:"cloud".into(), command:"remote-compute://zhizi".into(),
        cloud:Some(CloudLaunch { provider:CloudProvider::Zhizi, url:"wss://other.example/".into(), identifier:"test".into(), args:String::new() }), ..Default::default()
    }], EngineStartup::Default).unwrap();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    let v = reading(&mut h);
    assert!(!v.source.contains("other.example"));
    assert_eq!(v.status, ReadingStatus::Unsupported);
}

#[test]
fn reading_board_overflow_is_not_a_short_line() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb])");
    begin_reading(&mut h, fg);
    h.feed(fg,"info move A19 visits 20 order 0 pv A19 Q20 B19 rootInfo visits 21");
    let v = reading(&mut h);
    assert_eq!(v.candidates[0].end, ReadingEnd::Outside);
    assert_eq!(v.candidates[0].pv, [Point {x:0,y:0}]);
}

#[test]
fn reading_partial_stream_does_not_complete() {
    let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb])");
    begin_reading(&mut h, fg);
    h.feed(fg,&info_line("A19",21,0.5,0.));
    h.feed(fg,"");
    h.serve_gtp(fg);
    assert_eq!(reading(&mut h).status, ReadingStatus::Failed);
    assert_eq!(reading(&mut h).visits, 21);
}

#[test]
fn reading_restart_and_shutdown_drain_the_previous_instance() {
    for restart in [true, false] {
        let (mut h, fg) = reading_fixture("(;SZ[19]RU[japanese]AB[bb])");
        begin_reading(&mut h, fg);
        if restart {
            assert!(h.wb.restart_engine().unwrap());
        } else {
            assert!(h.wb.shutdown_engines(lizzie_core::api::EngineScope::Current));
        }
        assert!(h.serve_gtp(fg).iter().any(|c| c == "stop"));
    }
}

#[test]
fn reading_works_on_an_engine_started_with_other_rules_while_editing() {
    let (mut h, _) = reading_fixture("(;SZ[19]RU[japanese]AB[bb])");
    let v = reading(&mut h);
    assert_eq!((v.status, v.source.as_str(), v.remote), (ReadingStatus::Idle, "KataPrimary", false));
    assert!(h.wb.restart_engine().unwrap());
    let fg = *h.world.launched().last().unwrap();
    h.world.set_rules(fg, KATA_RULES.replace("\"suicide\":false", "\"suicide\":true"));
    let sent = h.serve_gtp(fg);
    assert!(sent.iter().any(|c| c.starts_with("kata-set-rules")), "{sent:?}");
    // Editing sends the engine no position and no search of one.
    assert!(!sent.iter().any(|c| c.starts_with("set_position") || c.starts_with("play ") || c.contains("allow")), "{sent:?}");
    assert_eq!(reading(&mut h).status, ReadingStatus::Idle);
    assert!(begin_reading(&mut h, fg).iter().any(|c| c.starts_with("kata-analyze")));
}

#[test]
fn reading_control_is_reserved() {
    let (mut h, _) = reading_fixture("(;SZ[19]RU[japanese]AB[bb])");
    for cmd in ["lizzie-reading-capability", "lizzie-reading-analyze B A1,B1", "LIZZIE-READING-ANALYZE B B2"] {
        assert!(h.wb.send_gtp(cmd).unwrap().is_some());
    }
    assert!(h.wb.send_gtp("name").unwrap().is_none());
}

fn request_reference(h: &mut Harness, version: &str) -> CommandResult {
    h.dispatch(Command::Tsumego { op: TsumegoCommand::RequestReference { version: version.into() } })
}

fn try_reference(h: &mut Harness, version: &str, engine: &str, point: Point) -> CommandResult {
    h.dispatch(Command::Tsumego { op: TsumegoCommand::TryReference { version: version.into(), engine: engine.into(), point } })
}

#[test]
fn reference_and_proof_disagree_without_changing_the_default_trial() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[B]C[original])");
    if !h.wb.view(false).engine.paused {
        assert!(h.wb.toggle_analysis().unwrap());
    }
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.wb.tsumego(TsumegoCommand::SetFrameSettings {
        settings: TsumegoFrameSettings { to_play: TsumegoToPlay::White, ..frame_settings(1, false) },
    }).unwrap();
    verify_corner(&mut h);
    let proof_target = target(&mut h);
    let before = h.wb.view(false);
    assert!(before.analysis.is_none());
    assert_eq!(request_reference(&mut h, &proof_target.version), CommandResult::Done);
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd.starts_with("kata-analyze W ")));
    let outside = "info move T19 visits 900 winrate 0.7 order 0 pv T19 B18";
    h.feed(fg, outside);
    assert!(h.wb.view(false).analysis.unwrap().candidates.is_empty());
    let alternative = Point { x: 1, y: 1 };
    h.feed(fg, &format!("{outside} info move B18 visits 70 winrate 0.4 order 1 pv B18"));
    let now = h.wb.view(false);
    assert_eq!(now.position, before.position);
    assert_eq!(now.tsumego.unwrap().phase, TsumegoPhase::Editing);
    assert_eq!(target(&mut h), proof_target);
    let analysis = now.analysis.unwrap();
    assert_eq!(analysis.candidates.iter().map(|c| (c.point, c.visits, c.order)).collect::<Vec<_>>(), [(Some(alternative), 70, 0)]);
    assert_eq!(analysis.candidates[0].pv, [Some(alternative)]);
    assert_eq!(analysis.visits, 970);
    assert_eq!(request_reference(&mut h, &proof_target.version), CommandResult::Done);
    assert!(h.wb.view(false).engine.analysing);
    assert_eq!(h.world.launched(), [fg]);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Done);
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).at(Point { x: 0, y: 1 }), Some(Stone::White));
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).at(alternative), None);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Captured);
    assert_eq!(h.wb.tsumego(TsumegoCommand::Exit { discard: None }).unwrap(), CommandResult::Done);
    assert!(h.wb.view(false).engine.paused);
    assert_eq!(h.wb.cursor(), ROOT);
}

#[test]
fn reference_trials_require_the_current_candidate_and_belong_only_to_the_trial_tree() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W]C[original])");
    let original = h.wb.record_text("test");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    verify_corner(&mut h);
    let setup = h.wb.tsumego_problem_sgf("test").unwrap();
    let stale = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &stale), CommandResult::Done);
    h.serve_gtp(fg);
    let alternative = Point { x: 1, y: 1 };
    let line = info_line("B18", 80, 0.4, -2.0);
    h.feed(fg, &line);
    let engine = h.wb.view(false).analysis.unwrap().engine;
    pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 0 });
    let current = target(&mut h).version;
    h.feed(fg, &line);
    assert!(h.wb.view(false).analysis.is_none());
    assert_eq!(request_reference(&mut h, &stale), CommandResult::Unchanged);
    assert_eq!(try_reference(&mut h, &stale, &engine, alternative), CommandResult::Unchanged);
    assert_eq!(request_reference(&mut h, &current), CommandResult::Done);
    h.serve_gtp(fg);
    let waiting = CommandResult::Refused { message_key: "product.tsumegoWaiting".into() };
    assert_eq!(try_reference(&mut h, &current, &engine, alternative), waiting);
    h.feed(fg, &line);
    assert_eq!(try_reference(&mut h, &current, "other-engine", alternative), CommandResult::Unchanged);
    assert_eq!(try_reference(&mut h, &current, &engine, Point { x: 0, y: 1 }), waiting);
    assert_eq!(try_reference(&mut h, &current, &engine, alternative), CommandResult::Done);
    let view = h.wb.view(false);
    assert_eq!(view.position.stones[BoardSize::STANDARD.index(alternative)], Some(Stone::White));
    let session = view.tsumego.unwrap();
    assert_eq!(session.phase, TsumegoPhase::Analyzing);
    assert!(session.applied.is_none());
    assert_eq!(h.wb.tsumego_problem_sgf("test").unwrap(), setup);
    h.feed(fg, &line);
    assert!(h.wb.view(false).analysis.is_none());
    assert_eq!(try_reference(&mut h, &current, &engine, alternative), CommandResult::Unchanged);
    assert_eq!(h.wb.tsumego(TsumegoCommand::Exit { discard: None }).unwrap(), CommandResult::Done);
    assert_eq!(h.wb.record_text("test"), original);
}

#[test]
fn reference_refuses_unavailable_or_rejected_engines_without_affecting_proof() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    verify_corner(&mut h);
    let before = target(&mut h);
    let offline = CommandResult::Refused { message_key: "product.tsumegoOffline".into() };
    assert_eq!(request_reference(&mut h, &before.version), offline);
    assert!(h.world.launched().is_empty());
    let fg = h.start_primary();
    h.reject_next_kata_analysis = true;
    assert_eq!(request_reference(&mut h, &before.version), CommandResult::Done);
    let commands = h.serve_gtp(fg);
    assert_eq!(commands.iter().filter(|c| c.starts_with("kata-analyze ")).count(), 1, "{commands:?}");
    assert!(h.wb.view(false).tsumego.unwrap().reference_error);
    let error = CommandResult::Refused { message_key: "product.tsumegoError".into() };
    assert_eq!(request_reference(&mut h, &before.version), error);
    let engine = h.wb.view(false).engine.foreground.unwrap().name;
    assert_eq!(try_reference(&mut h, &before.version, &engine, Point { x: 1, y: 1 }), error);
    assert_eq!(target(&mut h), before);
    assert_eq!(h.world.launched(), [fg]);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Done);
}

#[test]
fn toggling_analysis_in_editing_only_pauses_an_active_reference() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[aa]AW[ba]PL[W])");
    if !h.wb.view(false).engine.paused {
        h.wb.toggle_analysis().unwrap();
    }
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.serve_gtp(fg);
    verify_corner(&mut h);
    let proof = target(&mut h);
    let before = h.wb.view(false).position;
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Unchanged);
    assert!(h.serve_gtp(fg).is_empty());
    assert_eq!(request_reference(&mut h, &proof.version), CommandResult::Done);
    h.serve_gtp(fg);
    assert!(h.wb.view(false).engine.analysing);
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
    h.feed(fg, &info_line("B18", 80, 0.4, -2.0));
    assert!(h.wb.view(false).analysis.is_none());
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd == "stop"));
    assert!(!h.wb.view(false).engine.analysing);
    assert_eq!(h.wb.view(false).position, before);
    assert_eq!(target(&mut h), proof);
    assert_eq!(request_reference(&mut h, &proof.version), CommandResult::Done);
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd.starts_with("kata-analyze ")));
    assert_eq!(h.world.launched(), [fg]);
    h.wb.tsumego(TsumegoCommand::Exit { discard: None }).unwrap();
    assert!(h.wb.view(false).engine.paused);
}

#[test]
fn reference_frame_root_keeps_original_ko() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    assert!(h.wb.navigate(Navigation::Last));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 2 });
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    h.serve_gtp(fg);
    let version = target(&mut h).version;
    h.feed(fg, &info_line("B18", 800, 0.7, 3.0));
    let a = h.wb.view(false).analysis.unwrap();
    assert!(a.candidates.is_empty());
    assert_ne!(try_reference(&mut h, &version, &a.engine, Point { x: 1, y: 1 }), CommandResult::Done);
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Unchanged);
}

#[test]
fn reference_frame_preserves_estimate() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[qc]AW[rc])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, TsumegoPick::Replace, Point { x: 16, y: 2 });
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    h.serve_gtp(fg);
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
    h.serve_gtp(fg);
    let version = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &version), CommandResult::Done);
    h.serve_gtp(fg);
    assert!(h.wb.toggle_kata_estimate());
    h.serve_gtp(fg);
    h.feed(fg, &format!("info move S18 visits 30 winrate 0.4 order 0 pv S18 ownership {}", "0.5 ".repeat(361)));
    assert!(h.wb.view(false).kata_estimate.ownership.is_some());
    assert!(h.wb.view(false).engine.paused);
}

#[test]
fn paused_frame_reference_drops_late_results_on_same_node_target_change() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]AB[qc]AW[rc])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    h.wb.tsumego(TsumegoCommand::SetFrameSettings { settings: frame_settings(1, true) }).unwrap();
    pick(&mut h, TsumegoPick::Replace, Point { x: 16, y: 2 });
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    h.serve_gtp(fg);
    assert_eq!(h.dispatch(Command::ToggleAnalysis), CommandResult::Done);
    h.serve_gtp(fg);
    let before = h.wb.view(false).position;
    let old = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &old), CommandResult::Done);
    assert!(last_analyze(&h.serve_gtp(fg)).contains(" allow "));
    pick(&mut h, TsumegoPick::Replace, Point { x: 17, y: 2 });
    let new = target(&mut h).version;
    let point = Point { x: 17, y: 1 };
    h.feed(fg, &info_line("S18", 800, 0.7, 3.0)); // Before stop is acknowledged.
    assert!(h.wb.view(false).analysis.is_none());
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Unchanged);
    assert_eq!(h.wb.view(false).position, before);
    assert_eq!(request_reference(&mut h, &new), CommandResult::Done);
    assert!(h.serve_gtp(fg).iter().any(|cmd| cmd.starts_with("kata-analyze ")));
    h.feed(fg, &info_line("S18", 30, 0.4, -1.0));
    let analysis = h.wb.view(false).analysis.unwrap();
    assert_eq!(analysis.candidates[0].point, Some(point));
    assert_eq!(analysis.visits, 30);
    assert_eq!(try_reference(&mut h, &new, &analysis.engine, point), CommandResult::Done);
}

#[test]
fn original_reference_rejects_immediate_ko_until_the_board_is_set_up_again() {
    let mut h = Harness::new();
    let fg = h.start_primary();
    h.open_sgf("(;SZ[19]RU[japanese]AB[ab][ba][cb]AW[bb][ac][cc][bd];B[bc])");
    assert!(h.wb.navigate(Navigation::Last));
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    let anchor = Point { x: 1, y: 2 };
    let recapture = Point { x: 1, y: 1 };
    pick(&mut h, TsumegoPick::Replace, anchor);
    let version = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &version), CommandResult::Done);
    h.serve_gtp(fg);
    let line = info_line("B18", 800, 0.7, 3.0);
    h.feed(fg, &line);
    let a = h.wb.view(false).analysis.unwrap();
    assert!(a.candidates.is_empty());
    assert_eq!(try_reference(&mut h, &version, &a.engine, recapture), CommandResult::Refused { message_key: "product.tsumegoWaiting".into() });
    assert_eq!(h.dispatch(Command::Edit { op: EditCommand::PlayBestMove }), CommandResult::Unchanged);
    let legal = Point { x: 2, y: 0 };
    h.feed(fg, "info move B18 visits 800 winrate 0.7 order 0 pv B18 info move C19 visits 30 winrate 0.4 order 1 pv C19");
    assert_eq!(try_reference(&mut h, &version, &a.engine, legal), CommandResult::Done);
    assert_eq!(h.wb.document().record.position(h.wb.cursor()).at(legal), Some(Stone::White));

    h.wb.tsumego(TsumegoCommand::SwitchToEditing).unwrap();
    for stone in [None, Some(Stone::Black)] {
        assert_eq!(h.wb.tsumego(TsumegoCommand::SetProblemStone { point: anchor, stone }).unwrap(), CommandResult::Done);
    }
    pick(&mut h, TsumegoPick::Replace, anchor);
    let fresh = target(&mut h).version;
    assert_eq!(request_reference(&mut h, &fresh), CommandResult::Done);
    h.serve_gtp(fg);
    h.feed(fg, &line);
    assert_eq!(try_reference(&mut h, &fresh, &a.engine, recapture), CommandResult::Done);
    let position = h.wb.document().record.position(h.wb.cursor());
    assert_eq!(position.at(recapture), Some(Stone::White));
    assert_eq!(position.at(anchor), None);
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
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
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
        h.leela_secondary = true;
        h.open_sgf("(;SZ[19]RU[japanese]AB[aa]AW[ba]PL[W])");
        h.wb.tsumego(TsumegoCommand::Enter).unwrap();
        h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
        let fg = h.start_primary();
        let sec = h.enable_double_engine();
        h.serve_gtp(fg);
        h.serve_gtp(sec);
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
        pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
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
        pick(h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
    start_proof(&mut h);
    let job = h.wb.take_proof_job().unwrap();
    back_discarding(&mut h);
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
    assert_eq!(back_discarding(&mut h), CommandResult::Done);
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
        h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
        pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
        pick(&mut h, TsumegoPick::Add, Point { x: 9, y: 0 });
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
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
    pick(&mut h, TsumegoPick::Add, Point { x: 9, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
        pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 1 });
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
        h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
        pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
    h.wb.tsumego(TsumegoCommand::Exit { discard: None }).unwrap();
    assert_eq!(h.wb.record_text("test"), original);
}

#[test]
fn offline_capture_tries_only_the_certified_move_and_restores_original() {
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa]AW[ba]PL[W]C[original])");
    let original = h.wb.document().id;
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    pick(&mut h, TsumegoPick::Replace, Point { x: 0, y: 0 });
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
    h.wb.tsumego(TsumegoCommand::Exit { discard: None }).unwrap();
    assert_eq!(h.wb.document().id, original);
}


#[test]
fn targets_follow_only_matching_pure_variations() {
    use TsumegoPick::*;
    let mut h = Harness::new();
    h.open_sgf("(;SZ[13:9]AB[aa][ab][ca]AW[ea]PL[B])");
    h.wb.tsumego(TsumegoCommand::Enter).unwrap();
    assert_eq!(target(&mut h).color, None);
    let corner = Point { x: 0, y: 0 };
    pick(&mut h, Replace, corner);
    assert_eq!(target(&mut h).stones.len(), 2);
    assert_eq!(target(&mut h).liberties.len(), 3);
    pick(&mut h, Add, Point { x: 4, y: 0 });
    assert_eq!(target(&mut h).anchors, [corner]);
    let stale = target(&mut h).version;
    pick(&mut h, Add, Point { x: 2, y: 0 });
    h.wb.tsumego(TsumegoCommand::ClearTarget { version: stale }).unwrap();
    assert_eq!(target(&mut h).anchors.len(), 2);
    assert_eq!(target(&mut h).liberties.len(), 5);
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    play(&mut h, 1, 0);
    assert_eq!(target(&mut h).stones.len(), 4);
    assert_eq!(target(&mut h).to_play, Stone::White);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).stones.len(), 3);
    pick(&mut h, Replace, Point { x: 4, y: 0 });
    assert_eq!(target(&mut h).color, Some(Stone::White));
    assert_eq!(target(&mut h).to_play, Stone::Black);
    h.wb.tsumego(TsumegoCommand::SwitchToEditing).unwrap();
    h.wb.tsumego(TsumegoCommand::ClearProblem).unwrap();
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
        pick(&mut h, TsumegoPick::Replace, Point { x: 1, y: 2 });
        h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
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
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    pick(&mut h, TsumegoPick::Replace, anchor);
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
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    let v = h.wb.view(false);
    let frame = v.tsumego.unwrap().applied.unwrap();
    let stone = |p: &Point| v.position.stones[BoardSize::STANDARD.index(*p)];
    let threats = frame.ko_threat_points;
    let wall = (0..19).flat_map(|x| (0..19).map(move |y| Point { x, y }))
        .find(|p| !frame.problem_points.contains(p) && stone(p).is_some()).unwrap();
    pick(&mut h, TsumegoPick::Replace, wall);
    assert_eq!(target(&mut h).color, None);
    pick(&mut h, TsumegoPick::Replace, Point { x: 17, y: 0 });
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
    pick(&mut h, TsumegoPick::Replace, anchor);
    h.wb.tsumego(TsumegoCommand::StartAnalysis).unwrap();
    let trial = Point { x: 2, y: 0 };
    for picking in [TsumegoPick::Add, TsumegoPick::Replace] {
        let version = target(&mut h).version;
        h.wb.tsumego(TsumegoCommand::PickTarget { picking: Some(picking), version }).unwrap();
        for op in [EditCommand::Play { point: trial, color: None }, EditCommand::Pass,
                   EditCommand::PlayBestMove, EditCommand::PlayVariation { moves: vec![Some(trial)] }] {
            assert_eq!(h.dispatch(Command::Edit { op }), CommandResult::Unchanged);
        }
        let version = target(&mut h).version;
        h.wb.tsumego(TsumegoCommand::PickTarget { picking: None, version }).unwrap();
    }
    play(&mut h, trial.x, trial.y);
    pick(&mut h, TsumegoPick::Add, trial);
    assert!(h.wb.navigate(Navigation::Back(1)));
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Changed);
    assert!(target(&mut h).anchors.is_empty());
    assert!(h.wb.navigate(Navigation::Forward(1)));
    assert_eq!(target(&mut h).anchors, [anchor, trial]);
    assert!(h.wb.navigate(Navigation::Back(1)));
    play(&mut h, 3, 1);
    assert_eq!(target(&mut h).status, TsumegoTargetStatus::Changed);
    assert!(h.wb.navigate(Navigation::Back(1)));
    pick(&mut h, TsumegoPick::Replace, anchor);
    for change in [StoneChange::Delete, StoneChange::Switch, StoneChange::MoveTo { point: Point { x: 1, y: 1 } }] {
        h.dispatch(Command::Edit { op: EditCommand::EditStone { point: anchor, change } });
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Outside);
        h.dispatch(Command::Edit { op: EditCommand::UndoEdit });
        assert_eq!(target(&mut h).status, TsumegoTargetStatus::Ready);
    }
}

//! Reversible 死活分析 (tsumego analysis) session core.
//!
//! A 死活分析 session isolates all problem editing, 死活围墙 framing, frame komi (围墙贴目),
//! optional box-only `allow` search region and trial variations from the open main record by
//! moving the pre-session state into [`OriginSnapshot`] on entry and allocating fresh session
//! document ids. Returning to the original record ([`TsumegoCommand::Exit`]) atomically restores
//! the original `Document` (preserving every node `Node::stamp`), cursor, komi, komi-changed
//! mark, rules context, pre-session pause state, search region and primary/secondary engine
//! analysis caches. 局部研究 ([`study`]) shares the session and its snapshot.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use super::analysis::{AnalysisStore, RulesKey, SessionRules};
use super::editing::{Editing, KeptAnalysis};
use super::search::SearchFlow;
use super::{Document, PendingSave, SaveJob, Workbench};
use crate::api::{
    ApiError, Command, CommandResult, EditCommand, ErrorKind, FoxKifuCommand, GameCommand, HumanSlCommand,
    MatchCommand, OgsKifuCommand, OnlineCommand, RecoveryCommand, RulesPromptView, TencentKifuCommand, TsumegoAnchor,
    TsumegoAppliedFrameView, TsumegoCommand, TsumegoEnterOutcome, TsumegoFrameFailure, TsumegoMode, TsumegoPhase,
    TsumegoPreviewView, TsumegoProblemTag, TsumegoSessionView,
};
use crate::availability::Feature;
use crate::engine::rules::KataRules;
use crate::engine::runtime::InstanceId;
use crate::formats::sgf_write;
use crate::record::{BoardSize, DocumentEdit, GameRecord, NodeId, Point, Stone, ROOT};
use crate::settings::{CaptureSettingOutOfRange, CaptureSettings, TsumegoFrameSettings};
use crate::tsumego::capture::CapturedProblem;
use crate::tsumego::{build_frame, max_wall_distance, Frame, FrameOptions, FrameOutcome, MIN_WALL_DISTANCE};

mod reading;
pub(super) use reading::Reading;
mod reference;
mod study;
mod target;
mod verification;
pub use verification::{ProofJob, ProofReply};
pub(super) use verification::Verification;

/// The largest board a captured problem opens (`SetBoardSize`'s limit).
const MAX_BOARD: u16 = 52;

/// Search move depth for optional box-only `allow` restriction in 死活围墙 分析态.
const BOX_ONLY_ALLOW_UNTIL: u32 = study::MAX_STUDY_DEPTH;

/// Why an action that would mix with the session's record is refused while 死活分析 runs (返回原谱
/// or 保留到主棋盘 first).
pub(super) const TSUMEGO_REFUSED: &str = "product.tsumegoActionUnavailable";

/// The frame settings a session on a board of `size` starts with: the saved ones, with a wall
/// distance too large for this board clamped to its largest (the saved setting stays).
fn session_frame(saved: TsumegoFrameSettings, size: BoardSize) -> TsumegoFrameSettings {
    let mut frame = saved;
    let max_wall = max_wall_distance(size);
    if max_wall >= MIN_WALL_DISTANCE {
        frame.wall_distance = frame.wall_distance.clamp(MIN_WALL_DISTANCE, max_wall);
    }
    frame
}

/// Complete pre-session workbench state moved out on entering 死活分析 and atomically restored
/// on 返回原谱.
pub(super) struct OriginSnapshot {
    doc: Document,
    cursor: NodeId,
    komi: f64,
    komi_changed: bool,
    start_komi: Option<(InstanceId, f64)>,
    draw_bias: i8,
    rules: RulesContext,
    /// The rules the engines were given ([`Workbench::target_rules`]).
    target_rules: Option<KataRules>,
    paused: bool,
    limit_stop: Option<(u64, NodeId)>,
    limit_search: Option<(u64, Instant)>,
    secondary_limit_stop: Option<(u64, NodeId)>,
    side_hold: Option<(u64, NodeId)>,
    empty_board_resumed: Option<(u64, NodeId)>,
    analyze_black: bool,
    analyze_white: bool,
    search: SearchFlow,
    store: AnalysisStore,
    secondary_store: AnalysisStore,
    editing: Editing,
    scoring: Option<super::information::Scoring>,
    pk_board: Option<(u64, Option<Stone>)>,
    kata_board: Option<u64>,
    priority_points: Vec<Point>,
    priority_engine: Option<InstanceId>,
    priority_at: Option<(u64, NodeId)>,
    problem_mark: Option<(u64, NodeId, NodeId)>,
}

/// The rules the engines analyse with and what waits on them: set aside with a record and put
/// back with it.
pub(super) struct RulesContext {
    session_rules: SessionRules,
    rules_revision: u64,
    rules_override: Option<RulesKey>,
    rules_prompted: Option<RulesKey>,
    new_game_rules: Option<(u64, u64)>,
    awaits_engine_rules: Option<u64>,
    pending_prompt: Option<(u64, RulesKey)>,
    rules_prompt: Option<RulesPromptView>,
}

/// Pure 原题面 kept strictly separate from 死活围墙 stones and parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TsumegoProblem {
    size: BoardSize,
    stones: Vec<Option<Stone>>,
    to_play: Stone,
    dirty: bool,
    revision: u64,
}

impl TsumegoProblem {
    fn stone_count(&self) -> u32 {
        self.stones.iter().filter(|s| s.is_some()).count() as u32
    }

    fn is_empty(&self) -> bool {
        self.stones.iter().all(Option::is_none)
    }

    fn mark_modified(&mut self) {
        self.dirty = true;
        self.revision += 1;
    }

    fn bbox(&self) -> Option<(u16, u16, u16, u16)> {
        let mut found = false;
        let (mut min_x, mut max_x) = (self.size.width.saturating_sub(1), 0u16);
        let (mut min_y, mut max_y) = (self.size.height.saturating_sub(1), 0u16);
        for y in 0..self.size.height {
            for x in 0..self.size.width {
                if self.stones[self.size.index(Point { x, y })].is_some() {
                    found = true;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        found.then_some((min_x, max_x, min_y, max_y))
    }

    /// Translates every stone by `(dx, dy)` when every occupied intersection remains inside
    /// `self.size`. Returns `false` if empty, zero displacement, or any stone would leave the board.
    fn shift(&mut self, dx: i32, dy: i32) -> bool {
        if dx == 0 && dy == 0 {
            return false;
        }
        let Some((min_x, max_x, min_y, max_y)) = self.bbox() else {
            return false;
        };
        let (w, h) = (i32::from(self.size.width), i32::from(self.size.height));
        if i32::from(min_x) + dx < 0
            || i32::from(max_x) + dx >= w
            || i32::from(min_y) + dy < 0
            || i32::from(max_y) + dy >= h
        {
            return false;
        }
        let mut next = vec![None; self.size.area()];
        for y in 0..self.size.height {
            for x in 0..self.size.width {
                if let Some(stone) = self.stones[self.size.index(Point { x, y })] {
                    let nx = (i32::from(x) + dx) as u16;
                    let ny = (i32::from(y) + dy) as u16;
                    next[self.size.index(Point { x: nx, y: ny })] = Some(stone);
                }
            }
        }
        self.stones = next;
        self.mark_modified();
        true
    }

    /// Builds a pure standalone [`GameRecord`] containing only 原题面 stones and side to play.
    fn to_record(&self, komi: f64) -> GameRecord {
        self.record_for_turn(komi, self.to_play)
    }

    fn record_for_turn(&self, komi: f64, to_play: Stone) -> GameRecord {
        let mut record = GameRecord::empty(self.size, komi);
        record
            .apply(&DocumentEdit::ReplaceWithPosition {
                stones: self.stones.clone(),
                to_play,
            })
            .expect("pure tsumego problem fits its own board size");
        record
    }
}

/// Active frame metadata in 分析态.
#[derive(Clone, Debug)]
struct AppliedFrame {
    root_stones: Vec<Option<Stone>>,
    attacker: Stone,
    to_play: Stone,
    komi: f64,
    no_room: Vec<Stone>,
    problem_points: Vec<Point>,
    ko_threat_points: Vec<Point>,
    allow_points: Vec<Point>,
}

impl AppliedFrame {
    fn from_frame(frame: &Frame) -> Self {
        Self {
            root_stones: frame.stones.clone(),
            attacker: frame.attacker,
            to_play: if frame.black_to_play { Stone::Black } else { Stone::White },
            komi: frame.komi,
            no_room: frame.no_room.clone(),
            problem_points: frame.problem_points.clone(),
            ko_threat_points: frame.ko_threat_points.clone(),
            allow_points: frame.allow_points(),
        }
    }

    fn to_view(&self, allow_box_only: bool) -> TsumegoAppliedFrameView {
        TsumegoAppliedFrameView {
            attacker: self.attacker,
            to_play: self.to_play,
            komi: self.komi,
            no_room: self.no_room.clone(),
            allow_box_only,
            problem_points: self.problem_points.clone(),
            ko_threat_points: self.ko_threat_points.clone(),
        }
    }
}

/// Reversible 死活分析 session state owned by [`Workbench`].
pub(super) struct TsumegoSession {
    target: target::Selection,
    proof_threats: [u8; 2],
    reference: Option<reference::Reference>,
    id: u64,
    origin: OriginSnapshot,
    mode: TsumegoMode,
    phase: TsumegoPhase,
    problem: TsumegoProblem,
    frame: TsumegoFrameSettings,
    preview: Option<TsumegoPreviewView>,
    applied: Option<AppliedFrame>,
    /// 局部研究, while it is the session's mode.
    study: Option<study::LocalStudy>,
    /// A 局部研究 left for 死活围墙, to come back to.
    kept_study: Option<Box<study::KeptStudy>>,
    /// The session began on a position of the open record (not an empty board or a capture):
    /// leaving 死活围墙 for 局部研究 studies that position.
    record_position: bool,
}

impl TsumegoSession {
    /// This session's 原题面 as it stands, for a discard question and its answer.
    fn problem_tag(&self) -> TsumegoProblemTag {
        TsumegoProblemTag {
            session: self.id,
            revision: self.problem.revision,
        }
    }

    /// The discard question about this session's 原题面 as it stands, in the mode it is asked in.
    fn discard_question(&self) -> CommandResult {
        CommandResult::TsumegoNeedsDiscardConfirmation { problem: self.problem_tag(), mode: self.mode }
    }
}

fn frame_options(settings: &TsumegoFrameSettings) -> FrameOptions {
    FrameOptions {
        to_play: settings.to_play,
        attacker: settings.attacker,
        ko_threat: settings.ko_threat,
        wall_distance: settings.wall_distance,
    }
}

fn build_preview(problem: &TsumegoProblem, settings: &TsumegoFrameSettings) -> TsumegoPreviewView {
    match build_frame(
        problem.size,
        &problem.stones,
        problem.to_play == Stone::Black,
        &frame_options(settings),
    ) {
        FrameOutcome::Built(frame) => {
            let ghost_stones = problem
                .stones
                .iter()
                .zip(frame.stones.iter())
                .map(|(orig, framed)| if orig.is_none() { *framed } else { None })
                .collect();
            TsumegoPreviewView::Ready {
                ghost_stones,
                attacker: frame.attacker,
                to_play: if frame.black_to_play { Stone::Black } else { Stone::White },
                komi: frame.komi,
                no_room: frame.no_room,
                problem_points: frame.problem_points,
                ko_threat_points: frame.ko_threat_points,
            }
        }
        FrameOutcome::EmptyBoard => TsumegoPreviewView::EmptyBoard,
        FrameOutcome::AllEdgesTouched { attacker } => TsumegoPreviewView::AllEdgesTouched { attacker },
        FrameOutcome::InvalidWallDistance { min, max } => TsumegoPreviewView::InvalidWallDistance { min, max },
    }
}

fn frame_failure(outcome: &FrameOutcome) -> Option<TsumegoFrameFailure> {
    match outcome {
        FrameOutcome::Built(_) => None,
        FrameOutcome::EmptyBoard => Some(TsumegoFrameFailure::EmptyBoard),
        FrameOutcome::AllEdgesTouched { .. } => Some(TsumegoFrameFailure::AllEdgesTouched),
        FrameOutcome::InvalidWallDistance { min, max } => {
            Some(TsumegoFrameFailure::InvalidWallDistance { min: *min, max: *max })
        }
    }
}

fn is_cross_action_trigger(command: &Command) -> bool {
    matches!(
        command,
        // 1. Open new record (local files, clipboard, recovery slots, online & kifu windows)
        Command::ChooseAndOpenRecord
            | Command::OpenRecord { .. }
            | Command::PasteRecord { .. }
            | Command::Recovery {
                op: RecoveryCommand::LoadSlot { .. }
            }
            | Command::FoxKifu {
                op: FoxKifuCommand::OpenGame { .. }
            }
            | Command::TencentKifu {
                op: TencentKifuCommand::OpenGame { .. }
            }
            | Command::OgsKifu {
                op: OgsKifuCommand::OpenGame { .. }
            }
            | Command::Online {
                op: OnlineCommand::Open { .. } | OnlineCommand::FollowLive { .. } | OnlineCommand::BrowserLoad { .. }
            }
            // 2. New board & 3. Switch game type (Go <-> Gomoku)
            | Command::Edit {
                op: EditCommand::NewBoard { .. }
                    | EditCommand::ClearBoard
                    | EditCommand::SetBoardSize { .. }
                    | EditCommand::NewRecord { .. }
                    | EditCommand::SetGameType { .. }
            }
            // 4. Start human-AI game
            | Command::Game {
                op: GameCommand::Start { .. } | GameCommand::Continue { .. }
            }
            // 5. Start engine match
            | Command::Match {
                op: MatchCommand::Start { .. } | MatchCommand::StartToolbar
            }
            // 6. Start AI coach (HumanSL)
            | Command::HumanSl {
                op: HumanSlCommand::Start { .. }
            }
    )
}

fn refused(key: &str) -> CommandResult {
    CommandResult::Refused {
        message_key: key.to_string(),
    }
}

fn capture_range_error(bad: CaptureSettingOutOfRange) -> ApiError {
    ApiError::new(ErrorKind::InvalidArgument, format!("{} must be {} to {}", bad.setting, bad.min, bad.max))
}

fn rank_local_move(candidate: &mut crate::api::CandidateView, point: Point, rank: &mut u32) {
    // A variation belongs to its first move. Never promote a later ply.
    if candidate.pv.first().is_some_and(|first| *first != Some(point)) {
        candidate.pv.clear();
        candidate.pv_visits.clear();
        candidate.pv_captures.clear();
    }
    candidate.order = *rank;
    *rank += 1;
}

impl Workbench {
    // ------------------------------------------------------------------ session queries

    /// Whether a reversible 死活分析 session is active.
    pub fn tsumego_active(&self) -> bool {
        self.tsumego_session.is_some()
    }

    /// Whether 死活分析 is currently in 编题态 (engines declaratively paused).
    pub fn tsumego_editing(&self) -> bool {
        self.tsumego_session
            .as_ref()
            .is_some_and(|s| s.phase == TsumegoPhase::Editing)
    }

    /// Active 死活分析 session identifier, constant across 编题态↔分析态 document swaps.
    pub(super) fn tsumego_session_id(&self) -> Option<u64> {
        self.tsumego_session.as_ref().map(|s| s.id)
    }

    /// Session id and revision of the current session's 原题面, carried onto save jobs so a
    /// completed save clears `problem.dirty` only for the same session while the problem has not
    /// changed since.
    pub(super) fn tsumego_problem_revision(&self) -> Option<(u64, u64)> {
        self.tsumego_session.as_ref().map(|s| (s.id, s.problem.revision))
    }

    /// [`Self::tsumego_problem_revision`] for an ordinary save of the session's record: none while
    /// 死活围墙 analyses, whose record holds the wall and the frame's side to play rather than
    /// 原题面, so saving it leaves 原题面 unsaved.
    pub(super) fn tsumego_record_problem_revision(&self) -> Option<(u64, u64)> {
        self.tsumego_session
            .as_ref()
            .filter(|s| !(s.mode == TsumegoMode::Frame && s.phase == TsumegoPhase::Analyzing))
            .map(|s| (s.id, s.problem.revision))
    }

    /// Marks 原题面 clean when a save or export captured for `(session_id, revision)` succeeds.
    pub(super) fn tsumego_mark_problem_saved(&mut self, session_id: u64, revision: u64) {
        if let Some(session) = &mut self.tsumego_session {
            if session.id == session_id && session.problem.revision == revision {
                session.problem.dirty = false;
            }
        }
    }

    pub(super) fn has_applied_frame(&self) -> bool {
        self.tsumego_session.as_ref().is_some_and(|session| session.applied.is_some())
    }

    /// Filter only the display copy. The engine can search both the interior and the
    /// artificial threats, even when the box restriction is enabled.
    pub(super) fn project_frame_moves(&self, node: NodeId, shown: &mut crate::api::NodeAnalysisView) {
        let Some(s) = self.tsumego_session.as_ref().filter(|s| s.mode == TsumegoMode::Frame) else {
            return;
        };
        let Some(frame) = s.applied.as_ref() else {
            self.project_original_moves(s, node, shown);
            return;
        };
        let record = &self.doc.record;
        let position = record.position(node);
        let before = record.parent(node).map(|parent| record.position(parent).stones);
        // The artificial wall has no parent. Check recaptures on the original board.
        let original = (node == ROOT).then(|| s.target.root_history()).flatten();
        let rules = self.play_rules();
        let mut rank = 0;
        shown.candidates.retain_mut(|candidate| {
            let Some(point) = candidate.point else { return false };
            let threat = frame.ko_threat_points.contains(&point);
            if !threat && !frame.problem_points.contains(&point) {
                return false;
            }
            if record.rules().try_play(&position, before.as_deref(), shown.to_play, point, rules).is_none() {
                return false;
            }
            if threat {
                shown.ko_threats.push(crate::engine::gtp::vertex(record.size, point));
                return false;
            }
            if let Some((prior, pure)) = &original {
                if record.rules().try_play(pure, Some(&prior.stones), shown.to_play, point, rules).is_none() {
                    return false;
                }
            }
            rank_local_move(candidate, point, &mut rank);
            true
        });
    }

    pub(super) fn tsumego_view(&self) -> Option<TsumegoSessionView> {
        let session = self.tsumego_session.as_ref()?;
        let max_wall = max_wall_distance(session.problem.size);
        Some(TsumegoSessionView {
            target: self.target_view(session),
            reading: self.reading_view(session),
            reference_error: session.mode == TsumegoMode::Frame && self.tsumego_reference_error(),
            mode: session.mode,
            phase: session.phase,
            board_size: session.problem.size,
            problem_to_play: session.problem.to_play,
            problem_stone_count: session.problem.stone_count(),
            problem_dirty: session.problem.dirty,
            frame: session.frame,
            wall_distance_min: MIN_WALL_DISTANCE,
            wall_distance_max: max_wall,
            preview: session.preview.clone(),
            applied: session.applied.as_ref().map(|a| a.to_view(session.frame.allow_box_only)),
            has_variations: session.phase == TsumegoPhase::Analyzing && self.doc.record.has_children_of_root(),
            origin_komi: session.origin.komi,
            study: self.tsumego_study_view(session),
            study_kept: session.kept_study.is_some(),
        })
    }

    /// SGF text of the pure 原题面 (without wall, territory, ko-threat stones or trial moves),
    /// available in both 编题态 and 分析态 of 死活围墙.
    pub fn tsumego_problem_sgf(&self, application: &str) -> Option<String> {
        let session = self.tsumego_session.as_ref().filter(|s| s.mode == TsumegoMode::Frame)?;
        let rec = session.problem.to_record(session.origin.komi);
        Some(sgf_write::write(&rec, application, None))
    }

    /// Captures a pure 原题面 SGF export for the serial save queue.
    pub fn begin_export_tsumego_problem(&mut self, path: &str, application: &str) -> Result<SaveJob, ApiError> {
        let Some(text) = self.tsumego_problem_sgf(application) else {
            return Err(ApiError::new(ErrorKind::Unavailable, "no active tsumego session"));
        };
        let revision = self.tsumego_problem_revision();
        let ticket = self.next_save;
        self.next_save += 1;
        self.saves.push(PendingSave {
            ticket,
            document: self.doc.id,
            revision: self.doc.revision,
            path: path.to_string(),
            export: None,
            tsumego_problem_export: true,
            tsumego_problem_revision: revision,
        });
        Ok(SaveJob {
            ticket,
            path: PathBuf::from(path),
            create_parent: false,
            text,
        })
    }

    // ------------------------------------------------------------------ mode gate & lifecycle

    /// Command gate while 死活分析 is active:
    /// 1. Enforces the 6 cross-action exit-then-continue triggers (open record, new board, switch
    ///    game type, start human-AI game, start engine match, start AI coach): returns
    ///    `TsumegoNeedsDiscardConfirmation` when 原题面 is dirty, or cleanly ends 死活分析 and
    ///    lets the target command proceed when clean.
    /// 2. Refuses conflicting analysis/mode commands (whole-game, auto-analysis, flash, batch,
    ///    setup mode, try play, etc.).
    /// 3. In 编题态, ignores regular board moves/navigation/analysis toggles so the pure 原题面
    ///    and paused engine state stay intact.
    pub(super) fn tsumego_gate(&mut self, command: &Command) -> Option<CommandResult> {
        let session = self.tsumego_session.as_ref()?;
        if is_cross_action_trigger(command) {
            if session.problem.dirty {
                return Some(session.discard_question());
            }
            self.tsumego_restore_origin();
            return None;
        }

        // Commands refused in every 死活分析 phase to protect session isolation.
        match command {
            Command::StartWholeGameAnalysis { .. }
            | Command::ResumeWholeGameAnalysis
            | Command::StartAutoAnalysis { .. }
            | Command::StartFlashAnalysis { .. }
            | Command::RedoFlashAnalysis
            | Command::Batch { .. }
            | Command::Score { .. }
            | Command::Fox { .. }
            | Command::Contribution { .. }
            | Command::Edit {
                op: EditCommand::SetSetupMode { .. }
                    | EditCommand::ConvertToStartingPosition { .. }
                    | EditCommand::TryPlay
                    | EditCommand::Transform { .. },
            } => {
                return Some(refused(TSUMEGO_REFUSED));
            }
            _ => {}
        }

        // In 编题态, block board edits/navigation/analysis toggles outside `Command::Tsumego`.
        if session.phase == TsumegoPhase::Editing {
            match command {
                // Best move is a checked trial, never an edit of the original setup.
                Command::Edit { op: EditCommand::PlayBestMove } => {}
                Command::ToggleAnalysis if self.active_tsumego_reference().is_some() => {}
                Command::Edit { .. }
                | Command::Navigate { .. }
                | Command::GotoNode { .. }
                | Command::GotoMoveNumber { .. }
                | Command::JumpToProblemMove { .. }
                | Command::ToggleAnalysis
                | Command::ToggleRawNet
                | Command::StopRawNet
                | Command::Region { .. }
                | Command::Tracking { .. }
                | Command::SetPriorityPoint { .. }
                | Command::ClearPriorityPoints
                | Command::SetKomi { .. } => {
                    return Some(CommandResult::Unchanged);
                }
                _ => {}
            }
        }
        // In 局部研究, 强制计算区域 acts on the study's regions and the komi field sets the komi the
        // engine analyses with (the record keeps the game komi).
        if session.mode == TsumegoMode::LocalStudy {
            match command {
                Command::Region { op } => return Some(self.tsumego_study_region_command(op)),
                Command::SetKomi { komi } => {
                    return Some(self.tsumego_set_study_komi(*komi).unwrap_or(CommandResult::Unchanged));
                }
                _ => {}
            }
        }
        None
    }

    /// Entry mutual-exclusion guard shared by direct `Workbench::tsumego` callers and `game_gate`.
    fn tsumego_entry_refusal(&self) -> Option<CommandResult> {
        if self.feature_off(Feature::Tsumego) {
            return Some(refused("product.gomokuUnavailableTsumego"));
        }
        if self.fox_owns_board() || self.fox_holds_engine() {
            return Some(refused("Fox.conflict"));
        }
        if self.contribution_active() {
            return Some(refused(super::contribution::CONTRIBUTING));
        }
        if self.human_sl_active() {
            return Some(refused("AnalysisSettings.reuseStatus.human_sl_game"));
        }
        if self.match_active() {
            return Some(refused("LizzieFrame.engineGameStopFirstHint"));
        }
        if self.game_active() {
            return Some(refused(super::play::PLAY_MODE));
        }
        if self.whole_game_active() {
            return Some(refused("WholeGameAnalysis.conflict.analysis"));
        }
        if self.flash_active() || self.flash_releasing() || self.batch_engaged() || self.auto_analysis_active() {
            return Some(refused("AutoAnalyze.conflict"));
        }
        None
    }

    // ------------------------------------------------------------------ command entry

    /// Executes one reversible 死活分析 command.
    ///
    /// Note: `ExportProblemSgf` (chooser) and `ExportProblemSgfTo` (serial write) are handled by
    /// the platform adapter using [`Self::begin_export_tsumego_problem`]; calling them directly
    /// here returns `Unchanged` when no session is active or `InvalidArgument` if invoked without
    /// a path adapter.
    pub fn tsumego(&mut self, op: TsumegoCommand) -> Result<CommandResult, ApiError> {
        if self.picking_target() && matches!(op, TsumegoCommand::ToggleProblemStone { .. } | TsumegoCommand::SetProblemStone { .. }) {
            return Ok(CommandResult::Unchanged);
        }
        // 死活围墙's own commands do nothing in 局部研究.
        let frame_only = matches!(
            op,
            TsumegoCommand::ToggleProblemStone { .. }
                | TsumegoCommand::SetProblemStone { .. }
                | TsumegoCommand::ClearProblem
                | TsumegoCommand::SetProblemToPlay { .. }
                | TsumegoCommand::AlignProblem { .. }
                | TsumegoCommand::NudgeProblem { .. }
                | TsumegoCommand::SetFrameSettings { .. }
                | TsumegoCommand::StartAnalysis
                | TsumegoCommand::SwitchToEditing
        );
        if frame_only && self.tsumego_studying() {
            return Ok(CommandResult::Unchanged);
        }
        let correction = matches!(op, TsumegoCommand::ToggleProblemStone { .. } | TsumegoCommand::SetProblemStone { .. }
            | TsumegoCommand::NudgeProblem { .. } | TsumegoCommand::AlignProblem { .. }
            | TsumegoCommand::ClearProblem | TsumegoCommand::SetProblemToPlay { .. } | TsumegoCommand::SetFrameSettings { .. });
        let before = correction.then(|| self.import_input()).flatten();
        let result = match op {
            TsumegoCommand::StartProof { version, task, limit } => self.start_proof(&version, &task, limit),
            TsumegoCommand::SetProofThreats { version, black, white } => self.set_proof_threats(&version, black, white),
            TsumegoCommand::StopProof { version, task } => self.stop_proof(&version, &task),
            TsumegoCommand::TryProof { version, task } => self.try_proof(&version, &task, None),
            TsumegoCommand::BrowseProof { version, task, path } => self.browse_proof(&version, &task, path),
            TsumegoCommand::TryBranch { version, task, path } => self.try_proof(&version, &task, Some(path)),
            TsumegoCommand::ReadPosition { version, confirmed } => self.start_round(&version, confirmed, None, false, 1000),
            TsumegoCommand::ReadReplies { version, confirmed } => self.start_round(&version, confirmed, None, true, 1000),
            TsumegoCommand::DeepRead { version, confirmed, visits, after_first } => match visits {
                5000 | 20_000 | 50_000 | 100_000 => self.start_round(&version, confirmed, None, after_first, visits),
                _ => Ok(CommandResult::Unchanged),
            },
            TsumegoCommand::SelectReply { version, point } => self.choose_reply(&version, point),
            TsumegoCommand::SetImportReading { version, remote, enabled } => self.set_import_reading(&version, remote, enabled),
            TsumegoCommand::SkipImportReading { version } => self.skip_import_reading(&version),
            TsumegoCommand::ImportProblem { version, problem, discard, skip } => self.import_problem(&version, problem, discard, skip),
            TsumegoCommand::StopReading { version } => self.stop_reading(&version),
            TsumegoCommand::SelectReading { version, point } => self.choose_reading(&version, point, false),
            TsumegoCommand::TryReading { version, point } => self.choose_reading(&version, point, true),
            TsumegoCommand::RequestReference { version } => self.request_tsumego_reference(&version),
            TsumegoCommand::TryReference { version, engine, point } => self.try_tsumego_reference(&version, &engine, point),
            TsumegoCommand::PickTarget { picking, version } => self.pick_target(&version, picking),
            TsumegoCommand::SelectTarget { point, version } => self.select_target(&version, point),
            TsumegoCommand::ClearTarget { version } => self.clear_target(&version),
            TsumegoCommand::Enter => self.tsumego_enter(),
            TsumegoCommand::EnterLocalStudy => self.tsumego_enter_local_study(),
            TsumegoCommand::CheckImport => Ok(match self.tsumego_session.as_ref() {
                Some(session) if session.problem.dirty => session.discard_question(),
                Some(_) => CommandResult::Done,
                None => self.tsumego_entry_refusal().unwrap_or(CommandResult::Done),
            }),
            TsumegoCommand::EnterCaptured { problem, discard } => {
                let result = self.tsumego_enter_captured(problem, discard)?;
                if matches!(result, CommandResult::Done) {
                    self.cancel_import();
                }
                Ok(result)
            }
            TsumegoCommand::ToggleProblemStone { point, color } => self.tsumego_toggle_stone(point, color),
            TsumegoCommand::SetProblemStone { point, stone } => self.tsumego_set_stone(point, stone),
            TsumegoCommand::ClearProblem => self.tsumego_clear_problem(),
            TsumegoCommand::SetProblemToPlay { color } => self.tsumego_set_to_play(color),
            TsumegoCommand::AlignProblem { anchor } => self.tsumego_align_problem(anchor),
            TsumegoCommand::NudgeProblem { dx, dy } => self.tsumego_nudge_problem(dx, dy),
            TsumegoCommand::SetFrameSettings { settings } => self.tsumego_set_frame_settings(settings),
            TsumegoCommand::StartAnalysis => self.tsumego_start_analysis(),
            TsumegoCommand::SwitchToEditing => self.tsumego_switch_to_editing(),
            TsumegoCommand::KeepOnMainBoard => self.tsumego_keep_on_main_board(),
            TsumegoCommand::Exit { discard } => self.tsumego_exit(discard),
            TsumegoCommand::ExportProblemSgf { .. } | TsumegoCommand::ExportProblemSgfTo { .. } => {
                if !self.tsumego_active() {
                    return Ok(CommandResult::Unchanged);
                }
                Err(ApiError::new(
                    ErrorKind::Unavailable,
                    "problem export runs through begin_export_tsumego_problem",
                ))
            }
            TsumegoCommand::SwitchMode { mode, discard } => self.tsumego_switch_mode(mode, discard),
            TsumegoCommand::AddStudyRegion { from, to } => self.tsumego_add_study_region(from, to),
            TsumegoCommand::UndoStudyRegion => self.tsumego_undo_study_region(),
            TsumegoCommand::ClearStudyRegions => self.tsumego_clear_study_regions(),
            TsumegoCommand::SetStudyDepth { depth } => self.tsumego_set_study_depth(depth),
            TsumegoCommand::FlipStudyToPlay => self.tsumego_flip_study_to_play(),
            TsumegoCommand::BalanceKomi => self.tsumego_balance_komi(),
            TsumegoCommand::CancelBalanceKomi => self.tsumego_cancel_balance(),
            TsumegoCommand::SetStudyKomi { komi } => self.tsumego_set_study_komi(komi),
            TsumegoCommand::ResetStudyKomi => self.tsumego_reset_study_komi(),
        };
        self.reconcile_reading();
        if correction && result.is_ok() && before != self.import_input() {
            self.correct_import(Instant::now());
        }
        if self.clear_stale_tsumego_reference() {
            self.sync_engine();
        }
        result
    }

    fn tsumego_switch_mode(
        &mut self,
        mode: TsumegoMode,
        discard: Option<TsumegoProblemTag>,
    ) -> Result<CommandResult, ApiError> {
        match self.tsumego_session.as_ref().map(|s| s.mode) {
            Some(current) if current != mode => match mode {
                TsumegoMode::Frame => self.tsumego_study_to_frame(),
                TsumegoMode::LocalStudy => self.tsumego_frame_to_study(discard),
            },
            _ => Ok(CommandResult::Unchanged),
        }
    }

    // ------------------------------------------------------------------ enter & snapshot

    fn capture_origin_snapshot(&mut self) -> OriginSnapshot {
        // Cancel any background automatic quick analysis on the pre-session record so it does not
        // hold the foreground engine while 死活分析 runs.
        self.quick_cancel();
        let prev_doc_id = self.doc.id;
        let next_id = self.next_doc;
        self.next_doc += 1;
        let placeholder_doc = Document {
            id: next_id,
            record: Arc::new(GameRecord::empty(self.doc.record.size, self.komi)),
            format: None,
            path: None,
            revision: 0,
            saved_revision: None,
            origin_name: None,
        };
        let origin_doc = std::mem::replace(&mut self.doc, placeholder_doc);
        let mut store = AnalysisStore::default();
        store.reset(next_id);
        let origin_store = std::mem::replace(&mut self.store, store);
        let mut secondary_store = AnalysisStore::default();
        secondary_store.reset(next_id);
        let origin_secondary_store = std::mem::replace(&mut self.secondary_store, secondary_store);
        let origin_search = std::mem::take(&mut self.search);
        let origin_editing = std::mem::take(&mut self.editing);
        self.made = Some((prev_doc_id, next_id));
        self.tree_sent_for = None;

        OriginSnapshot {
            doc: origin_doc,
            cursor: self.cursor,
            komi: self.komi,
            komi_changed: self.komi_changed,
            start_komi: self.start_komi.take(),
            draw_bias: self.draw_bias,
            target_rules: self.target_rules().cloned(),
            rules: self.take_rules_context(),
            paused: self.paused,
            limit_stop: self.limit_stop.take(),
            limit_search: self.limit_search.take(),
            secondary_limit_stop: self.secondary_limit_stop.take(),
            side_hold: self.side_hold.take(),
            empty_board_resumed: self.empty_board_resumed.take(),
            analyze_black: self.analyze_black,
            analyze_white: self.analyze_white,
            search: origin_search,
            store: origin_store,
            secondary_store: origin_secondary_store,
            editing: origin_editing,
            scoring: self.scoring.take(),
            pk_board: self.pk_board.take(),
            kata_board: self.kata_board.take(),
            priority_points: std::mem::take(&mut self.priority_points),
            priority_engine: self.priority_engine.take(),
            priority_at: self.priority_at.take(),
            problem_mark: self.problem_mark.take(),
        }
    }

    /// The rules context, for a record about to be set aside; what waits on it goes with it.
    fn take_rules_context(&mut self) -> RulesContext {
        RulesContext {
            session_rules: self.session_rules.clone(),
            rules_revision: self.rules_revision,
            rules_override: self.rules_override,
            rules_prompted: self.rules_prompted,
            new_game_rules: self.new_game_rules.take(),
            awaits_engine_rules: self.awaits_engine_rules.take(),
            pending_prompt: self.pending_prompt.take(),
            rules_prompt: self.rules_prompt.take(),
        }
    }

    /// Puts back the rules context of a record coming back. Rules chosen since were sent to the
    /// engines: a fresh revision makes them confirm the record's rules again, and what waits on
    /// them follows it. A record that sends the engines no rules (it declares none, or the user
    /// chose to go on with the engines' rules) keeps the ones chosen, as Java leaves the engine's
    /// rules as they were last set; whether its stored analysis, made under the earlier rules, no
    /// longer counts is returned for the caller to drop once the record's stores are back.
    #[must_use]
    fn restore_rules_context(&mut self, rules: RulesContext) -> bool {
        let changed = self.rules_revision != rules.rules_revision;
        self.session_rules = rules.session_rules;
        if changed {
            let new_rev = self.issue_rules_revision();
            self.rules_revision = new_rev;
            self.rules_override = rules.rules_override.map(|(_, fg, sec)| (new_rev, fg, sec));
            self.rules_prompted = rules.rules_prompted.map(|(_, fg, sec)| (new_rev, fg, sec));
            self.new_game_rules = rules.new_game_rules.map(|(doc, _)| (doc, new_rev));
            self.pending_prompt = rules.pending_prompt.map(|(id, (_, fg, sec))| (id, (new_rev, fg, sec)));
        } else {
            self.rules_override = rules.rules_override;
            self.rules_prompted = rules.rules_prompted;
            self.new_game_rules = rules.new_game_rules;
            self.pending_prompt = rules.pending_prompt;
        }
        self.awaits_engine_rules = rules.awaits_engine_rules;
        self.rules_prompt = rules.rules_prompt;
        changed && self.target_rules().is_none()
    }

    fn tsumego_enter(&mut self) -> Result<CommandResult, ApiError> {
        if let Some(refusal) = self.tsumego_entry_refusal() {
            return Ok(refusal);
        }
        if self.tsumego_active() {
            return Ok(CommandResult::Unchanged);
        }

        let size = self.doc.record.size;
        let max_wall = max_wall_distance(size);
        if max_wall < MIN_WALL_DISTANCE {
            return Ok(CommandResult::TsumegoEntered {
                outcome: TsumegoEnterOutcome::BoardTooSmall {
                    min: MIN_WALL_DISTANCE,
                    max: max_wall,
                },
            });
        }

        let position = self.doc.record.position(self.cursor);
        let to_play = self.doc.record.node(self.cursor).to_play;
        let empty_board = position.stones.iter().all(Option::is_none);

        let session_frame = session_frame(self.config.tsumego.frame, size);

        if !empty_board {
            // Probe whether the current position can be framed at all. Only when stones touch
            // all four edges even at the minimum legal wall distance (`1`) is this a true
            // full-board position, which 局部研究 takes instead.
            let min_probe = FrameOptions {
                wall_distance: MIN_WALL_DISTANCE,
                ..frame_options(&session_frame)
            };
            if let FrameOutcome::AllEdgesTouched { .. } =
                build_frame(size, &position.stones, to_play == Stone::Black, &min_probe)
            {
                self.tsumego_begin_study();
                return Ok(CommandResult::TsumegoEntered {
                    outcome: TsumegoEnterOutcome::LocalStudy,
                });
            }
        }

        let problem = TsumegoProblem {
            size,
            stones: position.stones,
            to_play,
            dirty: false,
            revision: 0,
        };
        let preview = build_preview(&problem, &session_frame);
        let origin = self.capture_origin_snapshot();
        let editing_record = problem.to_record(origin.komi);
        self.doc.record = Arc::new(editing_record);
        self.cursor = ROOT;
        self.sounds.clear();
        self.tsumego_session = Some(TsumegoSession {
            id: self.doc.id,
            target: target::Selection::from_record(&origin.doc.record, origin.cursor),
            proof_threats: [0; 2],
            reference: None,
            origin,
            mode: TsumegoMode::Frame,
            phase: TsumegoPhase::Editing,
            problem,
            frame: session_frame,
            preview: Some(preview),
            applied: None,
            study: None,
            kept_study: None,
            record_position: !empty_board,
        });
        self.sync_engine();

        Ok(CommandResult::TsumegoEntered {
            outcome: if empty_board {
                TsumegoEnterOutcome::EditingEmpty
            } else {
                TsumegoEnterOutcome::EditingLocal
            },
        })
    }

    /// 局部研究 entered from its own menu item or function search, on whatever the board shows.
    fn tsumego_enter_local_study(&mut self) -> Result<CommandResult, ApiError> {
        if let Some(refusal) = self.tsumego_entry_refusal() {
            return Ok(refusal);
        }
        if self.tsumego_active() {
            return Ok(CommandResult::Unchanged);
        }
        self.tsumego_begin_study();
        Ok(CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::LocalStudy,
        })
    }

    fn tsumego_enter_captured(&mut self, captured: CapturedProblem, discard: Option<TsumegoProblemTag>) -> Result<CommandResult, ApiError> {
        let (bw, bh) = (captured.width, captured.height);
        if !(1..=4).contains(&captured.direction)
            || bw == 0
            || bh == 0
            || captured.stones.len() != usize::from(bw) * usize::from(bh)
        {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "captured problem"));
        }
        match self.tsumego_session.as_ref() {
            // Unsaved 原题面 goes only on an answer about it as it is now: an answer given before
            // it was edited again asks once more.
            Some(session) if session.problem.dirty && discard != Some(session.problem_tag()) => {
                return Ok(session.discard_question());
            }
            Some(_) => {}
            None => {
                if let Some(refusal) = self.tsumego_entry_refusal() {
                    return Ok(refusal);
                }
            }
        }

        let current_size = self
            .tsumego_session
            .as_ref()
            .map_or(self.doc.record.size, |s| s.problem.size);
        let size = if current_size.width < bw || current_size.height < bh {
            let side = bw.max(bh).clamp(2, MAX_BOARD);
            BoardSize {
                width: side,
                height: side,
            }
        } else {
            current_size
        };

        let mut stones = vec![None; size.area()];
        let (w, h) = (i32::from(size.width), i32::from(size.height));
        let (cw, ch) = (i32::from(bw), i32::from(bh));
        for y in 0..ch {
            for x in 0..cw {
                let color = match captured.stones[(y * cw + x) as usize] {
                    1 => Stone::Black,
                    2 => Stone::White,
                    _ => continue,
                };
                let (px, py) = match captured.direction {
                    1 => (x, y),
                    2 => (w - (cw - x), y),
                    3 => (x, h - (ch - y)),
                    _ => (w - (cw - x), h - (ch - y)),
                };
                if !(0..w).contains(&px) || !(0..h).contains(&py) {
                    continue;
                }
                let index = size.index(Point {
                    x: px as u16,
                    y: py as u16,
                });
                stones[index].get_or_insert(color);
            }
        }

        let saved_frame = self
            .tsumego_session
            .as_ref()
            .map_or(self.config.tsumego.frame, |s| s.frame);
        let session_frame = session_frame(saved_frame, size);

        let problem = TsumegoProblem {
            size,
            stones,
            to_play: Stone::Black,
            dirty: true,
            revision: self
                .tsumego_session
                .as_ref()
                .map_or(1, |s| s.problem.revision + 1),
        };
        let preview = build_preview(&problem, &session_frame);

        if self.tsumego_active() {
            // A 局部研究 running is kept to come back to, as when it is left for 死活围墙.
            if self.tsumego_studying() {
                self.tsumego_park_study();
            }
            // Preserve the outer OriginSnapshot when capturing inside an existing session.
            let session = self.tsumego_session.as_mut().unwrap();
            let origin_komi = session.origin.komi;
            let rec = problem.to_record(origin_komi);
            session.mode = TsumegoMode::Frame;
            session.phase = TsumegoPhase::Editing;
            session.problem = problem;
            session.frame = session_frame;
            session.target.reset();
            session.preview = Some(preview);
            session.applied = None;
            self.clear_session_region();
            self.install_session_document(rec, origin_komi, false);
        } else {
            let origin = self.capture_origin_snapshot();
            let rec = problem.to_record(origin.komi);
            self.doc.record = Arc::new(rec);
            self.cursor = ROOT;
            self.sounds.clear();
            self.tsumego_session = Some(TsumegoSession {
                id: self.doc.id,
                target: target::Selection::setup(),
                proof_threats: [0; 2],
                reference: None,
                origin,
                mode: TsumegoMode::Frame,
                phase: TsumegoPhase::Editing,
                problem,
                frame: session_frame,
                preview: Some(preview),
                applied: None,
                study: None,
                kept_study: None,
                record_position: false,
            });
        }
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    // ------------------------------------------------------------------ 编题态 commands

    fn tsumego_toggle_stone(&mut self, point: Point, color: Stone) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing {
            return Ok(CommandResult::Unchanged);
        }
        if !session.problem.size.contains(point) {
            return Err(ApiError::new(
                ErrorKind::InvalidArgument,
                format!("point {point:?} is off the board"),
            ));
        }
        let idx = session.problem.size.index(point);
        let next = match session.problem.stones[idx] {
            Some(existing) if existing == color => None,
            _ => Some(color),
        };
        session.problem.stones[idx] = next;
        session.problem.mark_modified();
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    fn tsumego_set_stone(&mut self, point: Point, stone: Option<Stone>) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing {
            return Ok(CommandResult::Unchanged);
        }
        if !session.problem.size.contains(point) {
            return Err(ApiError::new(
                ErrorKind::InvalidArgument,
                format!("point {point:?} is off the board"),
            ));
        }
        let idx = session.problem.size.index(point);
        if session.problem.stones[idx] == stone {
            return Ok(CommandResult::Unchanged);
        }
        session.problem.stones[idx] = stone;
        session.problem.mark_modified();
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    fn tsumego_clear_problem(&mut self) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing || session.problem.is_empty() {
            return Ok(CommandResult::Unchanged);
        }
        session.problem.stones.fill(None);
        session.problem.mark_modified();
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    fn tsumego_set_to_play(&mut self, color: Stone) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing || session.problem.to_play == color {
            return Ok(CommandResult::Unchanged);
        }
        session.problem.to_play = color;
        session.problem.mark_modified();
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    fn tsumego_align_problem(&mut self, anchor: TsumegoAnchor) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing {
            return Ok(CommandResult::Unchanged);
        }
        let Some((min_x, max_x, min_y, max_y)) = session.problem.bbox() else {
            return Ok(CommandResult::Unchanged);
        };
        let bw = max_x - min_x + 1;
        let bh = max_y - min_y + 1;
        let (w, h) = (session.problem.size.width, session.problem.size.height);
        let (tx, ty) = match anchor {
            TsumegoAnchor::TopLeft => (0, 0),
            TsumegoAnchor::TopRight => (w - bw, 0),
            TsumegoAnchor::BottomLeft => (0, h - bh),
            TsumegoAnchor::BottomRight => (w - bw, h - bh),
            TsumegoAnchor::Center => ((w - bw) / 2, (h - bh) / 2),
        };
        let dx = i32::from(tx) - i32::from(min_x);
        let dy = i32::from(ty) - i32::from(min_y);
        if !session.problem.shift(dx, dy) {
            return Ok(CommandResult::Unchanged);
        }
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    fn tsumego_nudge_problem(&mut self, dx: i16, dy: i16) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase != TsumegoPhase::Editing {
            return Ok(CommandResult::Unchanged);
        }
        if !session.problem.shift(i32::from(dx), i32::from(dy)) {
            return Ok(CommandResult::Unchanged);
        }
        self.sync_editing_problem_doc()?;
        Ok(CommandResult::Done)
    }

    /// Writes the pure 原题面 to the editing working document through the document's single write
    /// path (bumping the root `stamp` and `revision`), refreshes the live preview and keeps
    /// engines paused.
    fn sync_editing_problem_doc(&mut self) -> Result<(), ApiError> {
        let (stones, to_play, preview) = {
            let session = self.tsumego_session.as_mut().expect("active tsumego session");
            session.target.reset();
            let preview = build_preview(&session.problem, &session.frame);
            session.preview = Some(preview.clone());
            (session.problem.stones.clone(), session.problem.to_play, preview)
        };
        let _ = preview;
        self.apply_edit(DocumentEdit::ReplaceWithPosition { stones, to_play })
            .map_err(|e| ApiError::new(ErrorKind::InvalidArgument, e.to_string()))?;
        self.cursor = ROOT;
        self.limit_stop = None;
        self.secondary_limit_stop = None;
        self.sync_engine();
        Ok(())
    }

    // ------------------------------------------------------------------ frame settings & phases

    fn tsumego_set_frame_settings(&mut self, settings: TsumegoFrameSettings) -> Result<CommandResult, ApiError> {
        if self.tsumego_session.as_ref().is_some_and(|s| s.phase == TsumegoPhase::Analyzing && s.applied.is_none()) {
            return Ok(CommandResult::Unchanged);
        }
        let Some(phase) = self.tsumego_session.as_ref().map(|s| s.phase) else {
            return Ok(CommandResult::Unchanged);
        };
        let size = self.tsumego_session.as_ref().unwrap().problem.size;
        let max_wall = max_wall_distance(size);
        if max_wall < MIN_WALL_DISTANCE
            || settings.wall_distance < MIN_WALL_DISTANCE
            || settings.wall_distance > max_wall
        {
            if phase == TsumegoPhase::Editing {
                if let Some(session) = &mut self.tsumego_session {
                    session.frame = settings;
                    session.preview = Some(TsumegoPreviewView::InvalidWallDistance {
                        min: MIN_WALL_DISTANCE,
                        max: max_wall,
                    });
                }
            }
            return Ok(CommandResult::TsumegoNotFramed {
                reason: TsumegoFrameFailure::InvalidWallDistance {
                    min: MIN_WALL_DISTANCE,
                    max: max_wall,
                },
            });
        }

        match phase {
            TsumegoPhase::Editing => {
                let changed = self.tsumego_session.as_ref().unwrap().frame != settings;
                if settings != self.config.tsumego.frame {
                    self.commit_config(|c| c.tsumego.frame = settings)?;
                }
                let session = self.tsumego_session.as_mut().unwrap();
                session.frame = settings;
                session.preview = Some(build_preview(&session.problem, &session.frame));
                Ok(if changed {
                    CommandResult::Done
                } else {
                    CommandResult::Unchanged
                })
            }
            TsumegoPhase::Analyzing => {
                let prev = self.tsumego_session.as_ref().unwrap().frame;
                if prev == settings {
                    return Ok(CommandResult::Unchanged);
                }

                // Toggling only `allow_box_only` keeps the framed stones, komi and trial
                // variations intact and only updates the `allow` search region.
                let geometry_same = prev.to_play == settings.to_play
                    && prev.attacker == settings.attacker
                    && prev.ko_threat == settings.ko_threat
                    && prev.wall_distance == settings.wall_distance;
                if geometry_same {
                    if settings != self.config.tsumego.frame {
                        self.commit_config(|c| c.tsumego.frame = settings)?;
                    }
                    let (attacker, komi, no_room, allow_points) = {
                        let session = self.tsumego_session.as_mut().unwrap();
                        session.frame = settings;
                        let applied = session.applied.as_ref().expect("applied frame in analyzing phase");
                        (
                            applied.attacker,
                            applied.komi,
                            applied.no_room.clone(),
                            applied.allow_points.clone(),
                        )
                    };
                    if settings.allow_box_only {
                        self.set_session_allow_region(allow_points, Some(BOX_ONLY_ALLOW_UNTIL));
                    } else {
                        self.clear_session_region();
                    }
                    self.sync_engine();
                    return Ok(CommandResult::TsumegoFrameApplied {
                        attacker,
                        komi,
                        no_room,
                        variations_reset: false,
                    });
                }

                // Re-derive strictly from the pure 原题面 so earlier wall stones never accumulate.
                let outcome = {
                    let session = self.tsumego_session.as_ref().unwrap();
                    build_frame(
                        session.problem.size,
                        &session.problem.stones,
                        session.problem.to_play == Stone::Black,
                        &frame_options(&settings),
                    )
                };
                let frame = match outcome {
                    FrameOutcome::Built(frame) => frame,
                    other => {
                        return Ok(CommandResult::TsumegoNotFramed {
                            reason: frame_failure(&other).unwrap(),
                        });
                    }
                };
                if settings != self.config.tsumego.frame {
                    self.commit_config(|c| c.tsumego.frame = settings)?;
                }
                let variations_reset = self.doc.record.has_children_of_root();
                self.tsumego_session.as_mut().unwrap().frame = settings;
                Ok(self.apply_derived_frame(frame, settings.allow_box_only, variations_reset))
            }
        }
    }

    fn tsumego_start_analysis(&mut self) -> Result<CommandResult, ApiError> {
        let Some(session) = self.tsumego_session.as_ref() else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase == TsumegoPhase::Analyzing {
            return Ok(CommandResult::Unchanged);
        }
        let settings = session.frame;
        let outcome = build_frame(
            session.problem.size,
            &session.problem.stones,
            session.problem.to_play == Stone::Black,
            &frame_options(&settings),
        );
        let frame = match outcome {
            FrameOutcome::Built(frame) => frame,
            other => {
                return Ok(CommandResult::TsumegoNotFramed {
                    reason: frame_failure(&other).unwrap(),
                });
            }
        };
        if settings != self.config.tsumego.frame {
            self.commit_config(|c| c.tsumego.frame = settings)?;
        }
        Ok(self.apply_derived_frame(frame, settings.allow_box_only, false))
    }

    fn apply_derived_frame(&mut self, frame: Frame, allow_box_only: bool, variations_reset: bool) -> CommandResult {
        let size = self.tsumego_session.as_ref().unwrap().problem.size;
        let to_play = if frame.black_to_play {
            Stone::Black
        } else {
            Stone::White
        };
        let applied = AppliedFrame::from_frame(&frame);
        let allow_points = applied.allow_points.clone();
        let attacker = applied.attacker;
        let komi = applied.komi;
        let no_room = applied.no_room.clone();

        let mut record = GameRecord::empty(size, komi);
        record
            .apply(&DocumentEdit::ReplaceWithPosition {
                stones: frame.stones,
                to_play,
            })
            .expect("derived frame fits board size");

        {
            let session = self.tsumego_session.as_mut().unwrap();
            session.phase = TsumegoPhase::Analyzing;
            session.preview = None;
            session.applied = Some(applied);
        }

        self.install_session_document(record, komi, true);
        self.paused = false;
        self.limit_stop = None;
        self.limit_search = None;
        self.secondary_limit_stop = None;
        self.side_hold = None;
        self.empty_board_resumed = None;
        if allow_box_only {
            self.set_session_allow_region(allow_points, Some(BOX_ONLY_ALLOW_UNTIL));
        } else {
            self.clear_session_region();
        }
        self.sync_engine();

        CommandResult::TsumegoFrameApplied {
            attacker,
            komi,
            no_room,
            variations_reset,
        }
    }

    fn tsumego_switch_to_editing(&mut self) -> Result<CommandResult, ApiError> {
        let Some(session) = &mut self.tsumego_session else {
            return Ok(CommandResult::Unchanged);
        };
        if session.phase == TsumegoPhase::Editing {
            return Ok(CommandResult::Unchanged);
        }
        let origin_komi = session.origin.komi;
        let rec = session.problem.to_record(origin_komi);
        let preview = build_preview(&session.problem, &session.frame);
        session.phase = TsumegoPhase::Editing;
        session.preview = Some(preview);
        session.applied = None;

        self.clear_session_region();
        self.install_session_document(rec, origin_komi, false);
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    /// Installs a freshly derived working document inside the active 死活分析 session with a new
    /// document id and clean session analysis stores, leaving the outer snapshot untouched.
    fn install_session_document(&mut self, record: GameRecord, komi: f64, komi_changed: bool) {
        let prev_id = self.doc.id;
        let id = self.next_doc;
        self.next_doc += 1;
        self.made = Some((prev_id, id));
        self.doc = Document {
            id,
            record: Arc::new(record),
            format: None,
            path: None,
            revision: 0,
            saved_revision: None,
            origin_name: None,
        };
        self.cursor = ROOT;
        self.komi = komi;
        self.komi_changed = komi_changed;
        self.sounds.clear();
        self.editing = Editing::default();
        self.priority_points.clear();
        self.priority_engine = None;
        self.priority_at = None;
        self.problem_mark = None;
        self.reset_analysis();
        self.tree_sent_for = None;
    }

    // ------------------------------------------------------------------ exit & keep

    fn tsumego_exit(&mut self, discard: Option<TsumegoProblemTag>) -> Result<CommandResult, ApiError> {
        let Some(session) = self.tsumego_session.as_ref() else {
            return Ok(CommandResult::Unchanged);
        };
        // Unsaved 原题面 is dropped only on an answer about this very problem: an answer given for
        // an earlier session or revision asks again instead of discarding newer edits. From
        // 局部研究, 返回原谱 asks nothing, but an answer it brings must still be about this problem.
        let answered = session.study.is_none() || discard.is_some();
        if answered && session.problem.dirty && discard != Some(session.problem_tag()) {
            return Ok(session.discard_question());
        }
        self.tsumego_restore_origin();
        Ok(CommandResult::Done)
    }

    /// Atomically restores every field saved in [`OriginSnapshot`] and resyncs engines.
    pub(super) fn tsumego_restore_origin(&mut self) {
        let Some(session) = self.tsumego_session.take() else {
            return;
        };
        let origin = session.origin;
        let prev_doc_id = self.doc.id;

        self.doc = origin.doc;
        self.cursor = origin.cursor;
        self.komi = origin.komi;
        self.komi_changed = origin.komi_changed;
        self.start_komi = origin.start_komi;
        self.draw_bias = origin.draw_bias;
        let analysis_stale = self.restore_rules_context(origin.rules);
        self.paused = origin.paused;
        self.limit_stop = origin.limit_stop;
        self.limit_search = origin.limit_search;
        self.secondary_limit_stop = origin.secondary_limit_stop;
        self.side_hold = origin.side_hold;
        self.empty_board_resumed = origin.empty_board_resumed;
        self.analyze_black = origin.analyze_black;
        self.analyze_white = origin.analyze_white;
        self.search = origin.search;
        self.store = origin.store;
        self.secondary_store = origin.secondary_store;
        if analysis_stale {
            self.reset_analysis();
        }
        self.editing = origin.editing;
        self.scoring = origin.scoring;
        self.pk_board = origin.pk_board;
        self.kata_board = origin.kata_board;
        self.priority_points = origin.priority_points;
        self.priority_engine = origin.priority_engine;
        self.priority_at = origin.priority_at;
        self.problem_mark = origin.problem_mark;
        self.sounds.clear();
        self.made = Some((prev_doc_id, self.doc.id));
        self.tree_sent_for = None;
        self.sync_engine();
    }

    fn tsumego_keep_on_main_board(&mut self) -> Result<CommandResult, ApiError> {
        self.end_balancing();
        let Some(session) = self.tsumego_session.take() else {
            return Ok(CommandResult::Unchanged);
        };
        let origin = session.origin;
        let prev_doc_id = self.doc.id;

        match session.phase {
            TsumegoPhase::Analyzing => {
                // Keep the framed working record (including trial variations, frame komi and any
                // analysis accumulated during the session) as a fresh unsaved main record.
                self.doc.format = None;
                self.doc.path = None;
                self.doc.origin_name = None;
                self.doc.revision = self.doc.revision.max(1);
                self.doc.saved_revision = None;
                if session.mode == TsumegoMode::LocalStudy {
                    // A study's record is the real game's position: it keeps the game komi, never
                    // a 平衡贴目.
                    self.tsumego_keep_study_komi(origin.komi, origin.komi_changed);
                } else {
                    self.komi_changed = true;
                }
                self.clear_session_region();
            }
            TsumegoPhase::Editing => {
                // Keep the pure 原题面 (no wall/ko stones) as a fresh unsaved main record and
                // restore pre-session pause state.
                let pure = session.problem.to_record(origin.komi);
                self.doc.record = Arc::new(pure);
                self.doc.format = None;
                self.doc.path = None;
                self.doc.origin_name = None;
                self.doc.revision = self.doc.revision.max(1);
                self.doc.saved_revision = None;
                self.cursor = ROOT;
                self.komi = origin.komi;
                self.komi_changed = origin.komi_changed;
                self.paused = origin.paused;
                self.clear_session_region();
                self.reset_analysis();
            }
        }

        // The original pre-session record goes onto the standard undo stack so UndoEdit can still
        // recover it, with the analysis of both engines it had.
        let analysis = KeptAnalysis {
            primary: origin.store,
            secondary: origin.secondary_store,
            komi: origin.komi,
            rules: origin.target_rules,
            rules_revision: origin.rules.rules_revision,
        };
        let record = Arc::unwrap_or_clone(origin.doc.record);
        self.editing = Editing::with_undo(record, origin.cursor, analysis, Arc::make_mut(&mut self.doc.record));
        self.made = Some((prev_doc_id, self.doc.id));
        self.tree_sent_for = None;
        self.sounds.clear();
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    /// 抓取死活题 参数设置 确定: each value within its range ([`CaptureSettings::out_of_range`]);
    /// Java kept whatever integers were typed.
    pub fn set_capture_settings(&mut self, settings: CaptureSettings) -> Result<bool, ApiError> {
        if let Some(bad) = settings.out_of_range() {
            return Err(capture_range_error(bad));
        }
        self.store_capture_settings(settings)
    }

    /// The calibration's 识别灵敏度 kept for the next picture: only 灵敏度 is checked and changed,
    /// so a 参数设置 value kept from before the ranges stays as it was and does not hold it back.
    pub fn set_capture_sensitivity(&mut self, sensitivity: i32) -> Result<bool, ApiError> {
        if let Some(bad) = (CaptureSettings { sensitivity, ..CaptureSettings::default() }).out_of_range() {
            return Err(capture_range_error(bad));
        }
        self.store_capture_settings(CaptureSettings { sensitivity, ..self.config.tsumego.capture })
    }

    fn store_capture_settings(&mut self, settings: CaptureSettings) -> Result<bool, ApiError> {
        if self.config.tsumego.capture == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.tsumego.capture = settings)?;
        Ok(true)
    }

    /// 自定义工具栏 > 死活.
    pub fn set_tsumego_button_shown(&mut self, shown: bool) -> Result<bool, ApiError> {
        if self.config.tsumego.show_button == shown {
            return Ok(false);
        }
        self.commit_config(|c| c.tsumego.show_button = shown)?;
        Ok(true)
    }

    /// 抓取前隐藏主窗口 (`None`: as the displays suggest).
    pub fn set_capture_hide_main_window(&mut self, hide: Option<bool>) -> Result<bool, ApiError> {
        if self.config.tsumego.hide_main_window == hide {
            return Ok(false);
        }
        self.commit_config(|c| c.tsumego.hide_main_window = hide)?;
        Ok(true)
    }

    /// 抓取死活题's thresholds, for the platform capture.
    pub fn capture_settings(&self) -> CaptureSettings {
        self.config.tsumego.capture
    }
}

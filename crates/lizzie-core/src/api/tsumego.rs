//! 死活分析 (tsumego analysis) reversible session commands, results and view projection.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::record::{BoardSize, Point, Stone};
use crate::settings::TsumegoFrameSettings;
use crate::tsumego::capture::CapturedProblem;

/// Working mode of a 死活分析 session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoMode {
    /// 死活围墙: pure 原题面 separated from enclosing wall parameters.
    Frame,
    /// 局部研究: the whole real position kept, the engine's search confined to the chosen local
    /// regions, with a session-only move depth, side to play and 平衡贴目.
    LocalStudy,
}

/// Phase within 死活围墙 mode; 局部研究 is always [`TsumegoPhase::Analyzing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoPhase {
    /// 编题态: analysis paused, pure 原题面 shown with live translucent frame preview.
    Editing,
    /// 分析态: variations on a framed board, an original-board trial or a local study.
    Analyzing,
}

/// Five quick-alignment anchors for 原题面 in 编题态.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

/// Which 原题面 a discard question is about: the session and the problem's revision when asked.
/// A discard answered for it drops only that problem, never one edited or started since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TsumegoProblemTag {
    pub session: u64,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum TsumegoPick {
    Replace,
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoTargetStatus {
    Ready,
    Changed,
    Outside,
    Captured,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ProofNodeKind {
    Witness, Replies, Captured, TwoEyes, SekiFills, Punishment,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum ProofStep {
    Play { color: Stone, point: Point },
    Pass { color: Stone },
    Threat { color: Stone, remaining: u8, unlocks: Point },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct ProofBranch {
    pub path: Vec<u16>,
    pub trail: Vec<ProofStep>,
    pub kind: ProofNodeKind,
    pub choices: Vec<ProofStep>,
    pub trial: Option<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoProofStatus {
    Running, Alive, Dead, Seki, Nodes, Depth, Boundary, History, Rules, Unsettled, Stopped, Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoProofView {
    pub branch: Option<ProofBranch>,
    pub task: String,
    pub used: u32,
    pub limit: u32,
    pub status: TsumegoProofStatus,
    pub snapback: bool,
    pub threat_first: bool,
    pub first: Option<Point>,
}

/// Local verification on the original board. The inclusive range is not a board edge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoTargetView {
    pub black_threats: u8,
    pub white_threats: u8,
    pub proof: Option<TsumegoProofView>,
    pub version: String,
    pub status: TsumegoTargetStatus,
    pub picking: Option<TsumegoPick>,
    pub from: Point,
    pub to: Point,
    pub to_play: Stone,
    pub color: Option<Stone>,
    pub anchors: Vec<Point>,
    pub stones: Vec<Point>,
    pub liberties: Vec<Point>,
}

/// Commands for the reversible 死活分析 session.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "op")]
pub enum TsumegoCommand {
    SetProofThreats { version: String, black: u8, white: u8 },
    StartProof { version: String, task: String, limit: u32 },
    StopProof { version: String, task: String },
    TryProof { version: String, task: String },
    BrowseProof { version: String, task: String, path: Option<Vec<u16>> },
    TryBranch { version: String, task: String, path: Vec<u16> },
    ReadPosition { version: String, confirmed: bool },
    ReadReplies { version: String, confirmed: bool },
    DeepRead { version: String, confirmed: bool, visits: u32, #[serde(rename = "afterFirst")] after_first: bool },
    SelectReply { version: String, point: Point },
    StopReading { version: String },
    SetImportReading { version: String, remote: bool, enabled: bool },
    SkipImportReading { version: String },
    ImportProblem { problem: CapturedProblem, discard: Option<TsumegoProblemTag>, version: String, skip: bool },
    SelectReading { version: String, point: Point },
    TryReading { version: String, point: Point },
    /// Requests AI reference from the running foreground KataGo for this target position.
    RequestReference { version: String },
    /// Tries a local candidate currently shown for this version and `NodeAnalysisView.engine`.
    TryReference { version: String, engine: String, point: Point },
    PickTarget { picking: Option<TsumegoPick>, version: String },
    SelectTarget { point: Point, version: String },
    ClearTarget { version: String },
    /// Smart entry into 死活分析 from the current board position:
    /// - Empty board → enters 编题态 (empty 原题面).
    /// - Local position that can be framed → enters 编题态 with live preview.
    /// - Full-board position touching all four edges → enters 局部研究 on it
    ///   ([`TsumegoEnterOutcome::LocalStudy`]).
    Enter,
    /// Enters 局部研究 on the current position (the 局部研究 menu item and function search).
    EnterLocalStudy,
    /// Whether a captured or imported problem could enter now, asked before a picture is
    /// calibrated: outside a session `Done` when [`Self::EnterCaptured`] would enter, else the
    /// refusal it would give (a game, engine match, AI 陪练, 整盘精析 or Gomoku record); inside one
    /// `Done`, or `TsumegoNeedsDiscardConfirmation` naming 原题面 when it has unsaved edits.
    CheckImport,
    /// Enters (or replaces the pure 原题面 inside) 死活分析 编题态 with a captured problem,
    /// preserving any outer pre-session snapshot and marking 原题面 dirty. Unsaved 原题面 is
    /// replaced only when `discard` names it as it is now; otherwise nothing changes and the
    /// answer is `TsumegoNeedsDiscardConfirmation` naming it.
    EnterCaptured { problem: CapturedProblem, discard: Option<TsumegoProblemTag> },
    /// 编题态 stone toggle: empty → place `color`; same `color` → remove; opposite colour → overwrite.
    ToggleProblemStone { point: Point, color: Stone },
    /// 编题态 explicit stone write (`Some` places/overwrites, `None` erases).
    SetProblemStone { point: Point, stone: Option<Stone> },
    /// 编题态: clears all stones from 原题面.
    ClearProblem,
    /// 编题态: sets the side to play of 原题面.
    SetProblemToPlay { color: Stone },
    /// 编题态: aligns all 原题面 stones to one of the 5 board anchors without losing stones.
    AlignProblem { anchor: TsumegoAnchor },
    /// 编题态: shifts all 原题面 stones by `(dx, dy)` when every stone stays inside the board.
    NudgeProblem { dx: i16, dy: i16 },
    /// Updates 死活围墙 parameters:
    /// - In 编题态: validates `wall_distance` explicitly, persists valid choices and updates the
    ///   live preview (invalid wall distances return `TsumegoNotFramed` without overwriting saved
    ///   settings).
    /// - In 分析态: rebuilds from pure 原题面 (never accumulating prior wall stones), updates
    ///   围墙贴目 and optional `allow_box_only` search region, and reports whether trial variations
    ///   were reset. Toggling only `allow_box_only` preserves current variations.
    SetFrameSettings { settings: TsumegoFrameSettings },
    /// Transitions from 编题态 to 分析态: derives the framed working document from pure 原题面
    /// and current frame settings, applies 围墙贴目, applies optional `allow_box_only` search
    /// region covering the problem interior and placed ko-threat points, and resumes analysis.
    StartAnalysis,
    /// Transitions from 分析态 back to 编题态 to edit 原题面 without losing it; pauses analysis.
    SwitchToEditing,
    /// 保留到主棋盘: ends the session and adopts the current session content (working record with
    /// trial variations in 分析态, pure 原题面 in 编题态) as the main workbench record, pushing the
    /// pre-session record onto the standard undo stack and marking the adopted record unsaved.
    KeepOnMainBoard,
    /// 返回原谱: exits the session and atomically restores the pre-session document, cursor,
    /// komi, rules context, pause state, search region and primary/secondary analysis caches.
    /// When 原题面 has unsaved edits or comes from an unsaved capture, `discard` must name that
    /// problem as a `TsumegoNeedsDiscardConfirmation` named it; otherwise (none, or an answer
    /// given for an earlier problem) the session stays and the result asks again.
    Exit { discard: Option<TsumegoProblemTag> },
    /// 仅导出原题面 SGF via the save chooser (available in both 编题态 and 分析态).
    ExportProblemSgf { suggested_name: String },
    /// 仅导出原题面 SGF to an explicit path (after overwrite confirmation or automation).
    ExportProblemSgfTo { path: String },
    /// The bar's mode switch (and 隔离为纯净死活题, which is the switch to [`TsumegoMode::Frame`]):
    /// - 局部研究 → 死活围墙: with chosen regions, the stones inside them at the shown position
    ///   become 原题面; without, the shown position does when a frame can be built from it,
    ///   else `TsumegoStudyNeedsRegion`. Either way 编题态 opens and the 局部研究 (regions, depth,
    ///   平衡贴目, side to play, trial tree and its analysis) is kept to come back to.
    /// - 死活围墙 → 局部研究: back to the kept 局部研究, or a new one on the original record's
    ///   position when the session began on one; both drop 原题面, so unsaved edits need `discard`
    ///   naming it as [`TsumegoCommand::Exit`] does. A session begun on an empty board or a
    ///   captured problem studies the current 原题面 instead, which stays the session's.
    SwitchMode { mode: TsumegoMode, discard: Option<TsumegoProblemTag> },
    /// 局部研究: adds the rectangle between two corners to the chosen regions (框选 / 追加区域).
    AddStudyRegion { from: Point, to: Point },
    /// 局部研究: 撤回上一块区域.
    UndoStudyRegion,
    /// 局部研究: 清除区域.
    ClearStudyRegions,
    /// 局部研究: how many moves the `allow` regions bind (`1`, `4`, `8`, `999` or custom, 1–999);
    /// the user's 强制计算区域 defaults stay as they are.
    SetStudyDepth { depth: u32 },
    /// 局部研究: 切换先手. The study starts again from its start position with the other side to
    /// play; trial moves go, the original record is untouched.
    FlipStudyToPlay,
    /// 局部研究: 平衡贴目 / 重新平衡. Sets and locks the komi that brings the current position's
    /// KataGo `scoreLead` to zero (rounded to the nearest `x.5`, within ±150). Without a lead yet
    /// it analyses until the first one arrives (`balancing` in the view; [`Self::CancelBalanceKomi`]).
    BalanceKomi,
    /// 局部研究: stops waiting for the lead 平衡贴目 asked for.
    CancelBalanceKomi,
    /// 局部研究: the komi typed into the bar, locked like a balanced one.
    SetStudyKomi { komi: f64 },
    /// 局部研究: back to the original game komi.
    ResetStudyKomi,
}

/// Structured outcome of [`TsumegoCommand::Enter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum TsumegoEnterOutcome {
    /// Entered 编题态 from an empty board.
    EditingEmpty,
    /// Entered 编题态 from a local position with live preview projection.
    EditingLocal,
    /// Entered 局部研究: [`TsumegoCommand::EnterLocalStudy`], or [`TsumegoCommand::Enter`] on a
    /// position whose stones reach all four edges (no 死活围墙 fits the whole board).
    LocalStudy,
    /// Board is too small (`max < min`) to build any 死活围墙.
    BoardTooSmall { min: i32, max: i32 },
}

/// Live pure-function 死活围墙 preview computed from 原题面 and current frame settings in 编题态.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "status")]
pub enum TsumegoPreviewView {
    /// A valid frame preview is ready to draw over 原题面.
    Ready {
        /// Row-major translucent ghost stones added by the frame (wall, territory, ko threats);
        /// `None` on original problem intersections and empty points.
        ghost_stones: Vec<Option<Stone>>,
        /// Actual attacker colour resolved for this preview.
        attacker: Stone,
        /// Effective side to play after applying `frame.to_play`.
        to_play: Stone,
        /// Computed 围墙贴目 (frame komi).
        komi: f64,
        /// Requested ko-threat sides with no legal placement, attacker first.
        no_room: Vec<Stone>,
        /// Problem interior intersections strictly inside the enclosing wall.
        problem_points: Vec<Point>,
        /// Placed ko-threat intersections.
        ko_threat_points: Vec<Point>,
    },
    /// 原题面 has no stones yet.
    EmptyBoard,
    /// Stones plus the required wall gap reach all four board edges.
    AllEdgesTouched { attacker: Stone },
    /// `wall_distance` is outside `[min, max]` for the board size (`max < min` means board too small).
    InvalidWallDistance { min: i32, max: i32 },
}

/// Metadata of the currently active frame in 分析态.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TsumegoAppliedFrameView {
    pub attacker: Stone,
    pub to_play: Stone,
    pub komi: f64,
    pub no_room: Vec<Stone>,
    pub allow_box_only: bool,
    pub problem_points: Vec<Point>,
    pub ko_threat_points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ReadingStatus {
    Idle,
    Busy,
    Offline,
    Unsupported,
    NoMoves,
    History,
    Running,
    Complete,
    Stopped,
    Failed,
    Restoring,
    Outside,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ReadingRanking {
    Ordinary,
    Target,
    Multiple,
    Uncertain,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ReadingEnd {
    Seven,
    Short,
    Pass,
    Illegal,
    Outside,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ReadingMove {
    pub point: Point,
    pub rank: u32,
    pub visits: u32,
    pub pv: Vec<Point>,
    pub end: ReadingEnd,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReadingView {
    pub version: String,
    pub status: ReadingStatus,
    pub source: String,
    pub remote: bool,
    pub from: Option<Point>,
    pub to: Option<Point>,
    pub to_play: Stone,
    pub visits: u32,
    pub pass: bool,
    pub ranking: ReadingRanking,
    pub candidates: Vec<ReadingMove>,
    pub selected: Option<ReadingMove>,
    pub budget: u32,
    pub after_first: bool,
    pub replies: Vec<ReadingMove>,
    pub reply: Option<ReadingMove>,
}

/// Projection of an active 死活分析 session (`None` outside 死活分析).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TsumegoSessionView {
    pub target: Option<TsumegoTargetView>,
    /// The foreground engine failed or could not analyse the current reference position.
    pub reference_error: bool,
    pub mode: TsumegoMode,
    pub phase: TsumegoPhase,
    pub board_size: BoardSize,
    pub problem_to_play: Stone,
    pub problem_stone_count: u32,
    pub problem_dirty: bool,
    pub frame: TsumegoFrameSettings,
    pub wall_distance_min: i32,
    pub wall_distance_max: i32,
    pub preview: Option<TsumegoPreviewView>,
    pub applied: Option<TsumegoAppliedFrameView>,
    pub has_variations: bool,
    pub origin_komi: f64,
    /// 局部研究 as it stands (in [`TsumegoMode::LocalStudy`]).
    pub study: Option<TsumegoStudyView>,
    /// In 死活围墙: a 局部研究 is kept to come back to (the session left it for 死活围墙).
    pub study_kept: bool,
    pub reading: Option<ReadingView>,
}

/// One rectangle chosen in 局部研究, corners inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoStudyRegion {
    pub from: Point,
    pub to: Point,
}

/// Why 平衡贴目 cannot read a lead from the foreground engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoBalanceUnavailable {
    /// No foreground engine runs.
    NoEngine,
    /// The foreground engine is not KataGo, which reports `scoreLead`.
    NotKataGo,
}

/// Projection of 局部研究.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TsumegoStudyView {
    /// The chosen regions in the order they were added (撤回上一块区域 takes the last).
    pub regions: Vec<TsumegoStudyRegion>,
    /// How many moves the regions bind.
    pub depth: u32,
    /// The side to play at the study's start; `origin_to_play` is the record's.
    pub to_play: Stone,
    pub origin_to_play: Stone,
    /// The komi the engine analyses with; the record keeps `origin_komi`.
    pub komi: f64,
    /// A 平衡贴目 (or a typed komi) is locked in place of the game komi.
    pub komi_locked: bool,
    /// 平衡贴目 waits for the first lead of the current position.
    pub balancing: bool,
    /// Why 平衡贴目 is greyed; `None` while the foreground engine is KataGo.
    pub balance_unavailable: Option<TsumegoBalanceUnavailable>,
}

/// Snapshot for the import question and panel. A grant never travels back from the UI.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportReadingView {
    pub version: String,
    pub local: bool,
    pub remote: bool,
    /// None for an unknown route, empty for verified local, otherwise a safe destination.
    pub destination: Option<String>,
    pub automatic: bool,
    pub can_skip: bool,
    pub changed: bool,
}

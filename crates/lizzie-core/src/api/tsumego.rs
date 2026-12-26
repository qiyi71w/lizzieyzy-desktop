//! 死活分析 (tsumego analysis) reversible session commands, results and view projection.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::record::{BoardSize, NodeId, Point, Stone};
use crate::settings::TsumegoFrameSettings;
use crate::tsumego::capture::CapturedProblem;

/// Working mode of a 死活分析 session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoMode {
    /// Solving a problem: 试下 and 改题 of a pure 原题面, with or without 死活围墙.
    Frame,
    /// 局部研究: the whole real position kept, the engine's search confined to the chosen local
    /// regions, with a session-only move depth, side to play and 平衡贴目.
    LocalStudy,
}

/// What a session does now; 局部研究 is always [`TsumegoPhase::Analyzing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoPhase {
    /// 改题: 原题面 is edited and nothing is analysed.
    Editing,
    /// 试下, on the problem alone or inside its wall, or a local study.
    Analyzing,
}

/// Five quick-alignment anchors for 原题面 in 改题.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

/// How the selected chains stand on the shown position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoTargetStatus {
    Ready,
    /// 原题面 or its first player changed; the selection went.
    Changed,
    /// A selected stone is not played yet on this line; the selection waits there. The chains
    /// that are on the board keep their marks.
    Unplayed,
    /// The position does not come from 原题面 by moves inside the range.
    Outside,
    /// Every selected chain was captured.
    Captured,
}

/// Why a stone clicked in 选棋块 left the selection as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoTargetRefusal {
    /// The selected chains have the other colour.
    OtherColor,
    /// They do, and the moves that placed them are not shown on this board.
    OtherColorHidden,
    /// It belongs to the wall, not to 原题面.
    Wall,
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
    /// 选棋块: a click on the board selects or drops a chain and plays nothing.
    pub picking: bool,
    pub from: Point,
    pub to: Point,
    pub to_play: Stone,
    pub color: Option<Stone>,
    /// One stone of each selected chain on the shown position; `color` holds while any chain is
    /// selected, shown here or not.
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
    /// Plays a candidate shown for this version, if it is still offered.
    PlayCandidate { version: String, point: Point },
    /// Starts or ends 选棋块. The selection and its proof stay.
    PickTarget { picking: bool, version: String },
    /// 选棋块: selects the chain at `point`, or drops it when it is selected.
    SelectTarget { point: Point, version: String },
    /// Smart entry into 死活分析 from the current board position:
    /// - Empty board → enters 改题 (empty 原题面).
    /// - Local position → enters 试下 and analyses it.
    /// - Full-board position touching all four edges → enters 局部研究 on it
    ///   ([`TsumegoEnterOutcome::LocalStudy`]).
    Enter,
    /// 局部研究 (the menu item and function search, and 返回局部研究). On a record: enters it on the
    /// current position. While a problem is solved: back to the study that waits
    /// (`study_kept`), else a new one of the record position the session began on, or of 原题面
    /// when it began on none; the problem becomes 上一题.
    EnterLocalStudy,
    /// Whether a captured or imported problem could enter now, asked before a picture is
    /// calibrated: `Done` when [`Self::EnterCaptured`] would enter, else the refusal it would give
    /// (a game, engine match, AI 陪练, 整盘精析 or Gomoku record).
    CheckImport,
    /// Enters 死活分析 with a captured problem, or replaces the problem of the session, which
    /// becomes 上一题: into 试下, or 改题 when it has no stones. The record set aside stays.
    EnterCaptured { problem: CapturedProblem },
    /// 回到上一题: the problem last left or replaced, with its moves, position, wall and
    /// parameters, analysing, or in 改题 as it was left. In a session the current problem becomes
    /// 上一题; on a record a session begins. `Unchanged` without one
    /// (`WorkbenchView::previous_problem`).
    PreviousProblem,
    /// 改题 stone toggle: empty → place `color`; same `color` → remove; opposite colour → overwrite.
    ToggleProblemStone { point: Point, color: Stone },
    /// 改题 explicit stone write (`Some` places/overwrites, `None` erases).
    SetProblemStone { point: Point, stone: Option<Stone> },
    /// 改题: clears all stones from 原题面.
    ClearProblem,
    /// Sets the first player of 原题面, which the wall, the verification and the analysis all go
    /// by. In 试下 the moves go and it begins again, as after 改题.
    SetProblemToPlay { color: Stone },
    /// 改题: aligns all 原题面 stones to one of the 5 board anchors without losing stones.
    AlignProblem { anchor: TsumegoAnchor },
    /// 改题: shifts all 原题面 stones by `(dx, dy)` when every stone stays inside the board.
    NudgeProblem { dx: i16, dy: i16 },
    /// 试下: updates 死活围墙's parameters. A wall in place is rebuilt from pure 原题面 (never
    /// accumulating prior wall stones), and the trial goes on as with [`Self::SetWall`]. A wall
    /// in place that would not fit with them, or a distance out of range, changes nothing.
    SetFrameSettings { settings: TsumegoFrameSettings },
    /// 试下: 加围墙 or 去掉围墙. The moves are played again on the new board: one it does not allow
    /// is not shown, nor what follows it ([`TsumegoTrailView::hidden`]), until a board allows it.
    /// The position stays, or goes back to the last move that holds. A stopped analysis stays
    /// stopped. A wall that does not fit changes nothing.
    SetWall { on: bool },
    /// 试下 → 改题. The trial moves and the wall wait for [`Self::FinishProblem`].
    EditProblem,
    /// 改题 → 试下, analysing: with the moves (those not shown included) and position as they were
    /// when 原题面 and its first player are, else from the start. Refused on an empty 原题面.
    FinishProblem,
    /// 保留到主棋盘: ends the session and adopts the current session content (working record with
    /// trial variations in 试下, pure 原题面 in 改题) as the main workbench record, pushing the
    /// pre-session record onto the standard undo stack and marking the adopted record unsaved.
    KeepOnMainBoard,
    /// 返回原谱: exits the session and atomically restores the pre-session document, cursor,
    /// komi, rules context, pause state, search region and primary/secondary analysis caches. The
    /// problem becomes 上一题.
    Exit,
    /// 仅导出原题面 SGF via the save chooser (available in both 试下 and 改题).
    ExportProblemSgf { suggested_name: String },
    /// 仅导出原题面 SGF to an explicit path (after overwrite confirmation or automation).
    ExportProblemSgfTo { path: String },
    /// 隔离为死活题, in 局部研究: with chosen regions, the stones inside them at the shown position
    /// become 原题面; without, the shown position does when a wall fits the whole board (or it has
    /// no stones and a wall could), else `TsumegoStudyNeedsRegion`. It is then played on and
    /// analysed (with no stones, 改题 opens), and the study (regions, depth, komi, side to play,
    /// trial tree and its analysis) waits for [`Self::EnterLocalStudy`].
    IsolateProblem,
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
    /// 局部研究: the komi typed into the panel, locked like a balanced one.
    SetStudyKomi { komi: f64 },
    /// 局部研究: back to the original game komi.
    ResetStudyKomi,
}

/// Structured outcome of [`TsumegoCommand::Enter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum TsumegoEnterOutcome {
    /// Entered 改题 from an empty board.
    EditingEmpty,
    /// Entered 试下 on a local position.
    Trial,
    /// Entered 局部研究: [`TsumegoCommand::EnterLocalStudy`], or [`TsumegoCommand::Enter`] on a
    /// position whose stones reach all four edges (no 死活围墙 fits the whole board).
    LocalStudy,
    /// Board is too small (`max < min`) to build any 死活围墙.
    BoardTooSmall { min: i32, max: i32 },
}

/// Metadata of the wall in place.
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

/// How the foreground engine stands with the shown position of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TsumegoAnalysis {
    Running,
    /// The user stopped it.
    Stopped,
    /// A time or visit limit stopped it here; another position is analysed again.
    Limit,
    /// The engine is starting or taking the record's rules.
    Starting,
    NoEngine,
    /// The foreground engine failed.
    Failed,
    /// It refused this position.
    Rejected,
    /// It analyses another game, or nothing at all.
    Unsuitable,
    /// It could not be given the record's rules.
    Rules,
    /// The analysis has to keep to some points, which this engine cannot do.
    Unrestricted,
    /// 计算范围 holds no legal move.
    NoMoves,
    /// Another task holds it.
    Busy,
}

/// A move played in 试下.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoTrailMove {
    pub node: NodeId,
    pub color: Stone,
    /// `None` for a pass.
    pub point: Option<Point>,
}

/// One move of the selected line, and what else was played in its place (另试).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoTrailStep {
    pub played: TsumegoTrailMove,
    pub others: Vec<TsumegoTrailMove>,
}

/// 手顺: the whole selected line of 试下, the moves after the shown position included.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TsumegoTrailView {
    pub steps: Vec<TsumegoTrailStep>,
    /// How many of `steps` the shown position has; 0 shows the problem.
    pub shown: u32,
    /// How many moves, of every variation, the board shown does not allow: they were played with
    /// another wall or without one, and come back with a board that allows them.
    pub hidden: u32,
}

/// Projection of an active 死活分析 session (`None` outside 死活分析).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TsumegoSessionView {
    pub target: Option<TsumegoTargetView>,
    /// None in 改题.
    pub analysis: Option<TsumegoAnalysis>,
    /// In 试下.
    pub trail: Option<TsumegoTrailView>,
    /// 试下: the engine reported on the shown position, but no move that can be offered.
    pub nothing_to_offer: bool,
    pub mode: TsumegoMode,
    pub phase: TsumegoPhase,
    /// Another number for each problem or study that takes the place of the one before in this
    /// session; a wall, 改题 and a new start keep it.
    #[ts(type = "number")]
    pub turn: u64,
    pub board_size: BoardSize,
    pub problem_to_play: Stone,
    pub problem_stone_count: u32,
    pub frame: TsumegoFrameSettings,
    pub wall_distance_min: i32,
    pub wall_distance_max: i32,
    pub applied: Option<TsumegoAppliedFrameView>,
    /// Trial moves were played (in 改题: they wait).
    pub has_variations: bool,
    pub origin_komi: f64,
    /// Whether a move has been played up to the saved cursor, regardless of later variations.
    pub origin_has_moves: bool,
    /// 局部研究 as it stands (in [`TsumegoMode::LocalStudy`]).
    pub study: Option<TsumegoStudyView>,
    /// While a problem is solved: a 局部研究 of this session waits to be returned to, whichever way
    /// it was left for a problem (隔离为死活题, an import or 回到上一题).
    pub study_kept: bool,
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
    /// 双引擎模式's secondary engine cannot be kept to the regions, so it does not analyse.
    pub secondary_unrestricted: bool,
}

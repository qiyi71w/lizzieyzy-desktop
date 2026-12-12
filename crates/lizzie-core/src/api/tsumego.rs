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
}

/// Phase within 死活围墙 mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoPhase {
    /// 编题态: analysis paused, pure 原题面 shown with live translucent frame preview.
    Editing,
    /// 分析态: derived framed document active, 围墙贴目 applied, engine analysing.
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

/// Commands for the reversible 死活分析 session.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "op")]
pub enum TsumegoCommand {
    /// Smart entry into 死活分析 from the current board position:
    /// - Empty board → enters 编题态 (empty 原题面).
    /// - Local position that can be framed → enters 编题态 with live preview.
    /// - Full-board position touching all four edges → leaves the record untouched and returns
    ///   `TsumegoEntered` with [`TsumegoEnterOutcome::AllEdgesTouched`] (never silent).
    Enter,
    /// Enters (or replaces the pure 原题面 inside) 死活分析 编题态 with a captured problem,
    /// preserving any outer pre-session snapshot and marking 原题面 dirty.
    EnterCaptured { problem: CapturedProblem },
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
    /// 保留到主棋盘: ends the session and adopts the current session content (framed record with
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
}

/// Structured outcome of [`TsumegoCommand::Enter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum TsumegoEnterOutcome {
    /// Entered 编题态 from an empty board.
    EditingEmpty,
    /// Entered 编题态 from a local position with live preview projection.
    EditingLocal,
    /// Position touches all four edges and cannot be framed as a whole; the original record stays
    /// untouched so callers can show a clear prompt or transition into 局部研究.
    AllEdgesTouched { attacker: Stone },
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

/// Projection of an active 死活分析 session (`None` outside 死活分析).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TsumegoSessionView {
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
}

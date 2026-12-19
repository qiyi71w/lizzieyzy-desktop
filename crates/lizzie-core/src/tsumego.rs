//! 死活围墙 (tsumego frame): surround a local life-and-death problem with an attacker's wall and
//! fill the rest of the board so an engine focuses on the problem.
//!
//! [`build_frame`] is a pure, deterministic, side-effect-free construction on a plain position:
//!
//! - Validates `wall_distance` against `[1, max_wall_distance(size)]` and rejects empty boards or
//!   positions whose stones (plus wall gap) reach all four board edges with structured outcomes.
//! - Automatic attacker detection (`TsumegoAttacker::Auto`) inspects the open-side outer contour,
//!   open-side bounding-box enclosure, and outward radial distribution relative to the problem's
//!   interior anchor, falling back to the effective side to play only on exact geometric symmetry.
//! - Wall and territory construction runs through a single canonical left-anchored orientation
//!   transform so all four directions (left/right/top/bottom) and non-square boards are strictly
//!   symmetric and exact.
//! - Original problem stones are never overwritten or removed.
//! - Ko threats scan all four corners (both orientations) and safe edge slots inside the opposite
//!   territory without touching the problem interior or outer wall safety distance; `no_room` is
//!   reported only when no legal slot exists for a requested side.
//! - Exports `problem_points`, `ko_threat_points`, and `allow_points()` for optional box-only
//!   search (`allow`), along with a balanced frame komi (围墙贴目) within `[-150.0, 150.0]`.

pub mod capture;
pub mod solver;
pub mod image;
pub mod recognize;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::record::{BoardSize, Point, Stone};

/// Minimum allowed wall distance (empty lines between problem stones and the enclosing wall).
pub const MIN_WALL_DISTANCE: i32 = 1;

/// Legal frame komi clamp (`±150.0`, matching KataGo's komi bounds).
pub const MAX_FRAME_KOMI: f64 = 150.0;

/// Maximum wall distance that can still leave room for a wall on at least one side of `size`.
///
/// A wall on side `x` needs `gap = wall_distance + 1` lines from a stone at `0` plus at least one
/// line outside the wall (`gap <= max(w, h) - 2`), so `wall_distance <= max(w, h) - 3`.
/// Boards smaller than 4 lines on both sides return `<= 0`, meaning no wall distance is valid.
pub fn max_wall_distance(size: BoardSize) -> i32 {
    i32::from(size.width.max(size.height)) - 3
}

/// 先手方 (`tsume-go-to-play`: 1 继承, 2 黑先, 3 白先).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoToPlay {
    /// The side to play of the position stays.
    #[default]
    Keep,
    Black,
    White,
}

/// 进攻方 (`tsume-go-attaker`: 1 自动检测, 2 黑方, 3 白方).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoAttacker {
    #[default]
    Auto,
    Black,
    White,
}

/// 添加劫材 (`tsume-go-ko-threat`: 1 双方, 2 进攻方, 3 防守方, 4 无).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TsumegoKoThreat {
    #[default]
    Both,
    Attacker,
    Defender,
    None,
}

impl TsumegoKoThreat {
    fn attacker(self) -> bool {
        matches!(self, TsumegoKoThreat::Both | TsumegoKoThreat::Attacker)
    }

    fn defender(self) -> bool {
        matches!(self, TsumegoKoThreat::Both | TsumegoKoThreat::Defender)
    }
}

/// Parameters for building a 死活围墙.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameOptions {
    pub to_play: TsumegoToPlay,
    pub attacker: TsumegoAttacker,
    pub ko_threat: TsumegoKoThreat,
    /// 墙面间距: empty lines between the problem's stones and the enclosing wall (`>= 1`).
    pub wall_distance: i32,
}

/// A successfully built 死活围墙.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Row-major framed position, matching [`crate::record::Position::stones`].
    pub stones: Vec<Option<Stone>>,
    /// Actual attacker colour used (the resolved colour when `TsumegoAttacker::Auto` was chosen).
    pub attacker: Stone,
    pub black_to_play: bool,
    /// 围墙贴目 (frame komi), balanced for the attacker/defender outside territory difference.
    pub komi: f64,
    /// Requested ko-threat beneficiaries that genuinely had no legal placement, attacker first.
    pub no_room: Vec<Stone>,
    /// All intersections strictly inside the enclosing wall (problem interior, row-major order).
    pub problem_points: Vec<Point>,
    /// All intersections belonging to placed ko-threat shapes (row-major order).
    pub ko_threat_points: Vec<Point>,
}

impl Frame {
    /// Combined coordinates of the problem interior and any placed ko-threat regions, for
    /// optional box-only search (`allow`), sorted in row-major order without duplicates.
    pub fn allow_points(&self) -> Vec<Point> {
        let mut pts = Vec::with_capacity(self.problem_points.len() + self.ko_threat_points.len());
        pts.extend_from_slice(&self.problem_points);
        pts.extend_from_slice(&self.ko_threat_points);
        pts.sort_by_key(|p| (p.y, p.x));
        pts.dedup();
        pts
    }
}

/// Structured result of [`build_frame`].
#[derive(Clone, Debug, PartialEq)]
pub enum FrameOutcome {
    /// A valid frame was constructed.
    Built(Frame),
    /// The board contains no stones.
    EmptyBoard,
    /// Stones plus the required wall gap reach all four board edges; no wall can be built.
    AllEdgesTouched {
        /// The attacker colour that was chosen or detected for the position.
        attacker: Stone,
    },
    /// `wall_distance` is outside `[min, max]` for the board size (when `max < min`, the board is
    /// too small for any wall).
    InvalidWallDistance { min: i32, max: i32 },
}

impl FrameOutcome {
    /// Convenience accessor for the built frame, if any.
    pub fn frame(&self) -> Option<&Frame> {
        match self {
            FrameOutcome::Built(frame) => Some(frame),
            _ => None,
        }
    }

    /// Consumes the outcome and returns the built frame, if any.
    pub fn into_frame(self) -> Option<Frame> {
        match self {
            FrameOutcome::Built(frame) => Some(frame),
            _ => None,
        }
    }
}

/// Pure, deterministic modern 死活围墙 builder on `stones` (row-major for `size`).
pub fn build_frame(
    size: BoardSize,
    stones: &[Option<Stone>],
    black_to_play: bool,
    options: &FrameOptions,
) -> FrameOutcome {
    let max_wall = max_wall_distance(size);
    if max_wall < MIN_WALL_DISTANCE || options.wall_distance < MIN_WALL_DISTANCE || options.wall_distance > max_wall {
        return FrameOutcome::InvalidWallDistance {
            min: MIN_WALL_DISTANCE,
            max: max_wall,
        };
    }

    let w = i64::from(size.width);
    let h = i64::from(size.height);
    if stones.len() != size.area() {
        return FrameOutcome::EmptyBoard;
    }

    let Some(problem_bbox) = stone_bbox(w, h, stones) else {
        return FrameOutcome::EmptyBoard;
    };

    let effective_black_to_play = match options.to_play {
        TsumegoToPlay::Keep => black_to_play,
        TsumegoToPlay::Black => true,
        TsumegoToPlay::White => false,
    };
    let fallback_attacker = if effective_black_to_play {
        Stone::Black
    } else {
        Stone::White
    };
    let side = resolve_attacker(w, h, stones, problem_bbox, options.attacker, fallback_attacker);

    let gap = i64::from(options.wall_distance) + 1;
    let Some(bounds) = cover_box(w, h, problem_bbox, gap) else {
        return FrameOutcome::AllEdgesTouched { attacker: side };
    };

    let orientation = choose_orientation(w, h, bounds);
    let frame = build_oriented(
        size,
        stones,
        side,
        effective_black_to_play,
        bounds,
        orientation,
        options.ko_threat,
        problem_bbox,
    );
    FrameOutcome::Built(frame)
}

/// Bounding box of occupied stones on a `w × h` board (inclusive coordinates).
#[derive(Clone, Copy, Debug)]
struct BBox {
    min_x: i64,
    max_x: i64,
    min_y: i64,
    max_y: i64,
}

/// The cover wall coordinates: `-1` / `w` / `h` mean that side is open at the board edge.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
}

fn stone_at(w: i64, stones: &[Option<Stone>], x: i64, y: i64) -> Option<Stone> {
    stones[(y * w + x) as usize]
}

fn stone_bbox(w: i64, h: i64, stones: &[Option<Stone>]) -> Option<BBox> {
    let mut found = false;
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (w - 1, 0, h - 1, 0);
    for y in 0..h {
        for x in 0..w {
            if stone_at(w, stones, x, y).is_some() {
                found = true;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    found.then_some(BBox {
        min_x,
        max_x,
        min_y,
        max_y,
    })
}

fn cover_box(w: i64, h: i64, bb: BBox, gap: i64) -> Option<Bounds> {
    let b = Bounds {
        left: if bb.min_x - gap > 0 { bb.min_x - gap } else { -1 },
        right: if bb.max_x + gap < w - 1 { bb.max_x + gap } else { w },
        top: if bb.min_y - gap > 0 { bb.min_y - gap } else { -1 },
        bottom: if bb.max_y + gap < h - 1 { bb.max_y + gap } else { h },
    };
    let all_open = b.left == -1 && b.right == w && b.top == -1 && b.bottom == h;
    (!all_open).then_some(b)
}

/// Resolves the attacker colour.
///
/// For `TsumegoAttacker::Auto`, determines which colour surrounds the other on the open sides
/// facing the rest of the board by combining three scale-invariant geometric signals:
/// 1. **Open-side outer silhouette (raycasts)**: for each open side, which colour is hit first
///    along every occupied row/column from outside the problem.
/// 2. **Open-side bounding-box enclosure**: on which open sides one colour strictly extends
///    further toward the open board than the other (resilient to sparse outer shells with jumps).
/// 3. **Outward radial distribution from the interior anchor**: normalized Chebyshev distance of
///    each colour's stones from the corner/edge/center anchor (resilient to defender edge pokes
///    and large defender dragons with far more stones than the outer shell).
///
/// Falls back to `fallback` (the effective side to play) only when the geometry is completely
/// symmetric.
fn resolve_attacker(
    w: i64,
    h: i64,
    stones: &[Option<Stone>],
    bb: BBox,
    choice: TsumegoAttacker,
    fallback: Stone,
) -> Stone {
    match choice {
        TsumegoAttacker::Black => return Stone::Black,
        TsumegoAttacker::White => return Stone::White,
        TsumegoAttacker::Auto => {}
    }

    let mut black_bb: Option<BBox> = None;
    let mut white_bb: Option<BBox> = None;
    let mut black_pts = Vec::new();
    let mut white_pts = Vec::new();

    for y in bb.min_y..=bb.max_y {
        for x in bb.min_x..=bb.max_x {
            match stone_at(w, stones, x, y) {
                Some(Stone::Black) => {
                    black_pts.push((x, y));
                    update_bbox(&mut black_bb, x, y);
                }
                Some(Stone::White) => {
                    white_pts.push((x, y));
                    update_bbox(&mut white_bb, x, y);
                }
                None => {}
            }
        }
    }

    let (Some(b_bb), Some(w_bb)) = (black_bb, white_bb) else {
        return if black_bb.is_some() {
            Stone::Black
        } else if white_bb.is_some() {
            Stone::White
        } else {
            fallback
        };
    };

    let m_left = bb.min_x;
    let m_right = (w - 1) - bb.max_x;
    let m_top = bb.min_y;
    let m_bottom = (h - 1) - bb.max_y;

    let is_anchored = |margin: i64, opposite: i64| -> bool {
        margin == 0 || (margin <= 2 && opposite > margin) || (margin == 3 && opposite >= 8)
    };

    let mut left_open = !is_anchored(m_left, m_right);
    let mut right_open = !is_anchored(m_right, m_left);
    let mut top_open = !is_anchored(m_top, m_bottom);
    let mut bottom_open = !is_anchored(m_bottom, m_top);

    // Fallback when all four margins are tight (e.g. a small board or wide problem).
    if !left_open && !right_open && !top_open && !bottom_open {
        left_open = m_left > 0;
        right_open = m_right > 0;
        top_open = m_top > 0;
        bottom_open = m_bottom > 0;
        if !left_open && !right_open && !top_open && !bottom_open {
            left_open = true;
            right_open = true;
            top_open = true;
            bottom_open = true;
        }
    }

    // 1. Open-side outer silhouette raycasts.
    let mut ray_b = 0i64;
    let mut ray_w = 0i64;
    if left_open {
        for y in bb.min_y..=bb.max_y {
            if let Some(c) = (bb.min_x..=bb.max_x).find_map(|x| stone_at(w, stones, x, y)) {
                if c == Stone::Black { ray_b += 1; } else { ray_w += 1; }
            }
        }
    }
    if right_open {
        for y in bb.min_y..=bb.max_y {
            if let Some(c) = (bb.min_x..=bb.max_x).rev().find_map(|x| stone_at(w, stones, x, y)) {
                if c == Stone::Black { ray_b += 1; } else { ray_w += 1; }
            }
        }
    }
    if top_open {
        for x in bb.min_x..=bb.max_x {
            if let Some(c) = (bb.min_y..=bb.max_y).find_map(|y| stone_at(w, stones, x, y)) {
                if c == Stone::Black { ray_b += 1; } else { ray_w += 1; }
            }
        }
    }
    if bottom_open {
        for x in bb.min_x..=bb.max_x {
            if let Some(c) = (bb.min_y..=bb.max_y).rev().find_map(|y| stone_at(w, stones, x, y)) {
                if c == Stone::Black { ray_b += 1; } else { ray_w += 1; }
            }
        }
    }
    let ray_total = ray_b + ray_w;
    let ray_score = if ray_total > 0 {
        (ray_b - ray_w) as f64 / ray_total as f64
    } else {
        0.0
    };

    // 2. Open-side bounding-box enclosure.
    let mut ext_b = 0i64;
    let mut ext_w = 0i64;
    let mut open_count = 0i64;
    if left_open {
        open_count += 1;
        if b_bb.min_x < w_bb.min_x { ext_b += 1; } else if w_bb.min_x < b_bb.min_x { ext_w += 1; }
    }
    if right_open {
        open_count += 1;
        if b_bb.max_x > w_bb.max_x { ext_b += 1; } else if w_bb.max_x > b_bb.max_x { ext_w += 1; }
    }
    if top_open {
        open_count += 1;
        if b_bb.min_y < w_bb.min_y { ext_b += 1; } else if w_bb.min_y < b_bb.min_y { ext_w += 1; }
    }
    if bottom_open {
        open_count += 1;
        if b_bb.max_y > w_bb.max_y { ext_b += 1; } else if w_bb.max_y > b_bb.max_y { ext_w += 1; }
    }
    let ext_score = if open_count > 0 {
        (ext_b - ext_w) as f64 / open_count as f64
    } else {
        0.0
    };

    // 3. Mean normalized Chebyshev outwardness from the problem's interior anchor.
    let left_anchored = !left_open;
    let right_anchored = !right_open;
    let top_anchored = !top_open;
    let bottom_anchored = !bottom_open;

    let (ax, span_x, use_x) = match (left_anchored, right_anchored) {
        (true, false) => (bb.min_x as f64, ((bb.max_x - bb.min_x).max(1)) as f64, true),
        (false, true) => (bb.max_x as f64, ((bb.max_x - bb.min_x).max(1)) as f64, true),
        (false, false) => (
            (bb.min_x + bb.max_x) as f64 / 2.0,
            ((bb.max_x - bb.min_x) as f64 / 2.0).max(1.0),
            true,
        ),
        (true, true) => (0.0, 1.0, false),
    };
    let (ay, span_y, use_y) = match (top_anchored, bottom_anchored) {
        (true, false) => (bb.min_y as f64, ((bb.max_y - bb.min_y).max(1)) as f64, true),
        (false, true) => (bb.max_y as f64, ((bb.max_y - bb.min_y).max(1)) as f64, true),
        (false, false) => (
            (bb.min_y + bb.max_y) as f64 / 2.0,
            ((bb.max_y - bb.min_y) as f64 / 2.0).max(1.0),
            true,
        ),
        (true, true) => (0.0, 1.0, false),
    };

    let mean_outward = |pts: &[(i64, i64)]| -> f64 {
        let sum: f64 = pts
            .iter()
            .map(|&(x, y)| {
                let dx = if use_x { (x as f64 - ax).abs() / span_x } else { 0.0 };
                let dy = if use_y { (y as f64 - ay).abs() / span_y } else { 0.0 };
                dx.max(dy)
            })
            .sum();
        sum / pts.len() as f64
    };
    let rad_score = mean_outward(&black_pts) - mean_outward(&white_pts);

    let score = 0.45 * ray_score + 0.30 * ext_score + 0.25 * rad_score;
    const EPS: f64 = 1e-9;
    if score > EPS {
        Stone::Black
    } else if score < -EPS {
        Stone::White
    } else {
        fallback
    }
}

fn update_bbox(bb: &mut Option<BBox>, x: i64, y: i64) {
    match bb {
        Some(b) => {
            b.min_x = b.min_x.min(x);
            b.max_x = b.max_x.max(x);
            b.min_y = b.min_y.min(y);
            b.max_y = b.max_y.max(y);
        }
        None => {
            *bb = Some(BBox {
                min_x: x,
                max_x: x,
                min_y: y,
                max_y: y,
            });
        }
    }
}

/// Which board edge the attacker's territory anchors to; all four orientations map to the same
/// canonical left-anchored coordinate space `(u, v)` on a `cw × ch` board.
#[derive(Clone, Copy, Debug)]
enum Orientation {
    Left,
    Right,
    Top,
    Bottom,
}

impl Orientation {
    fn canonical_size(self, w: i64, h: i64) -> (i64, i64) {
        match self {
            Orientation::Left | Orientation::Right => (w, h),
            Orientation::Top | Orientation::Bottom => (h, w),
        }
    }

    /// Maps canonical coordinates `(u, v)` back to board coordinates `(x, y)`.
    fn to_board(self, w: i64, h: i64, u: i64, v: i64) -> (i64, i64) {
        match self {
            Orientation::Left => (u, v),
            Orientation::Right => (w - 1 - u, v),
            Orientation::Top => (v, u),
            Orientation::Bottom => (v, h - 1 - u),
        }
    }

    /// Transforms cover-box bounds from board coordinates into canonical coordinates.
    fn canonical_bounds(self, w: i64, h: i64, b: Bounds) -> Bounds {
        match self {
            Orientation::Left => b,
            Orientation::Right => Bounds {
                left: if b.right < w { w - 1 - b.right } else { -1 },
                right: if b.left >= 0 { w - 1 - b.left } else { w },
                top: b.top,
                bottom: b.bottom,
            },
            Orientation::Top => Bounds {
                left: b.top,
                right: b.bottom,
                top: b.left,
                bottom: b.right,
            },
            Orientation::Bottom => Bounds {
                left: if b.bottom < h { h - 1 - b.bottom } else { -1 },
                right: if b.top >= 0 { h - 1 - b.top } else { h },
                top: b.left,
                bottom: b.right,
            },
        }
    }
}

fn choose_orientation(w: i64, h: i64, b: Bounds) -> Orientation {
    let candidates = [
        (Orientation::Left, (b.right + 1) * h),
        (Orientation::Right, (w - b.left) * h),
        (Orientation::Top, (b.bottom + 1) * w),
        (Orientation::Bottom, (h - b.top) * w),
    ];
    candidates
        .into_iter()
        .min_by_key(|&(_, area)| area)
        .map(|(o, _)| o)
        .unwrap_or(Orientation::Left)
}

/// Disjoint partition of every board intersection during frame construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellRole {
    Unassigned,
    ProblemInterior,
    ProblemWall,
    AttackerBorder,
    AttackerTerritory,
    DividingAttacker,
    DividingDefender,
    DefenderBorder,
    DefenderTerritory,
    KoThreat,
}

#[allow(clippy::too_many_arguments)]
fn build_oriented(
    size: BoardSize,
    original: &[Option<Stone>],
    side: Stone,
    black_to_play: bool,
    board_bounds: Bounds,
    orientation: Orientation,
    ko_threat: TsumegoKoThreat,
    problem_bbox: BBox,
) -> Frame {
    let w = i64::from(size.width);
    let h = i64::from(size.height);
    let (cw, ch) = orientation.canonical_size(w, h);
    let cb = orientation.canonical_bounds(w, h, board_bounds);
    let other = side.opposite();

    let mut roles = vec![CellRole::Unassigned; (cw * ch) as usize];
    let cidx = |u: i64, v: i64| (v * cw + u) as usize;

    // 1. Mark problem interior (strictly inside cover walls; original stones live here).
    for v in 0..ch {
        for u in 0..cw {
            if u > cb.left && u < cb.right && v > cb.top && v < cb.bottom {
                roles[cidx(u, v)] = CellRole::ProblemInterior;
            }
        }
    }

    // 2. Mark problem cover walls.
    for v in 0..ch {
        for u in 0..cw {
            let on_vertical = (u == cb.left || u == cb.right) && v >= cb.top && v <= cb.bottom;
            let on_horizontal = (v == cb.top || v == cb.bottom) && u >= cb.left && u <= cb.right;
            if on_vertical || on_horizontal {
                roles[cidx(u, v)] = CellRole::ProblemWall;
            }
        }
    }

    // 3. Partition the remaining board into attacker vs defender borders and territories.
    let board_area = cw * ch;
    let half_area = board_area as f64 / 2.0;
    let half_with_komi = (half_area + 4.0).ceil() as i64;
    let slab_area = (cb.right + 1) * ch;

    if slab_area <= half_with_komi {
        // Subcase 1: vertical split across the full canonical height `ch`.
        // Keep at least one checkerboard `DefenderTerritory` column behind solid `DefenderBorder`
        // so the defender chain always has liberties (a 1-column defender rim uses checkerboard
        // directly; a 2-column defender rim drops the split column so `s + 2` is checkerboard).
        let s = (half_with_komi / ch - 1).clamp(cb.right, cw - 2);
        let remain = if s + 3 < cw {
            (half_with_komi - (s + 1) * ch).clamp(0, ch - 1)
        } else {
            0
        };
        let single_defender_col = remain == 0 && s + 1 == cw - 1;

        for v in 0..ch {
            for u in 0..cw {
                let slot = &mut roles[cidx(u, v)];
                if *slot != CellRole::Unassigned {
                    continue;
                }
                if u < s {
                    *slot = CellRole::AttackerTerritory;
                } else if u == s {
                    *slot = CellRole::AttackerBorder;
                } else if remain > 0 {
                    if u == s + 1 {
                        *slot = if v < remain {
                            CellRole::DividingAttacker
                        } else {
                            CellRole::DividingDefender
                        };
                    } else if u == s + 2 {
                        *slot = CellRole::DefenderBorder;
                    } else {
                        *slot = CellRole::DefenderTerritory;
                    }
                } else if u == s + 1 {
                    *slot = if single_defender_col {
                        CellRole::DefenderTerritory
                    } else {
                        CellRole::DefenderBorder
                    };
                } else {
                    *slot = CellRole::DefenderTerritory;
                }
            }
        }
    } else {
        // Subcase 2: trim the attacker's rectangle vertically to keep top or keep bottom,
        // whichever is closer to half the board.
        let bottom_end = (cb.bottom + 1).min(ch);
        let top_start = cb.top.max(0);
        let a_keep_top = (cb.right + 1) * bottom_end;
        let a_keep_bottom = (cb.right + 1) * (ch - top_start);
        let dist_top = (a_keep_top as f64 - half_area).abs();
        let dist_bottom = (a_keep_bottom as f64 - half_area).abs();
        let keep_top = dist_top <= dist_bottom;

        for v in 0..ch {
            for u in 0..cw {
                let slot = &mut roles[cidx(u, v)];
                if *slot != CellRole::Unassigned {
                    continue;
                }
                if keep_top {
                    if u <= cb.right && v <= cb.bottom {
                        if u == cb.right || v == cb.bottom {
                            *slot = CellRole::AttackerBorder;
                        } else {
                            *slot = CellRole::AttackerTerritory;
                        }
                    } else if u == cb.right + 1 || (u <= cb.right && v == cb.bottom + 1) {
                        *slot = CellRole::DefenderBorder;
                    } else {
                        *slot = CellRole::DefenderTerritory;
                    }
                } else if u <= cb.right && v >= cb.top {
                    if u == cb.right || v == cb.top {
                        *slot = CellRole::AttackerBorder;
                    } else {
                        *slot = CellRole::AttackerTerritory;
                    }
                } else if u == cb.right + 1 || (u <= cb.right && v == cb.top - 1) {
                    *slot = CellRole::DefenderBorder;
                } else {
                    *slot = CellRole::DefenderTerritory;
                }
            }
        }

        // If the defender only has a 1-line rim (no `DefenderTerritory` behind `DefenderBorder`),
        // downgrade the rim to checkerboard `DefenderTerritory` so its stones keep liberties.
        if !roles.contains(&CellRole::DefenderTerritory) {
            for role in &mut roles {
                if *role == CellRole::DefenderBorder {
                    *role = CellRole::DefenderTerritory;
                }
            }
        }
    }

    // 4. Project canonical roles back to board coordinates, render stones, and count areas.
    let mut board_roles = vec![CellRole::Unassigned; (w * h) as usize];
    let mut stones = original.to_vec();
    let mut attacker_area = 0i64;
    let mut defender_area = 0i64;

    for v in 0..ch {
        for u in 0..cw {
            let role = roles[cidx(u, v)];
            let (x, y) = orientation.to_board(w, h, u, v);
            let bi = (y * w + x) as usize;
            board_roles[bi] = role;
            let checker = (u + v) % 2 == 0;
            match role {
                CellRole::ProblemInterior => {
                    attacker_area += 1;
                    // Never touch original problem stones or interior empty points.
                }
                CellRole::ProblemWall | CellRole::AttackerBorder | CellRole::DividingAttacker => {
                    attacker_area += 1;
                    stones[bi] = stones[bi].or(Some(side));
                }
                CellRole::AttackerTerritory => {
                    attacker_area += 1;
                    if checker {
                        stones[bi] = stones[bi].or(Some(side));
                    }
                }
                CellRole::DefenderBorder | CellRole::DividingDefender => {
                    defender_area += 1;
                    stones[bi] = stones[bi].or(Some(other));
                }
                CellRole::DefenderTerritory => {
                    defender_area += 1;
                    if checker {
                        stones[bi] = stones[bi].or(Some(other));
                    }
                }
                CellRole::Unassigned | CellRole::KoThreat => {}
            }
        }
    }

    // 5. Compute balanced frame komi (围墙贴目) from exact outside area difference.
    // On an odd-area board `attacker_area - defender_area` is odd, so subtracting 1.5 gives a .5
    // komi where the attacker wins by +1.5 if the defender dies completely and loses as soon as
    // the defender makes life. On an even-area board the difference is even, so subtracting 0.5
    // yields a .5 komi with a +0.5 margin for complete death.
    let bias = if board_area % 2 == 0 { 0.5 } else { 1.5 };
    let mut komi = (attacker_area - defender_area) as f64 - bias;
    if side == Stone::White {
        komi = -komi;
    }
    let komi = komi.clamp(-MAX_FRAME_KOMI, MAX_FRAME_KOMI);

    // 6. Place requested ko threats across all four corners and safe edge slots.
    // Attacker's ko threat lives inside Defender's territory; Defender's inside Attacker's.
    let mut no_room = Vec::new();
    let mut ko_threat_points = Vec::new();
    let problem_center = (
        (problem_bbox.min_x + problem_bbox.max_x) as f64 / 2.0,
        (problem_bbox.min_y + problem_bbox.max_y) as f64 / 2.0,
    );

    if ko_threat.attacker() {
        if let Some(pts) = place_ko_threat(
            w,
            h,
            &mut stones,
            &mut board_roles,
            original,
            side,
            other,
            CellRole::DefenderTerritory,
            CellRole::DefenderBorder,
            problem_center,
        ) {
            ko_threat_points.extend(pts);
        } else {
            no_room.push(side);
        }
    }

    if ko_threat.defender() {
        if let Some(pts) = place_ko_threat(
            w,
            h,
            &mut stones,
            &mut board_roles,
            original,
            other,
            side,
            CellRole::AttackerTerritory,
            CellRole::AttackerBorder,
            problem_center,
        ) {
            ko_threat_points.extend(pts);
        } else {
            no_room.push(other);
        }
    }

    // 7. Collect problem interior and ko-threat point sets in deterministic row-major order.
    let mut problem_points = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if board_roles[(y * w + x) as usize] == CellRole::ProblemInterior {
                problem_points.push(Point {
                    x: x as u16,
                    y: y as u16,
                });
            }
        }
    }
    ko_threat_points.sort_by_key(|p| (p.y, p.x));
    ko_threat_points.dedup();

    Frame {
        stones,
        attacker: side,
        black_to_play,
        komi,
        no_room,
        problem_points,
        ko_threat_points,
    }
}

#[derive(Clone, Copy)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    fn coords(self, w: i64, h: i64) -> (i64, i64) {
        match self {
            Corner::TopLeft => (0, 0),
            Corner::TopRight => (w - 1, 0),
            Corner::BottomLeft => (0, h - 1),
            Corner::BottomRight => (w - 1, h - 1),
        }
    }

    fn transform(self, w: i64, h: i64, along: i64, across: i64, vertical: bool) -> (i64, i64) {
        let (right, bottom) = match self {
            Corner::TopLeft => (false, false),
            Corner::TopRight => (true, false),
            Corner::BottomLeft => (false, true),
            Corner::BottomRight => (true, true),
        };
        let (dx, dy) = if vertical { (across, along) } else { (along, across) };
        let x = if right { w - 1 - dx } else { dx };
        let y = if bottom { h - 1 - dy } else { dy };
        (x, y)
    }
}

type KoCell = (i64, i64, Option<Stone>);

/// Scans all four corners (both orientations) and then safe edge slots to place a ko threat for
/// `beneficiary` inside `host`'s territory (`host_territory`, safely bounded by `host_border`).
#[allow(clippy::too_many_arguments)]
fn place_ko_threat(
    w: i64,
    h: i64,
    stones: &mut [Option<Stone>],
    roles: &mut [CellRole],
    original: &[Option<Stone>],
    beneficiary: Stone,
    host: Stone,
    host_territory: CellRole,
    host_border: CellRole,
    problem_center: (f64, f64),
) -> Option<Vec<Point>> {
    // Priority 1: all four corners (ordered farthest from the problem center first), both
    // horizontal (4×2) and vertical (2×4) orientations.
    let mut corners = [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomRight,
    ];
    corners.sort_by(|&a, &b| {
        let (ax, ay) = a.coords(w, h);
        let (bx, by) = b.coords(w, h);
        let da = (ax as f64 - problem_center.0).powi(2) + (ay as f64 - problem_center.1).powi(2);
        let db = (bx as f64 - problem_center.0).powi(2) + (by as f64 - problem_center.1).powi(2);
        db.total_cmp(&da)
    });

    let corner_edge = [None, Some(beneficiary), Some(host), None];
    let corner_inner = [Some(beneficiary), Some(beneficiary), Some(beneficiary), None];

    for corner in corners {
        for vertical in [false, true] {
            let mut cells = Vec::with_capacity(8);
            let mut valid = true;
            for along in 0..4 {
                for (across, row) in [corner_edge, corner_inner].iter().enumerate() {
                    let (x, y) = corner.transform(w, h, along as i64, across as i64, vertical);
                    if !(0..w).contains(&x) || !(0..h).contains(&y) {
                        valid = false;
                        break;
                    }
                    cells.push((x, y, row[along]));
                }
                if !valid {
                    break;
                }
            }
            if valid && slot_is_safe(w, h, roles, original, &cells, host_territory, host_border) {
                return Some(commit_ko_slot(w, stones, roles, &cells));
            }
        }
    }

    // Priority 2: safe 5×2 / 2×5 edge ko-threat slots along all four board edges, preferring slots
    // farthest from the problem center.
    let edge_row0 = [Some(beneficiary), None, Some(beneficiary), Some(host), None];
    let edge_row1 = [
        Some(beneficiary),
        Some(beneficiary),
        Some(beneficiary),
        Some(beneficiary),
        None,
    ];

    let mut edge_candidates: Vec<(f64, Vec<KoCell>)> = Vec::new();
    // Top (y = 0,1) and Bottom (y = h-1, h-2) edges.
    if h >= 2 && w >= 5 {
        for &(y0, y1) in &[(0, 1), (h - 1, h - 2)] {
            for start_x in 0..=(w - 5) {
                let mut cells = Vec::with_capacity(10);
                for along in 0..5 {
                    let x = start_x + along as i64;
                    cells.push((x, y0, edge_row0[along]));
                    cells.push((x, y1, edge_row1[along]));
                }
                let cx = start_x as f64 + 2.0;
                let cy = y0 as f64;
                let dist = (cx - problem_center.0).powi(2) + (cy - problem_center.1).powi(2);
                edge_candidates.push((dist, cells));
            }
        }
    }
    // Left (x = 0,1) and Right (x = w-1, w-2) edges.
    if w >= 2 && h >= 5 {
        for &(x0, x1) in &[(0, 1), (w - 1, w - 2)] {
            for start_y in 0..=(h - 5) {
                let mut cells = Vec::with_capacity(10);
                for along in 0..5 {
                    let y = start_y + along as i64;
                    cells.push((x0, y, edge_row0[along]));
                    cells.push((x1, y, edge_row1[along]));
                }
                let cx = x0 as f64;
                let cy = start_y as f64 + 2.0;
                let dist = (cx - problem_center.0).powi(2) + (cy - problem_center.1).powi(2);
                edge_candidates.push((dist, cells));
            }
        }
    }

    edge_candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, cells) in edge_candidates {
        if slot_is_safe(w, h, roles, original, &cells, host_territory, host_border) {
            return Some(commit_ko_slot(w, stones, roles, &cells));
        }
    }

    None
}

/// Checks that every cell of a candidate ko-threat slot belongs purely to `host_territory`, never
/// touches an original stone, and that every orthogonal neighbour outside the slot stays inside
/// `host`'s own region (`host_territory` or `host_border`) — never touching the problem interior,
/// outer problem wall, dividing border, opposite territory, or another ko threat.
fn slot_is_safe(
    w: i64,
    h: i64,
    roles: &[CellRole],
    original: &[Option<Stone>],
    cells: &[KoCell],
    host_territory: CellRole,
    host_border: CellRole,
) -> bool {
    for &(x, y, _) in cells {
        let i = (y * w + x) as usize;
        if original[i].is_some() || roles[i] != host_territory {
            return false;
        }
    }
    let in_slot = |nx: i64, ny: i64| cells.iter().any(|&(cx, cy, _)| cx == nx && cy == ny);
    for &(x, y, _) in cells {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x + dx, y + dy);
            if !(0..w).contains(&nx) || !(0..h).contains(&ny) || in_slot(nx, ny) {
                continue;
            }
            let ni = (ny * w + nx) as usize;
            if original[ni].is_some() {
                return false;
            }
            let r = roles[ni];
            if r != host_territory && r != host_border {
                return false;
            }
        }
    }
    true
}

fn commit_ko_slot(
    w: i64,
    stones: &mut [Option<Stone>],
    roles: &mut [CellRole],
    cells: &[KoCell],
) -> Vec<Point> {
    let mut pts = Vec::with_capacity(cells.len());
    for &(x, y, color) in cells {
        let i = (y * w + x) as usize;
        stones[i] = color;
        roles[i] = CellRole::KoThreat;
        pts.push(Point {
            x: x as u16,
            y: y as u16,
        });
    }
    pts
}

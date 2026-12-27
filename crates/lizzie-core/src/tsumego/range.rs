//! 计算范围: the points both sides keep to while a problem without a wall is analysed.

use crate::record::{BoardSize, Point, Stone};

/// A first-line cut can face the outside on one side and still separate two stones
/// on the other. The opposite corner of the 2×2 must be occupied by their opponent.
fn edge_cut(size: BoardSize, now: &[Option<Stone>], p: Point) -> bool {
    if p.x != 0 && p.y != 0 && p.x + 1 < size.width && p.y + 1 < size.height {
        return false;
    }
    for dx in [-1, 1] {
        for dy in [-1, 1] {
            let x = p.x.wrapping_add_signed(dx);
            let y = p.y.wrapping_add_signed(dy);
            if !size.contains(Point { x, y }) {
                continue;
            }
            let Some(side) = now[size.index(Point { x, y: p.y })] else { continue };
            if now[size.index(Point { x: p.x, y })] == Some(side)
                && now[size.index(Point { x, y })].is_some_and(|s| s != side)
            {
                return true;
            }
        }
    }
    false
}

/// Look back along the line to the nearest stone. A three-space extension spans
/// four grid steps. Keep it local to the trial, even on a board with distant stones.
fn short_extension(size: BoardSize, now: &[Option<Stone>], played: &[(Point, Stone)], p: Point) -> bool {
    const SPAN: u16 = 4;
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let mut q = p;
        for _ in 0..SPAN {
            q = Point { x: q.x.wrapping_add_signed(dx), y: q.y.wrapping_add_signed(dy) };
            if !size.contains(q) {
                break;
            }
            if now[size.index(q)].is_some() {
                if played.iter().any(|(m, _)| q.x.abs_diff(m.x) + q.y.abs_diff(m.y) <= SPAN) {
                    return true;
                }
                break;
            }
        }
    }
    false
}

/// The range of the problem `stones` after the moves placed at `played`, on the board as it stands
/// (`now`), row by row; empty only for a problem without stones or moves.
///
/// 1. The rectangle around the stones and `played`, one line wider on every side of the board.
/// 2. Without the open ground outside the problem: a connected patch of the problem's empty points
///    next to stones of one colour only that reaches out of the rectangle, unless a move was
///    played into it. An eye space inside the rectangle stays.
/// 3. Keep edge cuts and allow short extensions where both sides have played in open space.
///    Fall back to the full rectangle if the original range has no empty point left.
pub fn calculation_range(
    size: BoardSize,
    stones: &[Option<Stone>],
    played: &[(Point, Stone)],
    now: &[Option<Stone>],
) -> Vec<Point> {
    let width = usize::from(size.width);
    let point = |at: usize| Point { x: (at % width) as u16, y: (at / width) as u16 };
    let on_board = stones.iter().enumerate().filter(|(_, s)| s.is_some()).map(|(at, _)| point(at));
    let bounds = on_board.chain(played.iter().map(|&(p, _)| p)).fold(None, |bounds: Option<(Point, Point)>, p| {
        let (a, b) = bounds.unwrap_or((p, p));
        Some((Point { x: a.x.min(p.x), y: a.y.min(p.y) }, Point { x: b.x.max(p.x), y: b.y.max(p.y) }))
    });
    let Some((a, b)) = bounds else { return Vec::new() };
    let columns = a.x.saturating_sub(1)..=(b.x + 1).min(size.width - 1);
    let rows = a.y.saturating_sub(1)..=(b.y + 1).min(size.height - 1);
    let inside = |p: Point| columns.contains(&p.x) && rows.contains(&p.y);

    let mut included: Vec<bool> = (0..size.area()).map(|at| inside(point(at))).collect();
    let mut seen = vec![false; size.area()];
    for start in 0..size.area() {
        if seen[start] || stones[start].is_some() {
            continue;
        }
        seen[start] = true;
        let mut patch = vec![start];
        let (mut black, mut white, mut leaves) = (false, false, false);
        let (mut black_played, mut white_played) = (false, false);
        let mut next = 0;
        while let Some(&at) = patch.get(next) {
            next += 1;
            let p = point(at);
            leaves |= !inside(p);
            // A capture changes the board, not which sides have played in this patch.
            black_played = black_played || played.contains(&(p, Stone::Black));
            white_played = white_played || played.contains(&(p, Stone::White));
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let q = Point { x: p.x.wrapping_add_signed(dx), y: p.y.wrapping_add_signed(dy) };
                if !size.contains(q) {
                    continue;
                }
                let at = size.index(q);
                match stones[at] {
                    Some(Stone::Black) => black = true,
                    Some(Stone::White) => white = true,
                    None if !std::mem::replace(&mut seen[at], true) => patch.push(at),
                    None => {}
                }
            }
        }
        if black != white && leaves && !black_played && !white_played {
            for at in patch {
                included[at] = false;
            }
        } else if leaves && black && white && black_played && white_played {
            for at in patch {
                if !included[at] && short_extension(size, now, played, point(at)) {
                    included[at] = true;
                }
            }
        }
    }

    let fallback = !included.iter().enumerate().any(|(at, &keep)| keep && now[at].is_none() && inside(point(at)));
    (0..size.area())
        .map(point)
        .filter(|&p| included[size.index(p)] || (inside(p) && (fallback || edge_cut(size, now, p))))
        .collect()
}

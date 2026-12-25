//! 计算范围: the points both sides keep to while a problem without a wall is analysed.

use crate::record::{BoardSize, Point, Stone};

/// The range of the problem `stones` after the moves placed at `played`, on the board as it stands
/// (`now`), row by row; empty only for a problem without stones or moves.
///
/// 1. The rectangle around the stones and `played`, one line wider on every side of the board.
/// 2. Without the open ground outside the problem: a connected patch of the problem's empty points
///    next to stones of one colour only that reaches out of the rectangle, unless a move was
///    played into it. An eye space inside the rectangle stays.
/// 3. The whole rectangle when none of that is empty now.
pub fn calculation_range(
    size: BoardSize,
    stones: &[Option<Stone>],
    played: &[Point],
    now: &[Option<Stone>],
) -> Vec<Point> {
    let width = usize::from(size.width);
    let point = |at: usize| Point { x: (at % width) as u16, y: (at / width) as u16 };
    let on_board = stones.iter().enumerate().filter(|(_, s)| s.is_some()).map(|(at, _)| point(at));
    let bounds = on_board.chain(played.iter().copied()).fold(None, |bounds: Option<(Point, Point)>, p| {
        let (a, b) = bounds.unwrap_or((p, p));
        Some((Point { x: a.x.min(p.x), y: a.y.min(p.y) }, Point { x: b.x.max(p.x), y: b.y.max(p.y) }))
    });
    let Some((a, b)) = bounds else { return Vec::new() };
    let columns = a.x.saturating_sub(1)..=(b.x + 1).min(size.width - 1);
    let rows = a.y.saturating_sub(1)..=(b.y + 1).min(size.height - 1);
    let inside = |p: Point| columns.contains(&p.x) && rows.contains(&p.y);

    let mut open_ground = vec![false; size.area()];
    let mut seen = vec![false; size.area()];
    for start in 0..size.area() {
        if seen[start] || stones[start].is_some() {
            continue;
        }
        seen[start] = true;
        let mut patch = vec![start];
        let (mut black, mut white, mut leaves, mut entered) = (false, false, false, false);
        let mut next = 0;
        while let Some(&at) = patch.get(next) {
            next += 1;
            let p = point(at);
            leaves |= !inside(p);
            entered |= played.contains(&p);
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
        if black != white && leaves && !entered {
            for at in patch {
                open_ground[at] = true;
            }
        }
    }

    let rectangle = || rows.clone().flat_map(|y| columns.clone().map(move |x| Point { x, y }));
    let range: Vec<Point> = rectangle().filter(|&p| !open_ground[size.index(p)]).collect();
    if range.iter().any(|&p| now[size.index(p)].is_none()) {
        range
    } else {
        rectangle().collect()
    }
}

//! 五子棋 rule judgement: which fives win under each 五子棋规则 and which points are Black's 禁手点
//! under 有禁手. Pure functions over a position; [`super::GameRules`] is their only caller.
//!
//! Fives (KataGomo `Gom2026` `getMovePriorityOneDirectionAssumeLegal`, `Caro2024`
//! `isFive_oneLine` with its default rules): 无禁手 wins with five or more in a row, 无禁手六不胜
//! with exactly five, 有禁手 with exactly five for Black and five or more for White, Caro with six
//! or more, or with exactly five unless an opponent stone blocks both of its ends (the board edge
//! is not a block).
//!
//! 禁手点 (Renju International Federation rules, articles 3 and 9.2-9.3, as KataGomo `Gom2026`
//! `ForbiddenPointFinder` decides them): an empty point where Black, without making a five, would
//! make an overline, a double four (two fours through the point, also on one line) or a double
//! three. A three counts only when the move that turns it into a straight four is itself allowed:
//! not a five, an overline, a double four or (judged the same way, recursively) a double three.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{BoardSize, GomokuRule, Point, Position, Stone};

/// Why Black may not play a 禁手点.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum ForbiddenKind {
    /// 三三: two threes at once.
    DoubleThree,
    /// 四四: two fours at once, on two lines or on one.
    DoubleFour,
    /// 长连: six or more in a row.
    Overline,
}

/// A 禁手点 and why it is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ForbiddenPoint {
    pub point: Point,
    pub kind: ForbiddenKind,
}

/// How the record's rules end a game: one side made a winning five, or a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum RuleResult {
    Win { winner: Stone },
    Draw { reason: DrawReason },
}

/// Why a Gomoku game is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum DrawReason {
    /// The board filled up without a five.
    FullBoard,
    /// Both sides passed in a row (two adjacent moves are passes).
    TwoPasses,
}

/// The four lines through a point: across, down, and the two diagonals.
const LINES: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

/// Whether the stone at `p` is part of a five that wins under `rule`.
pub(super) fn wins(rule: GomokuRule, pos: &Position, p: Point) -> bool {
    let Some(color) = pos.at(p) else {
        return false;
    };
    let board = Board {
        size: pos.size,
        stones: &pos.stones,
    };
    let (x, y) = (p.x as i32, p.y as i32);
    LINES.iter().any(|&(dx, dy)| {
        let (ahead, end_ahead) = board.run(x, y, dx, dy, color);
        let (behind, end_behind) = board.run(x, y, -dx, -dy, color);
        let n = 1 + ahead + behind;
        match rule {
            GomokuRule::Freestyle => n >= 5,
            GomokuRule::Standard => n == 5,
            GomokuRule::Renju => n == 5 || (n > 5 && color == Stone::White),
            GomokuRule::Caro => {
                let blocked = |end: Cell| end == Cell::Stone(color.opposite());
                n > 5 || (n == 5 && !(blocked(end_ahead) && blocked(end_behind)))
            }
        }
    })
}

/// Why Black may not play at the empty point `p` of `pos` under 有禁手, if it is a 禁手点.
pub(super) fn forbidden(pos: &Position, p: Point) -> Option<ForbiddenKind> {
    if pos.at(p).is_some() {
        return None;
    }
    let mut stones = pos.stones.clone();
    Renju {
        size: pos.size,
        stones: &mut stones,
    }
    .forbidden(p.x as i32, p.y as i32)
}

/// Every 禁手点 of `pos` for Black under 有禁手, row by row.
pub(super) fn forbidden_points(pos: &Position) -> Vec<ForbiddenPoint> {
    let mut stones = pos.stones.clone();
    let mut renju = Renju {
        size: pos.size,
        stones: &mut stones,
    };
    let mut found = Vec::new();
    for y in 0..pos.size.height {
        for x in 0..pos.size.width {
            let point = Point { x, y };
            if pos.at(point).is_none() {
                if let Some(kind) = renju.forbidden(x as i32, y as i32) {
                    found.push(ForbiddenPoint { point, kind });
                }
            }
        }
    }
    found
}

/// What ends a run of stones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Empty,
    Stone(Stone),
    Edge,
}

struct Board<'a> {
    size: BoardSize,
    stones: &'a [Option<Stone>],
}

impl Board<'_> {
    fn cell(&self, x: i32, y: i32) -> Cell {
        if x < 0 || y < 0 || x >= self.size.width as i32 || y >= self.size.height as i32 {
            return Cell::Edge;
        }
        match self.stones[y as usize * self.size.width as usize + x as usize] {
            None => Cell::Empty,
            Some(s) => Cell::Stone(s),
        }
    }

    /// The `color` stones in a row from (x, y) (not counted) towards (dx, dy), and what ends them.
    fn run(&self, mut x: i32, mut y: i32, dx: i32, dy: i32, color: Stone) -> (usize, Cell) {
        let mut n = 0;
        loop {
            x += dx;
            y += dy;
            match self.cell(x, y) {
                Cell::Stone(s) if s == color => n += 1,
                end => return (n, end),
            }
        }
    }
}

/// Black's moves under 有禁手 on a scratch copy of the stones: a judgement tries moves by putting
/// stones down and takes each one back before it returns.
struct Renju<'a> {
    size: BoardSize,
    stones: &'a mut [Option<Stone>],
}

impl Renju<'_> {
    fn board(&self) -> Board<'_> {
        Board {
            size: self.size,
            stones: self.stones,
        }
    }

    fn cell(&self, x: i32, y: i32) -> Cell {
        self.board().cell(x, y)
    }

    fn set(&mut self, x: i32, y: i32, stone: Option<Stone>) {
        self.stones[y as usize * self.size.width as usize + x as usize] = stone;
    }

    /// Black stones in a row through the empty or Black point (x, y) along (dx, dy), counting it.
    fn line(&self, x: i32, y: i32, dx: i32, dy: i32) -> usize {
        let board = self.board();
        1 + board.run(x, y, dx, dy, Stone::Black).0 + board.run(x, y, -dx, -dy, Stone::Black).0
    }

    /// The first point that is not Black from (x, y) towards (dx, dy), and what is there.
    fn past_run(&self, mut x: i32, mut y: i32, dx: i32, dy: i32) -> (i32, i32, Cell) {
        loop {
            x += dx;
            y += dy;
            match self.cell(x, y) {
                Cell::Stone(Stone::Black) => {}
                cell => return (x, y, cell),
            }
        }
    }

    /// Black at the empty (x, y) makes exactly five along (dx, dy).
    fn five_on(&self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        self.line(x, y, dx, dy) == 5
    }

    fn five(&self, x: i32, y: i32) -> bool {
        LINES.iter().any(|&(dx, dy)| self.five_on(x, y, dx, dy))
    }

    /// Black at the empty (x, y) makes six or more in a row and no five.
    fn overline(&self, x: i32, y: i32) -> bool {
        let lines = LINES.map(|(dx, dy)| self.line(x, y, dx, dy));
        !lines.contains(&5) && lines.iter().any(|&n| n > 5)
    }

    /// Black at the empty (x, y), making neither a five nor an overline, makes a four along
    /// (dx, dy): a point next to the run it joins would then complete exactly five.
    fn four_on(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        if self.five(x, y) || self.overline(x, y) {
            return false;
        }
        self.set(x, y, Some(Stone::Black));
        let four = [(dx, dy), (-dx, -dy)].into_iter().any(|(sx, sy)| {
            let (ex, ey, end) = self.past_run(x, y, sx, sy);
            end == Cell::Empty && self.five_on(ex, ey, dx, dy)
        });
        self.set(x, y, None);
        four
    }

    /// Black at the empty (x, y) along (dx, dy): 1 for a straight four (four in a row that both
    /// neighbouring points complete to exactly five), 2 for two fours on this line at once, 0 for
    /// neither (or a five or an overline).
    fn straight_four_on(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> u8 {
        if self.five(x, y) || self.overline(x, y) {
            return 0;
        }
        self.set(x, y, Some(Stone::Black));
        let both = [(dx, dy), (-dx, -dy)].into_iter().all(|(sx, sy)| {
            let (ex, ey, end) = self.past_run(x, y, sx, sy);
            end == Cell::Empty && self.five_on(ex, ey, dx, dy)
        });
        let n = self.line(x, y, dx, dy);
        self.set(x, y, None);
        match (both, n) {
            (false, _) => 0,
            (true, 4) => 1,
            (true, _) => 2,
        }
    }

    fn double_four(&mut self, x: i32, y: i32) -> bool {
        if self.five(x, y) {
            return false;
        }
        let mut fours = 0;
        for (dx, dy) in LINES {
            fours += match self.straight_four_on(x, y, dx, dy) {
                2 => 2,
                _ if self.four_on(x, y, dx, dy) => 1,
                _ => 0,
            };
            if fours >= 2 {
                return true;
            }
        }
        false
    }

    /// Black at the empty (x, y), making neither a five nor an overline, makes a three along
    /// (dx, dy): a point next to the run it joins makes a straight four there and is itself
    /// allowed (no double four, no double three).
    fn three_on(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        if self.five(x, y) || self.overline(x, y) {
            return false;
        }
        self.set(x, y, Some(Stone::Black));
        let mut three = false;
        for (sx, sy) in [(dx, dy), (-dx, -dy)] {
            let (ex, ey, end) = self.past_run(x, y, sx, sy);
            if end == Cell::Empty
                && self.straight_four_on(ex, ey, dx, dy) == 1
                && !self.double_four(ex, ey)
                && !self.double_three(ex, ey)
            {
                three = true;
                break;
            }
        }
        self.set(x, y, None);
        three
    }

    fn double_three(&mut self, x: i32, y: i32) -> bool {
        if self.five(x, y) {
            return false;
        }
        let mut threes = 0;
        for (dx, dy) in LINES {
            if self.three_on(x, y, dx, dy) {
                threes += 1;
                if threes >= 2 {
                    return true;
                }
            }
        }
        false
    }

    /// Fewer than two Black stones within two points on the lines through (x, y) leave no three,
    /// four or overline to make there (KataGomo `isForbidden`'s nearby count).
    fn isolated(&self, x: i32, y: i32) -> bool {
        let mut near = 0;
        for dy in -2..=2i32 {
            for dx in -2..=2i32 {
                if dx.abs() + dy.abs() != 3
                    && (dx, dy) != (0, 0)
                    && self.cell(x + dx, y + dy) == Cell::Stone(Stone::Black)
                {
                    near += 1;
                }
            }
        }
        near < 2
    }

    /// Black at the empty (x, y): an overline, a double four or a double three, unless it makes
    /// a five.
    fn forbidden(&mut self, x: i32, y: i32) -> Option<ForbiddenKind> {
        if self.isolated(x, y) {
            None
        } else if self.overline(x, y) {
            Some(ForbiddenKind::Overline)
        } else if self.double_four(x, y) {
            Some(ForbiddenKind::DoubleFour)
        } else if self.double_three(x, y) {
            Some(ForbiddenKind::DoubleThree)
        } else {
            None
        }
    }
}

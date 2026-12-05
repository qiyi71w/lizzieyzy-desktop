//! 棋类规则: what a move does on a record of a given 棋类. The 棋类 (and a Gomoku record's
//! 五子棋规则) belong to the record; every edit and read path takes the rules of its target record
//! ([`GameRecord::rules`](super::GameRecord::rules)) and asks them whether a move is legal, which
//! stones it removes, whether it ends the game and where Black may not play, instead of deciding
//! by 棋类 itself.
//!
//! Go keeps the fixed Java rules (`Board.place`, `BoardHistoryList.place`, `removeDeadChain`,
//! `violatesKoRule`); its games end by counting or resignation, never by these rules, and it has
//! no 禁手点. Gomoku places a stone on any empty point and never removes one; a winning five, a
//! full board or two passes in a row ([`GameRecord::rule_result`](super::GameRecord::rule_result))
//! end the game, and under 有禁手 Black has 禁手点 ([`super::gomoku`]).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::gomoku::{self, DrawReason, ForbiddenKind, ForbiddenPoint, RuleResult};
use super::{BoardSize, Point, Position, Stone};

/// 棋类 of a record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum GameType {
    #[default]
    Go,
    Gomoku,
}

/// 五子棋规则 of a Gomoku record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum GomokuRule {
    /// 无禁手: five or more in a row wins.
    #[default]
    Freestyle,
    /// 无禁手六不胜: exactly five in a row wins.
    Standard,
    /// 有禁手: Black may not make a double three, a double four or an overline.
    Renju,
    /// Caro: a five blocked by the opponent at both ends does not win.
    Caro,
}

/// Board sizes, each way, a new Gomoku record or an opening may have.
pub const GOMOKU_SIZES: std::ops::RangeInclusive<u16> = 15..=20;

/// What the foreground engine's rules allow beyond the record's own when a stone is placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayRules {
    /// Go: the engine allows suicide of more than one stone (`Leelaz.canSuicidal`, KataGo
    /// `suicide`); a single-stone suicide is never played.
    pub allow_suicide: bool,
}

/// The rules a record's moves follow, from its 棋类 and 五子棋规则.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameRules {
    Go,
    Gomoku(GomokuRule),
}

impl GameRules {
    pub fn new(game_type: GameType, rule: GomokuRule) -> GameRules {
        match game_type {
            GameType::Go => GameRules::Go,
            GameType::Gomoku => GameRules::Gomoku(rule),
        }
    }

    /// Whether a move can remove stones.
    pub fn captures(self) -> bool {
        self == GameRules::Go
    }

    /// Whether the stone at `p` of `pos` is part of a five that wins under these rules; never for
    /// Go.
    pub fn five(self, pos: &Position, p: Point) -> bool {
        match self {
            GameRules::Go => false,
            GameRules::Gomoku(rule) => gomoku::wins(rule, pos, p),
        }
    }

    /// How these rules end the game at `pos`, reached by a move at `last` (`None`: no move, such
    /// as a pass or setup stones): the mover wins with a winning five, a full board without one is
    /// a draw. `None` while the game goes on, and always for Go. Two passes in a row are a draw
    /// too: the record's path tells them ([`GameRecord::rule_result`](super::GameRecord::rule_result)).
    pub fn result(self, pos: &Position, last: Option<Point>) -> Option<RuleResult> {
        let GameRules::Gomoku(_) = self else {
            return None;
        };
        if let Some(p) = last.filter(|&p| self.five(pos, p)) {
            return pos.at(p).map(|winner| RuleResult::Win { winner });
        }
        pos.stones.iter().all(Option::is_some).then_some(RuleResult::Draw { reason: DrawReason::FullBoard })
    }

    /// Why `color` may not play at the empty point `p` of `pos`: Black's 禁手点 under 有禁手. `None`
    /// for any other point, colour or rules (a five is never forbidden).
    pub fn forbidden(self, pos: &Position, color: Stone, p: Point) -> Option<ForbiddenKind> {
        match self {
            GameRules::Gomoku(GomokuRule::Renju) if color == Stone::Black => gomoku::forbidden(pos, p),
            _ => None,
        }
    }

    /// Every 禁手点 of `pos` with `to_play` to move, row by row: empty unless Black is to play
    /// under 有禁手.
    pub fn forbidden_points(self, pos: &Position, to_play: Stone) -> Vec<ForbiddenPoint> {
        match self {
            GameRules::Gomoku(GomokuRule::Renju) if to_play == Stone::Black => gomoku::forbidden_points(pos),
            _ => Vec::new(),
        }
    }

    /// The position after `color` plays at `p` on `pos`, or `None` when the move is illegal.
    /// `before` holds the stones before the move that led to `pos`, if any.
    ///
    /// Go: a taken point, a suicide the rules do not allow (a single stone never; more stones
    /// only with `play.allow_suicide`, removing them) and a return to `before` (`violatesKoRule`)
    /// are illegal. Gomoku: only a taken point is.
    pub fn try_play(
        self,
        pos: &Position,
        before: Option<&[Option<Stone>]>,
        color: Stone,
        p: Point,
        play: PlayRules,
    ) -> Option<Position> {
        if pos.at(p).is_some() {
            return None;
        }
        let mut next = pos.clone();
        match self {
            GameRules::Go => {
                let suicided = go::play(&mut next, color, p);
                if suicided == 1 || (suicided > 1 && !play.allow_suicide) {
                    return None;
                }
                if before.is_some_and(|b| b == next.stones.as_slice()) {
                    return None;
                }
            }
            GameRules::Gomoku(_) => next.set(p, Some(color)),
        }
        Some(next)
    }

    /// Plays a move a record holds (or the caller checked) on `pos`, whatever was at `p`: Go
    /// removes the opponent chains left without a liberty (counting them as captures), then the
    /// mover's own chain if it has none. Returns the number of the mover's own stones removed.
    pub fn play(self, pos: &mut Position, color: Stone, p: Point) -> usize {
        match self {
            GameRules::Go => go::play(pos, color, p),
            GameRules::Gomoku(_) => {
                pos.set(p, Some(color));
                0
            }
        }
    }

    /// A move of a variation preview (`Branch`): puts `color` at `p` and appends the opponent
    /// stones the move removes to `removed`.
    pub fn place(self, pos: &mut Position, color: Stone, p: Point, removed: &mut Vec<Point>) {
        match self {
            GameRules::Go => go::place(pos, color, p, removed),
            GameRules::Gomoku(_) => pos.set(p, Some(color)),
        }
    }
}

/// The Go rules of the fixed Java build.
mod go {
    use super::{BoardSize, Point, Position, Stone};

    fn neighbours(size: BoardSize, p: Point) -> impl Iterator<Item = Point> {
        [
            (p.x.checked_sub(1), Some(p.y)),
            (p.x.checked_add(1), Some(p.y)),
            (Some(p.x), p.y.checked_sub(1)),
            (Some(p.x), p.y.checked_add(1)),
        ]
        .into_iter()
        .filter_map(move |c| match c {
            (Some(x), Some(y)) if size.contains(Point { x, y }) => Some(Point { x, y }),
            _ => None,
        })
    }

    /// The chain containing `p` if it has no liberty.
    fn dead_chain(pos: &Position, p: Point) -> Option<Vec<Point>> {
        let color = pos.at(p)?;
        let mut seen = vec![false; pos.size.area()];
        let mut stack = vec![p];
        let mut chain = Vec::new();
        seen[pos.size.index(p)] = true;
        while let Some(q) = stack.pop() {
            chain.push(q);
            for n in neighbours(pos.size, q) {
                match pos.at(n) {
                    None => return None,
                    Some(c) if c == color && !seen[pos.size.index(n)] => {
                        seen[pos.size.index(n)] = true;
                        stack.push(n);
                    }
                    _ => {}
                }
            }
        }
        Some(chain)
    }

    /// Places a stone and removes the opponent chains it captures, then its own chain if that has
    /// no liberty left (Java `BoardHistoryList.place`, `Board.removeDeadChain` on the four
    /// neighbours and on the point). Returns the number of own stones removed (a suicide).
    pub(super) fn play(pos: &mut Position, color: Stone, p: Point) -> usize {
        let mut captured = Vec::new();
        place(pos, color, p, &mut captured);
        let count = captured.len() as u32;
        match color {
            Stone::Black => pos.black_captures += count,
            Stone::White => pos.white_captures += count,
        }
        match dead_chain(pos, p) {
            Some(own) => {
                for &q in &own {
                    pos.set(q, None);
                }
                own.len()
            }
            None => 0,
        }
    }

    /// Puts `color` at `p` (whatever was there) and removes the opponent chains left without a
    /// liberty, appending their points to `captured` (`Branch`, `removeDeadChain`).
    pub(super) fn place(pos: &mut Position, color: Stone, p: Point, captured: &mut Vec<Point>) {
        pos.set(p, Some(color));
        let neighbours: Vec<Point> = neighbours(pos.size, p).collect();
        for n in neighbours {
            if pos.at(n) == Some(color.opposite()) {
                if let Some(chain) = dead_chain(pos, n) {
                    for &q in &chain {
                        pos.set(q, None);
                    }
                    captured.extend(chain);
                }
            }
        }
    }
}

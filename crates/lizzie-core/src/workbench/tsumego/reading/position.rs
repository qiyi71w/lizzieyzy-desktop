//! Replay the real path once. Bounds constrain placements, never captures or chain membership.
use super::*;
use crate::api::{ReadingEnd, ReadingMove, TsumegoTargetView};
use crate::engine::gtp::CandidateLine;
use crate::record::{GameRules, NodeKind, PlayRules, Position};
use crate::tsumego::solver::Ko;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Area(pub Point, pub Point);

impl Area {
    pub fn new(s: &TsumegoSession) -> Option<Self> {
        let (low, high) = target::range(s);
        let mut a = Point {
            x: u16::MAX,
            y: u16::MAX,
        };
        let mut b = Point { x: 0, y: 0 };
        let width = usize::from(s.problem.size.width);
        for (i, stone) in s.problem.stones.iter().enumerate() {
            if stone.is_none() {
                continue;
            }
            let x = (i % width) as u16;
            let y = (i / width) as u16;
            a.x = a.x.min(x.saturating_sub(2).max(low.x));
            a.y = a.y.min(y.saturating_sub(2).max(low.y));
            b.x = b.x.max(x.saturating_add(2).min(high.x));
            b.y = b.y.max(y.saturating_add(2).min(high.y));
        }
        (a.x <= b.x && a.y <= b.y).then_some(Self(a, b))
    }

    pub(super) fn contains(self, p: Point) -> bool {
        (self.0.x..=self.1.x).contains(&p.x) && (self.0.y..=self.1.y).contains(&p.y)
    }

    pub fn points(self) -> impl Iterator<Item = Point> {
        (self.0.y..=self.1.y).flat_map(move |y| (self.0.x..=self.1.x).map(move |x| Point { x, y }))
    }
}

pub(super) struct Board {
    pub(super) area: Area,
    ko: Ko,
    play: PlayRules,
    path: Vec<Position>,
    turn: Stone,
}

impl Board {
    pub fn prepare(w: &Workbench, s: &TsumegoSession, area: Area, ko: Ko) -> Result<(Self, Target), Status> {
        let komi = s.origin.komi;
        let mut record = s.problem.record_for_turn(komi, Workbench::problem_turn(s));
        let mut node = ROOT;
        let mut path = Vec::new();
        if let Some((original, cursor)) = &s.target.source {
            if original.node(ROOT).kind != NodeKind::Snapshot {
                return Err(Status::History);
            }
            let nodes = original.path_to(*cursor);
            let setup_count = nodes
                .iter()
                .take_while(|&&n| original.node(n).kind == NodeKind::Snapshot)
                .count();
            let setup = nodes[setup_count - 1];
            record = GameRecord::empty(original.size, komi);
            record
                .apply(&DocumentEdit::ReplaceWithPosition {
                    stones: original.position(setup).stones,
                    to_play: original.node(setup).to_play,
                })
                .map_err(|_| Status::History)?;
            path.extend(nodes[setup_count..].iter().map(|&n| original.node(n).kind));
        }
        let root = path.len();
        path.extend(
            w.doc
                .record
                .path_to(w.cursor)
                .into_iter()
                .skip(1)
                .map(|n| w.doc.record.node(n).kind),
        );
        if path.len() > 4096 {
            return Err(Status::History);
        }
        let mut board = Board {
            area,
            ko,
            play: w.play_rules(),
            turn: record.node(ROOT).to_play,
            path: vec![record.position(ROOT)],
        };
        let mut passes = 0;
        for (i, kind) in path.into_iter().enumerate() {
            if passes == 2 {
                return Err(Status::History);
            }
            if kind.action_color() != Some(board.turn) {
                return Err(Status::History);
            }
            let next = match kind {
                NodeKind::Move { point, .. } => {
                    if i >= root && !area.contains(point) {
                        return Err(Status::Outside);
                    }
                    passes = 0;
                    board.after(&[], point).ok_or(Status::History)?
                }
                NodeKind::Pass { .. } => {
                    passes += 1;
                    board.position().clone()
                }
                _ => return Err(Status::History),
            };
            board.path.push(next);
            board.turn = board.turn.opposite();
            node = record.push_child(node, kind);
        }
        if board.path[root].stones != s.problem.stones
            || board.position().stones != w.doc.record.position(w.cursor).stones
        {
            return Err(Status::History);
        }
        let turn = if w.cursor == ROOT {
            Workbench::problem_turn(s)
        } else {
            w.doc.record.node(w.cursor).to_play
        };
        if board.turn != turn {
            if node != ROOT {
                return Err(Status::History);
            }
            board.turn = turn;
            record.node_mut(ROOT).to_play = turn;
        }
        if passes == 2 || !area.points().any(|p| board.legal(p)) {
            return Err(Status::NoMoves);
        }
        let mut target = w.analysis_target();
        target.record = Arc::new(record);
        target.node = node;
        target.komi = komi;
        Ok((board, target))
    }

    pub(super) fn fix_first(&mut self, target: &mut Target, point: Point) -> Result<(), Status> {
        if !self.area.contains(point) || self.path.len() > 4096 {
            return Err(Status::History);
        }
        let next = self.after(&[], point).ok_or(Status::History)?;
        let kind = NodeKind::Move { color: self.turn, point };
        target.node = Arc::make_mut(&mut target.record).push_child(target.node, kind);
        self.path.push(next);
        self.turn = self.turn.opposite();
        if !self.area.points().any(|p| self.legal(p)) {
            return Err(Status::NoMoves);
        }
        Ok(())
    }

    fn position(&self) -> &Position {
        self.path.last().unwrap()
    }

    fn after(&self, pv: &[Position], p: Point) -> Option<Position> {
        let pos = pv.last().unwrap_or_else(|| self.position());
        if !pos.size.contains(p) {
            return None;
        }
        let mut past = pv.iter().rev().chain(self.path.iter().rev());
        let before = past.nth(1).map(|b| b.stones.as_slice());
        let turn = if pv.len() % 2 == 0 {
            self.turn
        } else {
            self.turn.opposite()
        };
        let next = GameRules::Go.try_play(pos, before, turn, p, self.play)?;
        if self.ko != Ko::Simple
            && pv
                .iter()
                .rev()
                .chain(self.path.iter().rev())
                .enumerate()
                .any(|(i, old)| (self.ko == Ko::Positional || i % 2 == 1) && old.stones == next.stones)
        {
            return None;
        }
        Some(next)
    }

    pub fn legal(&self, p: Point) -> bool {
        self.area.contains(p) && self.after(&[], p).is_some()
    }

    fn preview(&self, c: &CandidateLine) -> ReadingMove {
        let point = c.point.unwrap();
        let mut m = ReadingMove {
            point,
            rank: c.order,
            visits: count(c.visits),
            pv: vec![],
            end: match c.pv_error {
                Some(crate::engine::gtp::PvError::Outside) => ReadingEnd::Outside,
                Some(crate::engine::gtp::PvError::Illegal) => ReadingEnd::Illegal,
                Some(crate::engine::gtp::PvError::Terminal) => ReadingEnd::Terminal,
                None => ReadingEnd::Short,
            },
        };
        if c.pv.first().is_some_and(|first| *first != c.point) {
            m.end = ReadingEnd::Illegal;
            return m;
        }
        let mut past = vec![];
        for &step in c.pv.iter().take(7) {
            let Some(p) = step else {
                m.end = ReadingEnd::Pass;
                break;
            };
            if !self.area.contains(p) {
                m.end = ReadingEnd::Outside;
                break;
            }
            let Some(next) = self.after(&past, p) else {
                m.end = ReadingEnd::Illegal;
                break;
            };
            past.push(next);
            m.pv.push(p);
            if past.len() == 7 {
                m.end = ReadingEnd::Seven;
            }
        }
        m
    }

    fn score(&self, c: &CandidateLine, target: &TsumegoTargetView) -> Result<f64, Ranking> {
        let next = self.after(&[], c.point.unwrap()).ok_or(Ranking::Uncertain)?;
        let Some(values) = c
            .ownership
            .as_ref()
            .filter(|v| v.len() == next.size.area() && v.iter().all(|x| (-1.0..=1.0).contains(x)))
        else {
            return Err(Ranking::Missing);
        };
        let mut chain = target.clone();
        chain.stones.clear();
        chain.liberties.clear();
        let anchor = target.anchors[0];
        if next.at(anchor) != target.color {
            // A capture with immediate recapture potential is not a settled target.
            if next.at(c.point.unwrap()).is_none() {
                return Err(Ranking::Uncertain);
            }
            chain.color = Some(self.turn);
            target::mark(&mut chain, &next, vec![c.point.unwrap()]);
            if chain.liberties.len() <= 1 {
                return Err(Ranking::Uncertain);
            }
            return Ok(1.0);
        }
        target::mark(&mut chain, &next, vec![anchor]);
        Ok(chain.stones.iter().map(|&p| values[next.size.index(p)]).sum::<f64>() / chain.stones.len() as f64)
    }

    pub fn project(&self, line: &InfoLine, target: Option<&TsumegoTargetView>, view: &mut ReadingView) {
        let mut seen = std::collections::HashSet::new();
        let mut moves = vec![];
        for c in &line.candidates {
            if c.visits == 0 || c.is_symmetry {
                continue;
            }
            let Some(p) = c.point else {
                view.pass = true;
                continue;
            };
            if self.legal(p) && seen.insert(p) {
                moves.push(c);
            }
        }
        if let Some(t) = target.filter(|t| !t.anchors.is_empty() && !moves.is_empty()) {
            let mut chain = t.clone();
            chain.stones.clear();
            target::mark(&mut chain, self.position(), vec![t.anchors[0]]);
            if chain.stones.len() != t.stones.len() {
                view.ranking = Ranking::Multiple;
            } else {
                let mut best = f64::NEG_INFINITY;
                let mut index = 0;
                view.ranking = Ranking::Target;
                for (i, c) in moves.iter().enumerate() {
                    match self.score(c, t) {
                        Ok(x) if x > best => {
                            best = x;
                            index = i;
                        }
                        Ok(_) => (),
                        Err(why) => {
                            view.ranking = why;
                            break;
                        }
                    }
                }
                if view.ranking == Ranking::Target {
                    moves[..=index].rotate_right(1);
                }
            }
        }
        view.candidates = moves.into_iter().take(3).map(|c| self.preview(c)).collect();
    }
}

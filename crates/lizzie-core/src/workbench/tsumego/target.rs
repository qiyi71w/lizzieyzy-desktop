//! A frame is a display and a source of moves, never the board used to count liberties.
use super::*;
use crate::api::{TsumegoPick, TsumegoTargetStatus as Status, TsumegoTargetView};
use crate::record::{GameRules, NodeKind, Position};
use crate::tsumego::TsumegoToPlay;

#[derive(Default)]
pub(super) struct Selection {
    // Keep the path into the actual record, including passes, setup, and rules. No inferred
    // history for a picture, edited setup or subset cut from a study.
    source: Option<(Arc<GameRecord>, NodeId)>,
    generation: u64,
    picking: Option<TsumegoPick>,
    changed: bool,
    color: Option<Stone>,
    anchors: Vec<Anchor>,
}

struct Anchor {
    point: Point,
    // A trial stone belongs only to continuations of the move which put it there.
    birth: Option<(u64, u64)>,
}

impl Selection {
    pub(super) fn from_record(record: &Arc<GameRecord>, cursor: NodeId) -> Self {
        Self {
            source: Some((record.clone(), cursor)),
            ..Self::default()
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            changed: self.changed || self.color.is_some(),
            ..Self::default()
        };
    }
}

fn range(s: &TsumegoSession) -> (Point, Point) {
    let points = match (&s.preview, &s.applied) {
        (Some(TsumegoPreviewView::Ready { problem_points, .. }), _) => Some(problem_points),
        (_, Some(frame)) => Some(&frame.problem_points),
        _ => None,
    };
    if let Some(bounds) = points.and_then(|p| p.first().copied().zip(p.last().copied())) {
        return bounds;
    }
    let size = s.problem.size;
    (
        Point { x: 0, y: 0 },
        Point {
            x: size.width - 1,
            y: size.height - 1,
        },
    )
}

/// Flood on the original board, including liberties beyond the search range. Shared
/// liberties and chains joined during play are visited only once.
fn mark(view: &mut TsumegoTargetView, pos: &Position, mut stack: Vec<Point>) {
    let size = pos.size;
    let mut seen = vec![false; size.area()];
    while let Some(p) = stack.pop() {
        if std::mem::replace(&mut seen[size.index(p)], true) {
            continue;
        }
        if pos.at(p).is_none() {
            view.liberties.push(p);
        } else if pos.at(p) == view.color {
            view.stones.push(p);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let q = Point {
                    x: p.x.wrapping_add_signed(dx),
                    y: p.y.wrapping_add_signed(dy),
                };
                if size.contains(q) {
                    stack.push(q);
                }
            }
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn picking_target(&self) -> bool {
        self.tsumego_session
            .as_ref()
            .is_some_and(|s| s.mode == TsumegoMode::Frame && s.target.picking.is_some())
    }

    fn problem_turn(s: &TsumegoSession) -> Stone {
        match s.frame.to_play {
            TsumegoToPlay::Keep => s.problem.to_play,
            TsumegoToPlay::Black => Stone::Black,
            TsumegoToPlay::White => Stone::White,
        }
    }

    pub(super) fn target_version(&self, s: &TsumegoSession) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{:?}:{}",
            s.id,
            s.problem.revision,
            self.doc.id,
            self.doc.revision,
            self.doc.record.node(self.cursor).stamp,
            self.rules_revision,
            self.rules_overridden(),
            self.play_rules().allow_suicide,
            s.frame,
            s.target.generation
        )
    }

    pub(super) fn target_view(&self, s: &TsumegoSession) -> Option<TsumegoTargetView> {
        if s.mode != TsumegoMode::Frame {
            return None;
        }
        let (from, to) = range(s);
        let target = &s.target;
        let version = self.target_version(s);
        let mut view = TsumegoTargetView {
            proof: self.proof.view(&version),
            from,
            to,
            version,
            picking: target.picking,
            status: if target.changed { Status::Changed } else { Status::Ready },
            color: target.color,
            anchors: target.anchors.iter().map(|a| a.point).collect(),
            stones: Vec::new(),
            liberties: Vec::new(),
            to_play: Self::problem_turn(s),
        };
        if s.phase == TsumegoPhase::Analyzing || target.color.is_some() {
            if let Some((pos, live, born)) = self.replay_target(s, &view) {
                if born != target.anchors.len() {
                    // At least one selected move is absent on this branch. Keep the selection
                    // in the session so returning to its continuation restores it.
                    view.status = Status::Changed;
                    view.anchors.clear();
                    view.color = None;
                } else if live.is_empty() && target.color.is_some() {
                    view.status = Status::Captured;
                } else if !live.is_empty() {
                    view.anchors.retain(|p| live.contains(p));
                    mark(&mut view, &pos, live);
                }
            } else {
                view.status = Status::Outside;
            }
        }
        if s.phase == TsumegoPhase::Analyzing {
            view.to_play = self.doc.record.node(self.cursor).to_play;
        }
        Some(view)
    }

    fn replay_target(&self, s: &TsumegoSession, view: &TsumegoTargetView) -> Option<(Position, Vec<Point>, usize)> {
        let record = &self.doc.record;
        let mut framed = record.position(ROOT);
        if let Some(frame) = &s.applied {
            if framed.stones != frame.root_stones || record.node(ROOT).to_play != frame.to_play {
                return None;
            }
        } else if s.phase == TsumegoPhase::Analyzing
            && (framed.stones != s.problem.stones || record.node(ROOT).to_play != Self::problem_turn(s))
        {
            return None;
        }
        let mut pos = Position::new(s.problem.size);
        pos.stones.clone_from(&s.problem.stones);
        let mut live: Vec<_> = s
            .target
            .anchors
            .iter()
            .filter(|a| a.birth.is_none())
            .map(|a| a.point)
            .collect();
        let mut born = live.len();
        if self.cursor == ROOT {
            return Some((pos, live, born));
        }
        let mut before = None;
        let ko = self
            .target_rules()
            .and_then(|rules| rules.field("ko"))
            .and_then(|v| v.as_str());
        let situational = ko == Some("SITUATIONAL");
        let superko = situational || ko == Some("POSITIONAL");
        let key = |p: &Position, turn| (p.stones.clone(), situational.then_some(turn));
        let mut history = std::collections::HashSet::new();
        if let Some((source, cursor)) = &s.target.source {
            if superko {
                let mut past = source.start_position();
                for n in source.path_to(*cursor) {
                    let node = source.node(n);
                    past.enter(node, GameRules::Go);
                    history.insert(key(&past, node.to_play));
                }
            } else {
                before = source.parent(*cursor).map(|p| source.position(p).stones);
            }
        }
        if superko {
            history.insert(key(&pos, Self::problem_turn(s)));
        }
        let mut turn = Self::problem_turn(s);
        for id in record.path_to(self.cursor).into_iter().filter(|&n| n != ROOT) {
            let node = record.node(id);
            match node.kind {
                NodeKind::Pass { color } if color == turn => {
                    before = None;
                    if superko {
                        history.insert(key(&pos, turn.opposite()));
                    }
                }
                NodeKind::Move { color, point }
                    if color == turn
                        && (view.from.x..=view.to.x).contains(&point.x)
                        && (view.from.y..=view.to.y).contains(&point.y) =>
                {
                    let next = GameRules::Go.try_play(&pos, before.as_deref(), color, point, self.play_rules())?;
                    // Equal point and colour alone do not establish equivalent captures.
                    framed.enter(node, GameRules::Go);
                    if framed.black_captures != next.black_captures || framed.white_captures != next.white_captures {
                        return None;
                    }
                    if superko && !history.insert(key(&next, turn.opposite())) {
                        return None;
                    }
                    before = Some(pos.stones);
                    pos = next;
                    live.retain(|&p| pos.at(p) == view.color);
                    if s.target
                        .anchors
                        .iter()
                        .any(|a| a.birth == Some((self.doc.id, node.stamp)))
                    {
                        live.push(point);
                        born += 1;
                    }
                }
                _ => return None,
            }
            turn = turn.opposite();
        }
        Some((pos, live, born))
    }

    pub(super) fn proof_problem(&self, view: &TsumegoTargetView) -> Option<crate::tsumego::solver::Problem> {
        let s = self.tsumego_session.as_ref()?;
        let (position, targets, _) = self.replay_target(s, view)?;
        let mut history = Vec::new();
        let mut passes = 0;
        let mut append = |record: &GameRecord, cursor, mut pos: Position, trial: bool| {
            for n in record.path_to(cursor) {
                if trial && n == ROOT {
                    continue; // The trial root can contain artificial stones.
                }
                let node = record.node(n);
                match node.kind {
                    NodeKind::Move { .. } | NodeKind::Pass { .. } => {
                        if history.len() >= 4096 { return None; }
                        history.push(pos.stones.clone());
                        passes = if matches!(node.kind, NodeKind::Pass { .. }) { (passes + 1).min(2) } else { 0 };
                    }
                    NodeKind::Snapshot if history.is_empty() && !trial => (),
                    _ => return None,
                }
                pos.enter(node, GameRules::Go);
            }
            Some(())
        };
        if let Some((record, cursor)) = &s.target.source {
            append(record, *cursor, record.start_position(), false)?;
        }
        if self.cursor != ROOT {
            let mut pos = Position::new(s.problem.size);
            pos.stones.clone_from(&s.problem.stones);
            append(&self.doc.record, self.cursor, pos, true)?;
        }
        Some(crate::tsumego::solver::Problem {
            position, targets, color: view.color?, to_play: view.to_play,
            from: view.from, to: view.to, history: Some(history), passes,
        })
    }

    pub(super) fn current_target(&self, version: &str) -> Option<TsumegoTargetView> {
        let view = self.target_view(self.tsumego_session.as_ref()?)?;
        (view.version == version).then_some(view)
    }

    pub(super) fn pick_target(
        &mut self,
        version: &str,
        picking: Option<TsumegoPick>,
    ) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if picking.is_some() && view.status == Status::Outside
            || picking == Some(TsumegoPick::Add) && (view.status != Status::Ready || view.color.is_none())
        {
            return Ok(CommandResult::Unchanged);
        }
        let target = &mut self.tsumego_session.as_mut().unwrap().target;
        target.picking = picking;
        target.generation += 1;
        Ok(CommandResult::Done)
    }

    pub(super) fn clear_target(&mut self, version: &str) -> Result<CommandResult, ApiError> {
        if self.current_target(version).is_none() {
            return Ok(CommandResult::Unchanged);
        }
        let target = &mut self.tsumego_session.as_mut().unwrap().target;
        target.anchors.clear();
        target.color = None;
        target.changed = false;
        target.picking = None;
        target.generation += 1;
        Ok(CommandResult::Done)
    }

    pub(super) fn select_target(&mut self, version: &str, point: Point) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(picking) = view.picking else {
            return Ok(CommandResult::Unchanged);
        };
        let session = self.tsumego_session.as_mut().unwrap();
        if view.status == Status::Outside || !session.problem.size.contains(point) {
            return Ok(CommandResult::Unchanged);
        }
        let record = &self.doc.record;
        let Some(color) = record.position(self.cursor).at(point) else {
            return Ok(CommandResult::Unchanged);
        };
        let birth = record.path_to(self.cursor).into_iter().rev().find_map(|id| {
            let node = record.node(id);
            matches!(node.kind, NodeKind::Move { point: p, .. } if p == point).then_some((self.doc.id, node.stamp))
        });
        if birth.is_none() && session.problem.stones[session.problem.size.index(point)] != Some(color) {
            return Ok(CommandResult::Unchanged);
        }
        let target = &mut session.target;
        if picking == TsumegoPick::Add {
            if view.status != Status::Ready || view.color != Some(color) || view.stones.contains(&point) {
                return Ok(CommandResult::Unchanged);
            }
        } else {
            target.anchors.clear();
        }
        target.color = Some(color);
        target.anchors.push(Anchor { point, birth });
        target.picking = None;
        target.changed = false;
        target.generation += 1;
        Ok(CommandResult::Done)
    }
}

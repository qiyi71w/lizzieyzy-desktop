//! A frame is a display and a source of moves, never the board used to count liberties.
use super::*;
use std::collections::HashSet;

use crate::api::{TsumegoPick, TsumegoTargetStatus as Status, TsumegoTargetView};
use crate::record::{GameRules, NodeKind, Position};
use crate::tsumego::solver::{self, Ko, Problem};
use crate::tsumego::TsumegoToPlay;

#[derive(Default)]
pub(super) struct Selection {
    // Keep the path into the actual record, including passes, setup, and rules. No inferred
    // history for a picture, edited setup or subset cut from a study.
    pub(super) source: Option<(Arc<GameRecord>, NodeId)>,
    fresh_setup: bool,
    pub(super) generation: u64,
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
    pub(super) fn setup() -> Self {
        Self { fresh_setup: true, ..Self::default() }
    }

    pub(super) fn from_record(record: &Arc<GameRecord>, cursor: NodeId) -> Self {
        Self {
            source: Some((record.clone(), cursor)),
            ..Self::default()
        }
    }

    /// The board before the last original placement, if the setup still has record history.
    pub(super) fn before_root_move(&self) -> Option<Position> {
        let (record, node) = self.source.as_ref()?;
        if !matches!(record.node(*node).kind, NodeKind::Move { .. }) {
            return None;
        }
        record.parent(*node).map(|parent| record.position(parent))
    }

    pub(super) fn root_history(&self) -> Option<(Position, Position)> {
        let (record, node) = self.source.as_ref()?;
        Some((self.before_root_move()?, record.position(*node)))
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            changed: self.changed || self.color.is_some(),
            ..Self::setup()
        };
    }
}

pub(super) fn range(s: &TsumegoSession) -> (Point, Point) {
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
pub(super) fn mark(view: &mut TsumegoTargetView, pos: &Position, mut stack: Vec<Point>) {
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

    pub(super) fn problem_turn(s: &TsumegoSession) -> Stone {
        match s.frame.to_play {
            TsumegoToPlay::Keep => s.problem.to_play,
            TsumegoToPlay::Black => Stone::Black,
            TsumegoToPlay::White => Stone::White,
        }
    }

    pub(super) fn target_version(&self, s: &TsumegoSession) -> String {
        self.position_version(s, self.play_rules().allow_suicide)
    }

    // An explicit search must survive the initial engine sync to the requested rules.
    // Keep UI commands and proof ownership on the actual, confirmed rules above.
    pub(super) fn reference_version(&self, s: &TsumegoSession) -> String {
        let suicide = self.target_rules().and_then(|rules| rules.field("suicide"))
            .and_then(serde_json::Value::as_bool).unwrap_or_else(|| self.play_rules().allow_suicide);
        self.position_version(s, suicide)
    }

    fn position_version(&self, s: &TsumegoSession, suicide: bool) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{:?}:{}",
            s.id,
            s.problem.revision,
            self.doc.id,
            self.doc.revision,
            self.doc.record.node(self.cursor).stamp,
            self.rules_revision,
            self.rules_overridden(),
            suicide,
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
            black_threats: s.proof_threats[0],
            white_threats: s.proof_threats[1],
        };
        if s.phase == TsumegoPhase::Analyzing || target.color.is_some() {
            if let Some((pos, live, born, _)) = self.replay_target(s, &view) {
                if born != target.anchors.len() {
                    // At least one selected move is absent on this branch. Keep the selection
                    // in the session so returning to its continuation restores it.
                    view.status = Status::Changed;
                    view.anchors.clear();
                    view.color = None;
                } else if live.is_empty() && target.color.is_some() {
                    view.status = Status::Captured;
                } else if !live.is_empty() {
                    view.anchors.clone_from(&live);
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

    pub(super) fn replay_target(
        &self,
        s: &TsumegoSession,
        view: &TsumegoTargetView,
    ) -> Option<(Position, Vec<Point>, usize, bool)> {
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
            return Some((pos, live, born, false));
        }
        let mut before = None;
        let mut last_capture = None;
        let mut lost = Vec::new();
        let ko = self
            .target_rules()
            .and_then(|rules| rules.field("ko"))
            .and_then(|v| v.as_str());
        let situational = ko == Some("SITUATIONAL");
        let superko = situational || ko == Some("POSITIONAL");
        let key = |p: &Position, turn| (p.stones.clone(), situational.then_some(turn));
        let mut history = HashSet::new();
        if let Some((source, cursor)) = &s.target.source {
            if superko {
                let mut past = source.start_position();
                for n in source.path_to(*cursor) {
                    let node = source.node(n);
                    past.enter(node, GameRules::Go);
                    history.insert(key(&past, node.to_play));
                }
            } else {
                before = s.target.before_root_move();
            }
        }
        if superko {
            history.insert(key(&pos, Self::problem_turn(s)));
        }
        let mut turn = Self::problem_turn(s);
        for id in record.path_to(self.cursor).into_iter().filter(|&n| n != ROOT) {
            let node = record.node(id);
            if non_alternating_action(node.kind, node.to_play, turn) {
                return None;
            }
            match node.kind {
                NodeKind::Pass { .. } => {
                    before = None;
                    last_capture = None;
                    lost.clear();
                    if superko {
                        history.insert(key(&pos, turn.opposite()));
                    }
                }
                NodeKind::Move { color, point }
                    if (view.from.x..=view.to.x).contains(&point.x)
                        && (view.from.y..=view.to.y).contains(&point.y) =>
                {
                    let ko_before = before.as_ref().filter(|_| !superko).map(|p| p.stones.as_slice());
                    let next = GameRules::Go.try_play(&pos, ko_before, color, point, self.play_rules())?;
                    // Equal point and colour alone do not establish equivalent captures.
                    framed.enter(node, GameRules::Go);
                    if framed.black_captures != next.black_captures || framed.white_captures != next.white_captures {
                        return None;
                    }
                    if superko && !history.insert(key(&next, turn.opposite())) {
                        return None;
                    }
                    let recovered = before.as_ref().zip(last_capture).is_some_and(|(prior, capture)| {
                        lost.iter().any(|&anchor| solver::restoration(prior, &pos, &next, anchor, capture, point))
                    });
                    lost.clear();
                    live.retain(|&p| {
                        let survives = next.at(p) == view.color;
                        if !survives {
                            lost.push(p);
                        }
                        survives
                    });
                    // A lost anchor is eligible only on the next consecutive placement.
                    before = Some(pos);
                    last_capture = Some(point);
                    pos = next;
                    let selected_here = s.target.anchors.iter().any(|a| a.birth == Some((self.doc.id, node.stamp)));
                    if recovered || selected_here {
                        live.push(point);
                    }
                    born += usize::from(selected_here);
                }
                _ => return None,
            }
            turn = turn.opposite();
        }
        // The public solver root carries occupied targets only. Do not drop a
        // selected group while it could still return on the very next move.
        let pending = before.as_ref().zip(last_capture).is_some_and(|(prior, capture)| {
            !lost.is_empty() && prior.stones.iter().enumerate().any(|(i, &stone)| {
                if stone != view.color || pos.stones[i].is_some() { return false; }
                let width = usize::from(pos.size.width);
                let reply = Point { x: (i % width) as u16, y: (i / width) as u16 };
                GameRules::Go.try_play(&pos, Some(&prior.stones), turn, reply, self.play_rules()).is_some_and(|next| {
                    (!superko || !history.contains(&key(&next, turn.opposite())))
                        && lost.iter().any(|&a| solver::restoration(prior, &pos, &next, a, capture, reply))
                })
            })
        });
        Some((pos, live, born, pending))
    }

    pub(super) fn proof_problem(&self, view: &TsumegoTargetView, ko: Ko) -> Option<Problem> {
        let s = self.tsumego_session.as_ref()?;
        if ko != Ko::Simple && s.target.source.is_none() && !s.target.fresh_setup {
            return None;
        }
        let (position, targets, _, pending) = self.replay_target(s, view)?;
        if pending { return None; }
        let mut history = Vec::new();
        let mut passes = 0;
        let mut append = |record: &GameRecord, cursor, mut pos: Position, trial: bool| {
            let mut turn = record.node(ROOT).to_play;
            for n in record.path_to(cursor) {
                if trial && n == ROOT {
                    continue; // The trial root can contain artificial stones.
                }
                let node = record.node(n);
                match node.kind {
                    NodeKind::Move { .. } | NodeKind::Pass { .. } => {
                        if ko == Ko::Situational && non_alternating_action(node.kind, node.to_play, turn) {
                            return None;
                        }
                        if history.len() >= 4096 { return None; }
                        history.push(pos.stones.clone());
                        passes = if matches!(node.kind, NodeKind::Pass { .. }) { (passes + 1).min(2) } else { 0 };
                    }
                    NodeKind::Snapshot if history.is_empty() && !trial => (),
                    _ => return None,
                }
                pos.enter(node, GameRules::Go);
                turn = node.to_play;
            }
            Some(())
        };
        if let Some((record, cursor)) = &s.target.source {
            // The solver infers the side to play in each prior position by parity.
            if ko == Ko::Situational && record.node(*cursor).to_play != Self::problem_turn(s) {
                return None;
            }
            append(record, *cursor, record.start_position(), false)?;
        }
        if self.cursor != ROOT {
            let mut pos = Position::new(s.problem.size);
            pos.stones.clone_from(&s.problem.stones);
            append(&self.doc.record, self.cursor, pos, true)?;
        }
        if ko != Ko::Simple && !legal_superko_history(&history, &position.stones, view.to_play, ko) {
            return None;
        }
        Some(Problem {
            position, targets, color: view.color?, to_play: view.to_play,
            from: view.from, to: view.to, history: Some(history), passes,
            ko, threats: s.proof_threats,
        })
    }

    pub(super) fn current_target(&self, version: &str) -> Option<TsumegoTargetView> {
        let view = self.target_view(self.tsumego_session.as_ref()?)?;
        (view.version == version).then_some(view)
    }

    pub(super) fn set_proof_threats(&mut self, version: &str, black: u8, white: u8) -> Result<CommandResult, ApiError> {
        let Some(session) = self.tsumego_session.as_ref() else {
            return Ok(CommandResult::Unchanged);
        };
        if session.mode != TsumegoMode::Frame || version != self.target_version(session) {
            return Ok(CommandResult::Unchanged);
        }
        if black > 9 || white > 9 {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "proof threats must be 0 to 9"));
        }
        let threats = [black, white];
        if session.proof_threats == threats {
            return Ok(CommandResult::Unchanged);
        }
        let session = self.tsumego_session.as_mut().unwrap();
        session.proof_threats = threats;
        session.target.generation += 1;
        self.reconcile_proof();
        Ok(CommandResult::Done)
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

fn non_alternating_action(kind: NodeKind, next_turn: Stone, turn: Stone) -> bool {
    kind.action_color().is_some_and(|color| color != turn || next_turn != turn.opposite())
}

fn legal_superko_history(history: &[Vec<Option<Stone>>], current: &[Option<Stone>], to_play: Stone, ko: Ko) -> bool {
    // SGF import only enforces simple ko. Recheck its placements before accepting the
    // source path as superko history. Passes are permitted and still record the next turn.
    let mut seen = HashSet::with_capacity(history.len() + 1);
    let mut turn = if history.len() % 2 == 0 { to_play } else { to_play.opposite() };
    let mut previous = None;
    for stones in history.iter().map(Vec::as_slice).chain([current]) {
        if !seen.insert((stones, (ko == Ko::Situational).then_some(turn))) && previous != Some(stones) {
            return false;
        }
        // With suicide disallowed, only a pass can leave the board unchanged.
        previous = Some(stones);
        turn = turn.opposite();
    }
    true
}

//! A frame is a display and a source of moves, never the board used to count liberties.
use super::*;
use std::collections::HashSet;

use crate::api::{TsumegoTargetRefusal as Refusal, TsumegoTargetStatus as Status, TsumegoTargetView};
use crate::record::{GameRules, NodeKind, PlayRules, Position};
use crate::tsumego::solver::{self, Ko, Problem};

#[derive(Default)]
pub(super) struct Selection {
    // Keep the path into the actual record, including passes, setup, and rules. No inferred
    // history for a picture, edited setup or subset cut from a study.
    pub(super) source: Option<(Arc<GameRecord>, NodeId)>,
    fresh_setup: bool,
    pub(super) generation: u64,
    picking: bool,
    changed: bool,
    color: Option<Stone>,
    anchors: Vec<Anchor>,
}

/// One selected chain, known by one of its stones.
struct Anchor {
    point: Point,
    // The trial move which put it there: a trial stone belongs only to that move's continuations.
    birth: Option<NodeId>,
}

/// The ko the record's last move may have taken. The trial's root is a setup node, so its own
/// record cannot refuse taking it back.
pub(super) struct RootKo {
    prior: Position,
    position: Position,
    rules: PlayRules,
}

impl RootKo {
    /// Whether `color` may not begin at `point`.
    pub(super) fn bars(&self, color: Stone, point: Point) -> bool {
        !self.position.size.contains(point)
            || GameRules::Go.try_play(&self.position, Some(&self.prior.stones), color, point, self.rules).is_none()
    }
}

/// The selection followed from 原题面 to the shown position.
pub(super) struct Replay {
    /// 原题面 with the trial moves, without a wall.
    pub(super) position: Position,
    /// The anchors on the board, by their place in the selection. Joined chains keep one each.
    live: Vec<(usize, Point)>,
    /// How many anchors have been on the board on this line.
    born: usize,
    /// A captured chain could still come back with the next move.
    pending: bool,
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

    /// What bars a first move of the trial on account of the record's last one: nothing inside a
    /// wall, whose board starts as a setup of its own.
    pub(super) fn root_ko(&self, walled: bool, rules: PlayRules) -> Option<RootKo> {
        let (record, node) = self.source.as_ref().filter(|_| !walled)?;
        Some(RootKo { prior: self.before_root_move()?, position: record.position(*node), rules })
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            changed: self.changed || self.color.is_some(),
            ..Self::setup()
        };
    }

    pub(super) fn stop_picking(&mut self) {
        self.picking = false;
    }
}

/// The rectangle a wall as set now leaves for the problem; the whole board when none fits.
pub(super) fn range(s: &TsumegoSession) -> (Point, Point) {
    let size = s.problem.size;
    s.interior.unwrap_or((Point { x: 0, y: 0 }, Point { x: size.width - 1, y: size.height - 1 }))
}

fn neighbours(size: BoardSize, p: Point) -> impl Iterator<Item = Point> {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .map(move |(dx, dy)| Point { x: p.x.wrapping_add_signed(dx), y: p.y.wrapping_add_signed(dy) })
        .filter(move |&q| size.contains(q))
}

/// The connected stones at `point`, which holds one.
fn chain(pos: &Position, point: Point) -> Vec<Point> {
    let mut stones = vec![point];
    let mut next = 0;
    while let Some(&p) = stones.get(next) {
        next += 1;
        for q in neighbours(pos.size, p) {
            if pos.at(q) == pos.at(point) && !stones.contains(&q) {
                stones.push(q);
            }
        }
    }
    stones
}

/// Flood on the original board, including liberties beyond the search range. Shared
/// liberties and chains joined during play are visited only once: `anchors` gets one stone of
/// each chain.
fn mark(view: &mut TsumegoTargetView, pos: &Position, live: &[(usize, Point)]) {
    let mut seen = vec![false; pos.size.area()];
    view.anchors.clear();
    for &(_, anchor) in live {
        if seen[pos.size.index(anchor)] {
            continue;
        }
        view.anchors.push(anchor);
        let mut stack = vec![anchor];
        while let Some(p) = stack.pop() {
            if std::mem::replace(&mut seen[pos.size.index(p)], true) {
                continue;
            }
            if pos.at(p).is_none() {
                view.liberties.push(p);
            } else if pos.at(p) == view.color {
                view.stones.push(p);
                stack.extend(neighbours(pos.size, p));
            }
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn picking_target(&self) -> bool {
        self.tsumego_session
            .as_ref()
            .is_some_and(|s| s.mode == TsumegoMode::Frame && s.target.picking)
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
        if !s.trying() {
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
            color: None,
            anchors: target.anchors.iter().filter(|a| self.shown(a)).map(|a| a.point).collect(),
            stones: Vec::new(),
            liberties: Vec::new(),
            to_play: self.doc.record.node(self.cursor).to_play,
            black_threats: s.proof_threats[0],
            white_threats: s.proof_threats[1],
        };
        let selected = view.anchors.len();
        view.color = target.color.filter(|_| selected > 0);
        if let Some(Replay { position, live, born, .. }) = self.replay_target(s, &view) {
            mark(&mut view, &position, &live);
            if born != selected {
                // At least one selected move is absent on this branch. Keep the selection
                // in the session so returning to its continuation restores it.
                view.status = Status::Unplayed;
            } else if live.is_empty() && selected > 0 {
                view.status = Status::Captured;
            }
        } else {
            view.status = Status::Outside;
        }
        Some(view)
    }

    /// Whether the chain can stand on some line of the board shown. One whose move is set aside
    /// waits with it.
    fn shown(&self, anchor: &Anchor) -> bool {
        anchor.birth.is_none_or(|id| self.doc.record.contains(id))
    }

    /// Whether the chain is still selected: the trial move that placed it has not been removed.
    fn held(&self, anchor: &Anchor) -> bool {
        anchor.birth.is_none_or(|id| self.doc.record.holds(id))
    }

    pub(super) fn replay_target(
        &self,
        s: &TsumegoSession,
        view: &TsumegoTargetView,
    ) -> Option<Replay> {
        let record = &self.doc.record;
        let mut framed = record.position(ROOT);
        if let Some(frame) = &s.applied {
            if framed.stones != frame.root_stones || record.node(ROOT).to_play != frame.to_play {
                return None;
            }
        } else if framed.stones != s.problem.stones || record.node(ROOT).to_play != s.problem.to_play {
            return None;
        }
        let mut pos = Position::new(s.problem.size);
        pos.stones.clone_from(&s.problem.stones);
        let mut live: Vec<_> = s
            .target
            .anchors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.birth.is_none())
            .map(|(i, a)| (i, a.point))
            .collect();
        let mut born = live.len();
        if self.cursor == ROOT {
            return Some(Replay { position: pos, live, born, pending: false });
        }
        let mut before = None;
        let mut last_capture = None;
        let mut lost: Vec<(usize, Point)> = Vec::new();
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
            history.insert(key(&pos, s.problem.to_play));
        }
        let mut turn = s.problem.to_play;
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
                    let mut back: Vec<usize> = before.as_ref().zip(last_capture).map_or_else(Vec::new, |(prior, capture)| {
                        lost.iter()
                            .filter(|&&(_, anchor)| solver::restoration(prior, &pos, &next, anchor, capture, point))
                            .map(|&(i, _)| i)
                            .collect()
                    });
                    lost.clear();
                    live.retain(|&(i, p)| {
                        let survives = next.at(p) == s.target.color;
                        if !survives {
                            lost.push((i, p));
                        }
                        survives
                    });
                    // A lost anchor is eligible only on the next consecutive placement.
                    before = Some(pos);
                    last_capture = Some(point);
                    pos = next;
                    let selected_here = s.target.anchors.iter().position(|a| a.birth == Some(id));
                    back.extend(selected_here);
                    live.extend(back.into_iter().map(|i| (i, point)));
                    born += usize::from(selected_here.is_some());
                }
                _ => return None,
            }
            turn = turn.opposite();
        }
        // The public solver root carries occupied targets only. Do not drop a
        // selected group while it could still return on the very next move.
        let pending = before.as_ref().zip(last_capture).is_some_and(|(prior, capture)| {
            !lost.is_empty() && prior.stones.iter().enumerate().any(|(i, &stone)| {
                if stone != s.target.color || pos.stones[i].is_some() { return false; }
                let width = usize::from(pos.size.width);
                let reply = Point { x: (i % width) as u16, y: (i / width) as u16 };
                GameRules::Go.try_play(&pos, Some(&prior.stones), turn, reply, self.play_rules()).is_some_and(|next| {
                    (!superko || !history.contains(&key(&next, turn.opposite())))
                        && lost.iter().any(|&(_, a)| solver::restoration(prior, &pos, &next, a, capture, reply))
                })
            })
        });
        Some(Replay { position: pos, live, born, pending })
    }

    pub(super) fn proof_problem(&self, view: &TsumegoTargetView, ko: Ko) -> Option<Problem> {
        let s = self.tsumego_session.as_ref()?;
        if ko != Ko::Simple && s.target.source.is_none() && !s.target.fresh_setup {
            return None;
        }
        let Replay { position, live, pending, .. } = self.replay_target(s, view)?;
        if pending { return None; }
        let mut targets = Vec::with_capacity(live.len());
        for (_, p) in live {
            if !targets.contains(&p) { targets.push(p); }
        }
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
            if ko == Ko::Situational && record.node(*cursor).to_play != s.problem.to_play {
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
        if self.current_target(version).is_none() {
            return Ok(CommandResult::Unchanged);
        }
        if black > 9 || white > 9 {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "proof threats must be 0 to 9"));
        }
        let threats = [black, white];
        let session = self.tsumego_session.as_mut().unwrap();
        if session.proof_threats == threats {
            return Ok(CommandResult::Unchanged);
        }
        session.proof_threats = threats;
        session.target.generation += 1;
        self.reconcile_proof();
        Ok(CommandResult::Done)
    }

    /// Starts or ends choosing chains on the board; what is selected stays, and so does its proof.
    pub(super) fn pick_target(&mut self, version: &str, picking: bool) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if view.picking == picking || picking && view.status == Status::Outside {
            return Ok(CommandResult::Unchanged);
        }
        self.tsumego_session.as_mut().unwrap().target.picking = picking;
        Ok(CommandResult::Done)
    }

    /// Selects the chain at `point`, or drops it when it is selected. Chains which this position
    /// does not show stay selected, and with them the colour, also while their move is set aside.
    pub(super) fn select_target(&mut self, version: &str, point: Point) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version).filter(|v| v.picking) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(Replay { position, live, .. }) = self.tsumego_session.as_ref().and_then(|s| self.replay_target(s, &view)) else {
            return Ok(CommandResult::Unchanged);
        };
        if !position.size.contains(point) {
            return Ok(CommandResult::Unchanged);
        }
        let Some(color) = position.at(point) else {
            return Ok(match self.doc.record.position(self.cursor).at(point) {
                Some(_) => CommandResult::TsumegoTargetRefused { reason: Refusal::Wall },
                None => CommandResult::Unchanged,
            });
        };
        let target = &self.tsumego_session.as_ref().unwrap().target;
        if target.color.is_some_and(|c| c != color) && target.anchors.iter().any(|a| self.held(a)) {
            let reason = if view.color.is_some() { Refusal::OtherColor } else { Refusal::OtherColorHidden };
            return Ok(CommandResult::TsumegoTargetRefused { reason });
        }
        let stones = chain(&position, point);
        let dropped: Vec<usize> = live.into_iter().filter(|(_, p)| stones.contains(p)).map(|(i, _)| i).collect();
        let added = dropped.is_empty().then(|| self.anchor(&stones));
        let mut target = std::mem::take(&mut self.tsumego_session.as_mut().unwrap().target);
        let mut at = 0..;
        target.anchors.retain(|a| !at.next().is_some_and(|i| dropped.contains(&i)) && self.held(a));
        target.anchors.extend(added);
        target.color = (!target.anchors.is_empty()).then_some(color);
        target.changed = false;
        target.generation += 1;
        self.tsumego_session.as_mut().unwrap().target = target;
        self.reconcile_proof();
        Ok(CommandResult::Done)
    }

    /// The stone a chain is known by, whichever was clicked: one of 原题面, else the one played
    /// first, so the chain stays selected as far back as it goes.
    fn anchor(&self, stones: &[Point]) -> Anchor {
        let record = &self.doc.record;
        let path = record.path_to(self.cursor);
        let birth = |p: Point| {
            path.iter().rposition(|&id| matches!(record.node(id).kind, NodeKind::Move { point, .. } if point == p))
        };
        let (at, point) = stones.iter().map(|&p| (birth(p), p)).min_by_key(|&(at, _)| at).expect("a chain has stones");
        Anchor { point, birth: at.map(|i| path[i]) }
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

//! One tree of moves over changing starting positions: a move the present one does not allow is set
//! aside with everything after it, and comes back with a starting position that allows it. It keeps
//! its id, content and place among its siblings, and is no part of the record meanwhile: nothing
//! that walks, saves or edits the record sees it. It goes with the move it follows.

use std::rc::Rc;

use super::{GameRecord, NodeId, NodeKind, PlayRules, Point, Position, Stone, ROOT};

impl GameRecord {
    /// Makes `stones` (row-major) with `to_play` the starting position and plays every move again
    /// from it, those set aside before included. A move whose point is taken, or which ko, suicide
    /// or, as a first move, `barred` forbids, is set aside; passes always stay.
    pub(crate) fn play_from(
        &mut self,
        stones: &[Option<Stone>],
        to_play: Stone,
        rules: PlayRules,
        barred: impl Fn(Stone, Point) -> bool,
    ) {
        self.bring_back();
        self.set_start(stones, to_play);
        let game = self.rules();
        let mut pending: Vec<(NodeId, Option<Rc<Position>>, Rc<Position>)> = vec![(ROOT, None, Rc::new(self.position(ROOT)))];
        while let Some((at, before, here)) = pending.pop() {
            let number = self.node(at).move_number;
            let ko = before.as_ref().map(|b| b.stones.as_slice());
            let (mut stay, mut aside) = (Vec::new(), Vec::new());
            for (place, child) in std::mem::take(&mut self.node_mut(at).children).into_iter().enumerate() {
                let node = self.node_mut(child);
                node.move_number = number + u32::from(node.kind.is_action());
                let next = match node.kind {
                    NodeKind::Move { color, point } if at == ROOT && barred(color, point) => None,
                    NodeKind::Move { color, point } => game.try_play(&here, ko, color, point, rules),
                    _ => {
                        let mut next = (*here).clone();
                        next.enter(node, game);
                        Some(next)
                    }
                };
                match next {
                    Some(next) => {
                        stay.push(child);
                        pending.push((child, Some(Rc::clone(&here)), Rc::new(next)));
                    }
                    None => {
                        self.set_live(child, false);
                        aside.push((place, child));
                    }
                }
            }
            let first_went = aside.first().is_some_and(|&(place, _)| place == 0);
            let node = self.node_mut(at);
            node.children = stay;
            node.aside = aside;
            if first_went {
                self.align_turn_with_first_child(at);
            }
        }
    }

    /// Puts every move set aside back in its place.
    fn bring_back(&mut self) {
        let holding: Vec<NodeId> = self.nodes().filter(|(_, n)| !n.aside.is_empty()).map(|(id, _)| id).collect();
        for at in holding {
            let mut aside = std::mem::take(&mut self.node_mut(at).aside);
            aside.sort_by_key(|&(place, _)| place);
            let first_comes = aside[0].0 == 0;
            for (place, id) in aside {
                let children = &mut self.node_mut(at).children;
                children.insert(place.min(children.len()), id);
                self.set_live(id, true);
            }
            if first_comes {
                self.align_turn_with_first_child(at);
            }
        }
    }

    fn set_live(&mut self, id: NodeId, live: bool) {
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            let node = self.node_mut(id);
            node.live = live;
            stack.extend_from_slice(&node.children);
        }
    }

    /// The variations set `aside` at a node played again go on from `at`, its new place.
    pub(super) fn adopt_aside(&mut self, at: NodeId, aside: Vec<(usize, NodeId)>) {
        for &(_, id) in &aside {
            self.node_mut(id).parent = Some(at);
        }
        self.node_mut(at).aside.extend(aside);
    }

    /// Drops the moves set aside for good.
    pub(crate) fn forget_aside(&mut self) {
        for node in &mut self.nodes {
            node.aside.clear();
        }
    }

    /// How many moves and passes are set aside.
    pub(crate) fn moves_aside(&self) -> u32 {
        let mut stack: Vec<NodeId> = self.nodes().flat_map(|(_, n)| n.aside.iter().map(|&(_, id)| id)).collect();
        let mut count = 0;
        while let Some(id) = stack.pop() {
            let node = self.node(id);
            count += u32::from(node.kind.is_action());
            stack.extend_from_slice(&node.children);
        }
        count
    }

    /// Whether anything was played from the root, set aside or not.
    pub(crate) fn has_moves(&self) -> bool {
        self.has_children_of_root() || !self.node(ROOT).aside.is_empty()
    }

    /// The last node on the way to `id` that is in the record: `id` itself unless it is set aside;
    /// `None` for a removed one.
    pub(crate) fn nearest(&self, id: NodeId) -> Option<NodeId> {
        let mut at = Some(id).filter(|&id| (id as usize) < self.nodes.len());
        while let Some(id) = at {
            let node = self.node(id);
            if node.live {
                return Some(id);
            }
            at = node.parent;
        }
        None
    }
}

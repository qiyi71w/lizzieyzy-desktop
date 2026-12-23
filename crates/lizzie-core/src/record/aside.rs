//! One tree of moves over changing starting positions: a move the present one does not allow is set
//! aside with everything after it, and comes back with a starting position that allows it. It keeps
//! its id, content and place among its siblings, and is no part of the record meanwhile: nothing
//! that walks or saves the record sees it. It goes with the move it follows. [`Node::order`] holds
//! the places; edits change the continuations of a node through this module, so they hold whatever
//! is edited around them.
//!
//! [`Node::order`]: super::Node::order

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
            let all = std::mem::take(&mut self.node_mut(at).children);
            let mut stay = Vec::with_capacity(all.len());
            for &child in &all {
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
                    None => self.set_aside(child),
                }
            }
            let first_went = stay.first() != all.first();
            let node = self.node_mut(at);
            if stay.len() < all.len() {
                node.order = all;
            }
            node.children = stay;
            if first_went {
                self.align_turn_with_first_child(at);
            }
        }
    }

    /// Puts every move set aside back in its place, however deep.
    fn bring_back(&mut self) {
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            let node = self.node_mut(id);
            node.live = true;
            if !node.order.is_empty() {
                let first_comes = node.children.first() != node.order.first();
                node.children = std::mem::take(&mut node.order);
                if first_comes {
                    self.align_turn_with_first_child(id);
                }
            }
            stack.extend_from_slice(&self.node(id).children);
        }
    }

    fn set_aside(&mut self, id: NodeId) {
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            let node = self.node_mut(id);
            node.live = false;
            stack.extend_from_slice(&node.children);
        }
    }

    /// Every continuation of `at` in order, those set aside included.
    pub(super) fn continuations(&self, at: NodeId) -> &[NodeId] {
        let node = self.node(at);
        if node.order.is_empty() { &node.children } else { &node.order }
    }

    /// Changes the continuations of `at`, those set aside included.
    pub(super) fn edit_continuations(&mut self, at: NodeId, edit: impl FnOnce(&mut Vec<NodeId>)) {
        let node = self.node_mut(at);
        if node.order.is_empty() {
            return edit(&mut node.children);
        }
        let mut all = std::mem::take(&mut node.order);
        edit(&mut all);
        let shown: Vec<NodeId> = all.iter().copied().filter(|&c| self.node(c).live).collect();
        let node = self.node_mut(at);
        if shown.len() < all.len() {
            node.order = all;
        }
        node.children = shown;
    }

    /// The variation `id` set aside, taken out where it was, comes last after `at` now.
    pub(super) fn adopt_aside(&mut self, at: NodeId, id: NodeId) {
        self.node_mut(id).parent = Some(at);
        let node = self.node_mut(at);
        if node.order.is_empty() {
            node.order.clone_from(&node.children);
        }
        node.order.push(id);
    }

    /// Drops the moves set aside for good.
    pub(crate) fn forget_aside(&mut self) {
        for at in 0..self.nodes.len() {
            for id in std::mem::take(&mut self.nodes[at].order) {
                if !self.node(id).live {
                    self.mark_removed(id);
                }
            }
        }
    }

    /// How many moves and passes are set aside.
    pub(crate) fn moves_aside(&self) -> u32 {
        let mut stack = vec![ROOT];
        let mut count = 0;
        while let Some(id) = stack.pop() {
            let node = self.node(id);
            count += u32::from(!node.live && node.kind.is_action());
            stack.extend_from_slice(self.continuations(id));
        }
        count
    }

    /// Whether anything follows `at`, set aside or not.
    pub(crate) fn has_continuations(&self, at: NodeId) -> bool {
        !self.continuations(at).is_empty()
    }

    /// Whether anything was played from the root, set aside or not.
    pub(crate) fn has_moves(&self) -> bool {
        self.has_continuations(ROOT)
    }

    /// Whether `id` has not been removed: it is in the record or set aside.
    pub(crate) fn holds(&self, id: NodeId) -> bool {
        id == ROOT || self.nodes.get(id as usize).is_some_and(|n| n.parent.is_some())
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

//! 手顺: the line of 试下 the panel lists and browsing steps along. The record keeps every
//! variation; the session keeps which one is selected, so going back leaves the later moves of
//! that line in place. The problem alone and the problem inside a wall share the one record: a
//! move the board shown does not allow is set aside in it with what follows
//! ([`GameRecord::play_from`]). Nothing here depends on an engine.

use super::*;
use crate::api::{TsumegoTrailMove, TsumegoTrailStep, TsumegoTrailView};
use crate::browse::Navigation;
use crate::record::NodeKind;

fn trail_move(record: &GameRecord, node: NodeId) -> Option<TsumegoTrailMove> {
    let (color, point) = match record.node(node).kind {
        NodeKind::Move { color, point } => (color, Some(point)),
        NodeKind::Pass { color } => (color, None),
        _ => return None,
    };
    Some(TsumegoTrailMove { node, color, point })
}

impl Workbench {
    /// The nodes of the selected line in 试下, root first: through the shown position, on along
    /// the line that was selected, as far as this board allows it. `None` outside 试下.
    pub(in crate::workbench) fn trail(&self) -> Option<Vec<NodeId>> {
        let line = self.tsumego_session.as_ref().filter(|s| s.trying())?.line;
        let record = &self.doc.record;
        let through = |node| record.path_to(record.line_end(node));
        let mut nodes = record.nearest(line).map_or_else(Vec::new, through);
        if !nodes.contains(&self.cursor) {
            nodes = through(self.cursor);
        }
        nodes.retain(|&n| record.node(n).kind != NodeKind::DummyPass);
        Some(nodes)
    }

    /// A shown position off the selected line selects its own. A line whose last moves are set
    /// aside stays selected until another one is entered.
    pub(in crate::workbench) fn follow_trail(&mut self) {
        let Some(end) = self.trail().and_then(|nodes| nodes.last().copied()) else { return };
        let record = &self.doc.record;
        if let Some(session) = &mut self.tsumego_session {
            let waits = record.nearest(session.line).filter(|&n| n != session.line);
            if waits.is_none_or(|n| !record.path_to(n).contains(&self.cursor)) {
                session.line = end;
            }
        }
    }

    /// Where a forward browsing step lands on the selected line; `None` when `nav` is not one,
    /// and outside 试下.
    pub(in crate::workbench) fn trail_step(&self, nav: Navigation) -> Option<NodeId> {
        if !matches!(nav, Navigation::Forward(_) | Navigation::Last | Navigation::NextComment) {
            return None;
        }
        let nodes = self.trail()?;
        let ahead = &nodes[nodes.iter().position(|&n| n == self.cursor)?..];
        let steps = match nav {
            Navigation::Forward(n) => n as usize,
            Navigation::NextComment => ahead
                .iter()
                .skip(1)
                .position(|&n| !self.doc.record.node(n).comment.is_empty())
                .map_or(usize::MAX, |i| i + 1),
            _ => usize::MAX,
        };
        Some(ahead[steps.min(ahead.len() - 1)])
    }

    /// Where 跳转 to move `number` lands on the selected line; `None` outside 试下.
    pub(in crate::workbench) fn trail_move_number(&self, number: u32) -> Option<NodeId> {
        self.trail()?.into_iter().take_while(|&n| self.doc.record.node(n).move_number <= number).last()
    }

    pub(super) fn trail_view(&self) -> Option<TsumegoTrailView> {
        let nodes = self.trail()?;
        let record = &self.doc.record;
        let mut shown = 0;
        let mut steps = Vec::with_capacity(nodes.len());
        for &node in &nodes {
            if let (Some(played), Some(parent)) = (trail_move(record, node), record.parent(node)) {
                let siblings = record.node(parent).children.iter().filter(|&&n| n != node);
                steps.push(TsumegoTrailStep { played, others: siblings.filter_map(|&n| trail_move(record, n)).collect() });
            }
            if node == self.cursor {
                shown = steps.len() as u32;
            }
        }
        Some(TsumegoTrailView { steps, shown, hidden: record.moves_aside() })
    }
}

//! The operations behind [`DocumentEdit`]: moves and passes, insertion and stone edits that
//! replay the following moves, removal, branch order, side to play, starting-position setup,
//! whole-record transforms, comments, markup and player names.
//!
//! Behaviour follows the fixed Java build (`rules/Board.java` `place`/`pass`/`deleteMove`/
//! `moveBranchUp`/`setAsMainBranch`/`editMove`/`setup*`/`convertCurrentPositionToStartingPosition`/
//! `getAllMovelist`, `BoardHistoryNode.addOrGoto`, `LizzieFrame.insertMove`/`DraggedReleased`/
//! `tryToMarkup`). Where Java rebuilds moves through `MoveLinkedList` it keeps only coordinates and
//! colours; here the rebuilt nodes keep their comments, marks, setup snapshots and non-analysis
//! properties (Java silently dropped them), while analysis data (`LZ*`) of a node whose position
//! changed is dropped.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    DocumentEdit, GameInfo, GameRecord, Mark, MarkKind, NodeId, NodeKind, PlayRules, Point, Position, Property,
    RootCarry, Setup, Stone, ROOT,
};

/// A change to a stone already on the board (RightClickMenu2 反色 / 删除 / 移动, dragging).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum StoneChange {
    /// The stone changes colour.
    Switch,
    /// The stone is taken out of the record.
    Delete,
    /// The stone moves to an empty point.
    MoveTo { point: Point },
}

/// Markup tool of the top toolbar (`LizzieFrame.markupType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MarkTool {
    Letter,
    Number,
    Circle,
    Cross,
    Square,
    Triangle,
    Eraser,
}

/// Whole-record transforms of the Edit menu (`Board.exchangeBlackWhite`, `SpinAndMirror`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Transform {
    /// 交换黑白: every stone and pass changes colour, and so does the side to play.
    ExchangeColors,
    /// 向右旋转 (type 1): `(x, y) → (w-1-y, x)`.
    RotateRight,
    /// 向左旋转 (type 2): `(x, y) → (y, h-1-x)`.
    RotateLeft,
    /// 水平翻转 (type 3): `(x, y) → (w-1-x, y)`.
    MirrorVertical,
    /// 垂直翻转 (type 4): `(x, y) → (x, h-1-y)`.
    MirrorHorizontal,
}

/// Why an edit was refused; the record is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    UnknownNode(NodeId),
    /// Starting-position setup edits only a root that has nothing after it
    /// (`LizzieFrame.setupEditRequiresRootOnly`).
    SetupRequiresRootOnly,
    /// Rotation needs a square board (`SpinAndMirror.noneSquareError`).
    NotSquare,
    /// The 棋类 changes only on a record without moves and setup stones.
    GameTypeNeedsEmptyRecord,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::UnknownNode(n) => write!(f, "no node {n} in this document"),
            EditError::SetupRequiresRootOnly => f.write_str("setup edits only a root without moves"),
            EditError::NotSquare => f.write_str("only a square board can be rotated"),
            EditError::GameTypeNeedsEmptyRecord => f.write_str("the game type changes only on an empty record"),
        }
    }
}

/// Result of an applied edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Something in the record changed (its tree, a position or node content).
    pub changed: bool,
    /// Content a saved file holds changed; the document revision moves on.
    pub content: bool,
    /// The node the edit leads to: the played or followed move, the inserted move, the parent of a
    /// removed node, the current node after a replay.
    pub node: Option<NodeId>,
}

impl Applied {
    fn content(node: Option<NodeId>) -> Applied {
        Applied {
            changed: true,
            content: true,
            node,
        }
    }

    fn unchanged(node: Option<NodeId>) -> Applied {
        Applied {
            changed: false,
            content: false,
            node,
        }
    }
}

/// A node taken out of the tree to be played again (`MoveLinkedList`, keeping node content).
struct Carry {
    old: NodeId,
    kind: NodeKind,
    setup: Setup,
    explicit_to_play: Option<Stone>,
    to_play: Stone,
    comment: String,
    marks: Vec<Mark>,
    properties: Vec<Property>,
    children: Vec<Follow>,
}

/// A continuation of a node being played again.
enum Follow {
    Shown(Carry),
    /// One set aside ([`super::Node::order`]), which is not played again.
    Aside(NodeId),
}

/// Analysis results stored in the file (`LZ`, `LZ2`, `LZOP`, `LZOP2`) belong to one position.
fn without_analysis(properties: Vec<Property>) -> Vec<Property> {
    properties.into_iter().filter(|p| !p.id.starts_with("LZ")).collect()
}

impl GameRecord {
    /// Applies `edit`. An edit naming a node that is not in this record, or one the rules refuse
    /// to apply, leaves the record unchanged; an illegal move is ignored like Java (`Ok` with
    /// nothing changed and no node).
    pub fn apply(&mut self, edit: &DocumentEdit) -> Result<Applied, EditError> {
        let known = |rec: &GameRecord, n: NodeId| {
            if rec.contains(n) {
                Ok(())
            } else {
                Err(EditError::UnknownNode(n))
            }
        };
        match edit {
            DocumentEdit::SetComment { node, comment } => {
                known(self, *node)?;
                let target = &mut self.node_mut(*node).comment;
                if target == comment {
                    return Ok(Applied::unchanged(None));
                }
                comment.clone_into(target);
                Ok(Applied::content(None))
            }
            DocumentEdit::SetKomi { komi } => {
                if self.info.komi == *komi {
                    return Ok(Applied::unchanged(None));
                }
                self.info.komi = *komi;
                Ok(Applied::content(None))
            }
            DocumentEdit::SetPlayers { black, white } => {
                if &self.info.black == black && &self.info.white == white {
                    return Ok(Applied::unchanged(None));
                }
                black.clone_into(&mut self.info.black);
                white.clone_into(&mut self.info.white);
                Ok(Applied::content(None))
            }
            DocumentEdit::SetResult { result } => {
                if &self.info.result == result {
                    return Ok(Applied::unchanged(None));
                }
                result.clone_into(&mut self.info.result);
                Ok(Applied::content(None))
            }
            DocumentEdit::SetHandicap { handicap } => {
                if self.info.handicap == *handicap {
                    return Ok(Applied::unchanged(None));
                }
                self.info.handicap = *handicap;
                Ok(Applied::content(None))
            }
            DocumentEdit::SetGameType { game_type } => {
                if self.game_type == *game_type {
                    return Ok(Applied::unchanged(None));
                }
                if !self.is_empty() {
                    return Err(EditError::GameTypeNeedsEmptyRecord);
                }
                self.game_type = *game_type;
                // The other 棋类's record starts without what was read for this one: its `GM`,
                // and a `KM` / `KO`, which only a Gomoku record writes back as read.
                self.node_mut(ROOT).properties.retain(|p| !matches!(p.id.as_str(), "GM" | "KM" | "KO"));
                Ok(Applied::content(None))
            }
            DocumentEdit::SetGomokuRule { rule } => {
                // Only a Gomoku record has a 五子棋规则; a Go record stays as it is.
                if self.game_type != super::GameType::Gomoku || self.gomoku_rule == *rule {
                    return Ok(Applied::unchanged(None));
                }
                self.gomoku_rule = *rule;
                Ok(Applied::content(None))
            }
            DocumentEdit::SetRules { rules } => {
                let states = |text: &Option<String>| text.as_deref().is_some_and(|t| rules.declared_by(t));
                if self.game_type != super::GameType::Go || states(&self.info.rules) {
                    return Ok(Applied::unchanged(None));
                }
                self.info.rules = match &self.info.rules_read {
                    read @ Some(_) if states(read) => read.clone(),
                    _ => Some(rules.sgf_text()),
                };
                Ok(Applied::content(None))
            }
            DocumentEdit::CarryRules { rules, read } => {
                if self.game_type != super::GameType::Go || rules.is_empty() {
                    return Ok(Applied::unchanged(None));
                }
                if self.info.rules.as_deref() == Some(rules.as_str()) && self.info.rules_read == *read {
                    return Ok(Applied::unchanged(None));
                }
                self.info.rules = Some(rules.clone());
                self.info.rules_read = read.clone();
                Ok(Applied::content(None))
            }
            DocumentEdit::Play {
                at,
                color,
                point,
                alternate,
                rules,
            } => {
                known(self, *at)?;
                let kind = NodeKind::Move {
                    color: *color,
                    point: *point,
                };
                Ok(match self.place(*at, kind, *rules, *alternate) {
                    Some((node, created)) if created => Applied::content(Some(node)),
                    Some((node, _)) => Applied::unchanged(Some(node)),
                    None => Applied::unchanged(None),
                })
            }
            DocumentEdit::Pass { at, color } => {
                known(self, *at)?;
                let kind = NodeKind::Pass { color: *color };
                Ok(match self.place(*at, kind, PlayRules::default(), true) {
                    Some((node, true)) => Applied::content(Some(node)),
                    Some((node, false)) => Applied::unchanged(Some(node)),
                    None => Applied::unchanged(None),
                })
            }
            DocumentEdit::PassBranch { at, color } => {
                known(self, *at)?;
                let node = self.push_child(*at, NodeKind::Pass { color: *color });
                Ok(Applied::content(Some(node)))
            }
            DocumentEdit::PlayBranch { at, color, point, rules } => {
                known(self, *at)?;
                if !self.is_legal(*at, *color, *point, *rules) { return Ok(Applied::unchanged(None)); }
                let node = self.push_child(*at, NodeKind::Move { color: *color, point: *point });
                Ok(Applied::content(Some(node)))
            }
            DocumentEdit::AddBranch { at, moves, rules } => {
                known(self, *at)?;
                Ok(self.add_branch(*at, moves, *rules))
            }
            DocumentEdit::EndPlaceholder { at, present } => {
                known(self, *at)?;
                let children = self.node(*at).children.clone();
                let changed = match (*present, &children[..]) {
                    (true, []) => {
                        self.push_child(*at, NodeKind::DummyPass);
                        true
                    }
                    (false, &[only]) if self.is_end_dummy(only) => {
                        self.detach(only);
                        true
                    }
                    _ => false,
                };
                Ok(Applied { changed, content: false, node: None })
            }
            DocumentEdit::Insert {
                at,
                color,
                point,
                rules,
            } => {
                known(self, *at)?;
                Ok(self.insert(*at, *color, *point, *rules))
            }
            DocumentEdit::EditStone {
                at,
                point,
                change,
                rules,
            } => {
                known(self, *at)?;
                Ok(self.edit_stone(*at, *point, *change, *rules))
            }
            DocumentEdit::Remove { node } => {
                known(self, *node)?;
                let Some(parent) = self.parent(*node) else {
                    return Ok(Applied::unchanged(None));
                };
                self.detach(*node);
                Ok(Applied::content(Some(parent)))
            }
            DocumentEdit::MoveBranch { node, up } => {
                known(self, *node)?;
                Ok(self.move_branch(*node, *up))
            }
            DocumentEdit::SetAsMain { node } => {
                known(self, *node)?;
                let mut changed = false;
                while self.promote_once(*node) {
                    changed = true;
                }
                Ok(if changed {
                    Applied::content(None)
                } else {
                    Applied::unchanged(None)
                })
            }
            DocumentEdit::SetToPlay { node, color } => {
                known(self, *node)?;
                Ok(self.set_to_play(*node, *color))
            }
            DocumentEdit::SetupStone { point, stone } => {
                self.setup_root()?;
                Ok(self.setup_stone(*point, *stone))
            }
            DocumentEdit::SetupClearAll => {
                self.setup_root()?;
                let root = self.node_mut(ROOT);
                if root.setup.is_empty() {
                    return Ok(Applied::unchanged(None));
                }
                root.setup = Setup::default();
                self.root_carry.move_numbers.clear();
                self.restamp_position(ROOT);
                Ok(Applied::content(None))
            }
            DocumentEdit::SetupSideToPlay { color } => {
                self.setup_root()?;
                Ok(self.set_to_play(ROOT, *color))
            }
            DocumentEdit::AppendSnapshot {
                at,
                setup,
                to_play,
                explicit_to_play,
            } => {
                known(self, *at)?;
                let node = self.push_child(*at, NodeKind::Snapshot);
                let n = self.node_mut(node);
                n.setup = setup.clone();
                n.to_play = *to_play;
                n.explicit_to_play = *explicit_to_play;
                Ok(Applied::content(Some(node)))
            }
            DocumentEdit::ConvertToStartingPosition { node } => {
                known(self, *node)?;
                Ok(self.convert_to_start(*node))
            }
            DocumentEdit::ReplaceWithPosition { stones, to_play } => Ok(self.replace_with_position(stones, *to_play)),
            DocumentEdit::SyncSnapshot {
                stones,
                to_play,
                explicit_to_play,
                move_number,
                black_captures,
                white_captures,
                move_numbers,
                comment,
                properties,
            } => {
                let (info, komi_declared) = (std::mem::take(&mut self.info), self.komi_declared);
                self.replace_with_position(stones, *to_play);
                self.info = info;
                self.komi_declared = komi_declared;
                let area = self.size.area();
                self.root_carry = RootCarry {
                    black_captures: *black_captures,
                    white_captures: *white_captures,
                    move_numbers: if move_numbers.len() == area { move_numbers.clone() } else { Vec::new() },
                };
                let root = self.node_mut(ROOT);
                root.explicit_to_play = *explicit_to_play;
                root.move_number = *move_number;
                root.comment = comment.clone();
                root.properties = without_analysis(properties.clone());
                Ok(Applied::content(Some(ROOT)))
            }
            DocumentEdit::Transform(t) => self.transform(*t),
            DocumentEdit::ToggleMark { node, point, tool } => {
                known(self, *node)?;
                Ok(self.toggle_mark(*node, *point, *tool))
            }
            DocumentEdit::ClearMarks { node } => {
                known(self, *node)?;
                let marks = &mut self.node_mut(*node).marks;
                if marks.is_empty() {
                    return Ok(Applied::unchanged(None));
                }
                marks.clear();
                Ok(Applied::content(None))
            }
            DocumentEdit::SyncMainline { line, retractable, rules } => Ok(self.sync_mainline(line, retractable, *rules)),
            DocumentEdit::AddSourceBranch { at, line, rules } => {
                known(self, *at)?;
                Ok(self.add_source_branch(*at, line, *rules))
            }
        }
    }

    /// See [`DocumentEdit::SyncMainline`].
    fn sync_mainline(&mut self, line: &[super::SourceAction], retractable: &[NodeId], rules: PlayRules) -> Applied {
        let mut at = ROOT;
        let mut changed = false;
        for action in line {
            let same = self.node(at).children.iter().copied().find(|&c| self.node(c).kind == action.kind);
            let next = match same {
                Some(child) => child,
                None => {
                    let legal = match action.kind {
                        NodeKind::Move { color, point } => self.is_legal(at, color, point, rules),
                        NodeKind::Pass { .. } => true,
                        NodeKind::Snapshot | NodeKind::DummyPass => false,
                    };
                    if !legal {
                        break;
                    }
                    let id = self.add_action(at, action.kind);
                    action.comment.clone_into(&mut self.node_mut(id).comment);
                    changed = true;
                    id
                }
            };
            if self.main_child(at) != Some(next) {
                self.reorder(at, next, 0);
                changed = true;
            }
            at = next;
        }
        if let Some(rest) = self.main_child(at) {
            let mut stack = vec![rest];
            let mut all = true;
            while let Some(n) = stack.pop() {
                if !retractable.contains(&n) {
                    all = false;
                    break;
                }
                stack.extend(self.node(n).children.iter().copied());
            }
            if all {
                self.detach(rest);
                changed = true;
            }
        }
        Applied { changed, content: changed, node: Some(at) }
    }

    // ------------------------------------------------------------------------ placing

    /// `Board.place` / `Board.pass` from `at`: the move a click repeats is followed, an illegal
    /// stone is refused, an equal existing variation is followed, else a new last variation is
    /// added. Returns the node and whether it was created.
    ///
    /// `follow_main_by_point`: the alternate-colour fast path (`blackorwhite == 0`) follows the
    /// main continuation at the same point whatever its colour; a pass always follows a real pass
    /// that continues the line.
    fn place(
        &mut self,
        at: NodeId,
        kind: NodeKind,
        rules: PlayRules,
        follow_main_by_point: bool,
    ) -> Option<(NodeId, bool)> {
        if let Some(next) = self.visible_main_child(at) {
            let repeats = match (kind, self.node(next).kind) {
                (NodeKind::Move { point, .. }, NodeKind::Move { point: p, .. }) => follow_main_by_point && p == point,
                (NodeKind::Pass { .. }, NodeKind::Pass { .. }) => true,
                _ => false,
            };
            if repeats {
                return Some((next, false));
            }
        }
        if let NodeKind::Move { color, point } = kind {
            if !self.is_legal(at, color, point, rules) {
                return None;
            }
        }
        if let Some(&same) = self.node(at).children.iter().find(|&&c| self.node(c).kind == kind) {
            return Some((same, false));
        }
        Some((self.add_action(at, kind), true))
    }

    /// First child unless it is an end placeholder (`BoardHistoryNode.next(false)`).
    fn visible_main_child(&self, id: NodeId) -> Option<NodeId> {
        self.main_child(id).filter(|&c| !self.is_end_dummy(c))
    }

    fn is_end_dummy(&self, id: NodeId) -> bool {
        let n = self.node(id);
        n.kind == NodeKind::DummyPass && n.children.is_empty()
    }

    /// Whether `color` may play at `point` of `at`'s position under the record's 棋类规则.
    fn is_legal(&self, at: NodeId, color: Stone, point: Point, rules: PlayRules) -> bool {
        if !self.size.contains(point) {
            return false;
        }
        let before = self.parent(at).map(|b| self.position(b).stones);
        self.rules()
            .try_play(&self.position(at), before.as_deref(), color, point, rules)
            .is_some()
    }

    /// `BoardHistoryNode.addOrGoto` adding a node: an end placeholder is replaced, and an action
    /// node without `PL` that gets its first continuation takes that move's colour as its side
    /// to play (`alignParentTurnStateWithFirstActionChild`).
    fn add_action(&mut self, at: NodeId, kind: NodeKind) -> NodeId {
        let dummy = self.main_child(at).filter(|&c| self.is_end_dummy(c));
        let first = self.node(at).children.is_empty();
        let id = self.push_child(at, kind);
        if let Some(d) = dummy {
            self.edit_continuations(at, |all| {
                all.retain(|&c| c != id);
                let slot = all.iter().position(|&c| c == d).expect("placeholder child");
                all[slot] = id;
            });
            self.mark_removed(d);
        } else if first {
            self.align_turn_with_first_child(at);
        }
        id
    }

    fn add_branch(&mut self, at: NodeId, moves: &[Option<Point>], rules: PlayRules) -> Applied {
        let Some((&first, rest)) = moves.split_first() else {
            return Applied::unchanged(None);
        };
        let kind = |color: Stone, point: Option<Point>| match point {
            Some(point) => NodeKind::Move { color, point },
            None => NodeKind::Pass { color },
        };
        let color = self.node(at).to_play;
        if first.is_some_and(|p| !self.is_legal(at, color, p, rules)) {
            return Applied::unchanged(None);
        }
        if self.node(at).children.is_empty() {
            self.push_child(at, NodeKind::DummyPass);
        }
        let mut cur = self.push_child(at, kind(color, first));
        for &point in rest {
            let color = self.node(cur).to_play;
            match self.place(cur, kind(color, point), rules, false) {
                Some((next, _)) => cur = next,
                None => break,
            }
        }
        Applied::content(None)
    }

    fn add_source_branch(&mut self, at: NodeId, line: &[super::SourceAction], rules: PlayRules) -> Applied {
        let Some((first, rest)) = line.split_first() else {
            return Applied::unchanged(None);
        };
        let legal = |rec: &Self, at: NodeId, kind: NodeKind| match kind {
            NodeKind::Move { color, point } => rec.is_legal(at, color, point, rules),
            NodeKind::Pass { .. } => true,
            NodeKind::Snapshot | NodeKind::DummyPass => false,
        };
        if !legal(self, at, first.kind) {
            return Applied::unchanged(None);
        }
        if self.node(at).children.is_empty() {
            self.push_child(at, NodeKind::DummyPass);
        }
        let mut cur = self.push_child(at, first.kind);
        first.comment.clone_into(&mut self.node_mut(cur).comment);
        for action in rest {
            if let Some(same) = self.node(cur).children.iter().copied().find(|&c| self.node(c).kind == action.kind) {
                cur = same;
                continue;
            }
            if !legal(self, cur, action.kind) {
                break;
            }
            cur = self.add_action(cur, action.kind);
            action.comment.clone_into(&mut self.node_mut(cur).comment);
        }
        Applied::content(None)
    }

    // ------------------------------------------------------------------------ removal

    /// Takes `id` and everything after it out of the tree.
    fn detach(&mut self, id: NodeId) {
        if let Some(parent) = self.parent(id) {
            self.edit_continuations(parent, |all| all.retain(|&c| c != id));
        }
        self.mark_removed(id);
    }

    pub(super) fn mark_removed(&mut self, id: NodeId) {
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = self.node_mut(n);
            node.live = false;
            node.parent = None;
            self.edit_continuations(n, |all| stack.append(all));
        }
    }

    // ------------------------------------------------------------------------ replaying

    /// Takes everything after `at` out of the tree, to be played again.
    fn take_after(&mut self, at: NodeId) -> Vec<Follow> {
        let mut all = Vec::new();
        self.edit_continuations(at, |c| all.append(c));
        all.into_iter().map(|c| if self.node(c).live { Follow::Shown(self.take(c)) } else { Follow::Aside(c) }).collect()
    }

    fn take(&mut self, id: NodeId) -> Carry {
        let children = self.take_after(id);
        let n = self.node_mut(id);
        n.live = false;
        n.parent = None;
        Carry {
            old: id,
            kind: n.kind,
            setup: n.setup.clone(),
            explicit_to_play: n.explicit_to_play,
            to_play: n.to_play,
            comment: n.comment.clone(),
            marks: n.marks.clone(),
            properties: n.properties.clone(),
            children,
        }
    }

    /// Plays a taken node again under `parent` (`placeLinkedList`): a move that is no longer
    /// legal there is skipped and what followed it continues from `parent`; a move equal to an
    /// existing variation joins it. `map` records where every old node ended up.
    fn replay(
        &mut self,
        parent: NodeId,
        carry: Carry,
        rules: PlayRules,
        map: &mut HashMap<NodeId, NodeId>,
    ) -> Option<NodeId> {
        let landed = match carry.kind {
            NodeKind::Move { .. } | NodeKind::Pass { .. } => match self.place(parent, carry.kind, rules, false) {
                Some((id, created)) => {
                    let node = self.node_mut(id);
                    if created {
                        node.comment = carry.comment;
                        node.marks = carry.marks;
                        node.properties = without_analysis(carry.properties);
                    } else {
                        if node.comment.is_empty() {
                            node.comment = carry.comment;
                        }
                        if node.marks.is_empty() {
                            node.marks = carry.marks;
                        }
                    }
                    Some(id)
                }
                None => None,
            },
            NodeKind::Snapshot | NodeKind::DummyPass => {
                let id = self.push_child(parent, carry.kind);
                let node = self.node_mut(id);
                node.setup = carry.setup;
                node.explicit_to_play = carry.explicit_to_play;
                if carry.kind == NodeKind::Snapshot {
                    node.to_play = carry.explicit_to_play.unwrap_or(carry.to_play);
                }
                node.comment = carry.comment;
                node.marks = carry.marks;
                node.properties = without_analysis(carry.properties);
                Some(id)
            }
        };
        let next_parent = landed.unwrap_or(parent);
        map.insert(carry.old, next_parent);
        self.replay_after(next_parent, carry.children, rules, map);
        landed
    }

    /// Plays what was taken from after a node again after `at`; what is set aside stays so.
    fn replay_after(&mut self, at: NodeId, taken: Vec<Follow>, rules: PlayRules, map: &mut HashMap<NodeId, NodeId>) {
        for follow in taken {
            match follow {
                Follow::Shown(carry) => {
                    self.replay(at, carry, rules, map);
                }
                Follow::Aside(id) => self.adopt_aside(at, id),
            }
        }
    }

    /// Moves `child` of `parent` to position `index` among all its continuations.
    fn reorder(&mut self, parent: NodeId, child: NodeId, index: usize) {
        self.edit_continuations(parent, |all| {
            if let Some(at) = all.iter().position(|&c| c == child) {
                all.remove(at);
                all.insert(index.min(all.len()), child);
            }
        });
    }

    /// `LizzieFrame.insertMove`: a move between `at` and everything that followed it, which is
    /// played again after the new move. The new move is the current node afterwards.
    fn insert(&mut self, at: NodeId, color: Stone, point: Point, rules: PlayRules) -> Applied {
        if !self.is_legal(at, color, point, rules) {
            return Applied::unchanged(None);
        }
        let taken = self.take_after(at);
        let inserted = self.add_action(at, NodeKind::Move { color, point });
        self.replay_after(inserted, taken, rules, &mut HashMap::new());
        Applied::content(Some(inserted))
    }

    /// `Board.editMove` / `LizzieFrame.DraggedReleased` for the stone at `point` of `at`'s
    /// position. A stone played in the record is changed where it was played and everything after
    /// it is played again; a setup stone is changed in the setup that placed it and everything
    /// after that setup is played again. Returns where the current node `at` ended up.
    fn edit_stone(&mut self, at: NodeId, point: Point, change: StoneChange, rules: PlayRules) -> Applied {
        let here = self.position(at);
        let Some(stone) = here
            .stones
            .get(self.size.index(point))
            .copied()
            .flatten()
            .filter(|_| self.size.contains(point))
        else {
            return Applied::unchanged(None);
        };
        if let StoneChange::MoveTo { point: to } = change {
            if to == point || !self.size.contains(to) || here.at(to).is_some() {
                return Applied::unchanged(None);
            }
        }
        let mut map = HashMap::new();
        if let Some(m) = self.played_move(at, point, stone) {
            let parent = self.parent(m).expect("a move has a parent");
            let index = self.continuations(parent).iter().position(|&c| c == m).expect("child");
            self.edit_continuations(parent, |all| all.retain(|&c| c != m));
            let mut carry = self.take(m);
            match change {
                StoneChange::Delete => {
                    map.insert(carry.old, parent);
                    self.replay_after(parent, carry.children, rules, &mut map);
                }
                StoneChange::Switch | StoneChange::MoveTo { .. } => {
                    carry.kind = match change {
                        StoneChange::Switch => NodeKind::Move {
                            color: stone.opposite(),
                            point,
                        },
                        StoneChange::MoveTo { point: to } => NodeKind::Move {
                            color: stone,
                            point: to,
                        },
                        StoneChange::Delete => unreachable!(),
                    };
                    if let Some(head) = self.replay(parent, carry, rules, &mut map) {
                        self.reorder(parent, head, index);
                    }
                }
            }
        } else {
            let Some(anchor) = self.setup_anchor(at, point) else {
                return Applied::unchanged(None);
            };
            let had_stone_before = self
                .parent(anchor)
                .is_some_and(|p| self.position(p).at(point).is_some());
            let setup = &mut self.node_mut(anchor).setup;
            setup.add_black.retain(|&q| q != point);
            setup.add_white.retain(|&q| q != point);
            let (stays_at, color) = match change {
                StoneChange::Switch => (point, stone.opposite()),
                StoneChange::Delete | StoneChange::MoveTo { .. } => {
                    if had_stone_before && !setup.clear.contains(&point) {
                        setup.clear.push(point);
                    }
                    match change {
                        StoneChange::MoveTo { point: to } => (to, stone),
                        _ => (point, stone),
                    }
                }
            };
            if change != StoneChange::Delete {
                setup.clear.retain(|&q| q != stays_at);
                match color {
                    Stone::Black => setup.add_black.push(stays_at),
                    Stone::White => setup.add_white.push(stays_at),
                }
            }
            if anchor == ROOT {
                self.clear_root_number(point);
                self.clear_root_number(stays_at);
            }
            self.restamp_position(anchor);
            map.insert(anchor, anchor);
            let taken = self.take_after(anchor);
            self.replay_after(anchor, taken, rules, &mut map);
        }
        Applied::content(map.get(&at).copied())
    }

    /// The node [`DocumentEdit::EditStone`] changes for the stone `point` shows at `at`: the move
    /// that played it while that stone still stands, else the setup that placed it; `None` for an
    /// empty point.
    pub fn stone_origin(&self, at: NodeId, point: Point) -> Option<NodeId> {
        let stone = self.size.contains(point).then(|| self.position(at).at(point)).flatten()?;
        self.played_move(at, point, stone).or_else(|| self.setup_anchor(at, point))
    }

    /// The move on the path to `at` that played the `stone` standing at `point`.
    fn played_move(&self, at: NodeId, point: Point, stone: Stone) -> Option<NodeId> {
        self.path_to(at)
            .into_iter()
            .rev()
            .find(|&n| self.node(n).kind == NodeKind::Move { color: stone, point })
            .filter(|_| self.played_stone_stands(at, point))
    }

    /// The latest setup on the path to `at` that places a stone on `point`.
    fn setup_anchor(&self, at: NodeId, point: Point) -> Option<NodeId> {
        self.path_to(at).into_iter().rev().find(|&n| {
            let setup = &self.node(n).setup;
            setup.add_black.contains(&point) || setup.add_white.contains(&point)
        })
    }

    /// Whether the stone `point` holds at `at` is the one its latest move played there (a later
    /// setup on the path may have replaced it).
    fn played_stone_stands(&self, at: NodeId, point: Point) -> bool {
        for n in self.path_to(at).into_iter().rev() {
            let node = self.node(n);
            if matches!(node.kind, NodeKind::Move { point: p, .. } if p == point) {
                return true;
            }
            let s = &node.setup;
            if s.add_black.contains(&point) || s.add_white.contains(&point) || s.clear.contains(&point) {
                return false;
            }
        }
        false
    }

    // ------------------------------------------------------------------------ branches

    /// `Board.moveBranchUp/Down`: the branch holding `node` (from its top, `topOfBranch`) swaps
    /// places with the previous or next variation.
    fn move_branch(&mut self, node: NodeId, up: bool) -> Applied {
        let mut top = node;
        while let Some(p) = self.parent(top) {
            if self.node(p).children.len() != 1 {
                break;
            }
            top = p;
        }
        let Some(parent) = self.parent(top) else {
            return Applied::unchanged(None);
        };
        let children = &self.node(parent).children;
        let index = children.iter().position(|&c| c == top).expect("child");
        let other = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1).filter(|&i| i < children.len())
        };
        match other.map(|o| children[o]) {
            Some(other) => {
                self.edit_continuations(parent, |all| {
                    let at = |id| all.iter().position(|&c| c == id).expect("child");
                    let (a, b) = (at(top), at(other));
                    all.swap(a, b);
                });
                self.align_turn_with_first_child(parent);
                Applied::content(None)
            }
            None => Applied::unchanged(None),
        }
    }

    /// One step of `Board.setAsMainBranch`: the branch that joins the main trunk below `node`
    /// becomes the first variation there.
    fn promote_once(&mut self, node: NodeId) -> bool {
        if self.is_main_trunk(node) {
            return false;
        }
        let mut top = node;
        while let Some(p) = self.parent(top) {
            if self.is_main_trunk(p) {
                break;
            }
            top = p;
        }
        let parent = self.parent(top).expect("a branch joins the main trunk");
        let main = self.main_child(parent).expect("a branch has siblings");
        self.edit_continuations(parent, |all| {
            let at = |id| all.iter().position(|&c| c == id).expect("child");
            let (first, promoted) = (at(main), at(top));
            all.swap(first, promoted);
            // Those set aside before the main one do not become it when they come back.
            all[..=first].rotate_right(1);
        });
        self.align_turn_with_first_child(parent);
        true
    }

    /// `BoardHistoryNode.alignParentTurnStateWithFirstActionChild`: an action node without `PL`
    /// plays on in the colour of its first continuation's action. Reading a saved record applies
    /// the same rule (`formats::resolve_turns`), so a reordered branch point shows the side to
    /// play it reopens with; the analysis of the old side goes as with [`Self::set_to_play`].
    pub(super) fn align_turn_with_first_child(&mut self, parent: NodeId) {
        let node = self.node(parent);
        if !node.kind.is_action() || node.explicit_to_play.is_some() {
            return;
        }
        if let Some(color) = node.children.first().and_then(|&c| self.node(c).kind.action_color()) {
            self.set_to_play(parent, color);
        }
    }

    // ------------------------------------------------------------------------ side to play

    /// `Board.changeNextTurn` / `setupSetSideToPlay`. A snapshot records it as its `PL`; the
    /// node's analysis no longer applies (`clearbestmoves`, `invalidateSetupAnalysis`). Choosing
    /// the side that already plays changes nothing, as in Java.
    fn set_to_play(&mut self, node: NodeId, color: Stone) -> Applied {
        let n = self.node_mut(node);
        if n.to_play == color {
            return Applied::unchanged(None);
        }
        n.to_play = color;
        let snapshot = n.kind == NodeKind::Snapshot;
        if snapshot {
            n.explicit_to_play = Some(color);
        }
        let dropped_analysis = self.restamp_position(node);
        Applied {
            changed: true,
            content: snapshot || dropped_analysis,
            node: None,
        }
    }

    /// What `id`'s position means changed in place: it gets a new stamp, and the analysis saved
    /// with it (`LZ*`) is dropped. Returns whether saved analysis was dropped.
    fn restamp_position(&mut self, id: NodeId) -> bool {
        self.restamp(id);
        let node = self.node_mut(id);
        let before = node.properties.len();
        node.properties = without_analysis(std::mem::take(&mut node.properties));
        node.properties.len() != before
    }

    /// Every live node's position and side to play, from one walk of the tree.
    fn positions(&self) -> HashMap<NodeId, (Position, Stone)> {
        let rules = self.rules();
        let mut out = HashMap::new();
        let mut stack = vec![(ROOT, self.start_position())];
        while let Some((id, mut pos)) = stack.pop() {
            let node = self.node(id);
            pos.enter(node, rules);
            stack.extend(node.children.iter().map(|&c| (c, pos.clone())));
            out.insert(id, (pos, node.to_play));
        }
        out
    }

    /// A root setup edit changed the stone at `p`: the number carried for the old stone goes.
    fn clear_root_number(&mut self, p: Point) {
        let i = self.size.index(p);
        if let Some(n) = self.root_carry.move_numbers.get_mut(i) {
            *n = 0;
        }
    }

    // ------------------------------------------------------------------------ setup

    /// `Board.rootSetupNode`: setup edits change the root only while nothing follows it.
    fn setup_root(&self) -> Result<(), EditError> {
        let root = self.node(ROOT);
        if root.kind != NodeKind::Snapshot || !root.children.is_empty() {
            return Err(EditError::SetupRequiresRootOnly);
        }
        Ok(())
    }

    /// `setupPlaceStone` (`Some`) / `setupEraseStone` (`None`): no capture, ko or suicide rules,
    /// no move number.
    fn setup_stone(&mut self, point: Point, stone: Option<Stone>) -> Applied {
        if !self.size.contains(point) || self.position(ROOT).at(point) == stone {
            return Applied::unchanged(None);
        }
        let setup = &mut self.node_mut(ROOT).setup;
        setup.add_black.retain(|&q| q != point);
        setup.add_white.retain(|&q| q != point);
        setup.clear.retain(|&q| q != point);
        match stone {
            Some(Stone::Black) => setup.add_black.push(point),
            Some(Stone::White) => setup.add_white.push(point),
            None => {}
        }
        self.clear_root_number(point);
        self.restamp_position(ROOT);
        Applied::content(None)
    }

    /// `convertCurrentPositionToStartingPosition`: the stones and side to play of `node` become
    /// the root setup; every move and variation is discarded. Game information, the root comment,
    /// marks and other root properties stay.
    fn convert_to_start(&mut self, node: NodeId) -> Applied {
        let pos = self.position(node);
        let to_play = self.node(node).to_play;
        let (mut black, mut white) = (Vec::new(), Vec::new());
        for y in 0..self.size.height {
            for x in 0..self.size.width {
                let p = Point { x, y };
                match pos.at(p) {
                    Some(Stone::Black) => black.push(p),
                    Some(Stone::White) => white.push(p),
                    None => {}
                }
            }
        }
        self.clear_moves();
        let root = self.node_mut(ROOT);
        root.setup = Setup {
            add_black: black,
            add_white: white,
            clear: Vec::new(),
        };
        root.to_play = to_play;
        root.explicit_to_play = Some(to_play);
        root.move_number = 0;
        root.properties = without_analysis(std::mem::take(&mut root.properties));
        self.root_carry = RootCarry::default();
        self.has_setup_or_handicap = !self.node(ROOT).setup.is_empty();
        self.restamp(ROOT);
        Applied::content(Some(ROOT))
    }

    /// `Board.flattenWithCondition`: a new history holding one snapshot of `stones` (a fresh
    /// `BoardData` and `GameInfo`); the komi is set by the caller.
    fn replace_with_position(&mut self, stones: &[Option<Stone>], to_play: Stone) -> Applied {
        self.clear_moves();
        self.info = GameInfo {
            komi: self.info.komi,
            ..GameInfo::default()
        };
        self.komi_declared = false;
        self.set_start(stones, to_play);
        let root = self.node_mut(ROOT);
        root.comment.clear();
        root.marks.clear();
        root.properties.clear();
        Applied::content(Some(ROOT))
    }

    /// Takes every move out of the tree.
    fn clear_moves(&mut self) {
        let mut all = Vec::new();
        self.edit_continuations(ROOT, |c| all.append(c));
        for c in all {
            self.mark_removed(c);
        }
    }

    /// The root holds `stones` (row-major) with `to_play`, and nothing carried from an earlier game.
    pub(super) fn set_start(&mut self, stones: &[Option<Stone>], to_play: Stone) {
        let (mut black, mut white) = (Vec::new(), Vec::new());
        for y in 0..self.size.height {
            for x in 0..self.size.width {
                let p = Point { x, y };
                match stones.get(self.size.index(p)).copied().flatten() {
                    Some(Stone::Black) => black.push(p),
                    Some(Stone::White) => white.push(p),
                    None => {}
                }
            }
        }
        let root = self.node_mut(ROOT);
        root.setup = Setup {
            add_black: black,
            add_white: white,
            clear: Vec::new(),
        };
        root.to_play = to_play;
        root.explicit_to_play = Some(to_play);
        root.move_number = 0;
        self.root_carry = RootCarry::default();
        self.has_setup_or_handicap = !self.node(ROOT).setup.is_empty();
        self.restamp(ROOT);
    }

    // ------------------------------------------------------------------------ transforms

    /// Exchange colours, rotate or mirror the whole record, keeping its structure, comments and
    /// game information; marks and setup move with the stones. Analysis stays with the nodes whose
    /// position and side to play come out the same (the empty board, stones on the centre).
    fn transform(&mut self, t: Transform) -> Result<Applied, EditError> {
        let (w, h) = (self.size.width, self.size.height);
        if matches!(t, Transform::RotateLeft | Transform::RotateRight) && w != h {
            return Err(EditError::NotSquare);
        }
        let map = |p: Point| match t {
            Transform::ExchangeColors => p,
            Transform::RotateRight => Point { x: w - 1 - p.y, y: p.x },
            Transform::RotateLeft => Point { x: p.y, y: h - 1 - p.x },
            Transform::MirrorVertical => Point { x: w - 1 - p.x, y: p.y },
            Transform::MirrorHorizontal => Point { x: p.x, y: h - 1 - p.y },
        };
        let swap = |c: Stone| {
            if t == Transform::ExchangeColors {
                c.opposite()
            } else {
                c
            }
        };
        let before = self.positions();
        let live: Vec<NodeId> = before.keys().copied().collect();
        for &id in &live {
            let n = self.node_mut(id);
            n.kind = match n.kind {
                NodeKind::Move { color, point } => NodeKind::Move {
                    color: swap(color),
                    point: map(point),
                },
                NodeKind::Pass { color } => NodeKind::Pass { color: swap(color) },
                other => other,
            };
            let s = &mut n.setup;
            for p in s
                .add_black
                .iter_mut()
                .chain(s.add_white.iter_mut())
                .chain(s.clear.iter_mut())
            {
                *p = map(*p);
            }
            if t == Transform::ExchangeColors {
                std::mem::swap(&mut s.add_black, &mut s.add_white);
            }
            n.to_play = swap(n.to_play);
            n.explicit_to_play = n.explicit_to_play.map(swap);
            for m in &mut n.marks {
                m.point = map(m.point);
            }
        }
        let carry = &mut self.root_carry;
        if !carry.move_numbers.is_empty() {
            let mut moved = vec![0; carry.move_numbers.len()];
            for (i, &n) in carry.move_numbers.iter().enumerate() {
                let p = Point { x: (i % w as usize) as u16, y: (i / w as usize) as u16 };
                moved[self.size.index(map(p))] = n;
            }
            carry.move_numbers = moved;
        }
        if t == Transform::ExchangeColors {
            std::mem::swap(&mut carry.black_captures, &mut carry.white_captures);
        }
        let after = self.positions();
        for id in live {
            if before[&id] != after[&id] {
                self.restamp_position(id);
            }
        }
        Ok(Applied::content(None))
    }

    // ------------------------------------------------------------------------ markup

    /// `LizzieFrame.tryToMarkup`: a point that carries any mark loses its marks; otherwise the
    /// tool adds its mark (letters continue after the highest letter label, skipping the
    /// characters between `Z` and `a`; numbers after the highest number label).
    fn toggle_mark(&mut self, node: NodeId, point: Point, tool: MarkTool) -> Applied {
        if !self.size.contains(point) {
            return Applied::unchanged(None);
        }
        let marks = &mut self.node_mut(node).marks;
        if marks.iter().any(|m| m.point == point) {
            marks.retain(|m| m.point != point);
            return Applied::content(None);
        }
        let mark = match tool {
            MarkTool::Eraser => return Applied::unchanged(None),
            MarkTool::Circle => MarkKind::Circle,
            MarkTool::Cross => MarkKind::Cross,
            MarkTool::Square => MarkKind::Square,
            MarkTool::Triangle => MarkKind::Triangle,
            MarkTool::Letter => {
                // Java compares the first character of every label (`charAt(0)`).
                let last = marks
                    .iter()
                    .filter_map(|m| match &m.mark {
                        MarkKind::Label(t) => t.chars().next(),
                        _ => None,
                    })
                    .map(u32::from)
                    .fold(u32::from('A') - 1, u32::max);
                let mut next = last + 1;
                if (91..=96).contains(&next) {
                    next = 97;
                }
                MarkKind::Label(char::from_u32(next).map_or_else(String::new, String::from))
            }
            MarkTool::Number => {
                let last = marks
                    .iter()
                    .filter_map(|m| match &m.mark {
                        MarkKind::Label(t) => t.parse::<i32>().ok(),
                        _ => None,
                    })
                    .fold(0, i32::max);
                MarkKind::Label(last.wrapping_add(1).to_string())
            }
        };
        marks.push(Mark { point, mark });
        Applied::content(None)
    }
}

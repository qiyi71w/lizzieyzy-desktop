//! Game record (棋局文档): the record tree and what each node means for the game.
//!
//! Semantics follow the fixed Java behaviour (`wimi321/lizzieyzy-next`
//! `cb53acc55eda42c6c671b5f668cd3b597456bf07`, `rules/BoardHistoryList.java`, `BoardData.java`,
//! `docs/SNAPSHOT_NODE_KIND.md`):
//!
//! - `MOVE` and `PASS` are real history actions and consume one move number.
//! - `SNAPSHOT` is a static position anchor (the root and SGF setup nodes). Setup stones are not
//!   moves, do not consume a move number and do not go through capture rules.
//! - A dummy PASS (`DD[true]`) is a placeholder, never a real action.
//! - The main line is the chain of first children from the root.
//!
//! Content changes go through [`DocumentEdit`] and [`GameRecord::apply`] only (operations in
//! [`edit`]); browsing never changes a record.
//!
//! Node identity: a [`NodeId`] indexes the node arena and stays valid for the record's lifetime.
//! Removed nodes stay in the arena, detached and no longer live. Every node also carries a
//! [`Node::stamp`], unique within the record and replaced whenever what the node's position means
//! changes in place (its setup or side to play), so engine positions and stored analysis can tell
//! a changed node from the one they were made for.

mod aside;
mod edit;
mod gomoku;
mod rules;

pub use edit::{Applied, EditError, MarkTool, StoneChange, Transform};
pub use gomoku::{DrawReason, ForbiddenKind, ForbiddenPoint, RuleResult};
pub use rules::{GameRules, GameType, GomokuRule, PlayRules, GOMOKU_SIZES};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::rules::KataRules;

/// Index of a node inside one record. Stable for the lifetime of that record.
pub type NodeId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum Stone {
    Black,
    White,
}

impl Stone {
    pub fn opposite(self) -> Stone {
        match self {
            Stone::Black => Stone::White,
            Stone::White => Stone::Black,
        }
    }
}

/// Board intersection; `x` is the column from the left, `y` the row from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct Point {
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardSize {
    pub width: u16,
    pub height: u16,
}

impl BoardSize {
    pub const STANDARD: BoardSize = BoardSize { width: 19, height: 19 };

    pub fn contains(self, p: Point) -> bool {
        p.x < self.width && p.y < self.height
    }

    pub fn area(self) -> usize {
        self.width as usize * self.height as usize
    }

    pub fn index(self, p: Point) -> usize {
        p.y as usize * self.width as usize + p.x as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum NodeKind {
    /// Static position anchor: the root, or an SGF node carrying `AB`/`AW`/`AE`/`PL`.
    Snapshot,
    Move {
        color: Stone,
        point: Point,
    },
    Pass {
        color: Stone,
    },
    /// `DD[true]` placeholder; not a history action.
    DummyPass,
}

impl NodeKind {
    pub fn is_action(self) -> bool {
        matches!(self, NodeKind::Move { .. } | NodeKind::Pass { .. })
    }

    pub fn action_color(self) -> Option<Stone> {
        match self {
            NodeKind::Move { color, .. } | NodeKind::Pass { color } => Some(color),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", content = "text")]
pub enum MarkKind {
    Triangle,
    Square,
    Circle,
    Cross,
    Label(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Mark {
    pub point: Point,
    pub mark: MarkKind,
}

/// Static setup carried by a snapshot node: the net change of its `AB`, `AW`, `AE`, each point in
/// one list at most, so the order of application does not matter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub add_black: Vec<Point>,
    pub add_white: Vec<Point>,
    pub clear: Vec<Point>,
}

impl Setup {
    pub fn is_empty(&self) -> bool {
        self.add_black.is_empty() && self.add_white.is_empty() && self.clear.is_empty()
    }
}

/// An SGF property kept as read (identifier and unescaped values). Properties the record does
/// not interpret are retained so later save/export slices do not drop them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub id: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: NodeKind,
    pub setup: Setup,
    /// Explicit `PL` on this node.
    pub explicit_to_play: Option<Stone>,
    /// Side to play at this node as determined at import (Java `blackToPlay`).
    pub to_play: Stone,
    /// Java `BoardData.moveNumber`: actions count one, snapshots keep their parent's number.
    /// The display-only SGF `MN` is retained in `properties` without changing this count.
    pub move_number: u32,
    pub comment: String,
    pub marks: Vec<Mark>,
    pub properties: Vec<Property>,
    /// Position identity: unique in the record, replaced when the node's setup or side to play
    /// changes in place.
    pub stamp: u64,
    /// Still part of the record (not removed).
    pub live: bool,
    /// Variations that cannot be played on from here on the present starting position, each with
    /// its place among all of them; not live ([`GameRecord::play_from`]).
    pub(crate) aside: Vec<(usize, NodeId)>,
    /// 分支内从1开始显示 was on when the node was created (read or played): as a later sibling
    /// it starts its own move numbers at 1 (`BoardHistoryNode.addOrGoto`,
    /// `Menu.moveNumberInBranchTips`). Display only; not saved.
    pub branch_numbers_from_one: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
pub struct GameInfo {
    pub black: String,
    pub white: String,
    pub black_rank: String,
    pub white_rank: String,
    pub komi: f64,
    pub handicap: u32,
    pub result: String,
    /// 棋谱规则 of a Go record, as its SGF root `RU` states them: the text read, until rules that
    /// are not the ones it states are given ([`DocumentEdit::SetRules`]). `None`: the record
    /// declares no rules.
    pub rules: Option<String>,
    /// The root `RU` as it was read: rules equal to it are written in its own words again.
    #[serde(skip)]
    #[ts(skip)]
    pub rules_read: Option<String>,
    pub date: String,
}

/// Record format a document was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum RecordFormat {
    Sgf,
    Gib,
}

/// What the root position took over from the game it replaced: the stones each side had
/// captured and the move numbers of the stones still standing (Java keeps both in the snapshot
/// `BoardData` a 棋盘同步 rebuild makes, `ReadBoard.buildSnapshotBoardData`). Every other root
/// starts from nothing. Later moves add their captures to these, and a number stays on its stone
/// until the stone changes; the root itself shows no numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RootCarry {
    pub black_captures: u32,
    pub white_captures: u32,
    /// Row-major move numbers (0: none); empty when the root carries none.
    pub move_numbers: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct GameRecord {
    pub size: BoardSize,
    pub info: GameInfo,
    /// Whether the record itself declared a komi (`KM`/`KO`, or GIB `GONGJE`); never for a
    /// Gomoku record, which has no komi.
    pub komi_declared: bool,
    /// Whether the record starts from setup stones or declares a handicap; Java applies the
    /// record komi to such games even when automatic komi loading is off.
    pub has_setup_or_handicap: bool,
    nodes: Vec<Node>,
    /// Next [`Node::stamp`].
    next_stamp: u64,
    /// [`Node::branch_numbers_from_one`] of the nodes created from now on.
    branch_numbers_from_one: bool,
    root_carry: RootCarry,
    /// 棋类 and 五子棋规则 (the latter used by Gomoku records only); changed through
    /// [`DocumentEdit::SetGameType`] and [`DocumentEdit::SetGomokuRule`] only.
    game_type: GameType,
    gomoku_rule: GomokuRule,
}

pub const ROOT: NodeId = 0;

impl GameRecord {
    /// Empty Go record: one root snapshot, Black to play (Java `BoardData.empty`).
    pub fn empty(size: BoardSize, komi: f64) -> GameRecord {
        GameRecord::empty_game(GameType::Go, GomokuRule::default(), size, komi)
    }

    /// Empty record of `game_type` (and `gomoku_rule`, for Gomoku).
    pub fn empty_game(game_type: GameType, gomoku_rule: GomokuRule, size: BoardSize, komi: f64) -> GameRecord {
        GameRecord {
            size,
            info: GameInfo {
                komi,
                ..GameInfo::default()
            },
            komi_declared: false,
            has_setup_or_handicap: false,
            nodes: vec![Node {
                parent: None,
                children: Vec::new(),
                kind: NodeKind::Snapshot,
                setup: Setup::default(),
                explicit_to_play: None,
                to_play: Stone::Black,
                move_number: 0,
                comment: String::new(),
                marks: Vec::new(),
                properties: Vec::new(),
                stamp: 0,
                live: true,
                aside: Vec::new(),
                branch_numbers_from_one: true,
            }],
            next_stamp: 1,
            branch_numbers_from_one: true,
            root_carry: RootCarry::default(),
            game_type,
            gomoku_rule,
        }
    }

    /// 棋类 of the record.
    pub fn game_type(&self) -> GameType {
        self.game_type
    }

    /// 五子棋规则 of the record (meaningful for a Gomoku record).
    pub fn gomoku_rule(&self) -> GomokuRule {
        self.gomoku_rule
    }

    /// The 棋类规则 every move of the record follows.
    pub fn rules(&self) -> GameRules {
        GameRules::new(self.game_type, self.gomoku_rule)
    }

    /// No move or pass and no setup stone anywhere: its 棋类 may still change.
    pub fn is_empty(&self) -> bool {
        self.nodes()
            .all(|(_, n)| !n.kind.is_action() && n.setup.add_black.is_empty() && n.setup.add_white.is_empty())
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    /// Size of the node arena, removed nodes included.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Whether `id` is a node of this record that has not been removed.
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.get(id as usize).is_some_and(|n| n.live)
    }

    /// The nodes still in the record, by id.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.live)
            .map(|(i, n)| (i as NodeId, n))
    }

    /// Whether the record holds anything after its root (Java "has previous or next").
    pub fn has_children_of_root(&self) -> bool {
        !self.node(ROOT).children.is_empty()
    }

    /// What the root position took over from the game before it.
    pub fn root_carry(&self) -> &RootCarry {
        &self.root_carry
    }

    /// The position every replay starts from: an empty board holding the root's carried
    /// captures.
    pub(crate) fn start_position(&self) -> Position {
        Position {
            black_captures: self.root_carry.black_captures,
            white_captures: self.root_carry.white_captures,
            ..Position::new(self.size)
        }
    }

    /// `Board.hasRealMoveOrPassHistory`: any real move or pass anywhere in the tree.
    pub fn has_actions(&self) -> bool {
        self.nodes().any(|(_, n)| n.kind.is_action())
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id as usize]
    }

    fn new_stamp(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    /// Gives `id` a new [`Node::stamp`]: what its position means has changed in place.
    pub(crate) fn restamp(&mut self, id: NodeId) {
        let stamp = self.new_stamp();
        self.nodes[id as usize].stamp = stamp;
    }

    /// The 分支内从1开始显示 setting nodes created from now on are numbered with.
    pub(crate) fn set_branch_numbering(&mut self, from_one: bool) {
        self.branch_numbers_from_one = from_one;
    }

    /// A record just read takes the setting in force while it was read, like Java's reader,
    /// which numbers each branch as it creates it.
    pub(crate) fn number_branches_as_read(&mut self, from_one: bool) {
        self.branch_numbers_from_one = from_one;
        for n in &mut self.nodes {
            n.branch_numbers_from_one = from_one;
        }
    }

    /// Appends a child after the existing children of `parent`.
    pub(crate) fn push_child(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = self.nodes.len() as NodeId;
        let stamp = self.new_stamp();
        let parent_node = &self.nodes[parent as usize];
        let move_number = parent_node.move_number + u32::from(kind.is_action());
        let to_play = match kind.action_color() {
            Some(c) => c.opposite(),
            None => parent_node.to_play,
        };
        self.nodes.push(Node {
            parent: Some(parent),
            children: Vec::new(),
            kind,
            setup: Setup::default(),
            explicit_to_play: None,
            to_play,
            move_number,
            comment: String::new(),
            marks: Vec::new(),
            properties: Vec::new(),
            stamp,
            live: true,
            aside: Vec::new(),
            branch_numbers_from_one: self.branch_numbers_from_one,
        });
        self.nodes[parent as usize].children.push(id);
        id
    }

    /// Copies node `source` of `from` without its children (its kind, setup, side to play,
    /// comment, marks and properties) as a new child of `at`, after `at`'s existing children,
    /// with a new stamp.
    pub(crate) fn graft_node(&mut self, at: NodeId, from: &GameRecord, source: NodeId) -> NodeId {
        let node = from.node(source);
        let id = self.push_child(at, node.kind);
        let copy = self.node_mut(id);
        copy.setup = node.setup.clone();
        copy.explicit_to_play = node.explicit_to_play;
        copy.to_play = node.to_play;
        copy.comment = node.comment.clone();
        copy.marks = node.marks.clone();
        copy.properties = node.properties.clone();
        copy.branch_numbers_from_one = node.branch_numbers_from_one;
        id
    }

    /// Copies everything after `source` of `from` (its children and their variations, each node
    /// as [`GameRecord::graft_node`] copies it) under `at`, after `at`'s existing children.
    pub(crate) fn graft_children(&mut self, at: NodeId, from: &GameRecord, source: NodeId) {
        let mut pending: Vec<(NodeId, NodeId)> = from.node(source).children.iter().rev().map(|&c| (at, c)).collect();
        while let Some((parent, original)) = pending.pop() {
            let id = self.graft_node(parent, from, original);
            pending.extend(from.node(original).children.iter().rev().map(|&c| (id, c)));
        }
    }

    /// Makes `self` (an earlier state of the same document) safe to resume after `newer`: node
    /// ids and stamps handed out by `newer` are never handed out again, so nothing made for a
    /// node of `newer` can be mistaken for a node of `self`.
    pub(crate) fn resume_after(&mut self, newer: &GameRecord) {
        while self.nodes.len() < newer.nodes.len() {
            self.nodes.push(Node {
                parent: None,
                children: Vec::new(),
                kind: NodeKind::Snapshot,
                setup: Setup::default(),
                explicit_to_play: None,
                to_play: Stone::Black,
                move_number: 0,
                comment: String::new(),
                marks: Vec::new(),
                properties: Vec::new(),
                aside: Vec::new(),
                stamp: u64::MAX,
                live: false,
                branch_numbers_from_one: false,
            });
        }
        self.next_stamp = self.next_stamp.max(newer.next_stamp);
    }

    /// Makes `self` and `other`, records of two different documents, safe to swap in one: every
    /// node of `self` takes a stamp neither has handed out, and each record's ids and stamps
    /// move past the other's, so nothing made for a node of one can be mistaken for a node of
    /// the other.
    pub(crate) fn part_from(&mut self, other: &mut GameRecord) {
        self.resume_after(other);
        let live: Vec<NodeId> = self.nodes().map(|(id, _)| id).collect();
        for id in live {
            self.restamp(id);
        }
        other.resume_after(self);
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).parent
    }

    /// First child (Java `next()`).
    pub fn main_child(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).children.first().copied()
    }

    pub fn depth(&self, mut id: NodeId) -> usize {
        let mut d = 0;
        while let Some(p) = self.parent(id) {
            d += 1;
            id = p;
        }
        d
    }

    /// Whether every ancestor reaches this node through its first child.
    pub fn is_main_trunk(&self, mut id: NodeId) -> bool {
        while let Some(p) = self.parent(id) {
            if self.main_child(p) != Some(id) {
                return false;
            }
            id = p;
        }
        true
    }

    /// Last node of the first-child chain from `id`.
    pub fn line_end(&self, mut id: NodeId) -> NodeId {
        while let Some(c) = self.main_child(id) {
            id = c;
        }
        id
    }

    /// Nodes from the root to `id`, inclusive.
    pub fn path_to(&self, id: NodeId) -> Vec<NodeId> {
        let mut path = vec![id];
        let mut cur = id;
        while let Some(p) = self.parent(cur) {
            path.push(p);
            cur = p;
        }
        path.reverse();
        path
    }

    /// Replays the static setup and real moves from the root to `id`.
    pub fn position(&self, id: NodeId) -> Position {
        let rules = self.rules();
        let mut pos = self.start_position();
        for n in self.path_to(id) {
            pos.enter(self.node(n), rules);
        }
        pos
    }

    /// How the record's rules have ended the game by `id` (see [`GameRules::result`]): the first
    /// end on the way there decides — a winning five, a full board, or each side passing once in a
    /// row (two adjacent moves, nodes without a move such as a `PL` one between them not counting).
    /// Moves after the end do not change it (editing goes on). `None` while the game goes on, and
    /// always for Go.
    pub fn rule_result(&self, id: NodeId) -> Option<RuleResult> {
        let rules = self.rules();
        if rules == GameRules::Go {
            return None;
        }
        let mut pos = self.start_position();
        // The side whose pass was the last move, if the last move was a pass.
        let mut passed: Option<Stone> = None;
        for n in self.path_to(id) {
            let node = self.node(n);
            pos.enter(node, rules);
            if let Some(color) = node.kind.action_color() {
                match node.kind {
                    NodeKind::Move { point, .. } if rules.five(&pos, point) => return Some(RuleResult::Win { winner: color }),
                    NodeKind::Pass { .. } if passed == Some(color.opposite()) => {
                        return Some(RuleResult::Draw { reason: DrawReason::TwoPasses });
                    }
                    _ => {}
                }
                passed = matches!(node.kind, NodeKind::Pass { .. }).then_some(color);
            }
            if let Some(full) = rules.result(&pos, None) {
                return Some(full);
            }
        }
        None
    }
}

/// A content change to a record: the one write path of the document module. The operations are
/// in [`edit`]; [`GameRecord::apply`] returns [`edit::Applied`].
#[derive(Clone, Debug, PartialEq)]
pub enum DocumentEdit {
    /// Replaces the comment of a node (Java `BoardData.comment`).
    SetComment {
        node: NodeId,
        comment: String,
    },
    /// The game komi (`GameInfo.setKomi`), saved as `KM`.
    SetKomi {
        komi: f64,
    },
    /// Player names (`GameInfoDialog`: `PB`, `PW`).
    SetPlayers {
        black: String,
        white: String,
    },
    /// The game result (`GameInfo.setResult`, 终局点目 > 确认结果), saved as `RE`.
    SetResult {
        result: String,
    },
    /// The handicap of a new game (`GameInfo.setHandicap`), saved as `HA`.
    SetHandicap {
        handicap: u32,
    },
    /// 棋谱规则 of a Go record (规则面板, the rules a new game or an AI 陪练 game began under), saved
    /// as `RU`: the text the record was read with when it states these rules, else their name or
    /// their JSON ([`KataRules::sgf_text`]). A Gomoku record, whose `RU` is its 五子棋规则, stays as
    /// it is.
    SetRules {
        rules: KataRules,
    },
    /// Carries a Go record's declared 棋谱规则 (`info.rules` and `info.rules_read`) onto a newly
    /// replayed Go record (人机续弈重放). A Gomoku record or empty text leaves the record unchanged.
    CarryRules {
        rules: String,
        read: Option<String>,
    },
    /// The record's 棋类; refused ([`EditError::GameTypeNeedsEmptyRecord`]) unless the record
    /// [`is_empty`](GameRecord::is_empty). A `GM` the record was read with goes, so the saved
    /// file states the new 棋类.
    SetGameType {
        game_type: GameType,
    },
    /// The record's 五子棋规则; the moves stay as they are.
    SetGomokuRule {
        rule: GomokuRule,
    },
    /// A stone on `at`'s position (`Board.place`). `alternate`: the colour is the side to play
    /// (交替落子), so a click on the main continuation's point follows it.
    Play {
        at: NodeId,
        color: Stone,
        point: Point,
        alternate: bool,
        rules: PlayRules,
    },
    /// A real pass (`Board.pass`).
    Pass {
        at: NodeId,
        color: Stone,
    },
    /// A training pass that must start a fresh variation, even if an equal pass exists.
    PassBranch { at: NodeId, color: Stone },
    /// A legal stone that always starts a fresh variation; returns the new node.
    PlayBranch { at: NodeId, color: Stone, point: Point, rules: PlayRules },
    /// An engine variation added as a new branch of `at` without moving there
    /// (`BoardRenderer.addSuggestionAsBranch`): a node without continuation first gets an end
    /// placeholder so the variation stays a side branch; the first move always starts a new
    /// variation, the others follow equal existing moves. Colours alternate from `at`'s side to
    /// play; `None` is a pass, which takes its turn; an illegal move ends the variation.
    AddBranch {
        at: NodeId,
        moves: Vec<Option<Point>>,
        rules: PlayRules,
    },
    /// The end placeholder (`DD[true]`) that keeps moves added under `at` side branches: with
    /// `present` one is added when `at` has no continuation; without, the placeholder is taken
    /// out again while it is still `at`'s only child. The placeholder is not record content: the
    /// revision does not move either way (`WebBoardManager` enter/`cleanupMainlineDummy`).
    EndPlaceholder {
        at: NodeId,
        present: bool,
    },
    /// A move between `at` and its continuation, which is played again after it
    /// (`LizzieFrame.insertMove`).
    Insert {
        at: NodeId,
        color: Stone,
        point: Point,
        rules: PlayRules,
    },
    /// Changes the stone at `point` of `at`'s position where it was placed, and plays the rest
    /// again (`Board.editMove`, `LizzieFrame.DraggedReleased`).
    EditStone {
        at: NodeId,
        point: Point,
        change: StoneChange,
        rules: PlayRules,
    },
    /// Removes `node` and everything after it (`deleteMove`); not the root.
    Remove {
        node: NodeId,
    },
    /// The branch holding `node` swaps with its previous (`up`) or next variation.
    MoveBranch {
        node: NodeId,
        up: bool,
    },
    /// The line through `node` becomes the main line (`LizzieFrame.setAsMain`).
    SetAsMain {
        node: NodeId,
    },
    /// Side to play at `node` (`Board.changeNextTurn`).
    SetToPlay {
        node: NodeId,
        color: Stone,
    },
    /// Starting-position setup on a root without moves: `Some` places or replaces a stone,
    /// `None` erases it.
    SetupStone {
        point: Point,
        stone: Option<Stone>,
    },
    /// `setupClearAll`.
    SetupClearAll,
    /// 黑先 / 白先 of the starting position.
    SetupSideToPlay {
        color: Stone,
    },
    /// A setup snapshot added as the last child of `at` (any node, unlike the starting-position
    /// setup): its net `setup`, side to play and `PL`, as a node of another record had them. A
    /// new game replayed from a node after setup stones (人机续弈, 比赛 SGF 开局 / 固定当前局面)
    /// keeps them this way. Returns the new node.
    AppendSnapshot {
        at: NodeId,
        setup: Setup,
        to_play: Stone,
        explicit_to_play: Option<Stone>,
    },
    /// The position at `node` becomes the root position; all moves are discarded.
    ConvertToStartingPosition {
        node: NodeId,
    },
    /// The record becomes a new game holding only `stones` (row-major) as its root position with
    /// `to_play` (`Board.flattenWithCondition`): moves, variations, the root comment, marks and
    /// properties go, and the game information is new except for the komi.
    ReplaceWithPosition {
        stones: Vec<Option<Stone>>,
        to_play: Stone,
    },
    /// 棋盘同步 rebuilt the board from a frame (Java `buildSnapshotHistory` + `Board.setHistory`):
    /// the record becomes one root snapshot holding `stones` (row-major) with `to_play`, the `PL`
    /// `explicit_to_play`, Java's `moveNumber` and the comment and properties taken over from the
    /// snapshot it replaces; the root carries the captures and `moveNumberList` (row-major) of
    /// the rebuilt snapshot ([`RootCarry`]). Moves, variations and marks go; the game information
    /// stays.
    SyncSnapshot {
        stones: Vec<Option<Stone>>,
        to_play: Stone,
        explicit_to_play: Option<Stone>,
        move_number: u32,
        black_captures: u32,
        white_captures: u32,
        move_numbers: Vec<u32>,
        comment: String,
        properties: Vec<Property>,
    },
    Transform(Transform),
    /// Markup tool click on `point` of `node`.
    ToggleMark {
        node: NodeId,
        point: Point,
        tool: MarkTool,
    },
    /// 清除标记: the marks of `node`.
    ClearMarks {
        node: NodeId,
    },
    /// A followed live source's main line (打开在线链接, 弈客直播): the source owns the main line
    /// only. From the root, each action of `line` follows an equal child, which becomes the first
    /// child, or is added as a new first child, so a different continuation made there stays as a
    /// variation. A move the position refuses ends the sync there. After the last action, the
    /// first continuation is removed when every node of it is in `retractable` (source moves the
    /// source no longer has); anything else stays. `Applied::node` is the node of the last
    /// synced action (the root for an empty line).
    SyncMainline {
        line: Vec<SourceAction>,
        retractable: Vec<NodeId>,
        rules: PlayRules,
    },
    /// A followed source's commentator variation at `at` (`SGFParser.parseBranch` after
    /// `addBranch`): as [`DocumentEdit::AddBranch`], but each action keeps its own colour, a
    /// pass is a pass, and a created node takes the action's comment.
    AddSourceBranch {
        at: NodeId,
        line: Vec<SourceAction>,
        rules: PlayRules,
    },
}

/// One action of a followed source's main line ([`DocumentEdit::SyncMainline`]); `comment` is
/// written only when the node is created.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAction {
    pub kind: NodeKind,
    pub comment: String,
}

/// Stones on the board after replaying a path, with capture counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub size: BoardSize,
    pub stones: Vec<Option<Stone>>,
    /// Stones captured by Black / by White.
    pub black_captures: u32,
    pub white_captures: u32,
}

impl Position {
    pub fn new(size: BoardSize) -> Position {
        Position {
            size,
            stones: vec![None; size.area()],
            black_captures: 0,
            white_captures: 0,
        }
    }

    pub fn at(&self, p: Point) -> Option<Stone> {
        self.stones[self.size.index(p)]
    }

    fn set(&mut self, p: Point, s: Option<Stone>) {
        let i = self.size.index(p);
        self.stones[i] = s;
    }

    /// Puts `color` at `p` without removing anything, like a setup stone.
    pub fn put(&mut self, color: Stone, p: Point) {
        self.set(p, Some(color));
    }

    /// The step into `node` from its parent's position: its setup, then its move under the
    /// record's `rules`.
    pub(crate) fn enter(&mut self, node: &Node, rules: GameRules) {
        self.apply_setup(&node.setup);
        if let NodeKind::Move { color, point } = node.kind {
            rules.play(self, color, point);
        }
    }

    pub fn apply_setup(&mut self, setup: &Setup) {
        for &p in &setup.add_black {
            self.set(p, Some(Stone::Black));
        }
        for &p in &setup.add_white {
            self.set(p, Some(Stone::White));
        }
        for &p in &setup.clear {
            self.set(p, None);
        }
    }
}

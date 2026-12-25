use std::cmp::Reverse;
use std::sync::Arc;

use super::local::{capture_gain, neighbors, Local, State, Verdict};
use super::{reply_order, Action, Goal, Reason, Tree};

const INF: u64 = u64::MAX / 2;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Numbers {
    proof: u64,
    disproof: u64,
}

impl Numbers {
    const FRONTIER: Self = Self { proof: 1, disproof: 1 };
    const FOUND: Self = Self {
        proof: 0,
        disproof: INF,
    };
    const CLOSED: Self = Self {
        proof: INF,
        disproof: 0,
    };

    fn orient(self, or_node: bool) -> Self {
        if or_node {
            self
        } else {
            Self {
                proof: self.disproof,
                disproof: self.proof,
            }
        }
    }
}

struct Witness {
    goal: Goal,
    depth: u8,
    cost: usize,
    tree: Arc<Tree>,
}

struct Edge {
    point: Action,
    rank: Reverse<(u32, usize)>,
    child: Option<Box<Node>>,
    witness: Option<Box<Witness>>,
}

impl Edge {
    fn witness(&self, goal: Goal, remaining: u8) -> Option<&Witness> {
        self.witness.as_deref().filter(|w| w.goal == goal && w.depth <= remaining)
    }

    fn numbers(&self, slot: usize, goal: Goal, remaining: u8) -> Numbers {
        if self.witness(goal, remaining).is_some() {
            Numbers::FOUND
        } else {
            self.child.as_ref().map_or(Numbers::FRONTIER, |child| child.scores[slot].1)
        }
    }
}

// Position facts are shared by both objectives and all horizons. Scores are only
// hints for one horizon and are rebuilt from those facts when starting a round.
pub(super) struct Node {
    verdict: Option<Verdict>,
    scanned: usize,
    expanded: bool,
    probed: bool,
    edges: Vec<Edge>,
    scores: [(u8, Numbers); 2],
}

impl Default for Node {
    fn default() -> Self {
        Self {
            verdict: None,
            scanned: 0,
            expanded: false,
            probed: false,
            edges: Vec::new(),
            scores: [(0, Numbers::FRONTIER); 2],
        }
    }
}

impl Node {
    pub(super) fn started(&self) -> bool {
        self.verdict.is_some()
    }

    pub(super) fn has_path(&self, path: &[Action]) -> bool {
        match path.split_first() {
            None => true,
            Some((action, tail)) => self.edges.iter().find(|e| e.point == *action).is_some_and(|e| {
                tail.is_empty() || e.child.as_ref().is_some_and(|child| child.has_path(tail))
            }),
        }
    }

    pub(super) fn follow(&mut self, path: &[Action]) -> &mut Self {
        match path.split_first() {
            None => self,
            Some((action, tail)) => self.edges.iter_mut().find(|e| e.point == *action).unwrap()
                .child.get_or_insert_with(Box::default).follow(tail),
        }
    }

    // Keep cheap, shallow facts first. Evict a whole child if its own facts do
    // not fit; no score or witness may claim that an evicted reply was checked.
    pub(super) fn retain(&mut self, left: &mut usize) -> bool {
        let cost = 1 + self.edges.capacity();
        if cost > *left {
            return false;
        }
        *left -= cost;
        for edge in &mut self.edges {
            if let Some(witness) = &edge.witness {
                if witness.cost <= *left {
                    *left -= witness.cost;
                } else {
                    edge.witness = None;
                }
            }
        }
        for edge in &mut self.edges {
            if edge.child.as_mut().is_some_and(|child| !child.retain(left)) {
                edge.child = None;
                self.probed = false;
            }
        }
        true
    }
}

pub(super) struct Search<'a, F> {
    limit: u32,
    used: u32,
    progress: &'a mut F,
    needs_depth: bool,
    hit_boundary: bool,
    transfers: usize,
}

impl<'a, F: FnMut(u32) -> bool> Search<'a, F> {
    pub(super) fn new(limit: u32, progress: &'a mut F, relevance: bool) -> Self {
        Self {
            limit,
            used: 0,
            progress,
            needs_depth: false,
            hit_boundary: false,
            transfers: if relevance { 4096 } else { 0 },
        }
    }

    pub(super) fn poll(&mut self) -> Result<(), Reason> {
        (self.progress)(self.used).then_some(()).ok_or(Reason::Stopped)
    }

    fn charge(&mut self) -> Result<(), Reason> {
        if self.used == self.limit {
            return Err(Reason::Nodes);
        }
        self.used += 1;
        Ok(())
    }

    fn evaluate(&mut self, local: &Local<'_>, state: &State<'_>, node: &mut Node) -> Result<(), Reason> {
        if node.verdict.is_none() {
            self.charge()?;
            node.verdict = Some(local.verdict(state));
            self.poll()?;
        }
        Ok(())
    }

    pub(super) fn run(
        &mut self,
        local: &Local<'_>,
        root: &State<'_>,
        max_depth: u8,
        node: &mut Node,
        obligations: &mut [Node; 4],
    ) -> Result<(Goal, Tree), Reason> {
        self.evaluate(local, root, node)?;
        match node.verdict.as_ref().unwrap() {
            Verdict::Settled(goal) => return Ok((*goal, Tree::Terminal)),
            Verdict::Cut(reason) => return Err(*reason),
            Verdict::Open if max_depth == 0 => return Err(Reason::Depth),
            Verdict::Open => {}
        }
        if let Some(fights) = local.fights() {
            self.transfers = 0;
            let depth = max_depth.checked_sub(2).ok_or(Reason::Depth)?;
            let mut lines = Vec::new();
            for (fight, node) in fights.iter().zip(obligations) {
                let sub = Local::new(&fight.problem)?;
                self.needs_depth = false;
                self.round(&sub, &sub.root(), Goal::Alive, depth, node)?;
                if node.scores[0].1 != Numbers::FOUND {
                    return Err(if self.needs_depth { Reason::Depth } else { Reason::Unsettled });
                }
                lines.push(self.tree(node, Goal::Alive, false, depth)?);
            }
            return Ok((Goal::Seki, Tree::Mutual(lines)));
        }
        self.probe(local, root, node)?;
        let first = node.scores.map(|(depth, _)| depth.clamp(1, max_depth));
        let mut pending = [true; 2];
        for depth in first[0].min(first[1])..=max_depth {
            // Prefer the player who normally moves last at this horizon. At
            // even depths this lets one counterattack cover remote replies
            // before the opposite objective expands every such reply.
            let defender_last = (root.to_play == local.color()) == (depth % 2 == 1);
            let goals = if defender_last { [Goal::Alive, Goal::Dead] } else { [Goal::Dead, Goal::Alive] };
            for goal in goals {
                let slot = goal_slot(goal);
                if !pending[slot] || depth < first[slot] {
                    continue;
                }
                self.needs_depth = false;
                self.round(local, root, goal, depth, node)?;
                if node.scores[slot].1 == Numbers::FOUND {
                    let or_node = root.to_play == goal.winner(local.color());
                    return Ok((goal, self.tree(node, goal, or_node, depth)?));
                }
                pending[slot] = self.needs_depth;
            }
            if !pending.contains(&true) {
                break;
            }
        }
        Err(if pending.contains(&true) {
            Reason::Depth
        } else if self.hit_boundary {
            Reason::Boundary
        } else {
            Reason::Unsettled
        })
    }

    fn probe(&mut self, local: &Local<'_>, state: &State<'_>, node: &mut Node) -> Result<(), Reason> {
        if !node.probed {
            self.expand(local, state, node)?;
            for edge in &mut node.edges {
                if edge.child.as_ref().is_some_and(|child| child.verdict.is_some()) {
                    continue;
                }
                let placed = local.play(state, edge.point).ok_or(Reason::Unsettled)?;
                let next = state.after(edge.point, &placed, local.color());
                self.evaluate(local, &next, edge.child.get_or_insert_with(Box::default))?;
            }
            node.probed = true;
        }
        Ok(())
    }

    fn round(
        &mut self, local: &Local<'_>, state: &State<'_>, goal: Goal, remaining: u8, node: &mut Node,
    ) -> Result<(), Reason> {
        self.refresh(node, goal, state.to_play == goal.winner(local.color()), remaining)?;
        self.visit(local, state, goal, remaining, node, Numbers { proof: INF, disproof: INF })
    }

    fn leaf(&mut self, node: &Node, goal: Goal, remaining: u8) -> Option<Numbers> {
        match node.verdict.as_ref()? {
            Verdict::Settled(actual) => Some(if *actual == goal { Numbers::FOUND } else { Numbers::CLOSED }),
            Verdict::Cut(reason) => {
                self.hit_boundary |= *reason == Reason::Boundary;
                Some(Numbers::CLOSED)
            }
            Verdict::Open if remaining == 0 => {
                self.needs_depth = true;
                Some(Numbers::CLOSED)
            }
            Verdict::Open => None,
        }
    }

    fn refresh(&mut self, node: &mut Node, goal: Goal, or_node: bool, remaining: u8) -> Result<(), Reason> {
        self.poll()?;
        let slot = goal_slot(goal);
        let numbers = if let Some(numbers) = self.leaf(node, goal, remaining) {
            numbers
        } else {
            if remaining > 0 {
                for edge in &mut node.edges {
                    if let Some(child) = &mut edge.child {
                        self.refresh(child, goal, child_turn(or_node, edge.point), remaining - 1)?;
                    }
                }
            }
            if node.expanded {
                measure(node, slot, goal, or_node, remaining - 1).0.orient(or_node)
            } else {
                Numbers::FRONTIER
            }
        };
        node.scores[slot] = (remaining, numbers);
        Ok(())
    }

    /// Depth-first proof-number search; a cutoff closes only this goal and horizon.
    fn visit(
        &mut self,
        local: &Local<'_>,
        state: &State<'_>,
        goal: Goal,
        remaining: u8,
        node: &mut Node,
        limits: Numbers,
    ) -> Result<(), Reason> {
        let slot = goal_slot(goal);
        self.evaluate(local, state, node)?;
        node.scores[slot].0 = remaining;
        if let Some(numbers) = self.leaf(node, goal, remaining) {
            node.scores[slot].1 = numbers;
            return Ok(());
        }
        if !node.expanded {
            self.expand(local, state, node)?;
        }

        let or_node = state.to_play == goal.winner(local.color());
        let limits = limits.orient(or_node);
        let below = remaining - 1;
        loop {
            self.poll()?;
            let (numbers, best, second) = measure(node, slot, goal, or_node, below);
            node.scores[slot].1 = numbers.orient(or_node);
            if numbers.proof >= limits.proof || numbers.disproof >= limits.disproof {
                return Ok(());
            }
            let edge = &mut node.edges[best];
            let child_sum = edge.numbers(slot, goal, below).orient(or_node).disproof;
            let child_limits = Numbers {
                // Finish one-ply witnesses before spreading across all remote replies.
                proof: if !or_node && remaining == 2 && self.transfers > 0 {
                    limits.proof
                } else {
                    limits.proof.min(capped_add(second, 1))
                },
                disproof: capped_add(limits.disproof - numbers.disproof, child_sum),
            }
            .orient(or_node);
            let placed = local.play(state, edge.point).ok_or(Reason::Unsettled)?;
            let next = state.after(edge.point, &placed, local.color());
            let child = edge.child.get_or_insert_with(Box::default);
            self.visit(local, &next, goal, below, child, child_limits)?;
            if !or_node && self.transfers > 0 && child.scores[slot].1 == Numbers::FOUND
                && edge.point.point().is_some() && capture_gain(state.position, next.position) == 0
            {
                self.cover_remote(local, state, goal, node, best, &next, below)?;
            }
        }
    }

    fn cover_remote(
        &mut self, local: &Local<'_>, parent: &State<'_>, goal: Goal, node: &mut Node,
        index: usize, source: &State<'_>, remaining: u8,
    ) -> Result<(), Reason> {
        let eligible = |edge: &Edge| {
            edge.point.point().is_some() && edge.witness(goal, remaining).is_none()
                && edge.child.as_ref().is_none_or(|child| child.scanned == 0 && child.verdict.as_ref()
                    .is_none_or(|verdict| matches!(verdict, Verdict::Open)))
        };
        if !node.edges.iter().enumerate().any(|(i, e)| i != index && eligible(e)) {
            return Ok(());
        }
        let tree = self.tree(node.edges[index].child.as_ref().unwrap(), goal, true, remaining)?;
        let Some(zone) = source.zone(local, &tree) else { return Ok(()) };
        if !zone.matches(parent.position, source.position) {
            return Ok(());
        }
        let tree = Arc::new(tree);
        for (i, other) in node.edges.iter_mut().enumerate() {
            if self.transfers < zone.cost {
                break;
            }
            if i == index || !eligible(other) {
                continue;
            }
            self.poll()?;
            let Some(Some(board)) = local.play(parent, other.point) else { continue };
            if capture_gain(parent.position, &board) != 0 || !zone.matches(parent.position, &board) {
                continue;
            }
            self.transfers -= zone.cost;
            let placed = Some(board);
            let next = parent.after(other.point, &placed, local.color());
            if super::verify(local, &next, goal, &tree, &mut false, &mut || self.poll())? {
                other.witness = Some(Box::new(Witness { goal, depth: remaining, cost: zone.cost, tree: Arc::clone(&tree) }));
            }
        }
        Ok(())
    }

    fn expand(&mut self, local: &Local<'_>, state: &State<'_>, node: &mut Node) -> Result<(), Reason> {
        let size = state.position.size;
        for point in local.candidates(state).skip(node.scanned) {
            self.charge()?;
            node.scanned += 1;
            let rank = if let Action::Play(p) = point {
                let Some(next) = local.play(state, point).flatten() else { self.poll()?; continue };
                let empty_neighbors = neighbors(size, size.index(p)).filter(|&i| state.position.stones[i].is_none()).count();
                Reverse((capture_gain(state.position, &next), empty_neighbors))
            } else {
                Reverse((0, 0))
            };
            node.edges.push(Edge { point, rank, child: None, witness: None });
            self.poll()?;
        }
        // Capture first, then prefer dividing the empty space; outside exchange
        // and pass are last. Never exclude a legal reply based on order.
        node.edges.sort_unstable_by_key(|edge| (edge.point.point().is_none(), edge.rank, reply_order(edge.point)));
        node.expanded = true;
        Ok(())
    }

    fn tree(&mut self, node: &Node, goal: Goal, or_node: bool, remaining: u8) -> Result<Tree, Reason> {
        self.poll()?;
        if matches!(node.verdict, Some(Verdict::Settled(_))) {
            return Ok(Tree::Terminal);
        }
        let below = remaining.checked_sub(1).ok_or(Reason::Unsettled)?;
        let slot = goal_slot(goal);
        let mut edges = Vec::new();
        for edge in &node.edges {
            if edge.numbers(slot, goal, below) != Numbers::FOUND {
                continue;
            }
            let tree = if let Some(witness) = edge.witness(goal, below) {
                Arc::clone(&witness.tree)
            } else {
                let child = edge.child.as_ref().ok_or(Reason::Unsettled)?;
                Arc::new(self.tree(child, goal, child_turn(or_node, edge.point), below)?)
            };
            edges.push((edge.point, tree));
            if or_node {
                break;
            }
        }
        if !or_node {
            edges.sort_unstable_by_key(|(point, _)| reply_order(*point));
        }
        Ok(Tree::Moves(edges))
    }
}

fn goal_slot(goal: Goal) -> usize {
    usize::from(goal == Goal::Dead)
}

fn child_turn(or_node: bool, point: Action) -> bool {
    or_node == matches!(point, Action::Threat { .. })
}

fn measure(node: &Node, slot: usize, goal: Goal, or_node: bool, below: u8) -> (Numbers, usize, u64) {
    let mut best = (INF, 0);
    let mut second = INF;
    let mut sum = 0;
    for (i, edge) in node.edges.iter().enumerate() {
        let child = edge.numbers(slot, goal, below).orient(or_node);
        if child.proof < best.0 {
            second = best.0;
            best = (child.proof, i);
        } else {
            second = second.min(child.proof);
        }
        sum = capped_add(sum, child.disproof);
    }
    (Numbers { proof: best.0, disproof: sum }, best.1, second)
}

fn capped_add(left: u64, right: u64) -> u64 {
    (left + right).min(INF)
}

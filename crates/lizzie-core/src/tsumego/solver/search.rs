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

struct Edge {
    point: Action,
    child: Option<Box<Node>>,
}

impl Edge {
    fn numbers(&self) -> Numbers {
        self.child.as_ref().map_or(Numbers::FRONTIER, |child| child.numbers)
    }
}

struct Node {
    numbers: Numbers,
    edges: Vec<Edge>,
    covered: Vec<(Action, Arc<Tree>)>,
}

impl Node {
    fn new() -> Self {
        Self {
            numbers: Numbers::FRONTIER,
            edges: Vec::new(),
            covered: Vec::new(),
        }
    }

    fn into_tree(self, or_node: bool) -> Tree {
        if self.edges.is_empty() {
            return Tree::Terminal;
        }
        let mut edges: Vec<_> = self
            .edges
            .into_iter()
            .filter_map(|edge| {
                let child = edge.child?;
                let child_or = or_node == matches!(edge.point, Action::Threat { .. });
                (child.numbers == Numbers::FOUND).then(|| (edge.point, Arc::new(child.into_tree(child_or))))
            })
            .take(if or_node { 1 } else { usize::MAX })
            .collect();
        if !or_node {
            edges.extend(self.covered);
            edges.sort_unstable_by_key(|(point, _)| reply_order(*point));
        }
        Tree::Moves(edges)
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
        if (self.progress)(self.used) {
            Ok(())
        } else {
            Err(Reason::Stopped)
        }
    }

    fn charge(&mut self) -> Result<(), Reason> {
        if self.used == self.limit {
            return Err(Reason::Nodes);
        }
        self.used += 1;
        self.poll()
    }

    pub(super) fn run(&mut self, local: &Local<'_>, root: &State<'_>, max_depth: u8) -> Result<(Goal, Tree), Reason> {
        let goals = if root.to_play == local.color() {
            [Goal::Alive, Goal::Dead]
        } else {
            [Goal::Dead, Goal::Alive]
        };
        self.charge()?;
        match local.verdict(root) {
            Verdict::Settled(goal) => return Ok((goal, Tree::Terminal)),
            Verdict::Cut(reason) => return Err(reason),
            Verdict::Open if max_depth == 0 => return Err(Reason::Depth),
            Verdict::Open => {}
        }
        if let Some(fights) = local.fights() {
            self.transfers = 0;
            let depth = max_depth.checked_sub(2).ok_or(Reason::Depth)?;
            let mut lines = Vec::new();
            for fight in &fights {
                let sub = Local::new(&fight.problem)?;
                // Only survival can certify this counterattack. Share the node budget
                // and search directly at the remaining horizon for this obligation.
                self.charge()?;
                self.charge()?;
                let mut tree = Node::new();
                self.needs_depth = false;
                self.visit(
                    &sub,
                    &sub.root(),
                    Goal::Alive,
                    depth,
                    &mut tree,
                    Numbers {
                        proof: INF,
                        disproof: INF,
                    },
                )?;
                if tree.numbers != Numbers::FOUND {
                    return Err(if self.needs_depth {
                        Reason::Depth
                    } else {
                        Reason::Unsettled
                    });
                }
                lines.push(tree.into_tree(false));
            }
            return Ok((Goal::Seki, Tree::Mutual(lines)));
        }
        let mut pending = [true; 2];
        for depth in 1..=max_depth {
            for (slot, goal) in goals.into_iter().enumerate() {
                if !pending[slot] {
                    continue;
                }
                self.needs_depth = false;
                let mut tree = Node {
                    covered: Vec::new(),
                    numbers: Numbers::FRONTIER,
                    edges: self.expand(local, root)?,
                };
                self.visit(
                    local,
                    root,
                    goal,
                    depth,
                    &mut tree,
                    Numbers {
                        proof: INF,
                        disproof: INF,
                    },
                )?;
                if tree.numbers == Numbers::FOUND {
                    return Ok((goal, tree.into_tree(root.to_play == goal.winner(local.color()))));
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

    /// Depth-first proof-number search. A cutoff is closed only for this objective and depth:
    /// the opposite objective starts independently and must find its own complete proof.
    fn visit(
        &mut self,
        local: &Local<'_>,
        state: &State<'_>,
        goal: Goal,
        remaining: u8,
        node: &mut Node,
        limits: Numbers,
    ) -> Result<(), Reason> {
        if node.numbers == Numbers::FRONTIER && node.edges.is_empty() {
            match local.verdict(state) {
                Verdict::Settled(actual) => {
                    node.numbers = if actual == goal {
                        Numbers::FOUND
                    } else {
                        Numbers::CLOSED
                    };
                    return Ok(());
                }
                Verdict::Cut(reason) => {
                    self.hit_boundary |= reason == Reason::Boundary;
                    node.numbers = Numbers::CLOSED;
                    return Ok(());
                }
                Verdict::Open if remaining == 0 => {
                    self.needs_depth = true;
                    node.numbers = Numbers::CLOSED;
                    return Ok(());
                }
                Verdict::Open => node.edges = self.expand(local, state)?,
            }
        }

        let or_node = state.to_play == goal.winner(local.color());
        let limits = limits.orient(or_node);
        loop {
            // Orient the local numbers so that the same smallest-child recurrence works at
            // an OR node (proof, sum disproof) and at an AND node (disproof, sum proof).
            let mut best = (INF, 0);
            let mut second = INF;
            let mut sum = 0;
            for (i, edge) in node.edges.iter().enumerate() {
                let child = edge.numbers().orient(or_node);
                if child.proof < best.0 {
                    second = best.0;
                    best = (child.proof, i);
                } else {
                    second = second.min(child.proof);
                }
                sum = capped_add(sum, child.disproof);
            }
            node.numbers = Numbers {
                proof: best.0,
                disproof: sum,
            }
            .orient(or_node);
            if node.numbers == Numbers::CLOSED {
                node.edges = Vec::new();
            }
            if best.0 >= limits.proof || sum >= limits.disproof {
                return Ok(());
            }

            let edge = &mut node.edges[best.1];
            let child_sum = edge.numbers().orient(or_node).disproof;
            let child_limits = Numbers {
                // Finish a one-ply witness before spreading the frontier across
                // siblings. Otherwise every sibling already paid for expansion
                // by the time the first transferable proof becomes available.
                proof: if !or_node && remaining == 2 && self.transfers > 0 {
                    limits.proof
                } else {
                    limits.proof.min(capped_add(second, 1))
                },
                disproof: capped_add(limits.disproof - sum, child_sum),
            }
            .orient(or_node);
            let Some(placed) = local.play(state, edge.point) else {
                // Search and replay share the move rules. Never certify an edge if they
                // cannot reconstruct the board used when it was generated.
                return Err(Reason::Unsettled);
            };
            let next = state.after(edge.point, &placed, local.color());
            let child = edge.child.get_or_insert_with(|| Box::new(Node::new()));
            self.visit(local, &next, goal, remaining - 1, child, child_limits)?;
            if !or_node
                && self.transfers > 0
                && child.numbers == Numbers::FOUND
                && edge.point.point().is_some()
                && capture_gain(state.position, next.position) == 0
                && node
                    .edges
                    .iter()
                    .any(|e| e.child.is_none() && e.point.point().is_some())
            {
                self.cover_remote(local, state, goal, node, best.1, &next)?;
            }
        }
    }

    // A transferred edge has a full concrete certificate. The next iteration counts
    // it as FOUND and recomputes both numbers before choosing another obligation.
    fn cover_remote(
        &mut self,
        local: &Local<'_>,
        parent: &State<'_>,
        goal: Goal,
        node: &mut Node,
        index: usize,
        source: &State<'_>,
    ) -> Result<(), Reason> {
        let edge = node.edges.remove(index);
        let tree = Arc::new(edge.child.unwrap().into_tree(true));
        node.covered.push((edge.point, Arc::clone(&tree)));
        let Some(zone) = source.zone(local, &tree) else {
            return Ok(());
        };
        if !zone.matches(parent.position, source.position) {
            return Ok(());
        }
        // Intersect the outstanding placements with the zone. Keep any exception
        // whose history, captures or continuation could not be matched exactly.
        for i in (0..node.edges.len()).rev() {
            let other = &node.edges[i];
            if self.transfers < zone.cost {
                break;
            }
            if other.child.is_some() || other.point.point().is_none() {
                continue;
            }
            self.poll()?;
            let Some(Some(board)) = local.play(parent, other.point) else {
                continue;
            };
            if capture_gain(parent.position, &board) != 0 || !zone.matches(parent.position, &board) {
                continue;
            }
            self.transfers -= zone.cost;
            let placed = Some(board);
            let next = parent.after(other.point, &placed, local.color());
            if super::verify(local, &next, goal, &tree, &mut false, &mut || self.poll())? {
                node.covered.push((node.edges.remove(i).point, Arc::clone(&tree)));
            }
        }
        Ok(())
    }

    fn expand(&mut self, local: &Local<'_>, state: &State<'_>) -> Result<Vec<Edge>, Reason> {
        let size = state.position.size;
        let mut placements = Vec::new();
        let mut threat = None;
        for point in local.candidates(state) {
            self.charge()?;
            if matches!(point, Action::Threat { .. }) {
                threat = Some(Edge { point, child: None });
            }
            if let Action::Play(p) = point {
                let Some(next) = local.play(state, point).flatten() else {
                    continue;
                };
                let empty_neighbors = neighbors(size, size.index(p))
                    .filter(|&i| state.position.stones[i].is_none())
                    .count();
                placements.push((Reverse((capture_gain(state.position, &next), empty_neighbors)), p));
            }
        }
        // Capture first, then try intersections which divide the empty space. No reply
        // (including pass) is dropped on the basis of this ordering.
        placements.sort_unstable();
        Ok(placements
            .into_iter()
            .map(|(_, p)| Edge {
                point: Action::Play(p),
                child: None,
            })
            .chain(threat)
            .chain(std::iter::once(Edge {
                point: Action::Pass,
                child: None,
            }))
            .collect())
    }
}

fn capped_add(left: u64, right: u64) -> u64 {
    (left + right).min(INF)
}

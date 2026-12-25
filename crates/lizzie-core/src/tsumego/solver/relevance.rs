//! A pattern is a filter, never a substitute for proof replay.
use super::*;
use std::collections::VecDeque;
use std::sync::Mutex;

impl Problem {
    pub(super) fn fresh(&self) -> bool {
        self.ko == Ko::Simple && self.history.as_deref() == Some(&[]) && self.threats == [0, 0] && self.passes == 0
    }
}

pub(super) struct Zone {
    points: Vec<usize>,
    pub(super) cost: usize,
    depth: u8,
}

impl Zone {
    pub(super) fn matches(&self, a: &Position, b: &Position) -> bool {
        a.size == b.size && self.points.iter().all(|&i| a.stones[i] == b.stones[i])
    }

    // Seed every witness and union all reply subtrees. Include even points played
    // after a capture: they may be occupied in the original pattern.
    fn collect(&mut self, local: &Local<'_>, state: &State<'_>, tree: &Tree, depth: u8) -> Option<()> {
        let board = state.position;
        self.cost += 1;
        if self.cost > 4096 {
            return None;
        }
        self.depth = self.depth.max(depth);
        match tree {
            Tree::Terminal => {
                // Every point of a vital eye touches its supporting chain.
                // Follow shared liberties to other supporting chains, without
                // crossing open space to unrelated friendly stones.
                if !state.anchors.is_empty() {
                    let mut seen = vec![false; board.size.area()];
                    let mut pending = state.anchors.to_vec();
                    while let Some(i) = pending.pop() {
                        if std::mem::replace(&mut seen[i], true) {
                            continue;
                        }
                        self.points.push(i);
                        for j in local::neighbors(board.size, i) {
                            if board.stones[j] == Some(local.color())
                                || (board.stones[i].is_some() && board.stones[j].is_none())
                            {
                                pending.push(j);
                            }
                        }
                    }
                }
            }
            Tree::Mutual(lines) => {
                for (fight, line) in local.fights()?.iter().zip(lines) {
                    let sub = Local::new(&fight.problem).ok()?;
                    self.collect(&sub, &sub.root(), line, depth + 2)?;
                }
            }
            Tree::Moves(edges) => {
                for (action, child) in edges {
                    if let Action::Play(p) = action {
                        self.points.push(board.size.index(*p));
                    }
                    let placed = local.play(state, *action)?;
                    let next = state.after(*action, &placed, local.color());
                    self.collect(local, &next, child, depth + 1)?;
                }
            }
        }
        Some(())
    }
}

impl State<'_> {
    pub(super) fn zone(&self, local: &Local<'_>, tree: &Tree) -> Option<Zone> {
        let board = self.position;
        let mut zone = Zone {
            points: self.anchors.to_vec(),
            cost: 0,
            depth: 0,
        };
        zone.collect(local, self, tree, 0)?;
        // Expand through touching strings of either color until all their liberties
        // (including vital eye points) are fixed. Played empties also expand: they
        // can connect strings and capture neighbors later in the proof.
        let mut seen = vec![false; board.stones.len()];
        zone.points.retain(|&i| !std::mem::replace(&mut seen[i], true));
        let seeds = zone.points.len();
        let mut cursor = 0;
        while cursor < zone.points.len() {
            let i = zone.points[cursor];
            if cursor < seeds || board.stones[i].is_some() {
                for j in local::neighbors(board.size, i) {
                    if !seen[j] {
                        seen[j] = true;
                        zone.points.push(j);
                    }
                }
            }
            cursor += 1;
        }
        Some(zone)
    }
}

struct Entry {
    proof: Proof,
    zone: Zone,
}

/// Bounded, workbench-owned table of completed strategies.
#[derive(Default)]
pub struct ProofTable(Mutex<VecDeque<Arc<Entry>>>);

impl ProofTable {
    /// Charge one root for a hit. Never hold the table lock during replay or callbacks.
    pub fn solve(
        &self,
        problem: &Problem,
        nodes: u32,
        depth: u8,
        progress: impl FnMut(u32) -> bool,
    ) -> Result<Proof, Reason> {
        self.solve_with(None, problem, nodes, depth, progress)
    }

    /// Continue exactly matching work, including compatible trial descendants.
    /// Only new search work counts towards this invocation's node budget.
    pub fn resume(
        &self,
        resume: &Resume,
        problem: &Problem,
        nodes: u32,
        depth: u8,
        progress: impl FnMut(u32) -> bool,
    ) -> Result<Proof, Reason> {
        self.solve_with(Some(resume), problem, nodes, depth, progress)
    }

    fn solve_with(
        &self,
        resume: Option<&Resume>,
        problem: &Problem,
        nodes: u32,
        depth: u8,
        mut progress: impl FnMut(u32) -> bool,
    ) -> Result<Proof, Reason> {
        if nodes == 0 {
            return solve(problem, nodes, depth, progress);
        }
        if !progress(0) {
            return Err(Reason::Stopped);
        }
        let local = Local::new(problem)?;
        let mut run = |root: &mut Node, obligations: &mut [Node; 4], warm: bool| {
            if let Some(proof) = self.completed(&local, depth, !warm, u32::from(resume.is_none()), &mut progress)? {
                return Ok(proof);
            }
            let proof = search_work(&local, nodes, depth, &mut progress, true, root, obligations)?;
            if let Some(zone) = local.root().zone(&local, &proof.0.tree) {
                let mut entries = self.0.lock().unwrap();
                entries.truncate(15);
                entries.push_front(Arc::new(Entry { proof: proof.clone(), zone }));
            }
            Ok(proof)
        };
        if let Some(resume) = resume {
            resume.with_work(problem, &local, run)
        } else {
            let mut work = super::resume::Work::default();
            run(&mut work.root, &mut work.obligations, false)
        }
    }

    fn completed(
        &self, local: &Local<'_>, depth: u8, allow_pattern: bool, used: u32,
        progress: &mut impl FnMut(u32) -> bool,
    ) -> Result<Option<Proof>, Reason> {
        let problem = local.problem();
        let entries = self.0.lock().unwrap().clone();
        let eligible = |entry: &&Arc<Entry>| entry.zone.depth <= depth;
        let exact = entries.iter().filter(eligible).find(|e| e.proof.0.problem == *problem);
        let candidate = exact.or_else(|| {
            if !allow_pattern || !problem.fresh() || entries.is_empty() || local.fights().is_some() {
                return None;
            }
            entries.iter().filter(eligible).find(|entry| {
                let old = &entry.proof.0.problem;
                old.fresh()
                    && !entry.proof.seki()
                    && old.from == problem.from
                    && old.to == problem.to
                    && old.color == problem.color
                    && old.to_play == problem.to_play
                    && old.targets == problem.targets
                    && entry.zone.matches(&old.position, &problem.position)
            })
        });
        if let Some(entry) = candidate {
            let old = &entry.proof.0;
            let mut snapback = false;
            if verify(local, &local.root(), old.goal, &old.tree, &mut snapback, &mut || {
                progress(used).then_some(()).ok_or(Reason::Stopped)
            })? {
                return Ok(Some(if exact.is_some() {
                    entry.proof.clone()
                } else {
                    Proof(Arc::new(Certificate {
                        problem: problem.clone(),
                        goal: old.goal,
                        tree: old.tree.clone(),
                        snapback,
                    }))
                }));
            }
        }
        Ok(None)
    }
}

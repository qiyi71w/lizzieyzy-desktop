//! Bounded, exact local Go search with a replayable winning strategy.
//!
//! Local placements, passes and paired outside exchanges are considered. Liberties and move
//! legality use the full board. A line which would change exterior stones or open a target
//! to the exterior is not evidence. The result is conditional on this fixed exterior, not
//! a claim about outside moves or ko threats in the original game.

mod local;
mod search;
mod branch;
mod relevance;
mod resume;

pub use relevance::ProofTable;
pub use resume::Resume;

use std::sync::Arc;

use crate::record::{Point, Position, Stone};

use local::{Local, State, Verdict};
use search::{Node, Search};

pub(crate) use local::restoration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ko {
    Simple,
    Positional,
    Situational,
}

/// A position with suicide forbidden. A target point identifies its
/// entire current chain. The defender needs to save at least one selected chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub position: Position,
    pub color: Stone,
    pub targets: Vec<Point>,
    pub to_play: Stone,
    pub from: Point,
    pub to: Point,
    /// Full-size boards strictly before `position`, oldest first, including pass duplicates.
    /// `Some([])` is a fresh setup; `None` means the history is not available.
    pub history: Option<Vec<Vec<Option<Stone>>>>,
    pub passes: u8,
    /// Black and white mandatory outside exchanges, respectively.
    pub threats: [u8; 2],
    /// History includes every ply; situational history alternates back from `to_play`.
    pub ko: Ko,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Nodes,
    Depth,
    Boundary,
    History,
    Unsettled,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    Alive,
    Dead,
    Seki,
}

impl Goal {
    fn winner(self, color: Stone) -> Stone {
        match self {
            Self::Alive | Self::Seki => color,
            Self::Dead => color.opposite(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play(Point),
    Pass,
    // Both outside plies form one edge: the initiator plays again, ban lifted.
    Threat {
        again: Stone,
        remaining: u8,
        unlocks: Point,
    },
}

impl Action {
    fn point(self) -> Option<Point> {
        if let Self::Play(p) = self {
            Some(p)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
enum Tree {
    Terminal,
    Mutual(Vec<Tree>),
    Moves(Vec<(Action, Arc<Tree>)>),
}

fn reply_order(action: Action) -> (u8, u16, u16) {
    match action {
        Action::Play(p) => (0, p.y, p.x),
        Action::Threat { .. } => (1, 0, 0),
        Action::Pass => (2, 0, 0),
    }
}

#[derive(Debug)]
struct Certificate {
    problem: Problem,
    goal: Goal,
    tree: Tree,
    snapback: bool,
}

/// An opaque certificate, bound to the exact input used for verification.
#[derive(Clone, Debug)]
pub struct Proof(Arc<Certificate>);

impl Proof {
    pub fn alive(&self) -> bool {
        self.0.goal != Goal::Dead
    }

    pub fn seki(&self) -> bool {
        self.0.goal == Goal::Seki
    }

    pub fn snapback(&self) -> bool {
        self.0.snapback
    }

    pub fn threat_first(&self) -> bool {
        let proof = &self.0;
        proof.problem.to_play == proof.goal.winner(proof.problem.color)
            && matches!(&proof.tree, Tree::Moves(edges) if matches!(edges.first(), Some((Action::Threat { .. }, _))))
    }

    /// A point to try only when the winner is to play and the strategy starts with a placement.
    pub fn first(&self) -> Option<Point> {
        let proof = &self.0;
        if proof.problem.to_play != proof.goal.winner(proof.problem.color) {
            return None;
        }
        match &proof.tree {
            Tree::Terminal | Tree::Mutual(_) => None,
            Tree::Moves(edges) => edges.first().and_then(|(action, _)| action.point()),
        }
    }

    pub fn replay(&self, problem: &Problem) -> bool {
        let proof = &self.0;
        if &proof.problem != problem {
            return false;
        }
        let Ok(local) = Local::new(problem) else {
            return false;
        };
        let mut snapback = false;
        verify(
            &local,
            &local.root(),
            proof.goal,
            &proof.tree,
            &mut snapback,
            &mut || Ok(()),
        )
        .unwrap_or(false)
            && snapback == proof.snapback
    }
}

/// Search both objectives at progressively greater depths under one shared budget.
/// Reports the number of charged nodes, including the final count; a false callback cancels.
/// Charges evaluated positions and generated move candidates. A placement, a pass
/// or a paired outside exchange each costs one depth level.
pub fn solve(problem: &Problem, nodes: u32, depth: u8, progress: impl FnMut(u32) -> bool) -> Result<Proof, Reason> {
    search(problem, nodes, depth, progress, true)
}

/// Same bounded proof-number search, expanding replies independently for comparison.
pub fn solve_exhaustive(problem: &Problem, nodes: u32, depth: u8, progress: impl FnMut(u32) -> bool) -> Result<Proof, Reason> {
    search(problem, nodes, depth, progress, false)
}

fn search(problem: &Problem, nodes: u32, depth: u8, mut progress: impl FnMut(u32) -> bool, relevance: bool) -> Result<Proof, Reason> {
    if !progress(0) {
        return Err(Reason::Stopped);
    }
    let local = Local::new(problem)?;
    let mut work = resume::Work::default();
    search_work(&local, nodes, depth, &mut progress, relevance, &mut work.root, &mut work.obligations)
}

fn search_work(
    local: &Local<'_>,
    nodes: u32,
    depth: u8,
    progress: &mut impl FnMut(u32) -> bool,
    relevance: bool,
    node: &mut Node,
    obligations: &mut [Node; 4],
) -> Result<Proof, Reason> {
    let problem = local.problem();
    let mut search = Search::new(nodes, progress, relevance && problem.fresh());
    let root = local.root();
    let (goal, tree) = search.run(local, &root, depth, node, obligations)?;
    let mut snapback = false;
    if !verify(local, &root, goal, &tree, &mut snapback, &mut || search.poll())? {
        return Err(Reason::Unsettled);
    }
    Ok(Proof(Arc::new(Certificate {
        problem: problem.clone(),
        goal,
        tree,
        snapback,
    })))
}

fn verify(
    local: &Local<'_>,
    state: &State<'_>,
    goal: Goal,
    tree: &Tree,
    snapback: &mut bool,
    poll: &mut impl FnMut() -> Result<(), Reason>,
) -> Result<bool, Reason> {
    poll()?;
    *snapback |= state.restored;
    let verdict = local.verdict(state);
    if let Tree::Mutual(lines) = tree {
        if goal != Goal::Seki || !matches!(verdict, Verdict::Open) {
            return Ok(false);
        }
        let Some(fights) = local.fights() else { return Ok(false) };
        if fights.len() != lines.len() {
            return Ok(false);
        }
        for (fight, line) in fights.iter().zip(lines) {
            let sub = Local::new(&fight.problem)?;
            if !verify(&sub, &sub.root(), Goal::Alive, line, snapback, poll)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    let Tree::Moves(edges) = tree else {
        return Ok(matches!(verdict, Verdict::Settled(actual) if goal == actual));
    };
    if !matches!(verdict, Verdict::Open) {
        return Ok(false);
    }
    if state.to_play == goal.winner(local.color()) {
        let [(point, child)] = edges.as_slice() else {
            return Ok(false);
        };
        let Some(placed) = local.play(state, *point) else {
            return Ok(false);
        };
        return verify(
            local,
            &state.after(*point, &placed, local.color()),
            goal,
            child,
            snapback,
            poll,
        );
    }

    // Enumerate independently of the search ranking and frontier. The reply list must
    // exactly match row-major placements, any outside exchange and pass, without duplicates.
    let mut replies = edges.iter();
    for point in local.candidates(state) {
        poll()?;
        let Some(placed) = local.play(state, point) else {
            continue;
        };
        let Some((played, child)) = replies.next() else {
            return Ok(false);
        };
        if *played != point
            || !verify(
                local,
                &state.after(point, &placed, local.color()),
                goal,
                child,
                snapback,
                poll,
            )?
        {
            return Ok(false);
        }
    }
    Ok(replies.next().is_none())
}

#[cfg(test)]
mod tests;

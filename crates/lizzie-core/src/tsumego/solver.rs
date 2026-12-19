//! Bounded, exact local Go search with a replayable winning strategy.
//!
//! Only moves in the inclusive rectangle (and passes) are considered. Liberties and move
//! legality use the full board. A line which would change exterior stones or open a target
//! to the exterior is not evidence. The result is conditional on this fixed exterior, not
//! a claim about outside moves or ko threats in the original game.

mod local;
mod search;

use std::sync::Arc;

use crate::record::{Point, Position, Stone};

use local::{Local, State, Verdict};
use search::Search;

/// A position under simple ko, with suicide forbidden. A target point identifies its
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
}

impl Goal {
    fn winner(self, color: Stone) -> Stone {
        match self {
            Self::Alive => color,
            Self::Dead => color.opposite(),
        }
    }
}

// A move of None is a pass. A terminal leaf must re-establish its verdict on replay.
#[derive(Debug)]
enum Tree {
    Terminal,
    Moves(Vec<(Option<Point>, Tree)>),
}

fn reply_order(point: Option<Point>) -> (bool, u16, u16) {
    point.map_or((true, 0, 0), |p| (false, p.y, p.x))
}

#[derive(Debug)]
struct Certificate {
    problem: Problem,
    goal: Goal,
    tree: Tree,
}

/// An opaque certificate, bound to the exact input used for verification.
#[derive(Clone, Debug)]
pub struct Proof(Arc<Certificate>);

impl Proof {
    pub fn alive(&self) -> bool {
        self.0.goal == Goal::Alive
    }

    /// A point to try only when the winner is to play and the strategy starts with a placement.
    pub fn first(&self) -> Option<Point> {
        let proof = &self.0;
        if proof.problem.to_play != proof.goal.winner(proof.problem.color) {
            return None;
        }
        match &proof.tree {
            Tree::Terminal => None,
            Tree::Moves(edges) => edges.first().and_then(|(point, _)| *point),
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
        verify(&local, &local.root(), proof.goal, &proof.tree, &mut || Ok(())).unwrap_or(false)
    }
}

/// Search both objectives at progressively greater depths under one shared budget.
/// Reports the number of charged nodes, including the final count; a false callback cancels.
/// The node budget charges roots and generated move candidates, bounding the retained frontier
/// as well as the search work. The depth budget counts plies, including passes.
pub fn solve(problem: &Problem, nodes: u32, depth: u8, mut progress: impl FnMut(u32) -> bool) -> Result<Proof, Reason> {
    if !progress(0) {
        return Err(Reason::Stopped);
    }
    let local = Local::new(problem)?;
    let mut search = Search::new(nodes, &mut progress);
    let root = local.root();
    let (goal, tree) = search.run(&local, &root, depth)?;
    if !verify(&local, &root, goal, &tree, &mut || search.poll())? {
        return Err(Reason::Unsettled);
    }
    Ok(Proof(Arc::new(Certificate {
        problem: problem.clone(),
        goal,
        tree,
    })))
}

fn verify(
    local: &Local<'_>,
    state: &State<'_>,
    goal: Goal,
    tree: &Tree,
    poll: &mut impl FnMut() -> Result<(), Reason>,
) -> Result<bool, Reason> {
    poll()?;
    let verdict = local.verdict(state);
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
        return verify(local, &state.after(*point, &placed, local.color()), goal, child, poll);
    }

    // Enumerate independently of the search ranking and frontier. The reply list must
    // exactly match row-major legal placements followed by pass, without duplicates.
    let mut replies = edges.iter();
    for point in local.candidates(state) {
        poll()?;
        let Some(placed) = local.play(state, point) else {
            continue;
        };
        let Some((played, child)) = replies.next() else {
            return Ok(false);
        };
        if *played != point || !verify(local, &state.after(point, &placed, local.color()), goal, child, poll)? {
            return Ok(false);
        }
    }
    Ok(replies.next().is_none())
}

#[cfg(test)]
mod tests;

use std::sync::Mutex;

use super::local::{Local, State};
use super::search::Node;
use super::{Action, Point, Problem};
use crate::record::Stone;

const ROOTS: usize = 4;
const RETAINED: usize = 65_536;
const HISTORY_BYTES: usize = 2 * 1024 * 1024;

/// Incomplete, exact search work for one study session, including visited trial branches.
/// Keep it across trials and navigation; replace it when starting or changing the study.
#[derive(Default)]
pub struct Resume(Mutex<Vec<Entry>>);

#[derive(Default)]
pub(super) struct Work {
    pub(super) root: Node,
    pub(super) obligations: [Node; 4],
}

struct Entry {
    problem: Problem,
    work: Work,
}

impl Resume {
    // The caller normally serializes jobs. Detach the entries while searching so
    // callbacks do not hold this lock; concurrent callers may lose cache hits only.
    pub(super) fn with_work<T>(
        &self,
        problem: &Problem,
        local: &Local<'_>,
        f: impl FnOnce(&mut Node, &mut [Node; 4], bool) -> T,
    ) -> T {
        let history = problem.history.as_ref().unwrap();
        let bytes = (history.len() + 1)
            .saturating_mul(problem.position.stones.len() * std::mem::size_of::<Option<Stone>>());
        if bytes > HISTORY_BYTES {
            let mut work = Work::default();
            return f(&mut work.root, &mut work.obligations, false);
        }

        let mut entries = std::mem::take(&mut *self.0.lock().unwrap());
        let found = entries.iter().position(|entry| &entry.problem == problem).map(|i| (i, Vec::new()))
            .or_else(|| entries.iter().enumerate().find_map(|(i, entry)| {
                let route = trial_route(&entry.problem, problem, local)?;
                // The four seki obligations belong to a specific root fight,
                // never to another trial in the same search tree.
                (entry.work.root.has_path(&route) && local.fights().is_none()).then_some((i, route))
            }));
        let (mut entry, route) = match found {
            Some((index, route)) => (entries.remove(index), route),
            None => (Entry { problem: problem.clone(), work: Work::default() }, Vec::new()),
        };
        let root = entry.work.root.follow(&route);
        let warm = root.started();
        let result = f(root, &mut entry.work.obligations, warm);
        entries.truncate(ROOTS - 1);
        if entry.work.root.started() {
            entries.insert(0, entry);
        }
        let mut left = RETAINED;
        entries.retain_mut(|entry| {
            if !entry.work.root.retain(&mut left) {
                return false;
            }
            for node in &mut entry.work.obligations {
                if !node.retain(&mut left) {
                    *node = Node::default();
                }
            }
            true
        });
        *self.0.lock().unwrap() = entries;
        result
    }
}

fn trial_route(base: &Problem, trial: &Problem, local: &Local<'_>) -> Option<Vec<Action>> {
    if base.position.size != trial.position.size || base.from != trial.from || base.to != trial.to
        || base.ko != trial.ko || base.color != trial.color || base.threats != trial.threats
    {
        return None;
    }
    let base_history = base.history.as_deref()?;
    let history = trial.history.as_deref()?;
    let tail = history.strip_prefix(base_history)?;
    if tail.is_empty() || tail.len() > usize::from(u8::MAX) {
        return None;
    }
    let original = Local::new(base).ok()?;
    let mut route = Vec::with_capacity(tail.len());
    replay_trial(&original, &original.root(), tail, trial, local, &mut route)?;
    Some(route)
}

fn replay_trial(
    original: &Local<'_>,
    state: &State<'_>,
    tail: &[Vec<Option<Stone>>],
    trial: &Problem,
    local: &Local<'_>,
    route: &mut Vec<Action>,
) -> Option<()> {
    let Some((before, rest)) = tail.split_first() else {
        let root = local.root();
        // Include cutoffs checked on the trial edge; a certified strategy must
        // not inherit a different verdict when read as a standalone problem.
        return (state.matches_trial_root(&root) && original.verdict(state) == local.verdict(&root)).then_some(());
    };
    if *before != state.position.stones {
        return None;
    }
    let after = rest.first().unwrap_or(&trial.position.stones);
    let action = if after == before {
        Action::Pass
    } else {
        let i = before.iter().zip(after).position(|(was, now)| was.is_none() && *now == Some(state.to_play))?;
        let width = usize::from(state.position.size.width);
        Action::Play(Point { x: (i % width) as u16, y: (i / width) as u16 })
    };
    let played = original.play(state, action)?;
    let next = state.after(action, &played, original.color());
    route.push(action);
    replay_trial(original, &next, rest, trial, local, route)
}

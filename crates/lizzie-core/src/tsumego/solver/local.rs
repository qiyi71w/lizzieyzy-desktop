use std::borrow::Cow;

use crate::record::{BoardSize, GameRules, PlayRules, Point, Position, Stone};

use super::{Goal, Problem, Reason};

pub(super) struct Local<'a> {
    problem: &'a Problem,
    history: &'a [Vec<Option<Stone>>],
    range: Range,
    anchors: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Range {
    low: Point,
    high: Point,
}

impl Range {
    fn new(from: Point, to: Point) -> Self {
        Self {
            low: Point {
                x: from.x.min(to.x),
                y: from.y.min(to.y),
            },
            high: Point {
                x: from.x.max(to.x),
                y: from.y.max(to.y),
            },
        }
    }

    fn contains(self, p: Point) -> bool {
        self.low.x <= p.x && p.x <= self.high.x && self.low.y <= p.y && p.y <= self.high.y
    }
}

pub(super) enum Verdict {
    Open,
    Settled(Goal),
    Cut(Reason),
}

pub(super) struct State<'a> {
    pub(super) position: &'a Position,
    pub(super) to_play: Stone,
    anchors: Cow<'a, [usize]>,
    passes: u8,
    last: Option<Point>,
    previous: Option<&'a State<'a>>,
}

impl<'a> Local<'a> {
    pub(super) fn new(problem: &'a Problem) -> Result<Self, Reason> {
        let history = problem.history.as_deref().ok_or(Reason::History)?;
        let size = problem.position.size;
        let stones = &problem.position.stones;
        if stones.len() != size.area() || !size.contains(problem.from) || !size.contains(problem.to) {
            return Err(Reason::Boundary);
        }
        if history.iter().any(|board| board.len() != size.area())
            || history
                .iter()
                .rev()
                .take(2)
                .take_while(|&board| board == stones)
                .count()
                != usize::from(problem.passes.min(2))
        {
            return Err(Reason::History);
        }
        let range = Range::new(problem.from, problem.to);
        if problem.targets.is_empty()
            || problem
                .targets
                .iter()
                .any(|&point| !size.contains(point) || problem.position.at(point) != Some(problem.color))
        {
            return Err(Reason::Unsettled);
        }
        let anchors = problem.targets.iter().map(|&p| size.index(p)).collect();
        Ok(Self {
            problem,
            history,
            range,
            anchors,
        })
    }

    pub(super) fn color(&self) -> Stone {
        self.problem.color
    }

    pub(super) fn root(&self) -> State<'_> {
        State {
            position: &self.problem.position,
            to_play: self.problem.to_play,
            anchors: Cow::Borrowed(&self.anchors),
            passes: self.problem.passes,
            last: None,
            previous: None,
        }
    }

    pub(super) fn candidates<'s>(&self, state: &State<'s>) -> impl Iterator<Item = Option<Point>> + 's {
        let Range { low, high } = self.range;
        let position = state.position;
        (low.y..=high.y)
            .flat_map(move |y| (low.x..=high.x).map(move |x| Point { x, y }))
            .filter(move |&p| position.at(p).is_none())
            .map(Some)
            .chain(std::iter::once(None))
    }

    /// Outer None is illegal; inner None is a pass and shares the preceding board.
    pub(super) fn play(&self, state: &State<'_>, at: Option<Point>) -> Option<Option<Position>> {
        let Some(at) = at else {
            return Some(None);
        };
        if !self.range.contains(at) {
            return None;
        }
        let before = state
            .previous
            .map(|parent| parent.position.stones.as_slice())
            .or_else(|| self.history.last().map(Vec::as_slice));
        GameRules::Go
            .try_play(state.position, before, state.to_play, at, PlayRules::default())
            .map(Some)
    }

    pub(super) fn verdict(&self, state: &State<'_>) -> Verdict {
        if state.passes >= 2 {
            return Verdict::Cut(Reason::Unsettled);
        }

        let board = state.position;
        let size = board.size;
        let survey = Survey::new(board);
        if let (Some(last), Some(parent)) = (state.last, state.previous) {
            let captured = capture_gain(parent.position, board);
            if captured > 0 {
                if board
                    .stones
                    .iter()
                    .zip(&parent.position.stones)
                    .enumerate()
                    .any(|(i, (now, before))| now != before && !self.range.contains(point(size, i)))
                {
                    return Verdict::Cut(Reason::Boundary);
                }
                // Playing on the sole liberty of the capturing group necessarily takes
                // that group. Keep new ko unresolved (even when the immediate return is
                // forbidden), and leave disputed target restoration to a later solver.
                let chain = &survey.zones[survey.id[size.index(last)]];
                let restores_target = state.anchors.len() != parent.anchors.len();
                let simple_ko = chain.len() == 1 && captured == 1;
                if restores_target || simple_ko {
                    if let Some(index) = survey.only_liberty(chain) {
                        if parent.position.stones[index] == Some(state.to_play) {
                            let reply = point(size, index);
                            return Verdict::Cut(if self.range.contains(reply) {
                                Reason::Unsettled
                            } else {
                                Reason::Boundary
                            });
                        }
                    }
                }
            }
            if self.repeated(state) {
                return Verdict::Cut(Reason::Unsettled);
            }
        }
        if state.anchors.is_empty() {
            return Verdict::Settled(Goal::Dead);
        }
        if state.previous.is_none()
            && survey
                .zones
                .iter()
                .any(|zone| board.stones[zone[0]].is_some() && survey.liberties(zone).next().is_none())
        {
            // Setup nodes may contain stones with no liberties, unlike legal play.
            return Verdict::Cut(Reason::Unsettled);
        }
        for &anchor in state.anchors.iter() {
            let chain = &survey.zones[survey.id[anchor]];
            if chain
                .iter()
                .copied()
                .chain(survey.liberties(chain))
                .any(|i| !self.range.contains(point(size, i)))
            {
                return Verdict::Cut(Reason::Boundary);
            }
        }
        if survey.benson(self.color(), self.range, &state.anchors) {
            Verdict::Settled(Goal::Alive)
        } else {
            Verdict::Open
        }
    }

    fn repeated(&self, state: &State<'_>) -> bool {
        let stones = &state.position.stones;
        let mut prior = state.previous;
        while let Some(parent) = prior {
            if &parent.position.stones == stones {
                return true;
            }
            prior = parent.previous;
        }
        self.history.iter().any(|board| board == stones)
    }
}

impl State<'_> {
    pub(super) fn after<'a>(&'a self, at: Option<Point>, played: &'a Option<Position>, color: Stone) -> State<'a> {
        let position = played.as_ref().unwrap_or(self.position);
        let anchors = if self.to_play != color
            && capture_gain(self.position, position) > 0
            && self.anchors.iter().any(|&i| position.stones[i].is_none())
        {
            Cow::Owned(
                self.anchors
                    .iter()
                    .copied()
                    .filter(|&i| position.stones[i] == Some(color))
                    .collect(),
            )
        } else {
            Cow::Borrowed(self.anchors.as_ref())
        };
        State {
            position,
            to_play: self.to_play.opposite(),
            anchors,
            passes: if at.is_some() { 0 } else { self.passes + 1 },
            last: at,
            previous: Some(self),
        }
    }
}

pub(super) fn capture_gain(before: &Position, after: &Position) -> u32 {
    (after.black_captures - before.black_captures) + (after.white_captures - before.white_captures)
}

fn point(size: BoardSize, index: usize) -> Point {
    let width = usize::from(size.width);
    Point {
        x: (index % width) as u16,
        y: (index / width) as u16,
    }
}

pub(super) fn neighbors(size: BoardSize, i: usize) -> impl Iterator<Item = usize> {
    let width = usize::from(size.width);
    let x = i % width;
    [
        (x > 0).then(|| i - 1),
        (x + 1 < width).then(|| i + 1),
        (i >= width).then(|| i - width),
        (i + width < size.area()).then(|| i + width),
    ]
    .into_iter()
    .flatten()
}

/// Connected components, including empty regions, of the full board.
struct Survey<'a> {
    board: &'a Position,
    id: Vec<usize>,
    zones: Vec<Vec<usize>>,
}

impl<'a> Survey<'a> {
    fn new(board: &'a Position) -> Self {
        let mut id = vec![usize::MAX; board.stones.len()];
        let mut zones = Vec::new();
        for (i, &color) in board.stones.iter().enumerate() {
            if id[i] != usize::MAX {
                continue;
            }
            let mut zone = vec![i];
            id[i] = zones.len();
            let mut head = 0;
            while head < zone.len() {
                for next in neighbors(board.size, zone[head]) {
                    if id[next] == usize::MAX && board.stones[next] == color {
                        id[next] = zones.len();
                        zone.push(next);
                    }
                }
                head += 1;
            }
            zones.push(zone);
        }
        Self { board, id, zones }
    }

    fn liberties<'b>(&'b self, chain: &'b [usize]) -> impl Iterator<Item = usize> + 'b {
        chain
            .iter()
            .flat_map(|&i| neighbors(self.board.size, i))
            .filter(|&i| self.board.stones[i].is_none())
    }

    fn only_liberty(&self, chain: &[usize]) -> Option<usize> {
        let mut liberties = self.liberties(chain);
        let first = liberties.next()?;
        liberties.all(|i| i == first).then_some(first)
    }

    /// Benson's fixed point using only entirely empty, entirely local regions. A vital
    /// region is one in which every point is a liberty of the same surviving chain.
    fn benson(&self, color: Stone, range: Range, anchors: &[usize]) -> bool {
        let size = self.board.size;
        let stone = |zone: usize| self.board.stones[self.zones[zone][0]];
        let mut regions = Vec::new();
        for (zone, empty) in self.zones.iter().enumerate() {
            if stone(zone).is_some() || empty.iter().any(|&i| !range.contains(point(size, i))) {
                continue;
            }
            let mut border: Vec<_> = empty
                .iter()
                .flat_map(|&i| neighbors(size, i))
                .map(|i| self.id[i])
                .filter(|&id| id != zone)
                .collect();
            if border.is_empty() || border.iter().any(|&id| stone(id) != Some(color)) {
                continue;
            }
            border.sort_unstable();
            border.dedup();
            let vital: Vec<_> = border
                .iter()
                .copied()
                .filter(|&id| empty.iter().all(|&i| neighbors(size, i).any(|n| self.id[n] == id)))
                .collect();
            regions.push((border, vital));
        }
        if regions.len() < 2 {
            return false;
        }
        let mut alive: Vec<_> = (0..self.zones.len()).map(|id| stone(id) == Some(color)).collect();
        let mut counts = vec![0usize; alive.len()];
        loop {
            counts.fill(0);
            for (_, vital) in &regions {
                for &id in vital {
                    counts[id] += 1;
                }
            }
            let mut changed = false;
            for (present, count) in alive.iter_mut().zip(&counts) {
                if *present && *count < 2 {
                    *present = false;
                    changed = true;
                }
            }
            if !anchors.iter().any(|&i| alive[self.id[i]]) {
                return false;
            }
            if !changed {
                return true;
            }
            regions.retain(|(border, _)| border.iter().all(|&id| alive[id]));
        }
    }
}

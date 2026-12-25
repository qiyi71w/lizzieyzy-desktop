use std::borrow::Cow;

use crate::record::{BoardSize, GameRules, PlayRules, Point, Position, Stone};

use super::{Action, Goal, Ko, Problem, Reason};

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

#[derive(PartialEq, Eq)]
pub(super) enum Verdict {
    Open,
    Settled(Goal),
    Cut(Reason),
}

pub(super) struct State<'a> {
    pub(super) position: &'a Position,
    pub(super) to_play: Stone,
    pub(super) anchors: Cow<'a, [usize]>,
    passes: u8,
    threats: [u8; 2],
    pub(super) restored: bool,
    last: Option<Point>,
    previous: Option<&'a State<'a>>,
}

pub(super) struct Fight {
    pub fill: Point,
    pub capture: Point,
    pub problem: Problem,
}

impl State<'_> {
    // Removing the leading trial edge must not change the identity carried into
    // a possible restoration on the next move.
    pub(super) fn matches_trial_root(&self, root: &State<'_>) -> bool {
        self.position == root.position
            && self.to_play == root.to_play
            && self.passes == root.passes
            && self.threats == root.threats
            && self.anchors == root.anchors
            && self.previous.is_some_and(|parent| parent.anchors == self.anchors)
            && !self.restored
    }
}

impl<'a> Local<'a> {
    pub(super) fn problem(&self) -> &'a Problem {
        self.problem
    }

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
            threats: self.problem.threats,
            restored: false,
            last: None,
            previous: None,
        }
    }

    pub(super) fn candidates<'s>(&self, state: &State<'s>) -> impl Iterator<Item = Action> + 's {
        let Range { low, high } = self.range;
        let position = state.position;
        (low.y..=high.y)
            .flat_map(move |y| (low.x..=high.x).map(move |x| Point { x, y }))
            .filter(move |&p| position.at(p).is_none())
            .map(Action::Play)
            .chain(self.threat(state))
            .chain(std::iter::once(Action::Pass))
    }

    fn threat(&self, state: &State<'_>) -> Option<Action> {
        let remaining = state.threats[side(state.to_play)].checked_sub(1)?;
        let prior = state
            .previous
            .map(|s| &s.position.stones)
            .or_else(|| self.history.last())?;
        let i = prior
            .iter()
            .zip(&state.position.stones)
            .position(|(&was, now)| was == Some(state.to_play) && now.is_none())?;
        let unlocks = point(state.position.size, i);
        if !self.range.contains(unlocks) {
            return None;
        }
        let next = GameRules::Go.try_play(state.position, None, state.to_play, unlocks, PlayRules::default())?;
        (next.stones == *prior).then_some(Action::Threat {
            again: state.to_play,
            remaining,
            unlocks,
        })
    }

    pub(super) fn play(&self, state: &State<'_>, action: Action) -> Option<Option<Position>> {
        let at = match action {
            Action::Play(p) => p,
            Action::Pass => return Some(None),
            Action::Threat { .. } => return (self.threat(state) == Some(action)).then_some(None),
        };
        if !self.range.contains(at) {
            return None;
        }
        let before = state
            .previous
            .map(|parent| parent.position.stones.as_slice())
            .or_else(|| self.history.last().map(Vec::as_slice));
        let next = GameRules::Go.try_play(state.position, before, state.to_play, at, PlayRules::default())?;
        if self.problem.ko != Ko::Simple && self.seen(state, &next, state.to_play.opposite()) {
            return None;
        }
        Some(Some(next))
    }

    pub(super) fn verdict(&self, state: &State<'_>) -> Verdict {
        if state.passes >= 2 {
            return Verdict::Cut(Reason::Unsettled);
        }

        let board = state.position;
        let size = board.size;
        let survey = Survey::new(board);
        if let (Some(_), Some(parent)) = (state.last, state.previous) {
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
            }
            if self.problem.ko == Ko::Simple && self.seen(parent, board, state.to_play) {
                return Verdict::Cut(Reason::Unsettled);
            }
        }
        if state.anchors.is_empty() && !self.can_restore(state, &survey) {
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

    /// Mutual life on a closed board with one chain per side, one private
    /// liberty each and one shared liberty. Reconstruct all legal fills for
    /// both turns, then require separate survival proofs after taking back.
    pub(super) fn fights(&self) -> Option<Vec<Fight>> {
        let board = &self.problem.position;
        if !self.history.is_empty()
            || board.stones.iter().filter(|s| s.is_none()).count() != 3
            || !self.range.contains(Point { x: 0, y: 0 })
            || !self.range.contains(point(board.size, board.size.area() - 1))
        {
            return None;
        }
        let survey = Survey::new(board);
        let chains = |color| survey.zones.iter().filter(move |z| board.stones[z[0]] == Some(color));
        let mut fights = Vec::new();
        for turn in [Stone::Black, Stone::White] {
            let mut groups = chains(turn);
            let own = groups.next()?;
            let enemy = chains(turn.opposite()).next()?;
            let mut libs: Vec<_> = survey.liberties(own).collect();
            libs.sort_unstable();
            libs.dedup();
            if groups.next().is_some() || libs.len() != 2 {
                return None;
            }
            for (i, stone) in board.stones.iter().enumerate() {
                if stone.is_some() {
                    continue;
                }
                let Some(fill) = GameRules::Go.try_play(board, None, turn, point(board.size, i), PlayRules::default())
                else {
                    continue;
                };
                if !libs.contains(&i) || capture_gain(board, &fill) != 0 {
                    return None;
                }
                let last = point(board.size, *libs.iter().find(|&&j| j != i)?);
                let end =
                    GameRules::Go.try_play(&fill, Some(&board.stones), turn.opposite(), last, PlayRules::default())?;
                if end.stones.contains(&Some(turn)) {
                    return None;
                }
                fights.push(Fight {
                    fill: point(board.size, i),
                    capture: last,
                    problem: Problem {
                        position: end,
                        color: turn.opposite(),
                        targets: vec![point(board.size, enemy[0])],
                        to_play: turn,
                        history: Some(vec![board.stones.clone(), fill.stones]),
                        ..self.problem.clone()
                    },
                });
            }
        }
        (fights.len() == 4).then_some(fights)
    }

    fn can_restore(&self, state: &State<'_>, survey: &Survey<'_>) -> bool {
        let (Some(last), Some(parent)) = (state.last, state.previous) else {
            return false;
        };
        if parent.anchors.is_empty() {
            return false;
        }
        let size = state.position.size;
        let chain = &survey.zones[survey.id[size.index(last)]];
        let Some(i) = survey.only_liberty(chain) else {
            return false;
        };
        let reply = point(size, i);
        self.play(state, Action::Play(reply)).flatten().is_some_and(|next| {
            parent
                .anchors
                .iter()
                .any(|&a| restoration(parent.position, state.position, &next, point(size, a), last, reply))
        })
    }

    fn seen(&self, state: &State<'_>, next: &Position, turn: Stone) -> bool {
        let matches = |board: &[Option<Stone>], player| {
            (self.problem.ko != Ko::Situational || player == turn) && board == next.stones
        };
        let mut prior = Some(state);
        while let Some(parent) = prior {
            // Each mandatory outside exchange changes the full exterior irreversibly.
            if parent.threats != state.threats {
                return false;
            }
            if matches(&parent.position.stones, parent.to_play) {
                return true;
            }
            prior = parent.previous;
        }
        let mut player = self.problem.to_play;
        self.history.iter().rev().any(|board| {
            player = player.opposite();
            matches(board, player)
        })
    }
}

impl State<'_> {
    pub(super) fn after<'a>(&'a self, action: Action, played: &'a Option<Position>, color: Stone) -> State<'a> {
        let position = played.as_ref().unwrap_or(self.position);
        let mut threats = self.threats;
        let to_play = if let Action::Threat { again, remaining, .. } = action {
            threats[side(again)] = remaining;
            again
        } else {
            self.to_play.opposite()
        };
        let size = position.size;
        let restored = self.to_play == color
            && capture_gain(self.position, position) > 0
            && self
                .previous
                .zip(self.last)
                .zip(action.point())
                .is_some_and(|((before, capture), reply)| {
                    before
                        .anchors
                        .iter()
                        .any(|&i| restoration(before.position, self.position, position, point(size, i), capture, reply))
                });
        let anchors = if restored {
            let mut anchors = self.anchors.to_vec();
            anchors.push(size.index(action.point().unwrap()));
            Cow::Owned(anchors)
        } else if self.to_play != color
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
            to_play,
            threats,
            restored,
            anchors,
            passes: if action == Action::Pass { self.passes + 1 } else { 0 },
            last: action.point(),
            previous: Some(self),
        }
    }
}

pub(super) fn capture_gain(before: &Position, after: &Position) -> u32 {
    (after.black_captures - before.black_captures) + (after.white_captures - before.white_captures)
}

fn side(color: Stone) -> usize {
    usize::from(color == Stone::White)
}

/// The caller has already checked both consecutive placements for legality.
pub(crate) fn restoration(
    before: &Position,
    captured: &Position,
    restored: &Position,
    anchor: Point,
    capture: Point,
    reply: Point,
) -> bool {
    if captured.at(anchor).is_some()
        || restored.at(capture).is_some()
        || before.at(anchor).is_none()
        || before.at(anchor) != restored.at(reply)
    {
        return false;
    }
    let survey = Survey::new(before);
    survey.id[before.size.index(anchor)] == survey.id[before.size.index(reply)]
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

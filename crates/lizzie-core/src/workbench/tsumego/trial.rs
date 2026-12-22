//! 试下: what the foreground engine may search at the shown position, which of its moves are
//! offered there, and why it does not analyse when it does not.

use super::*;
use crate::api::{NodeAnalysisView, TsumegoAnalysis};
use crate::engine::runtime::{Phase, RegionCapability, RulesOutcome};
use crate::record::{GameRules, NodeKind, PlayRules, Position};
use crate::tsumego::range::calculation_range;

/// How many candidates a position offers.
const OFFERED: usize = 3;

/// How many moves, of both sides, keep to 计算范围.
const RANGE_DEPTH: u32 = 7;

/// What the analysis of a position keeps to.
enum Limit {
    /// The whole board.
    Free,
    /// These points, for this many moves of both sides.
    Points(Vec<Point>, u32),
    /// The range holds no legal move: nothing is analysed.
    NoMoves,
}

/// The moves a position of 试下 can offer. The board, the panel, a preview and a click go by the
/// same ones.
struct Moves {
    position: Position,
    /// The position before the last move, for its ko.
    before: Option<Position>,
    /// At the root: the position before the record's last move and the one it made. The root is a
    /// setup, so the ko that move may have taken is known only from here.
    original: Option<(Position, Position)>,
    to_play: Stone,
    rules: PlayRules,
    inside: Vec<bool>,
}

impl Moves {
    fn holds(&self, p: Point) -> bool {
        self.position.size.contains(p) && self.inside[self.position.size.index(p)]
    }

    fn offers(&self, p: Point) -> bool {
        let legal = |position: &Position, before: Option<&Position>| {
            let before = before.map(|b| b.stones.as_slice());
            GameRules::Go.try_play(position, before, self.to_play, p, self.rules).is_some()
        };
        self.holds(p)
            && legal(&self.position, self.before.as_ref())
            && self.original.as_ref().is_none_or(|(prior, position)| legal(position, Some(prior)))
    }

    fn points(&self) -> Vec<Point> {
        let size = self.position.size;
        (0..size.height)
            .flat_map(|y| (0..size.width).map(move |x| Point { x, y }))
            .filter(|&p| self.inside[size.index(p)])
            .collect()
    }
}

impl TsumegoSession {
    /// 试下 of a problem: neither 改题 nor 局部研究.
    pub(super) fn trying(&self) -> bool {
        self.mode == TsumegoMode::Frame && self.phase == TsumegoPhase::Analyzing
    }
}

impl Workbench {
    /// Whether the session solves a problem (试下 or 改题), not 局部研究.
    pub(in crate::workbench) fn tsumego_solving(&self) -> bool {
        self.tsumego_session.as_ref().is_some_and(|s| s.mode == TsumegoMode::Frame)
    }

    fn trial_moves(&self, node: NodeId) -> Option<Moves> {
        let s = self.tsumego_session.as_ref().filter(|s| s.trying())?;
        let record = &self.doc.record;
        let size = record.size;
        let position = record.position(node);
        let mut inside = vec![false; size.area()];
        if let Some(frame) = &s.applied {
            for &p in &frame.problem_points {
                inside[size.index(p)] = true;
            }
            for &p in &frame.ko_threat_points {
                inside[size.index(p)] = false;
            }
        } else {
            let played: Vec<Point> = record
                .path_to(node)
                .into_iter()
                .filter_map(|n| match record.node(n).kind {
                    NodeKind::Move { point, .. } => Some(point),
                    _ => None,
                })
                .collect();
            for p in calculation_range(size, &s.problem.stones, &played, &position.stones) {
                inside[size.index(p)] = true;
            }
        }
        Some(Moves {
            position,
            before: record.parent(node).map(|parent| record.position(parent)),
            original: (node == ROOT).then(|| s.target.root_history()).flatten(),
            to_play: record.node(node).to_play,
            rules: self.play_rules(),
            inside,
        })
    }

    fn trial_limit(&self) -> Option<Limit> {
        let s = self.tsumego_session.as_ref().filter(|s| s.trying())?;
        if let Some(frame) = &s.applied {
            return Some(if s.frame.allow_box_only {
                Limit::Points(frame.allow_points.clone(), BOX_ONLY_ALLOW_UNTIL)
            } else {
                Limit::Free
            });
        }
        let moves = self.trial_moves(self.cursor)?;
        let points = moves.points();
        Some(if points.iter().any(|&p| moves.offers(p)) {
            Limit::Points(points, RANGE_DEPTH)
        } else {
            Limit::NoMoves
        })
    }

    /// Hands the search what 试下 keeps to at the shown position. Whether there is anything to
    /// analyse; outside 试下 nothing changes.
    pub(in crate::workbench) fn sync_trial_region(&mut self) -> bool {
        let (region, analyse) = match self.trial_limit() {
            None => return true,
            Some(Limit::Free) => (None, true),
            Some(Limit::Points(points, until)) => (Some((points, until)), true),
            Some(Limit::NoMoves) => (None, false),
        };
        self.set_trial_region(region);
        analyse
    }

    /// How the foreground engine stands with the shown position; none in 改题, which is not
    /// analysed.
    pub(in crate::workbench) fn tsumego_analysis(&self) -> Option<TsumegoAnalysis> {
        use TsumegoAnalysis as A;
        let s = self.tsumego_session.as_ref().filter(|s| s.phase == TsumegoPhase::Analyzing)?;
        let Some(fg) = self.engines.foreground() else {
            return Some(match self.engines.foreground_failure_reason() {
                Some(_) => A::Failed,
                None => A::NoEngine,
            });
        };
        if self.engines.phase(fg) != Some(Phase::Ready) {
            return Some(A::Starting);
        }
        if self.category_mismatch(Some(fg)) || !self.engines.can_analyse(fg) {
            return Some(A::Unsuitable);
        }
        if !self.rules_permit_analysis() {
            let pending = matches!(&self.session_rules, SessionRules::Valid { rules, .. }
                if self.engines.rules_outcome(fg, rules, self.rules_revision) == RulesOutcome::Pending);
            return Some(if pending { A::Starting } else { A::Rules });
        }
        let limit = if s.trying() { self.trial_limit() } else { None };
        if matches!(limit, Some(Limit::NoMoves)) {
            return Some(A::NoMoves);
        }
        if self.region_required() && self.engines.region_capability(fg) != RegionCapability::Supported {
            return Some(A::Unrestricted);
        }
        let here = (self.doc.id, self.cursor);
        Some(if self.engines.foreground_rejected(here.0, here.1) {
            A::Rejected
        } else if self.paused || self.side_hold == Some(here) {
            A::Stopped
        } else if self.limit_stop == Some(here) {
            A::Limit
        } else if self.engines.wants_analysis(here.0, here.1) {
            A::Running
        } else {
            A::Busy
        })
    }

    /// Keeps the first [`OFFERED`] moves 试下 can offer at `node` among the engine's, in its
    /// order, each with its continuation as far as that stays among them. All of them are shown,
    /// whatever 最大候选点数 says, and each one's share is its visits of the report's `visits`.
    pub(in crate::workbench) fn project_trial_moves(&self, node: NodeId, shown: &mut NodeAnalysisView) {
        let Some(moves) = self.trial_moves(node) else { return };
        let mut offered: Vec<Point> = Vec::with_capacity(OFFERED);
        shown.candidates.retain_mut(|c| {
            let Some(point) = c.point else { return false };
            if offered.len() == OFFERED || offered.contains(&point) || !moves.offers(point) {
                return false;
            }
            c.order = offered.len() as u32;
            c.kept = true;
            c.allocation_visits = c.visits;
            offered.push(point);
            // A variation belongs to its first move. Never promote a later ply.
            let line = if c.pv.first() == Some(&Some(point)) {
                c.pv.iter().take_while(|p| p.is_some_and(|p| moves.holds(p))).count()
            } else {
                0
            };
            c.pv.truncate(line);
            c.pv_visits.truncate(line);
            c.pv_captures.truncate(line);
            true
        });
    }

    /// The candidate clicked in the panel or on the board, if it is still offered at the position
    /// it was shown for.
    pub(super) fn play_candidate(&mut self, version: &str, point: Point) -> Result<CommandResult, ApiError> {
        let current = self
            .tsumego_session
            .as_ref()
            .is_some_and(|s| s.trying() && !self.picking_target() && version == self.target_version(s));
        if !current || !self.current_analysis().is_some_and(|a| a.candidates.iter().any(|c| c.point == Some(point))) {
            return Ok(CommandResult::Unchanged);
        }
        self.play_offered(point)
    }

    /// Plays an offered move for the side it was offered to: without a colour the record would
    /// follow an older variation at the point, whichever side played it.
    fn play_offered(&mut self, point: Point) -> Result<CommandResult, ApiError> {
        let color = Some(self.doc.record.node(self.cursor).to_play);
        self.edit(EditCommand::Play { point, color })
    }

    /// 落最佳一手: the proven first move, else the first candidate.
    pub(in crate::workbench) fn play_tsumego_best_move(&mut self) -> Result<CommandResult, ApiError> {
        let Some(view) = self.tsumego_session.as_ref().and_then(|s| self.target_view(s)).filter(|v| v.picking.is_none())
        else {
            return Ok(CommandResult::Unchanged);
        };
        if let Some(point) = view.proof.as_ref().and_then(|proof| proof.first) {
            return self.try_tsumego_move(&view, point);
        }
        match self.current_analysis().and_then(|a| a.candidates.first()?.point) {
            Some(point) => self.play_offered(point),
            None => Ok(CommandResult::Unchanged),
        }
    }

    /// A trial's root is a setup node, so the record alone cannot refuse taking back the ko the
    /// record's last move took.
    pub(in crate::workbench) fn forbidden_trial_recapture(&self, point: Point, color: Option<Stone>) -> bool {
        if self.cursor != ROOT {
            return false;
        }
        let trial = self.tsumego_session.as_ref().filter(|s| s.trying() && s.applied.is_none());
        let Some((prior, position)) = trial.and_then(|s| s.target.root_history()) else {
            return false;
        };
        let color = color.unwrap_or(self.doc.record.node(ROOT).to_play);
        !position.size.contains(point)
            || GameRules::Go.try_play(&position, Some(&prior.stones), color, point, self.play_rules()).is_none()
    }
}

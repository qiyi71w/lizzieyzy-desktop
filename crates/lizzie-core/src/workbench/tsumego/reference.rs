//! Foreground KataGo reference is separate from the local proof and never edits the setup.
use super::*;
use crate::api::{NodeAnalysisView, TsumegoTargetStatus, TsumegoTargetView};
use crate::engine::runtime::{Phase, RulesOutcome, Target};

const REFERENCE_ERROR: &str = "product.tsumegoError";
const REFERENCE_OFFLINE: &str = "product.tsumegoOffline";

pub(in crate::workbench) struct Reference {
    version: String,
    instance: InstanceId,
    pub(in crate::workbench) foreground_only: bool,
    // A search started solely for this reference must not write into the browsing cache.
    pub(in crate::workbench) scoped_target: Option<Target>,
    pub(in crate::workbench) analysis: Option<NodeAnalysisView>,
    pub(in crate::workbench) ownership: Option<Vec<f64>>,
}

impl Workbench {
    fn reference_needs_own_target(&self) -> bool {
        self.tsumego_editing() || self.paused || self.side_hold.is_some()
    }

    pub(in crate::workbench) fn active_tsumego_reference(&self) -> Option<&Reference> {
        let s = self.tsumego_session.as_ref()?;
        let reference = s.reference.as_ref()?;
        (s.mode == TsumegoMode::Frame
            && Some(reference.instance) == self.engines.foreground()
            && reference.scoped_target.is_some() == self.reference_needs_own_target()
            && reference.version == self.reference_version(s))
            .then_some(reference)
    }

    pub(in crate::workbench) fn clear_tsumego_reference(&mut self) {
        if let Some(s) = &mut self.tsumego_session {
            s.reference = None;
        }
    }

    pub(in crate::workbench) fn clear_stale_tsumego_reference(&mut self) -> bool {
        if self.tsumego_session.as_ref().is_some_and(|s| s.reference.is_some())
            && self.active_tsumego_reference().is_none()
        {
            self.clear_tsumego_reference();
            return true;
        }
        false
    }

    pub(super) fn tsumego_reference_error(&self) -> bool {
        matches!(self.reference_engine(), Err(REFERENCE_ERROR))
    }

    fn reference_engine(&self) -> Result<InstanceId, &'static str> {
        let Some(fg) = self.engines.foreground() else {
            let key = if self.engines.foreground_failure_reason().is_some() {
                REFERENCE_ERROR
            } else {
                REFERENCE_OFFLINE
            };
            return Err(key);
        };
        if self.engines.phase(fg) != Some(Phase::Ready) || !self.engines.is_katago(fg) || !self.engines.can_analyse(fg) {
            return Err(REFERENCE_OFFLINE);
        }
        let rejected = match self.scoped_reference_target() {
            Some(target) => self.engines.foreground_rejected(target.doc, target.node),
            None => self.engines.foreground_rejected(self.doc.id, self.cursor),
        };
        if !self.reference_rules_usable(fg) || rejected {
            return Err(REFERENCE_ERROR);
        }
        Ok(fg)
    }

    fn reference_rules_usable(&self, fg: InstanceId) -> bool {
        self.rules_overridden() || (!matches!(self.session_rules, SessionRules::Invalid { .. })
            && self.target_rules().is_none_or(|rules| {
                !matches!(self.engines.rules_outcome(fg, rules, self.rules_revision), RulesOutcome::Failed(_))
            }))
    }

    pub(in crate::workbench) fn scoped_reference_target(&self) -> Option<&Target> {
        self.active_tsumego_reference()?.scoped_target.as_ref()
    }

    pub(in crate::workbench) fn reference_rules_confirmed(&self) -> bool {
        self.engines.foreground().is_some_and(|fg| {
            self.reference_rules_usable(fg) && self.target_rules().is_none_or(|rules| {
                self.engines.rules_outcome(fg, rules, self.rules_revision) == RulesOutcome::Confirmed
            })
        })
    }

    pub(in crate::workbench) fn set_scoped_reference_result(&mut self, analysis: Option<NodeAnalysisView>, ownership: Option<Vec<f64>>) {
        if let Some(reference) = self.tsumego_session.as_mut().and_then(|s| s.reference.as_mut()) {
            if analysis.is_none() || ownership.is_some() {
                reference.ownership = ownership;
            }
            reference.analysis = analysis;
        }
    }

    fn reference_target_current(view: &TsumegoTargetView) -> bool {
        view.picking.is_none() && matches!(view.status, TsumegoTargetStatus::Ready | TsumegoTargetStatus::Captured)
    }

    pub(super) fn request_tsumego_reference(&mut self, version: &str) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version).filter(Self::reference_target_current) else {
            return Ok(CommandResult::Unchanged);
        };
        let instance = match self.reference_engine() {
            Ok(instance) => instance,
            Err(key) => return Ok(refused(key)),
        };
        if self.active_tsumego_reference().is_none() {
            let scoped_target = if self.reference_needs_own_target() {
                let mut target = self.analysis_target();
                target.doc = self.next_doc;
                self.next_doc += 1;
                if self.tsumego_editing() && target.record.node(target.node).to_play != view.to_play {
                    let s = self.tsumego_session.as_ref().unwrap();
                    target.record = Arc::new(s.problem.record_for_turn(target.komi, view.to_play));
                }
                Some(target)
            } else {
                None
            };
            let version = self.reference_version(self.tsumego_session.as_ref().unwrap());
            self.tsumego_session.as_mut().unwrap().reference = Some(Reference {
                version,
                instance,
                foreground_only: self.limit_stop.is_some(),
                scoped_target,
                analysis: None,
                ownership: None,
            });
        }
        self.limit_stop = None;
        self.engines.stop_raw_net();
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    pub(super) fn try_tsumego_reference(&mut self, version: &str, engine: &str, point: Point) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_target(version).filter(Self::reference_target_current) else {
            return Ok(CommandResult::Unchanged);
        };
        let instance = match self.reference_engine() {
            Ok(instance) => instance,
            Err(key) => return Ok(refused(key)),
        };
        if self.engines.display_name(instance).as_deref() != Some(engine) {
            return Ok(CommandResult::Unchanged);
        }
        if !self.current_analysis().is_some_and(|a| {
            a.engine == engine && a.to_play == view.to_play && a.candidates.iter().any(|c| c.point == Some(point))
        }) {
            return Ok(refused("product.tsumegoWaiting"));
        }
        self.try_tsumego_move(&view, point)
    }

    pub(in crate::workbench) fn play_tsumego_best_move(&mut self) -> Result<CommandResult, ApiError> {
        let view = self.tsumego_session.as_ref().and_then(|s| self.target_view(s)).filter(Self::reference_target_current);
        if let Some(view) = &view {
            if let Some(point) = view.proof.as_ref().and_then(|proof| proof.first) {
                return self.try_tsumego_move(view, point);
            }
        }
        let Some(point) = self.current_analysis().and_then(|a| a.candidates.into_iter().min_by_key(|c| c.order)?.point) else {
            return Ok(CommandResult::Unchanged);
        };
        if self.has_applied_frame() {
            // The current framed board, not the applicability of its proof, governs ordinary play.
            return self.edit(EditCommand::Play { point, color: None });
        }
        match view {
            Some(view) if self.reference_engine().is_ok() => self.try_tsumego_move(&view, point),
            _ => Ok(CommandResult::Unchanged),
        }
    }

    pub(super) fn project_original_moves(&self, s: &TsumegoSession, node: NodeId, shown: &mut NodeAnalysisView) {
        let (from, to) = target::range(s);
        let record = &self.doc.record;
        let position = record.position(node);
        let before = if node == ROOT {
            s.target.before_root_move()
        } else {
            record.parent(node).map(|parent| record.position(parent))
        };
        let before = before.as_ref().map(|p| p.stones.as_slice());
        let rules = self.play_rules();
        let mut rank = 0;
        shown.candidates.retain_mut(|candidate| {
            let Some(point) = candidate.point else { return false };
            if !(from.x..=to.x).contains(&point.x) || !(from.y..=to.y).contains(&point.y)
                || record.rules().try_play(&position, before, shown.to_play, point, rules).is_none()
            {
                return false;
            }
            super::rank_local_move(candidate, point, &mut rank);
            true
        });
    }
}

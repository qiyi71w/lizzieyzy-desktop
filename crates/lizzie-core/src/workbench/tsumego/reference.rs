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
    // The editing board stays untouched, including its recorded turn. A distinct engine
    // target carries the effective turn and prevents late replies crossing editing requests.
    pub(in crate::workbench) editing_target: Option<Target>,
    pub(in crate::workbench) analysis: Option<NodeAnalysisView>,
}

impl Workbench {
    pub(in crate::workbench) fn active_tsumego_reference(&self) -> Option<&Reference> {
        let s = self.tsumego_session.as_ref()?;
        let reference = s.reference.as_ref()?;
        (s.mode == TsumegoMode::Frame
            && Some(reference.instance) == self.engines.foreground()
            && reference.version == self.target_version(s))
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
        let rejected = match self.editing_reference_target() {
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

    pub(in crate::workbench) fn editing_reference_target(&self) -> Option<&Target> {
        self.active_tsumego_reference()?.editing_target.as_ref()
    }

    pub(in crate::workbench) fn reference_rules_confirmed(&self) -> bool {
        self.engines.foreground().is_some_and(|fg| {
            self.reference_rules_usable(fg) && self.target_rules().is_none_or(|rules| {
                self.engines.rules_outcome(fg, rules, self.rules_revision) == RulesOutcome::Confirmed
            })
        })
    }

    pub(in crate::workbench) fn set_editing_reference_result(&mut self, analysis: NodeAnalysisView) {
        if let Some(reference) = self.tsumego_session.as_mut().and_then(|s| s.reference.as_mut()) {
            reference.analysis = Some(analysis);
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
            let editing_target = if self.tsumego_editing() {
                let mut target = self.analysis_target();
                target.doc = self.next_doc;
                self.next_doc += 1;
                let s = self.tsumego_session.as_ref().unwrap();
                if target.record.node(target.node).to_play != view.to_play {
                    target.record = Arc::new(s.problem.record_for_turn(target.komi, view.to_play));
                }
                Some(target)
            } else {
                None
            };
            self.tsumego_session.as_mut().unwrap().reference = Some(Reference {
                version: view.version,
                instance,
                foreground_only: self.limit_stop.is_some(),
                editing_target,
                analysis: None,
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
        let Some(view) = self.tsumego_session.as_ref().and_then(|s| self.target_view(s)).filter(Self::reference_target_current) else {
            return Ok(CommandResult::Unchanged);
        };
        let point = view.proof.as_ref().and_then(|proof| proof.first).or_else(|| {
            self.reference_engine().ok()?;
            self.current_analysis()?.candidates.iter().min_by_key(|c| c.order)?.point
        });
        match point {
            Some(point) => self.try_tsumego_move(&view, point),
            None => Ok(CommandResult::Unchanged),
        }
    }

    pub(super) fn project_original_moves(&self, s: &TsumegoSession, node: NodeId, shown: &mut NodeAnalysisView) {
        let (from, to) = target::range(s);
        let record = &self.doc.record;
        let position = record.position(node);
        let before = record.parent(node).map(|parent| record.position(parent).stones);
        let rules = self.play_rules();
        let mut rank = 0;
        shown.candidates.retain_mut(|candidate| {
            let Some(point) = candidate.point else { return false };
            if !(from.x..=to.x).contains(&point.x) || !(from.y..=to.y).contains(&point.y)
                || record.rules().try_play(&position, before.as_deref(), shown.to_play, point, rules).is_none()
            {
                return false;
            }
            super::rank_local_move(candidate, point, &mut rank);
            true
        });
    }
}

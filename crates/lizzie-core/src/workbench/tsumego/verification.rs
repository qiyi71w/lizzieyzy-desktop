//! One executing search and at most one replacement. Only the workbench can admit a reply.
use super::*;
use crate::api::{TsumegoProofStatus as Status, TsumegoProofView, TsumegoTargetStatus};
use crate::tsumego::solver::{self, Ko, Problem, Proof, Reason};
use std::sync::atomic::{AtomicBool, Ordering};

const LIMIT: u32 = 10_000;

#[derive(Default)]
pub(in crate::workbench) struct Verification {
    serial: u64,
    running: Option<u64>,
    current: Option<Request>,
    table: Arc<solver::ProofTable>,
}

struct Request {
    version: String,
    view: TsumegoProofView,
    cancelled: Arc<AtomicBool>,
    pending: Option<Problem>,
    proof: Option<Proof>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Verification {
    pub(super) fn view(&self, version: &str) -> Option<TsumegoProofView> {
        self.current
            .as_ref()
            .filter(|r| r.version == version)
            .map(|r| r.view.clone())
    }
}

pub struct ProofJob {
    id: u64,
    problem: Problem,
    table: Arc<solver::ProofTable>,
    cancelled: Arc<AtomicBool>,
}

pub struct ProofReply {
    id: u64,
    used: u32,
    outcome: Option<Result<Proof, Reason>>,
}

impl ProofJob {
    pub fn failure(&self) -> ProofReply {
        ProofReply {
            id: self.id,
            used: 0,
            outcome: None,
        }
    }

    pub fn run(self, mut progress: impl FnMut(u64, u32)) -> ProofReply {
        let mut used = 0;
        let outcome = self.table.solve(&self.problem, LIMIT, 16, |nodes| {
            used = nodes;
            if self.cancelled.load(Ordering::Relaxed) {
                return false;
            }
            progress(self.id, nodes);
            true
        });
        ProofReply {
            id: self.id,
            used,
            outcome: Some(outcome),
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn reconcile_proof(&mut self) {
        if let Some(request) = &self.proof.current {
            if !self
                .tsumego_session
                .as_ref()
                .is_some_and(|s| s.mode == TsumegoMode::Frame && request.version == self.target_version(s))
            {
                self.proof.current = None;
            }
        }
    }

    fn proof_ko(&self) -> Option<Ko> {
        if self.play_rules().allow_suicide || self.rules_overridden() {
            return None;
        }
        match &self.session_rules {
            SessionRules::Unspecified => Some(Ko::Simple),
            SessionRules::Valid { rules, .. } if rules.field("suicide").and_then(|s| s.as_bool()) == Some(false) => {
                match rules.field("ko").and_then(|k| k.as_str()) {
                    Some("SIMPLE") => Some(Ko::Simple),
                    Some("POSITIONAL") => Some(Ko::Positional),
                    Some("SITUATIONAL") => Some(Ko::Situational),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(super) fn start_proof(&mut self, version: &str, task: &str) -> Result<CommandResult, ApiError> {
        self.reconcile_proof();
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if view.status != TsumegoTargetStatus::Ready
            || view.color.is_none()
            || view.picking.is_some()
            || view.proof.as_ref().is_some_and(|v| v.status == Status::Running)
            || view.proof.as_ref().map_or("", |v| v.task.as_str()) != task
        {
            return Ok(CommandResult::Unchanged);
        }
        let ko = self.proof_ko();
        let pending = ko.and_then(|ko| self.proof_problem(&view, ko));
        let status = if ko.is_none() {
            Status::Rules
        } else if pending.is_none() {
            Status::History
        } else {
            Status::Running
        };
        self.proof.serial += 1;
        self.proof.current = Some(Request {
            version: view.version,
            view: TsumegoProofView {
                branch: None,
                task: self.proof.serial.to_string(),
                used: 0,
                limit: LIMIT,
                status,
                first: None,
                snapback: false,
                threat_first: false,
            },
            pending,
            cancelled: Arc::default(),
            proof: None,
        });
        Ok(CommandResult::Done)
    }

    pub(super) fn stop_proof(&mut self, version: &str, task: &str) -> Result<CommandResult, ApiError> {
        self.reconcile_proof();
        let Some(r) = &mut self.proof.current else {
            return Ok(CommandResult::Unchanged);
        };
        if r.version != version || r.view.task != task || r.view.status != Status::Running {
            return Ok(CommandResult::Unchanged);
        }
        r.cancelled.store(true, Ordering::Relaxed);
        r.pending = None;
        r.view.status = Status::Stopped;
        Ok(CommandResult::Done)
    }

    pub fn take_proof_job(&mut self) -> Option<ProofJob> {
        self.reconcile_proof();
        if self.proof.running.is_some() {
            return None;
        }
        let r = self.proof.current.as_mut()?;
        let problem = r.pending.take()?;
        let id = self.proof.serial;
        self.proof.running = Some(id);
        Some(ProofJob {
            id,
            problem,
            table: Arc::clone(&self.proof.table),
            cancelled: r.cancelled.clone(),
        })
    }

    fn active_proof(&mut self, id: u64) -> Option<&mut Request> {
        self.reconcile_proof();
        self.proof
            .current
            .as_mut()
            .filter(|r| self.proof.serial == id && r.view.status == Status::Running)
    }

    pub fn proof_progress(&mut self, id: u64, used: u32) -> bool {
        if self.proof.running != Some(id) {
            return false;
        }
        let Some(r) = self.active_proof(id) else { return false };
        if used <= r.view.used || used > LIMIT {
            return false;
        }
        r.view.used = used;
        true
    }

    fn trial_matches(&self, point: Point) -> bool {
        if !self.has_applied_frame() {
            return true;
        }
        let Some(s) = self.tsumego_session.as_ref() else {
            return false;
        };
        let Some(view) = self.target_view(s) else { return false };
        let Some((pure_position, ..)) = self.replay_target(s, &view) else {
            return false;
        };
        let record = &self.doc.record;
        let before = record.parent(self.cursor).map(|n| record.position(n).stones);
        let play = |pos: &crate::record::Position, prior| {
            record
                .rules()
                .try_play(pos, prior, view.to_play, point, self.play_rules())
        };
        let Some(framed) = play(&record.position(self.cursor), before.as_deref()) else {
            return false;
        };
        let Some(pure) = play(&pure_position, None) else {
            return false;
        };
        pure.black_captures == framed.black_captures && pure.white_captures == framed.white_captures
    }

    pub fn finish_proof(&mut self, reply: ProofReply) {
        if self.proof.running != Some(reply.id) {
            return;
        }
        self.proof.running = None;
        if self.active_proof(reply.id).is_none() {
            return;
        }
        let first = reply
            .outcome
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(Proof::first)
            .filter(|&p| self.trial_matches(p));
        let Some(r) = self.active_proof(reply.id) else { return };
        r.view.used = reply.used.max(r.view.used);
        r.view.status = match reply.outcome {
            None => Status::Failed,
            Some(Err(reason)) => match reason {
                Reason::Nodes => Status::Nodes,
                Reason::Depth => Status::Depth,
                Reason::History => Status::History,
                Reason::Boundary => Status::Boundary,
                Reason::Stopped => Status::Stopped,
                Reason::Unsettled => Status::Unsettled,
            },
            Some(Ok(proof)) => {
                r.view.first = first;
                r.view.snapback = proof.snapback();
                r.view.threat_first = proof.threat_first();
                let status = if proof.seki() {
                    Status::Seki
                } else if proof.alive() {
                    Status::Alive
                } else {
                    Status::Dead
                };
                r.proof = Some(proof);
                status
            }
        };
    }

    pub(super) fn browse_proof(
        &mut self,
        version: &str,
        task: &str,
        path: Option<Vec<u16>>,
    ) -> Result<CommandResult, ApiError> {
        use crate::api::ProofStep;
        self.reconcile_proof();
        let Some(target) = self.current_target(version).filter(|t| t.picking.is_none()) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(request) = self
            .proof
            .current
            .as_ref()
            .filter(|r| r.view.task == task && r.version == version)
        else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(proof) = &request.proof else {
            return Ok(CommandResult::Unchanged);
        };
        let branch = if let Some(path) = path {
            let Some(mut branch) = proof.branch(path) else {
                return Ok(CommandResult::Unchanged);
            };
            // Only the first edge starts at the actual board, even deep in a preview.
            if let Some(ProofStep::Play { color, point }) = branch.trail.first() {
                if *color == target.to_play && self.trial_matches(*point) {
                    branch.trial = Some(*point);
                }
            }
            Some(branch)
        } else {
            None
        };
        self.proof.current.as_mut().unwrap().view.branch = branch;
        Ok(CommandResult::Done)
    }

    pub(super) fn try_proof(
        &mut self,
        version: &str,
        task: &str,
        path: Option<Vec<u16>>,
    ) -> Result<CommandResult, ApiError> {
        self.reconcile_proof();
        let Some(r) = self
            .proof
            .current
            .as_ref()
            .filter(|r| r.version == version && r.view.task == task)
        else {
            return Ok(CommandResult::Unchanged);
        };
        let trial = match path {
            None if r.view.branch.is_none() => r.view.first,
            Some(path) => r.view.branch.as_ref().filter(|b| b.path == path).and_then(|b| b.trial),
            _ => None,
        };
        let Some(point) = trial.filter(|&p| self.trial_matches(p)) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if view.picking.is_some() {
            return Ok(CommandResult::Unchanged);
        }
        if self.tsumego_editing() {
            // Start an ordinary variation on the pure board. Do not construct a wall,
            // change analysis settings or promote this move into the setup.
            let s = self.tsumego_session.as_mut().unwrap();
            let komi = s.origin.komi;
            let record = s.problem.record_for_turn(komi, view.to_play);
            s.phase = TsumegoPhase::Analyzing;
            self.install_session_document(record, komi, false);
        }
        // Ordinary alternating play may follow a main variation by point alone.
        let result = self.edit(EditCommand::Play {
            point,
            color: Some(view.to_play),
        })?;
        self.reconcile_proof();
        Ok(result)
    }
}

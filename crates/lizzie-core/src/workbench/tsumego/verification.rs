//! One executing search and at most one replacement. Only the workbench can admit a reply.
use super::*;
use crate::api::{TsumegoProofStatus as Status, TsumegoProofView, TsumegoTargetStatus};
use crate::tsumego::solver::{self, Ko, Problem, Proof, Reason};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// Document revision and cursor identify replies, not the problem: navigating a
// trial changes both. The solver checks each position and its entire history.
#[derive(PartialEq)]
struct Scope {
    session: u64,
    problem: u64,
    selection: u64,
    rules: u64,
    frame: TsumegoFrameSettings,
}

#[derive(Default)]
struct Control {
    cancelled: AtomicBool,
    used: AtomicU32,
}

#[derive(Default)]
pub(in crate::workbench) struct Verification {
    serial: u64,
    running: Option<u64>,
    /// The search's reply, come while the session was aside ([`Workbench::settle_waiting_proof`]).
    waiting: Option<ProofReply>,
    current: Option<Request>,
    table: Arc<solver::ProofTable>,
    checkpoint: Option<(Scope, Arc<solver::Resume>)>,
}

struct Request {
    version: String,
    view: TsumegoProofView,
    control: Arc<Control>,
    depth: u8,
    pending: Option<Problem>,
    proof: Option<Proof>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.control.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Verification {
    pub(super) fn view(&self, version: &str) -> Option<TsumegoProofView> {
        self.current
            .as_ref()
            .filter(|r| r.version == version)
            .map(|r| r.view.clone())
    }

    /// Stops the running verification, to be gone on with later.
    pub(super) fn pause(&mut self) {
        let Some(r) = self.current.as_mut().filter(|r| r.view.status == Status::Running) else {
            return;
        };
        r.control.cancelled.store(true, Ordering::Relaxed);
        r.view.used = r.view.used.max(r.control.used.load(Ordering::Relaxed));
        r.pending = None;
        r.view.status = Status::Stopped;
    }
}

pub struct ProofJob {
    id: u64,
    problem: Problem,
    table: Arc<solver::ProofTable>,
    resume: Arc<solver::Resume>,
    limit: u32,
    depth: u8,
    control: Arc<Control>,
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
            used: self.control.used.load(Ordering::Relaxed),
            outcome: None,
        }
    }

    pub fn run(self, mut progress: impl FnMut(u64, u32)) -> ProofReply {
        let outcome = self.table.resume(&self.resume, &self.problem, self.limit, self.depth, |nodes| {
            if self.control.cancelled.load(Ordering::Relaxed) {
                return false;
            }
            self.control.used.store(nodes, Ordering::Relaxed);
            progress(self.id, nodes);
            true
        });
        ProofReply {
            id: self.id,
            used: self.control.used.load(Ordering::Relaxed),
            outcome: Some(outcome),
        }
    }
}

impl Workbench {
    fn proof_scope(&self) -> Option<Scope> {
        let s = self.tsumego_session.as_ref()?;
        (s.mode == TsumegoMode::Frame && !self.rules_overridden()).then_some(Scope {
            session: s.id,
            problem: s.problem.revision,
            selection: s.target.generation,
            rules: self.rules_revision,
            frame: s.frame,
        })
    }

    pub(in crate::workbench) fn reconcile_proof(&mut self) {
        // The session the results belong to may come back as it was.
        if self.tsumego_aside.is_some() {
            return;
        }
        if let Some((scope, _)) = &self.proof.checkpoint {
            if self.proof_scope().as_ref() != Some(scope) {
                self.proof.checkpoint = None;
            }
        }
        if let Some(request) = &self.proof.current {
            if !self
                .tsumego_session
                .as_ref()
                .is_some_and(|s| s.trying() && request.version == self.target_version(s))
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

    pub(super) fn start_proof(&mut self, version: &str, task: &str, limit: u32) -> Result<CommandResult, ApiError> {
        self.reconcile_proof();
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if view.status != TsumegoTargetStatus::Ready
            || view.color.is_none()
            || view.proof.as_ref().is_some_and(|v| v.status == Status::Running)
            || view.proof.as_ref().map_or("", |v| v.task.as_str()) != task
        {
            return Ok(CommandResult::Unchanged);
        }
        let depth = match limit {
            10_000 => 16,
            100_000 => 24,
            1_000_000 => 32,
            _ => return Err(ApiError::new(ErrorKind::InvalidArgument, "unsupported proof node limit")),
        };
        let ko = self.proof_ko();
        let pending = ko.and_then(|ko| self.proof_problem(&view, ko));
        let status = if ko.is_none() {
            Status::Rules
        } else if pending.is_none() {
            Status::History
        } else {
            Status::Running
        };
        // Starting ends 选棋块, which would hold back the proved move.
        self.tsumego_session.as_mut().unwrap().target.stop_picking();
        self.proof.serial += 1;
        self.proof.current = Some(Request {
            version: view.version,
            view: TsumegoProofView {
                branch: None,
                task: self.proof.serial.to_string(),
                used: 0,
                limit,
                status,
                first: None,
                snapback: false,
                threat_first: false,
            },
            pending,
            control: Arc::default(),
            depth,
            proof: None,
        });
        Ok(CommandResult::Done)
    }

    pub(super) fn stop_proof(&mut self, version: &str, task: &str) -> Result<CommandResult, ApiError> {
        self.reconcile_proof();
        let Some(r) = &self.proof.current else {
            return Ok(CommandResult::Unchanged);
        };
        if r.version != version || r.view.task != task || r.view.status != Status::Running {
            return Ok(CommandResult::Unchanged);
        }
        self.proof.pause();
        Ok(CommandResult::Done)
    }

    pub fn take_proof_job(&mut self) -> Option<ProofJob> {
        self.reconcile_proof();
        if self.proof.running.is_some() {
            return None;
        }
        let scope = self.proof_scope()?;
        let r = self.proof.current.as_mut()?;
        let problem = r.pending.take()?;
        let id = self.proof.serial;
        self.proof.running = Some(id);
        Some(ProofJob {
            id,
            problem,
            table: Arc::clone(&self.proof.table),
            resume: Arc::clone(&self.proof.checkpoint.get_or_insert_with(|| (scope, Arc::default())).1),
            control: r.control.clone(),
            limit: r.view.limit,
            depth: r.depth,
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
        if used <= r.view.used || used > r.view.limit {
            return false;
        }
        r.view.used = used;
        true
    }

    pub(super) fn trial_matches(&self, view: &crate::api::TsumegoTargetView, point: Point) -> bool {
        let Some(s) = self.tsumego_session.as_ref() else {
            return false;
        };
        let Some(super::target::Replay { position: pure_position, .. }) = self.replay_target(s, view) else {
            return false;
        };
        let record = &self.doc.record;
        let original_before = (self.cursor == ROOT).then(|| s.target.before_root_move()).flatten();
        let original_before = original_before.as_ref().map(|p| p.stones.as_slice());
        let frame = self.has_applied_frame();
        let before = record.parent(self.cursor).map(|n| record.position(n).stones);
        let before = before.as_deref().or(original_before.filter(|_| !frame));
        let play = |pos: &crate::record::Position, prior| {
            record
                .rules()
                .try_play(pos, prior, view.to_play, point, self.play_rules())
        };
        let Some(framed) = play(&record.position(self.cursor), before) else {
            return false;
        };
        if !frame {
            return true;
        }
        let Some(pure) = play(&pure_position, original_before) else {
            return false;
        };
        pure.black_captures == framed.black_captures && pure.white_captures == framed.white_captures
    }

    /// The session came back, or is gone: a reply that waited for it is taken, or dropped.
    pub(super) fn settle_waiting_proof(&mut self) {
        if let Some(reply) = self.proof.waiting.take() {
            self.finish_proof(reply);
        }
    }

    pub fn finish_proof(&mut self, reply: ProofReply) {
        if self.proof.running != Some(reply.id) {
            return;
        }
        // The problem it is about may come back.
        if self.tsumego_aside.is_some() {
            self.proof.waiting = Some(reply);
            return;
        }
        self.proof.running = None;
        if self.active_proof(reply.id).is_none() {
            return;
        }
        let first = reply.outcome.as_ref().and_then(|r| r.as_ref().ok()).and_then(Proof::first);
        let first = first.filter(|&p| {
            self.tsumego_session.as_ref().and_then(|s| self.target_view(s))
                .is_some_and(|view| self.trial_matches(&view, p))
        });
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
        let Some(target) = self.current_target(version).filter(|t| !t.picking) else {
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
                if *color == target.to_play && self.trial_matches(&target, *point) {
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
        let Some(point) = trial else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(view) = self.current_target(version) else {
            return Ok(CommandResult::Unchanged);
        };
        self.try_tsumego_move(&view, point)
    }

    pub(super) fn try_tsumego_move(
        &mut self,
        view: &crate::api::TsumegoTargetView,
        point: Point,
    ) -> Result<CommandResult, ApiError> {
        if view.picking || !self.trial_matches(view, point) {
            return Ok(CommandResult::Unchanged);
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

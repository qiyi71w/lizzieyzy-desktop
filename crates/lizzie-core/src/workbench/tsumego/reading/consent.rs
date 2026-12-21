//! Import consent belongs to a connection, not an engine profile. The local preference
//! survives restart; neither the remote grant nor the provenance of a problem does.
use super::*;
use crate::api::ImportReadingView;
use std::time::Duration;

const QUIET: Duration = Duration::from_millis(300);
const LIMIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) struct Imports {
    revision: u64,
    grant: Option<u64>,
    closed: bool,
    problem: Option<Imported>,
    pending: Option<(Instant, String)>,
}

struct Imported {
    session: u64,
    epoch: u64,
    remote: bool,
    paused: bool,
    changed: bool,
}

impl Workbench {
    /// Run under the dispatch lock before the main window starts destroying child windows.
    pub fn close_import_reading(&mut self) {
        self.reading.imports.closed = true;
        self.reading.imports.grant = None;
        self.cancel_import();
    }

    pub(in crate::workbench) fn invalidate_cloud_import(&mut self) {
        let cloud = self
            .engines
            .foreground()
            .and_then(|id| self.engines.profile_of(id))
            .and_then(|profile| profile.cloud.as_ref());
        if cloud.is_some_and(|launch| launch.provider == crate::engine::cloud::CloudProvider::Zhizi) {
            self.reading.imports.grant = None;
            self.cancel_import();
        }
    }

    fn destination(&self) -> Option<String> {
        self.engines.import_route(self.engines.foreground()?)
    }

    fn auto_deadline(&self) -> Option<Instant> {
        self.reading.current.as_ref().filter(|r| r.lease.is_some())?.deadline
    }

    pub(in crate::workbench) fn import_reading_view(&self) -> ImportReadingView {
        let state = &self.reading.imports;
        let epoch = self.engines.import_epoch();
        let destination = self.destination();
        let local = self.config.tsumego.local_import_reading;
        let remote = state.grant == Some(epoch) && destination.as_ref().is_some_and(|d| !d.is_empty());
        let automatic = !state.closed
            && destination
                .as_ref()
                .is_some_and(|d| if d.is_empty() { local } else { remote })
            && self.engines.foreground().is_some_and(|id| {
                self.engines.reading_capable(id)
                    && !self.engines.reading_unsupported(id)
                    && self.reading_ko(id).is_some()
                    && self.engines.unrestored(id).is_none()
            })
            && self.borrow_availability().is_ok()
            && self.reading.releasing.is_none();
        let version = format!(
            "{}:{}:{}:{}:{}:{}:{:?}:{:?}:{}:{}",
            self.doc.id,
            self.doc.revision,
            self.cursor,
            self.reading.generation,
            state.revision,
            epoch,
            self.tsumego_problem_revision(),
            self.engines.foreground(),
            self.rules_revision,
            automatic
        );
        ImportReadingView {
            version,
            local,
            remote,
            destination,
            automatic,
            can_skip: state.problem.as_ref().is_some_and(|p| p.remote) && self.auto_deadline().is_some(),
            changed: state.problem.as_ref().is_some_and(|p| p.changed),
        }
    }

    pub(in crate::workbench::tsumego) fn set_import_reading(
        &mut self,
        version: &str,
        remote: bool,
        enabled: bool,
    ) -> Result<CommandResult, ApiError> {
        let view = self.import_reading_view();
        if self.reading.imports.closed || !self.tsumego_active() || version != view.version {
            return Ok(CommandResult::Unchanged);
        }
        if remote {
            if view.remote == enabled || !view.destination.is_some_and(|d| !d.is_empty()) {
                return Ok(CommandResult::Unchanged);
            }
            self.reading.imports.grant = enabled.then(|| self.engines.import_epoch());
        } else if view.local == enabled {
            return Ok(CommandResult::Unchanged);
        }
        if !remote {
            self.commit_config(|config| config.tsumego.local_import_reading = enabled)?;
        }
        self.reading.imports.revision += 1;
        if !enabled
            && self
                .reading
                .imports
                .problem
                .as_ref()
                .is_some_and(|p| p.remote == remote)
        {
            self.cancel_import();
        }

        Ok(CommandResult::Done)
    }

    pub(in crate::workbench::tsumego) fn skip_import_reading(
        &mut self,
        version: &str,
    ) -> Result<CommandResult, ApiError> {
        let view = self.import_reading_view();
        if version != view.version || !view.can_skip {
            return Ok(CommandResult::Unchanged);
        }
        self.cancel_import();
        Ok(CommandResult::Done)
    }

    pub(in crate::workbench::tsumego) fn cancel_import(&mut self) {
        self.reading.imports.problem = None;
        self.reading.imports.pending = None;
        self.reading.imports.revision += 1;
        if self.auto_deadline().is_some() {
            self.finish_reading(Status::Stopped);
            self.reading.current = None;
        }
    }

    pub(in crate::workbench::tsumego) fn import_problem(
        &mut self,
        version: &str,
        problem: CapturedProblem,
        discard: Option<TsumegoProblemTag>,
        skip: bool,
    ) -> Result<CommandResult, ApiError> {
        let view = self.import_reading_view();
        if self.reading.imports.closed || version != view.version {
            return Ok(CommandResult::Unchanged);
        }
        let now = Instant::now();
        let result = self.tsumego_enter_captured(problem, discard)?;
        if matches!(result, CommandResult::Done) {
            self.cancel_import();
            self.reconcile_reading();
            if view.automatic && !skip && self.nonempty_input() {
                self.reading.imports.problem = Some(Imported {
                    session: self.tsumego_session.as_ref().unwrap().id,
                    epoch: self.engines.import_epoch(),
                    remote: view.remote,
                    paused: false,
                    changed: false,
                });
                self.start_import(now);
            }
        }
        Ok(result)
    }

    pub(in crate::workbench::tsumego) fn import_input(&self) -> Option<(u64, Stone)> {
        let s = self.tsumego_session.as_ref()?;
        (s.phase == TsumegoPhase::Editing && s.mode == TsumegoMode::Frame)
            .then(|| (s.problem.revision, Self::problem_turn(s)))
    }

    fn nonempty_input(&self) -> bool {
        self.tsumego_session
            .as_ref()
            .is_some_and(|s| s.problem.stones.iter().any(Option::is_some))
    }

    pub(super) fn import_allowed(&self) -> bool {
        let Some(p) = &self.reading.imports.problem else {
            return false;
        };
        p.epoch == self.engines.import_epoch()
            && self.tsumego_session.as_ref().is_some_and(|s| s.id == p.session)
            && self.destination().is_some_and(|d| {
                if p.remote {
                    !d.is_empty() && self.reading.imports.grant == Some(p.epoch)
                } else {
                    d.is_empty() && self.config.tsumego.local_import_reading
                }
            })
    }

    fn start_import(&mut self, trigger: Instant) {
        if self.import_input().is_none() || !self.import_allowed() || !self.nonempty_input() {
            return;
        }
        if let Some(view) = self.tsumego_session.as_ref().and_then(|s| self.reading_view(s)) {
            let _ = self.start_round(&view.version, true, Some(trigger + LIMIT), false, 1000);
        }
    }

    pub(super) fn pause_import(&mut self) {
        self.reading.imports.pending = None;
        if let Some(p) = &mut self.reading.imports.problem {
            p.paused = true;
        }
    }

    pub(super) fn resume_import(&mut self) {
        self.reading.imports.pending = None;
        if let Some(p) = &mut self.reading.imports.problem {
            p.paused = false;
            p.changed = false;
        }
    }

    pub(in crate::workbench::tsumego) fn correct_import(&mut self, now: Instant) {
        self.reading.imports.pending = None;
        let Some(p) = &mut self.reading.imports.problem else {
            return;
        };
        if p.remote {
            p.changed = true;
        } else if !p.paused && self.nonempty_input() {
            if let Some(key) = self.tsumego_session.as_ref().and_then(|s| self.reading_key(s)) {
                self.reading.imports.pending = Some((now + QUIET, key));
            }
        }
    }

    pub(super) fn reconcile_import(&mut self, now: Instant) {
        if self.import_input().is_none() {
            self.reading.imports.pending = None;
        }
        if self.reading.imports.problem.is_some() && !self.import_allowed() {
            self.cancel_import();
        }
        self.expire_import(now);
    }

    pub(in crate::workbench) fn expire_import(&mut self, now: Instant) -> bool {
        if self.auto_deadline().is_some_and(|end| now >= end) {
            self.finish_reading(Status::Stopped);
            return true;
        }
        false
    }

    pub(in crate::workbench) fn import_timer(&self) -> Option<Instant> {
        self.auto_deadline()
            .or_else(|| self.reading.imports.pending.as_ref().map(|(due, _)| *due))
    }

    pub(in crate::workbench) fn import_tick(&mut self, now: Instant) -> bool {
        if let Some((due, key)) = self.reading.imports.pending.take_if(|(due, _)| now >= *due) {
            if now < due + LIMIT && self.tsumego_session.as_ref().and_then(|s| self.reading_key(s)) == Some(key) {
                self.start_import(due);
            }
            return true;
        }
        self.expire_import(now)
    }
}

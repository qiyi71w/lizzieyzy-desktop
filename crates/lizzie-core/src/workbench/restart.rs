//! Engines that end unexpectedly start again (自动检测引擎是否存活, Java
//! `EngineManager.checkEngineAlive` / `Leelaz.AutomaticRestartAttempt`, and the engine-game
//! participant recovery).
//!
//! A foreground engine whose process or remote command ended after it was ready is started again
//! with the same profile, as the foreground engine. Nothing of the open game is captured for it:
//! the restarted engine follows the seat's wish like any newly seated one, so it is brought to
//! the position, komi, session rules and board size current when it is synced (a position the
//! user moved to meanwhile included), and it analyses only while the user has not paused. Komi
//! and board size stay those of the game; the profile's apply only to a new engine choice. A
//! restarted engine that refuses the position it is brought to, or whose rules override the user
//! declines, is left unrestored (引擎状态未恢复) without a dialog and is not tried again, as Java's
//! failed restore round leaves it not loaded.
//!
//! Java only restarts an engine it may check (`canCheckAlive`): a restart clears that until the
//! new process produced an accepted analysis line or a legal game move, so an engine that keeps
//! crashing is restarted once, not in a loop. The death is detected from the process / connection
//! end the runtime reports rather than by polling.
//!
//! A 智子 session lost after it was established is reconnected whatever that setting says, at
//! most three times in a row, after 1, 2 and 4 seconds; a reconnection that produced an accepted
//! analysis line, the result of a borrowed search or a legal game move starts the count again.
//! The engine is starting while it waits and connects, so ending it (断开智子引擎 included) ends
//! the reconnection. A session lost again after the third reconnection is reported as an engine
//! that failed to start and its seat stays empty. (Java reconnects at once and without a limit.)
//!
//! A participant of an engine match that ends retires the match (unchanged); once the match is
//! retired the participant starts again, unless its entry played itself and its other process
//! still runs, which then takes its seat. Its failures to start are logged without the ordinary
//! diagnostic, and it is not tried again.

use std::collections::HashSet;
use std::time::Duration;

use super::{selection::Selection, Workbench};
use crate::engine::cloud::CloudStartFailure;
use crate::engine::runtime::{EngineFailure, InstanceId, Phase};
use crate::sanitize::sanitize;

/// How long each reconnection in a row of a lost 智子 session waits before it connects. A
/// session lost again after the last one is not reconnected.
const RECONNECT_WAITS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)];

struct Restart {
    profile: String,
    previous: InstanceId,
    reconnections: Option<usize>,
    choice: Selection,
}

#[derive(Default)]
pub(super) struct RestartFlow {
    /// Instances an automatic restart started that have produced neither an accepted analysis
    /// line nor a legal game move yet (Java `canCheckAlive == false`): ending again before that
    /// does not restart them.
    unproven: HashSet<InstanceId>,
    /// A restart admitted after a failure, carried out once its other consequences settle.
    due: Option<Restart>,
    /// The instance the newest reconnection of a lost 智子 session started and how many were
    /// made in a row with it, until it produces an accepted analysis line, the result of a
    /// borrowed search or a legal game move.
    reconnection: Option<(InstanceId, usize)>,
    /// Replacements of match participants until they are ready: a failure to start is logged, not
    /// shown (Java's deferred participant recovery marks the engine not loaded, silently).
    quiet: HashSet<InstanceId>,
    /// The restarted engine in the foreground seat until it holds the position wished for it
    /// (the newest one when the user moved meanwhile).
    restoring: Option<InstanceId>,
}

impl Workbench {
    /// An engine ended unexpectedly. Decides whether it starts again and returns whether the
    /// ordinary failure diagnostic is shown for it; a 智子 session lost once more than is
    /// reconnected becomes the failure to start that is shown.
    pub(super) fn restart_on_failure(&mut self, f: &mut EngineFailure) -> bool {
        let choice = self.take_selection(f.instance);
        let proven = !self.restart.unproven.remove(&f.instance);
        let reconnections = self.restart.reconnection.take_if(|(i, _)| *i == f.instance).map_or(0, |(_, n)| n);
        if self.restart.quiet.remove(&f.instance) && f.during_startup {
            self.log(true, format!("engine restart [{}] failed: {}", f.engine_name, sanitize(&f.message)));
            return false;
        }
        // A deliberately retired cloud session uses Java's transport-recovery path, independent
        // of the ordinary alive-check setting and whether this incarnation has produced yet. Like
        // every automatic restart it leaves an engine a GMA hand reserves or that was left
        // unrestored alone (`restartRemoteEngineInBackground` → `beginAutomaticRestartAttempt`).
        if f.cloud_recovery {
            let admitted = f.foreground && !f.reserved && !self.setup_mode() && !self.match_active();
            if admitted && reconnections == RECONNECT_WAITS.len() {
                // Reported like a service that cannot be reached at all: the engine did not start.
                f.during_startup = true;
                f.message = CloudStartFailure::Disconnected.to_string();
                f.cloud = Some(CloudStartFailure::Disconnected);
                if let Some(profile) = self.engines.foreground_failure().cloned() {
                    self.engines.foreground_launch_failed(&profile, f);
                }
                self.log(true, format!("engine restart [{}]: the session was lost after {reconnections} reconnections in a row", f.engine_name));
                return true;
            }
            if admitted {
                self.restart.due = Some(Restart {
                    profile: f.profile_id.clone(), previous: f.instance, reconnections: Some(reconnections), choice,
                });
            }
            self.log_engine_failure(f);
            return false;
        }
        // `checkEngineAlive`: the foreground engine only, once it was ready, not while a holder
        // owned its state, while 起始局面设置模式 is on, or during an engine match (whose
        // participants are restarted after it).
        let admitted = self.config.engine.analysis.auto_check_engine_alive
            && f.foreground
            && !f.during_startup
            && !f.held
            && proven
            && !self.setup_mode()
            && !self.match_active()
            && !self.contribution_session_exists();
        if admitted {
            self.restart.due = Some(Restart { profile: f.profile_id.clone(), previous: f.instance, reconnections: None, choice });
        }
        true
    }

    /// Carries out a restart admitted while handling the events of the engine's end.
    pub(super) fn restart_due(&mut self) {
        if let Some(restart) = self.restart.due.take() {
            self.restart_foreground(&restart.profile, restart.reconnections, Some((restart.previous, restart.choice)));
        }
    }

    /// 重启已失败的前台引擎: starts the engine of `profile_id` again as the foreground engine, synced
    /// to the current position, komi, session rules and board size, analysing unless paused. The
    /// seat must be empty; a launch failure is reported like any engine start. Returns whether an
    /// engine took the seat.
    pub(super) fn restart_failed_foreground(&mut self, profile_id: &str) -> bool {
        self.restart_foreground(profile_id, None, None)
    }

    /// [`Self::restart_failed_foreground`]; with `reconnections` it is the next reconnection of a
    /// lost 智子 session after that many in a row, which waits its turn's time before it connects.
    fn restart_foreground(
        &mut self, profile_id: &str, reconnections: Option<usize>, continuation: Option<(InstanceId, Selection)>,
    ) -> bool {
        if self.engines.foreground().is_some() || self.setup_mode() {
            return false;
        }
        let Some(profile) = self.config.engine.engines.iter().find(|p| p.id == profile_id).cloned() else {
            return false;
        };
        let wait = reconnections.map_or(Duration::ZERO, |n| RECONNECT_WAITS[n]);
        let instance = match self.engines.start_after(&profile, self.bootstrap(&profile), wait) {
            Ok(i) => i,
            Err(f) => {
                self.engines.foreground_launch_failed(&profile, &f);
                self.engine_failed(*f);
                return false;
            }
        };
        self.log(false, format!("engine restart [{}] {}", profile.name, sanitize(&profile.command)));
        self.restart.unproven.insert(instance);
        if let Some(n) = reconnections {
            self.restart.reconnection = Some((instance, n + 1));
        }
        self.restart.restoring = Some(instance);
        let keep = self.config.engine.analysis.fast_engine_change;
        // A disconnect can precede the first Ready. Only unfinished work for the
        // original empty record follows the replacement; later restores keep the game.
        let choice = if let Some((previous, choice)) = continuation {
            if let Some((owner, _, _)) = self.follow_engine.as_mut()
                .filter(|(id, doc, _)| *id == previous && *doc == self.doc.id)
            {
                *owner = instance;
                if let Some((owner, _)) = self.start_komi.as_mut().filter(|(id, _)| *id == previous) {
                    *owner = instance;
                }
            }
            choice
        } else {
            Selection::TEMPORARY
        };
        self.install_foreground(instance, keep, choice);
        self.sync_engine();
        self.drain_engine_events();
        true
    }

    /// A match participant that ended during the match starts again after it; the one that held
    /// the foreground seat takes it back when nothing else did meanwhile. Not tried again. When
    /// its entry still runs (it played itself), that process takes the seat instead.
    pub(super) fn restart_participant(&mut self, profile_id: &str, foreground: bool) {
        let seat = foreground && self.engines.foreground().is_none();
        let running = self.engines.instance_of(profile_id);
        if running.is_some() && !seat {
            return;
        }
        let Some(profile) = self.config.engine.engines.iter().find(|p| p.id == profile_id).cloned() else {
            return;
        };
        let instance = match running {
            Some(instance) => instance,
            None => match self.engines.start(&profile, self.bootstrap(&profile)) {
                Ok(instance) => {
                    self.log(false, format!("engine restart [{}] {}", profile.name, sanitize(&profile.command)));
                    self.restart.quiet.insert(instance);
                    instance
                }
                Err(f) => {
                    if seat {
                        self.engines.foreground_launch_failed(&profile, &f);
                    }
                    self.log(true, format!("engine restart [{}] failed: {}", profile.name, sanitize(&f.message)));
                    return;
                }
            },
        };
        if seat {
            let keep = self.config.engine.analysis.fast_engine_change;
            self.install_foreground(instance, keep, Selection::TEMPORARY);
            self.restart.restoring = Some(instance);
            self.sync_engine();
        }
    }

    /// The instance started up: a participant's replacement reports its failures again.
    pub(super) fn restart_ready(&mut self, instance: InstanceId) {
        self.restart.quiet.remove(&instance);
    }

    /// A restarted engine is still catching up with its position (Java `foregroundRestoreInProgress`).
    pub(super) fn restart_restoring(&self) -> bool {
        self.restart.restoring.is_some()
    }

    /// Whether `instance` is the restarted engine still catching up with its position.
    pub(super) fn restart_restores(&self, instance: InstanceId) -> bool {
        self.restart.restoring == Some(instance)
    }

    /// Settles the restore of a restarted engine: done once it holds the position wished for it
    /// now (catching up with a position the user moved to meanwhile) under rules that permit
    /// analysis; a refusal of that position leaves it unrestored (no dialog, no further attempt),
    /// as does declining the rules override it asks for ([`Self::restart_rules_declined`]).
    /// Returns whether it was left unrestored.
    pub(super) fn restart_settle(&mut self) -> bool {
        let Some(instance) = self.restart.restoring else { return false };
        if self.engines.foreground() != Some(instance)
            || (self.engines.holds_wish(instance) && self.rules_permit_analysis())
        {
            self.restart.restoring = None;
            return false;
        }
        if !self.engines.sync_refused(instance) {
            return false;
        }
        self.restart.restoring = None;
        self.engines.restore_failed(instance);
        self.log(true, "engine restart: the position was refused; the engine is left unrestored".into());
        true
    }

    /// The user declined the rules override the restarted foreground engine asked for: its
    /// restore round fails (同步规则不满足时进入规则覆盖提示路径，拒绝则失败) and it is left
    /// unrestored, without a dialog or a further attempt. Returns whether a restore was settled.
    pub(super) fn restart_rules_declined(&mut self) -> bool {
        let Some(instance) = self.restart.restoring else { return false };
        if self.engines.foreground() != Some(instance) {
            return false;
        }
        self.restart.restoring = None;
        self.engines.restore_failed(instance);
        self.log(true, "engine restart: the rules override was declined; the engine is left unrestored".into());
        true
    }

    /// Whether `instance` is the reconnection of a lost 智子 session still under way: waiting,
    /// connecting, or catching up with its position.
    pub(super) fn reconnecting(&self, instance: InstanceId) -> bool {
        self.restart.reconnection.is_some_and(|(i, _)| i == instance)
            && (self.engines.phase(instance) == Some(Phase::Starting) || self.restart_restores(instance))
    }

    /// The instance produced an accepted analysis line or a legal game move: an automatic restart
    /// is admitted for it again, and a 智子 session lost after it is reconnected as a first loss.
    pub(super) fn restart_proven(&mut self, instance: InstanceId) {
        self.restart.unproven.remove(&instance);
        self.restart.reconnection.take_if(|(i, _)| *i == instance);
    }

    /// A search of the engine lease `lease` borrowed ended with a result: a 智子 session lost
    /// after it is reconnected as a first loss. The admission of an automatic restart is not
    /// touched.
    pub(super) fn restart_lease_produced(&mut self, lease: u64) {
        if let Some(instance) = self.engines.lease_instance(lease) {
            self.restart.reconnection.take_if(|(i, _)| *i == instance);
        }
    }

    /// The record took a game engine's move: the engine board holds it, and the engine proved
    /// itself (`Leelaz.genmove` → `canCheckAlive = true`).
    pub(super) fn engine_move_committed(&mut self, game: u64, request: u64, stamp: u64) {
        if let Some(instance) = self.engines.game_instance(game) {
            self.restart_proven(instance);
        }
        self.engines.game_move_committed(game, request, stamp);
    }
}

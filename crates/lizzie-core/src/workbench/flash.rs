//! 闪电分析 (Java `LizzieFrame.flashAnalyzeGame`, `AnalysisEngine.startRequest` /
//! `startRequestAllBranches`, `WaitForAnalysis`): the user analyses the main trunk (整盘速览), a
//! range of its moves (局部精析) or every branch (全部分支精析) with the 精析设置 analysis engine —
//! a KataGo analysis process, or the borrowed foreground engine when 复用当前前台引擎 is set or a
//! cloud foreground engine serves the default analysis command ([`Workbench::analysis_borrow`]).
//!
//! A run asks once for every chosen move that has fewer visits than a request searches (all of
//! them with 总是覆盖), in order, and stores each answer where it was asked for, as automatic quick
//! analysis does. While an analysis process runs, the foreground engine stops; it analyses again
//! when the run completes (`shouldRePonder`), and the user's resume lets it analyse at once.
//! 取消分析 keeps every answer so far; the cancelled process ends and the foreground engine stays
//! stopped, as Java's `destroyAnalysisEngine` leaves it. A borrowed engine is given back through
//! the foreground lease, which only restores the engine it took: a run is complete once the engine
//! is confirmed back, and a failed restore is reported and leaves the engine unrestored.
//!
//! An automatic quick analysis hands its engine over first (`MANUAL_FLASH`): its analysis process
//! stays for the flash run, a borrowed engine is given back before the run borrows it again, and
//! the foreground engine does not resume in between. Opening another record or a new board ends a
//! run silently (`requestStillTargetsCurrentGame`); a switched engine ends a borrowing run.

use std::collections::{HashMap, VecDeque};

use super::analysis::AnalysisStore;
use super::quick::{AnalysisPurpose, Query, RulesSignature};
use super::Workbench;
use crate::api::{AnalysisUnfit, ApiError, FlashAnalysisView, FlashOutcome, FlashTarget};
use crate::browse::Navigation;
use crate::engine::cloud::CloudProvider;
use crate::engine::kata_analysis::{self, Response};
use crate::engine::diagnosis::StartupDiagnosis;
use crate::engine::runtime::{EngineFailure, InstanceId, LeaseAvailability, LeaseFailure, RuntimeEvent, Target};
use crate::engine::ssh::RemoteFailure;
use crate::record::{GameRecord, NodeId, ROOT};
use crate::settings::FlashRange;

/// `LizzieFrame.analysisCommandMissing`: no analysis command and the current engine not reused.
pub const ANALYSIS_COMMAND_MISSING: &str = "LizzieFrame.analysisCommandMissing";
/// `AnalysisEngine.requestDispatchFailed`: the borrowed engine refused or lost a search.
pub(super) const REQUEST_DISPATCH_FAILED: &str = "AnalysisEngine.requestDispatchFailed";
/// `AnalysisEngine.foregroundRestoreFailed`: the borrowed engine could not be given back.
pub(super) const FOREGROUND_RESTORE_FAILED: &str = "AnalysisEngine.foregroundRestoreFailed";
/// `WholeGameAnalysis.conflict.analysis`: a whole-game session holds the analysis entries.
pub const WHOLE_GAME_CONFLICT: &str = "WholeGameAnalysis.conflict.analysis";
/// `GtpAnalysisProtocol.supportsOverviewBudget`: 整盘速览's own protocol serves searches of at
/// most this many visits.
const OVERVIEW_MAX_VISITS: u64 = 500;

#[derive(Default)]
pub(super) struct FlashFlow {
    run: Option<Run>,
    next_run: u64,
    /// The last flash analysis asked for, for 确定并重新计算 (`analysisRecentIsPartGame`,
    /// `analysisRecentIsAllBranches`).
    recent: Option<FlashTarget>,
    /// A run waiting for a borrowed engine to come back before it starts (`whenSettled`), with
    /// what it analyses and the positions it was accepted for.
    waiting: Option<(u64, FlashTarget, Vec<(NodeId, u64)>)>,
    /// A cancelled run's borrowed engine still being given back: run and lease.
    releasing: Option<(u64, u64)>,
    outcome: Option<FlashOutcome>,
}

struct Run {
    id: u64,
    doc: u64,
    total: u32,
    done: u32,
    /// An analysis process took the position from the analysing foreground engine, which
    /// analyses again when the run completes (`shouldRePonder`).
    holds: bool,
    /// The rules settings the run asks under; other ones end it as a failed request.
    rules: RulesSignature,
    engine: Engine,
}

enum Engine {
    Process {
        instance: InstanceId,
        command: String,
        queries: HashMap<String, Query>,
    },
    Lease {
        lease: u64,
        /// The positions still to search: node and the stamp it had when the run was asked for.
        queue: VecDeque<(NodeId, u64)>,
        /// Giving the engine back after the last search (`true`) or a failed one.
        ending: Option<bool>,
        /// 整盘速览 on a borrowed 智子 engine ([`Workbench::flash_overview`]): the next position
        /// is searched in place of stopping, `following` the one the engine was told of.
        overview: bool,
        following: Option<(NodeId, u64)>,
        /// Why the run stopped searching, when the engine became 棋类不符 during it.
        refusal: Option<&'static str>,
    },
}

/// `AnalysisSettings.reuseStatus.<availability>` (`Leelaz.ExclusiveGtpLeaseAvailability`).
pub(super) fn reuse_status_key(availability: LeaseAvailability) -> String {
    let name = match availability {
        LeaseAvailability::Available => "available",
        LeaseAvailability::NoForegroundEngine => "no_foreground_engine",
        LeaseAvailability::EngineNotReady => "engine_not_ready",
        LeaseAvailability::NotKatago => "not_katago",
        LeaseAvailability::MissingCapability => "missing_capability",
        LeaseAvailability::ExistingLease => "existing_lease",
        LeaseAvailability::EngineStateUnrestored => "engine_state_unrestored",
        LeaseAvailability::PlayMode => "play_mode",
        LeaseAvailability::ApplicationExclusive => "application_exclusive_mode",
        LeaseAvailability::HumanSlGame => "human_sl_game",
        LeaseAvailability::ReadBoardGma => "readboard_gma",
    };
    format!("AnalysisSettings.reuseStatus.{name}")
}

impl Workbench {
    // -------------------------------------------------------------------- state

    /// A flash analysis is running or waiting to start.
    pub(super) fn flash_active(&self) -> bool {
        self.flash.run.is_some() || self.flash.waiting.is_some()
    }

    /// A cancelled run's borrowed engine is still being given back.
    pub(super) fn flash_releasing(&self) -> bool {
        self.flash.releasing.is_some()
    }

    /// The foreground engine leaves the position to a flash analysis: a waiting or borrowing run,
    /// or an analysis process that took it from the analysing foreground engine.
    pub(super) fn flash_holds_foreground(&self) -> bool {
        self.flash.waiting.is_some()
            || self
                .flash
                .run
                .as_ref()
                .is_some_and(|r| r.holds || matches!(r.engine, Engine::Lease { .. }))
    }

    /// The moves a run asks about, in order (see [`flash_nodes_of`]).
    fn flash_nodes(&self, target: FlashTarget) -> Vec<NodeId> {
        let a = &self.config.analysis_engine;
        flash_nodes_of(
            &self.doc.record,
            &self.store,
            target,
            self.flash_visits(),
            a.always_override,
        )
    }

    /// The visits a request searches: one more than 单步计算量 (`targetAnalysisVisits`).
    fn flash_visits(&self) -> u64 {
        u64::from(self.config.analysis_engine.max_visits.max(1)) + 1
    }

    /// 整盘速览 of the whole trunk on a 智子 foreground engine within
    /// [`OVERVIEW_MAX_VISITS`] (Java `manualOverviewRequest`, `usesManualZhiziOverview`): a run
    /// that borrows it asks with its own protocol. Other analyses, engines and budgets keep the
    /// lease's ordinary searches.
    fn flash_overview(&self, target: FlashTarget) -> bool {
        let whole = match target {
            FlashTarget::WholeGame => true,
            FlashTarget::MoveRange { start_move, end_move } => start_move < 0 && end_move < 0,
            FlashTarget::AllBranches => false,
        };
        whole
            && self.flash_visits() <= OVERVIEW_MAX_VISITS
            && self
                .engines
                .foreground()
                .and_then(|f| self.engines.profile_of(f))
                .and_then(|p| p.cloud.as_ref())
                .is_some_and(|c| c.provider == CloudProvider::Zhizi)
    }

    /// The positions a run is asked for, frozen when it is accepted: each node with its stamp, so
    /// a later edit or deletion makes it a position the run no longer searches.
    fn flash_plan(&self, target: FlashTarget) -> Vec<(NodeId, u64)> {
        let rec = &self.doc.record;
        self.flash_nodes(target)
            .into_iter()
            .map(|n| (n, rec.node(n).stamp))
            .collect()
    }

    // -------------------------------------------------------------------- operations

    /// 整盘速览 / 局部精析 / 全部分支精析 (`flashAnalyzeGame`). `Err` holds the Java key of a refusal.
    pub fn start_flash_analysis(&mut self, target: FlashTarget) -> Result<Result<bool, String>, ApiError> {
        if self.whole_game_active() {
            return Ok(Err(WHOLE_GAME_CONFLICT.to_string()));
        }
        // A batch holds the analysis engine or the foreground engine for its own records.
        if self.batch_engaged() {
            return Ok(Err(super::batch::CONFLICT.to_string()));
        }
        if let FlashTarget::MoveRange { start_move, end_move } = target {
            let range = FlashRange { start_move, end_move };
            if self.config.flash_range != range {
                self.commit_config(|c| c.flash_range = range)?;
            }
        }
        let borrow = self.analysis_borrow(AnalysisPurpose::Manual).is_some();
        if !borrow && self.analysis_command_base(false).trim().is_empty() {
            return Ok(Err(ANALYSIS_COMMAND_MISSING.to_string()));
        }
        // `cancelPendingManualAutoAnalysisForExclusiveTask`, `prepareForManualFlashAnalysis`.
        self.auto_analysis_cancel_pending();
        self.warmup_stop();
        self.flash.recent = Some(target);
        self.flash_replace();
        // `MANUAL_FLASH`: an automatic quick analysis hands its engine over.
        self.quick_hand_over();
        self.flash.next_run += 1;
        let id = self.flash.next_run;
        let plan = self.flash_plan(target);
        if self.quick_releasing() || self.flash_releasing() {
            self.flash.waiting = Some((id, target, plan));
            self.sync_engine();
            return Ok(Ok(true));
        }
        Ok(self.flash_begin(id, target, plan).map(|()| true))
    }

    /// 取消分析 (`destroyAnalysisEngine`): the answers so far stay. An analysis process ends and
    /// the foreground engine stays stopped; a borrowed engine is given back.
    pub fn cancel_flash_analysis(&mut self) -> bool {
        if self.flash.waiting.take().is_some() {
            self.sync_engine();
            return true;
        }
        let Some(run) = self.flash.run.take() else {
            return false;
        };
        match run.engine {
            Engine::Process { instance, .. } => {
                self.engines.terminate(instance);
                if run.holds {
                    self.paused = true;
                }
            }
            Engine::Lease { lease, ending, .. } => self.flash_give_back(run.id, lease, ending.is_none()),
        }
        self.drain_engine_events();
        self.sync_engine();
        true
    }

    /// 确定并重新计算: the run stops and the last flash analysis starts again.
    pub fn redo_flash_analysis(&mut self) -> Result<Result<bool, String>, ApiError> {
        let Some(target) = self.flash.recent else {
            return Ok(Ok(false));
        };
        self.cancel_flash_analysis();
        self.start_flash_analysis(target)
    }

    /// Starts run `id` now. `Err` holds the Java key of why it cannot.
    fn flash_begin(&mut self, id: u64, target: FlashTarget, plan: Vec<(NodeId, u64)>) -> Result<(), String> {
        let borrow = self.analysis_borrow(AnalysisPurpose::Manual).is_some();
        if borrow {
            if let Err(refusal) = self.borrow_availability() {
                self.sync_engine();
                return Err(refusal.key());
            }
        }
        // An analysis process of another 引擎类别 than the record needs is not started (棋类不符).
        if let Some(unfit) = (!borrow).then(|| self.analysis_category_mismatch(false, &self.doc.record)).flatten() {
            self.flash.outcome = Some(FlashOutcome::Unfit { run: id, unfit });
            self.sync_engine();
            return Ok(());
        }
        // Positions edited or removed since the run was asked for are not searched.
        let rec = self.doc.record.clone();
        let plan: Vec<(NodeId, u64)> = plan
            .into_iter()
            .filter(|&(n, stamp)| rec.contains(n) && rec.node(n).stamp == stamp)
            .collect();
        let nodes: Vec<NodeId> = plan.iter().map(|&(n, _)| n).collect();
        if nodes.is_empty() {
            // `finishSuccessfulEmptyRequest`: nothing to ask, nothing to report.
            self.sync_engine();
            return Ok(());
        }
        let total = nodes.len() as u32;
        let rules = self.quick_rules_signature();
        let engine = if borrow {
            let lease = self.begin_borrow().map_err(|r| r.key())?;
            Engine::Lease {
                lease,
                queue: plan.into(),
                ending: None,
                overview: self.flash_overview(target),
                following: None,
                refusal: None,
            }
        } else {
            let command = self.tuned_analysis_command(&self.analysis_command_base(false));
            let instance = match self.take_analysis_process(&command) {
                Ok(instance) => instance,
                Err(error) => {
                    self.flash_engine_failed(id, &command, true, error.message, Vec::new(), None, error.diagnosis);
                    self.sync_engine();
                    return Ok(());
                }
            };
            let (queries, sent) = self.send_analysis_queries(instance, &nodes, &format!("flash{id}"));
            if !sent {
                self.engines.terminate(instance);
                self.flash_engine_failed(id, &command, true, "input closed".into(), Vec::new(), None, None);
                self.sync_engine();
                return Ok(());
            }
            Engine::Process {
                instance,
                command,
                queries,
            }
        };
        self.flash.run = Some(Run {
            id,
            doc: self.doc.id,
            total,
            done: 0,
            holds: !borrow && !self.paused,
            rules,
            engine,
        });
        self.drain_engine_events();
        self.sync_engine();
        Ok(())
    }

    /// A new run replaces the current one (`prepareRequestState`): its analysis process stays for
    /// reuse, its borrowed engine is given back first.
    fn flash_replace(&mut self) {
        self.flash.waiting = None;
        let Some(run) = self.flash.run.take() else { return };
        match run.engine {
            Engine::Process { instance, command, .. } => self.keep_analysis_process(instance, command),
            Engine::Lease { lease, ending, .. } => self.flash_give_back(run.id, lease, ending.is_none()),
        }
        self.drain_engine_events();
    }

    /// Gives a cancelled run's borrowed engine back and waits for it.
    fn flash_give_back(&mut self, run: u64, lease: u64, end: bool) {
        if end {
            self.engines.end_lease(lease);
        }
        if self.engines.lease_alive(lease) {
            self.flash.releasing = Some((run, lease));
        }
    }

    /// The record is being replaced (another record, a new board): a run of it ends without a
    /// report (`requestStillTargetsCurrentGame`). An analysis process ends; a borrowed engine is
    /// given back.
    pub(super) fn flash_document_closing(&mut self) {
        self.flash.waiting = None;
        let Some(run) = self.flash.run.take() else { return };
        match run.engine {
            Engine::Process { instance, .. } => self.engines.terminate(instance),
            Engine::Lease { lease, ending, .. } => self.flash_give_back(run.id, lease, ending.is_none()),
        }
        self.drain_engine_events();
    }

    /// The foreground engine was switched, restarted or closed: a borrowing run ends and gives
    /// the engine it took back; an analysis process continues and no longer holds the position.
    pub(super) fn flash_engine_changed(&mut self) {
        match self.flash.run.as_mut() {
            Some(Run {
                engine: Engine::Lease { .. },
                ..
            }) => self.flash_document_closing(),
            Some(run) => run.holds = false,
            None => {}
        }
    }

    /// Space / 继续分析 while an analysis process holds the position: the foreground engine
    /// analyses again at once (`resumeFromAnalysisControl`). Returns whether it was handled here.
    pub(super) fn flash_toggle_pause(&mut self) -> bool {
        if self.paused {
            return false;
        }
        match self.flash.run.as_mut() {
            Some(run) if run.holds => {
                run.holds = false;
                true
            }
            _ => false,
        }
    }

    /// A borrowed engine came back (quick analysis or a cancelled run): a read waiting for it is
    /// adopted, then a run waiting for it starts.
    pub(super) fn borrowed_engine_returned(&mut self) {
        self.complete_deferred_open();
        if self.quick_releasing() || self.flash_releasing() {
            return;
        }
        if let Some((id, target, plan)) = self.flash.waiting.take() {
            if let Err(message_key) = self.flash_begin(id, target, plan) {
                self.flash.outcome = Some(FlashOutcome::Failed { run: id, message_key });
            }
        }
    }

    // -------------------------------------------------------------------- ending

    /// Every position was answered (`setResult`): the analysed document is no engine game any
    /// more ([`Workbench::analysis_request_completed`]), browsing at the root steps to the first
    /// move, and the foreground engine analyses again unless the user paused it.
    fn flash_completed(&mut self, run: &Run) {
        self.analysis_request_completed(run.doc);
        if run.doc == self.doc.id && self.cursor == ROOT {
            self.navigate(Navigation::Forward(1));
        }
        self.flash.outcome = Some(FlashOutcome::Completed { run: run.id });
    }

    /// The analysis process failed (`showErrMsg`): reported like an engine failure, then
    /// 精析设置 offers 确定并重新计算. `diagnosis`: its start was refused with an explanation.
    #[allow(clippy::too_many_arguments)]
    fn flash_engine_failed(
        &mut self,
        run: u64,
        command: &str,
        during_startup: bool,
        message: String,
        output: Vec<String>,
        remote: Option<RemoteFailure>,
        diagnosis: Option<StartupDiagnosis>,
    ) {
        self.engine_failed(EngineFailure {
            instance: 0,
            profile_id: String::new(),
            engine_name: "AnalysisEngine".into(),
            command: command.to_string(),
            during_startup,
            message,
            output,
            remote,
            cloud: None,
            diagnosis,
            foreground: false,
            secondary: false,
            held: false,
            reserved: false,
            cloud_recovery: false,
        });
        self.flash.outcome = Some(FlashOutcome::EngineFailed { run });
    }

    /// An answer (or an error) for one query of the running process.
    fn flash_worker_line(&mut self, line: &str) {
        let size = self.doc.record.size;
        let signature = self.quick_rules_signature();
        let Some(run) = self.flash.run.as_mut() else { return };
        let Engine::Process { instance, queries, .. } = &mut run.engine else {
            return;
        };
        let bytes = line.len();
        let (query, line) = match kata_analysis::parse(line, size) {
            Response::Result { id, line } => {
                self.engines.worker_answered(*instance);
                match queries.remove(&id) {
                    Some(mut q) => {
                        q.answered(&self.diagnostics, bytes, Some(&line));
                        (q, line)
                    }
                    None => return,
                }
            }
            Response::Error { id, rules, .. } => {
                let ours = id.and_then(|id| queries.get_mut(&id)).is_some_and(|q| {
                    q.answered(&self.diagnostics, bytes, None);
                    true
                });
                self.log(true, crate::diagnostics::journal::Notice::FlashFailed);
                if ours {
                    let unfit = self.analysis_rules_refused(false, rules);
                    self.flash_request_failed(unfit);
                }
                return;
            }
            Response::Other => return,
        };
        let run = self.flash.run.as_mut().unwrap();
        // `requestStillTargetsCurrentGame`: an answer under other rules settings ends the run
        // as a failed request (`finishFailedRequestDispatch`); nothing of it is stored.
        if run.rules != signature {
            return self.flash_request_failed(false);
        }
        run.done += 1;
        let doc = run.doc;
        self.store_background_result(doc, &query, line, false);
        let finished =
            matches!(&self.flash.run, Some(Run { engine: Engine::Process { queries, .. }, .. }) if queries.is_empty());
        if finished {
            let run = self.flash.run.take().unwrap();
            let Engine::Process { instance, command, .. } = &run.engine else {
                unreachable!()
            };
            // `analysis-auto-quit`; otherwise the process stays for the next analysis.
            if self.config.analysis_engine.auto_quit {
                self.engines.terminate(*instance);
            } else {
                self.keep_analysis_process(*instance, command.clone());
            }
            self.flash_completed(&run);
            self.sync_engine();
        }
    }

    /// The process rejected a query (`finishFailedRequestDispatch`): the run ends with
    /// requestDispatchFailed, its answers so far stay, the process stays for reuse and the
    /// foreground engine analyses again unless the user paused it. `unfit`: it refused the
    /// record's rules as an engine of another 棋类 may ([`Workbench::analysis_rules_refused`]); the
    /// run ends with that reason, the process ends and automatic quick analysis does not ask it
    /// the same again.
    fn flash_request_failed(&mut self, unfit: bool) {
        let run = self.flash.run.take().unwrap();
        if let Engine::Process { instance, command, .. } = run.engine {
            if unfit {
                self.engines.terminate(instance);
                self.analysis_refusal_noted(run.doc, false);
            } else {
                self.keep_analysis_process(instance, command);
            }
        }
        self.flash.outcome = Some(if unfit {
            FlashOutcome::Unfit {
                run: run.id,
                unfit: AnalysisUnfit::RulesRefused,
            }
        } else {
            FlashOutcome::Failed {
                run: run.id,
                message_key: REQUEST_DISPATCH_FAILED.into(),
            }
        });
        self.sync_engine();
    }

    /// Asks the borrowed engine about the next move, or gives it back after the last one.
    fn flash_lease_next(&mut self) {
        let signature = self.quick_rules_signature();
        let Some(Run {
            engine:
                Engine::Lease {
                    lease,
                    ending: None,
                    overview,
                    ..
                },
            rules,
            ..
        }) = self.flash.run.as_ref()
        else {
            return;
        };
        let (lease, overview) = (*lease, *overview);
        // `requestStillTargetsCurrentGame` before each dispatch: other rules settings fail
        // the run instead of searching under them.
        if *rules != signature {
            return self.flash_lease_end(false);
        }
        // A search that has not ended yet (its refused move being stopped) reports first.
        if !self.engines.lease_idle(lease) {
            return;
        }
        let Some(target) = self.flash_lease_position() else {
            // Nothing left to ask, but a rule changed while the last report was awaited may have
            // made the engine 棋类不符: the run ends with the reason a next search would have been
            // refused for, not as analysed in full.
            return match self.borrow_mismatch() {
                Ok(()) => self.flash_lease_end(true),
                Err(refusal) => self.flash_lease_refused(refusal),
            };
        };
        let rules = self.quick_lease_rules();
        let visits = self.flash_visits();
        let started = match self.borrowed_search(lease, &target, visits, rules.as_deref(), overview) {
            Ok(started) => started,
            // A rule changed during the run made the engine 棋类不符: the run ends as a start on
            // it is refused.
            Err(refusal) => return self.flash_lease_refused(refusal),
        };
        if !started {
            return self.flash_lease_end(false);
        }
        if overview {
            self.flash_lease_follow();
        }
    }

    /// The borrowed engine is held for 棋类不符 ([`Self::borrow_mismatch`]): the run fails with
    /// `refusal`, its reason.
    fn flash_lease_refused(&mut self, refusal: &'static str) {
        if let Some(Run { engine: Engine::Lease { refusal: r, .. }, .. }) = self.flash.run.as_mut() {
            *r = Some(refusal);
        }
        self.flash_lease_end(false);
    }

    /// Takes the next position still as the run was asked for off the queue, as a search target;
    /// positions edited or removed since are skipped and counted done.
    fn flash_lease_position(&mut self) -> Option<Target> {
        let node = loop {
            let Some(Run {
                engine: Engine::Lease { queue, .. },
                done,
                ..
            }) = self.flash.run.as_mut()
            else {
                return None;
            };
            let (node, stamp) = queue.pop_front()?;
            let rec = &self.doc.record;
            if rec.contains(node) && rec.node(node).stamp == stamp {
                break node;
            }
            *done += 1;
        };
        let mut target = self.analysis_target();
        target.node = node;
        Some(target)
    }

    /// Tells 整盘速览's search in flight which position comes next, so that the moves to it
    /// replace `stop`.
    fn flash_lease_follow(&mut self) {
        // An engine held for 棋类不符 is told of no next position: the search in flight stops and
        // the next dispatch ends the run.
        let next = if self.borrow_mismatch().is_ok() { self.flash_lease_position() } else { None };
        let following = next.as_ref().map(|t| (t.node, t.record.node(t.node).stamp));
        let Some(Run {
            engine: Engine::Lease {
                lease, following: f, ..
            },
            ..
        }) = self.flash.run.as_mut()
        else {
            return;
        };
        *f = following;
        let lease = *lease;
        self.engines.lease_overview_follow(lease, next);
    }

    /// 整盘速览's searches not written yet are withdrawn once the engine is held for 棋类不符 (a
    /// rule or 棋类 changed since they were asked for, [`Self::borrow_mismatch`]): the position
    /// named for after the search in flight, and the search a setup or replay waits to write
    /// ([`Engines::lease_overview_withdraw`](crate::engine::runtime::Engines::lease_overview_withdraw)).
    /// The run then ends with that reason, through its next dispatch
    /// ([`Self::borrowed_search`]) or the withdrawn search failing. Called on every change the
    /// engine is told of.
    pub(super) fn flash_withdraw_unwritten(&mut self) {
        let Some(Run { engine: Engine::Lease { overview: true, ending: None, .. }, .. }) = self.flash.run.as_ref() else {
            return;
        };
        let Err(key) = self.borrow_mismatch() else { return };
        let Some(Run { engine: Engine::Lease { lease, refusal, .. }, .. }) = self.flash.run.as_mut() else {
            return;
        };
        *refusal = Some(key);
        let lease = *lease;
        self.engines.lease_overview_withdraw(lease);
    }

    /// A search ended: when 整盘速览 continued with the position it followed, that one is
    /// searched now and the next is named; otherwise the followed position goes back to the
    /// queue and the next search starts as usual.
    fn flash_lease_searched(&mut self, continued: bool) {
        let Some(Run {
            engine: Engine::Lease { queue, following, .. },
            ..
        }) = self.flash.run.as_mut()
        else {
            return;
        };
        let followed = following.take();
        if continued {
            return self.flash_lease_follow();
        }
        if let Some(position) = followed {
            queue.push_front(position);
        }
        self.flash_lease_next();
    }

    /// The run is over (`completed` or failed): its borrowed engine is given back first.
    fn flash_lease_end(&mut self, completed: bool) {
        let Some(Run {
            engine: Engine::Lease { lease, ending, .. },
            ..
        }) = self.flash.run.as_mut()
        else {
            return;
        };
        if ending.is_some() {
            return;
        }
        *ending = Some(completed);
        let lease = *lease;
        self.engines.end_lease(lease);
        self.drain_engine_events();
    }

    /// Runtime events of flash analysis; any other event is handed back.
    pub(super) fn flash_event(&mut self, ev: RuntimeEvent) -> Option<RuntimeEvent> {
        let (lease, process) = match self.flash.run.as_ref().map(|r| &r.engine) {
            Some(Engine::Lease { lease, .. }) => (Some(*lease), None),
            Some(Engine::Process { instance, .. }) => (None, Some(*instance)),
            None => (None, None),
        };
        let releasing = self.flash.releasing.map(|(_, l)| l);
        match ev {
            RuntimeEvent::LeaseReady { lease: l } if lease == Some(l) => self.flash_lease_next(),
            RuntimeEvent::LeaseResult {
                lease: l,
                doc,
                node,
                stamp,
                komi,
                draw_bias,
                rules_rev,
                to_play,
                line,
                continued,
            } if lease == Some(l) => {
                let signature = self.quick_rules_signature();
                let run = self.flash.run.as_mut().unwrap();
                if matches!(run.engine, Engine::Lease { ending: None, .. }) {
                    if run.rules != signature {
                        // `requestStillTargetsCurrentGame`: the answer is not stored, the run
                        // fails once the engine is given back.
                        self.flash_lease_end(false);
                    } else {
                        run.done += 1;
                        let q = Query {
                            request: None,
                            node,
                            stamp,
                            komi,
                            draw_bias: Some(draw_bias),
                            rules_rev,
                            to_play,
                        };
                        self.store_background_result(doc, &q, line, true);
                        self.flash_lease_searched(continued);
                    }
                }
            }
            RuntimeEvent::LeaseSearchFailed { lease: l } if lease == Some(l) => self.flash_lease_end(false),
            RuntimeEvent::LeaseEnded { lease: l, failure } if lease == Some(l) || releasing == Some(l) => {
                if failure.is_some() {
                    self.log(true, crate::diagnostics::journal::Notice::LeaseFailed);
                }
                // A closed engine is reported as an engine failure, not as a failed restore.
                let restore_failed = failure.is_some_and(|f| f.unrestores() && f != LeaseFailure::TransportClosed);
                if releasing == Some(l) {
                    let (run, _) = self.flash.releasing.take().unwrap();
                    if restore_failed {
                        self.flash.outcome = Some(FlashOutcome::Failed {
                            run,
                            message_key: FOREGROUND_RESTORE_FAILED.into(),
                        });
                    }
                    self.borrowed_engine_returned();
                } else {
                    let run = self.flash.run.take().unwrap();
                    let completed = matches!(run.engine, Engine::Lease { ending: Some(true), .. });
                    if restore_failed {
                        self.flash.outcome = Some(FlashOutcome::Failed {
                            run: run.id,
                            message_key: FOREGROUND_RESTORE_FAILED.into(),
                        });
                    } else if completed && failure.is_none() {
                        self.flash_completed(&run);
                    } else {
                        // A refused or lost search, or an end the run did not ask for.
                        let refusal = match run.engine {
                            Engine::Lease { refusal, .. } => refusal,
                            Engine::Process { .. } => None,
                        };
                        self.flash.outcome = Some(FlashOutcome::Failed {
                            run: run.id,
                            message_key: refusal.unwrap_or(REQUEST_DISPATCH_FAILED).into(),
                        });
                    }
                }
                self.sync_engine();
            }
            RuntimeEvent::WorkerLine { instance, line } if process == Some(instance) => self.flash_worker_line(&line),
            RuntimeEvent::WorkerExited {
                instance,
                message,
                output,
                remote,
                during_startup,
            } if process == Some(instance) => {
                let run = self.flash.run.take().unwrap();
                // `finishAbortedAnalysis` does not resume the foreground engine.
                if run.holds {
                    self.paused = true;
                }
                if let Engine::Process { command, .. } = &run.engine {
                    self.flash_engine_failed(run.id, command, during_startup, message, output, remote, None);
                }
                self.sync_engine();
            }
            other => return Some(other),
        }
        None
    }

    // -------------------------------------------------------------------- projection

    pub(super) fn flash_view(&self) -> Option<FlashAnalysisView> {
        if let Some((run, _, _)) = &self.flash.waiting {
            return Some(FlashAnalysisView {
                run: *run,
                loading: true,
                done: 0,
                total: 0,
                borrowed: self.analysis_borrow(AnalysisPurpose::Manual).is_some(),
            });
        }
        self.flash.run.as_ref().map(|r| FlashAnalysisView {
            run: r.id,
            loading: false,
            done: r.done,
            total: r.total,
            borrowed: matches!(r.engine, Engine::Lease { .. }),
        })
    }

    /// The flash outcome for the next view, handed over once.
    pub(super) fn take_flash_outcome(&mut self) -> Option<FlashOutcome> {
        self.flash.outcome.take()
    }

    pub(super) fn flash_outcome(&self) -> Option<FlashOutcome> {
        self.flash.outcome.clone()
    }
}

/// The moves a flash request asks about, in order: main-trunk moves and passes counted from 1
/// within `[start, end)` (`shouldAnalyzeTurn`), or every move of every branch, depth first with
/// the main line first (`startRequestAllBranchesNow`); moves with `visits` already are skipped
/// unless 总是覆盖 (`shouldAnalyzeNode`).
pub(super) fn flash_nodes_of(
    rec: &GameRecord,
    store: &AnalysisStore,
    target: FlashTarget,
    visits: u64,
    always_override: bool,
) -> Vec<NodeId> {
    let wanted = |n: NodeId| {
        rec.node(n).kind.is_action() && (always_override || store.get(rec, n).map_or(0, |r| r.visits) < visits)
    };
    let (start, end) = match target {
        FlashTarget::AllBranches => {
            let mut nodes = Vec::new();
            let mut stack = vec![ROOT];
            while let Some(n) = stack.pop() {
                if wanted(n) {
                    nodes.push(n);
                }
                stack.extend(rec.node(n).children.iter().rev().filter(|&&c| rec.contains(c)));
            }
            return nodes;
        }
        FlashTarget::WholeGame => (-1, -1),
        FlashTarget::MoveRange { start_move, end_move } => (start_move, end_move),
    };
    rec.path_to(rec.line_end(ROOT))
        .into_iter()
        .filter(|&n| rec.node(n).kind.is_action())
        .zip(1..)
        .filter(|&(_, number)| (start < 0 || number >= start) && (end < 0 || number < end))
        .map(|(n, _)| n)
        .filter(|&n| wanted(n))
        .collect()
}

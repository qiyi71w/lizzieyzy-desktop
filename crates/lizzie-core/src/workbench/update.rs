//! 检查更新's lifecycle (Java `UpdateCheckCoordinator`): one check, offer, package preparation
//! and installation handover at a time. Checking and downloading run off the state lock in the
//! platform adapter, which hands each result back with the task id it was given; a result of a
//! task that is no longer current is dropped.
//!
//! Authority follows Java: seeing an offer grants nothing; 自动下载更新 only prepares the package;
//! 立即更新 is the one confirmation that prepares (if needed) and installs it. The automatic
//! options are taken from the settings once at start (`captureStartupPolicy`): turning one on
//! applies from the next start, turning it off (or changing the channel) withdraws this run's
//! automatic work at once. 下载源 ([`crate::settings::DownloadSource`]) only decides where
//! manifests and packages are read: changing it keeps the check result and its offer, a check or
//! transfer under way keeps the 下载源 it started with, and the next one (检查更新, 继续, 重试,
//! 立即更新) takes the new one.
//!
//! A finished check is judged against the record of accepted releases
//! ([`crate::update::AcceptedReleases`], in the local data root) as it is then, and the record is
//! saved before the result is shown: a result whose record cannot be read or saved is a failed
//! check, so a release a newer manifest withdrew is never offered again from an older one.

use super::Workbench;
use crate::api::{
    ApiError, LocalFailure, SourceFailure, UpdateCommand, UpdateDownloadPhase, UpdateDownloadView, UpdateError,
    UpdateOfferView, UpdateOrigin, UpdateOutcome, UpdateResultView, UpdateView,
};
use crate::resources::{
    DownloadPlan, DownloadProgress, DownloadRoute, DownloadSourceInfo, DownloadSpec, DownloadSwitchNotice,
    NetworkEnvironment, RouteObservation, RoutePlanHints,
};
use crate::update::{
    AcceptedReleases, CheckOutcome, CheckResult, Discovery, FailureKind, InstallForm, InstalledApp, ManifestCheck, Offer,
    UpdateChannel, UpdateSettings,
};
use crate::version::{display_version, record_application};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A check to run off-lock with [`crate::update::discover`]; hand what it read to
/// [`Workbench::complete_update_check`].
#[derive(Clone, Debug)]
pub struct UpdateCheckJob {
    pub id: u64,
    pub check: ManifestCheck,
}

/// A package to prepare: download into `dir` (keeping a partial file for later) from the
/// addresses of `spec` in order, then verify its signature against `offer`. Progress goes to
/// [`Workbench::update_download_progress`], the result to [`Workbench::complete_update_download`].
#[derive(Clone, Debug)]
pub struct UpdateDownloadJob {
    pub id: u64,
    /// The update staging folder of this release; other releases' folders beside it are stale.
    pub dir: PathBuf,
    /// The package's addresses ordered by 下载源 when this transfer started: the manifest's
    /// address and its `mirrors` (with the website mirror's copy of a 正式 package once approved)
    /// along [`crate::resources::DownloadRoute`]; its size, and no digest (the signature stands
    /// for it).
    pub spec: DownloadSpec,
    /// Structured adaptive candidate plan captured when this transfer started.
    pub plan: DownloadPlan,
    pub offer: Offer,
    pub cancel: Arc<AtomicBool>,
}

/// A preparation that failed: why, with [`UpdateError::Sources`] why the last of the package's
/// addresses failed, and with [`UpdateError::Local`] what kept this computer from writing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadFailure {
    pub error: UpdateError,
    pub last: Option<SourceFailure>,
    pub local: Option<LocalFailure>,
}
impl From<UpdateError> for DownloadFailure {
    fn from(error: UpdateError) -> Self {
        DownloadFailure { error, last: None, local: None }
    }
}

/// A prepared package to install. Failure goes to [`Workbench::update_install_failed`].
#[derive(Clone, Debug)]
pub struct UpdateInstallJob {
    pub offer: Offer,
    pub form: InstallForm,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub enum UpdateTask {
    Check(UpdateCheckJob),
    Download(UpdateDownloadJob),
    Install(UpdateInstallJob),
}

/// A line for the program's log about an update operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNote {
    Info(String),
    Warning(String),
}

/// What an update operation did: whether the view changed, the work to start and what to log.
#[derive(Clone, Debug, Default)]
pub struct UpdateStep {
    pub changed: bool,
    pub task: Option<UpdateTask>,
    pub notes: Vec<UpdateNote>,
}

impl UpdateStep {
    fn changed() -> Self {
        UpdateStep { changed: true, ..UpdateStep::default() }
    }
    fn task(task: Option<UpdateTask>) -> Self {
        UpdateStep { changed: true, task, ..UpdateStep::default() }
    }
}

struct ActiveDownload {
    id: u64,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Transfer {
    phase: UpdateDownloadPhase,
    bytes: u64,
    total: u64,
    /// A progress report arrived since 立即更新 or 自动下载 started this preparation.
    started: bool,
    verifying: bool,
    error: Option<UpdateError>,
    detail: Option<String>,
    source_failure: Option<SourceFailure>,
    local_failure: Option<LocalFailure>,
    source: Option<DownloadSourceInfo>,
    bytes_per_sec: Option<u64>,
    eta_secs: Option<u64>,
    switched: Option<DownloadSwitchNotice>,
}

pub(super) struct UpdateFlow {
    installed: InstalledApp,
    staging: PathBuf,
    startup_captured: bool,
    startup_consumed: bool,
    startup: Option<UpdateChannel>,
    automatic_check: bool,
    automatic_download: bool,
    checking: bool,
    origin: Option<UpdateOrigin>,
    channel: Option<UpdateChannel>,
    result: Option<CheckResult>,
    /// Identity of `result`: the offer the page and the offer window refer to.
    result_id: u64,
    transfer: Transfer,
    next_task: u64,
    active_check: Option<u64>,
    active_download: Option<ActiveDownload>,
    /// 继续 was pressed while the paused transfer was still winding down.
    resume_pending: bool,
    /// 立即更新 confirmed this preparation: install as soon as it is ready.
    manual_download: bool,
    /// The automatic work was withdrawn while it ran.
    invalidated: bool,
    reminded: bool,
    show_offer: u64,
    prepared: Option<PathBuf>,
    installing: bool,
    /// The previous run closed to hand an update over, which did not happen; with the portable
    /// update's link or junction where it stopped.
    handover_failed: Option<(UpdateError, Option<String>)>,
}

impl Default for UpdateFlow {
    fn default() -> Self {
        UpdateFlow {
            installed: InstalledApp {
                version: semver::Version::new(0, 0, 0),
                os: String::new(),
                arch: String::new(),
                form: InstallForm::Unpackaged,
                signing_configured: false,
            },
            staging: PathBuf::new(),
            startup_captured: false,
            startup_consumed: false,
            startup: None,
            automatic_check: false,
            automatic_download: false,
            checking: false,
            origin: None,
            channel: None,
            result: None,
            result_id: 0,
            transfer: Transfer::default(),
            next_task: 0,
            active_check: None,
            active_download: None,
            resume_pending: false,
            manual_download: false,
            invalidated: false,
            reminded: false,
            show_offer: 0,
            prepared: None,
            installing: false,
            handover_failed: None,
        }
    }
}

impl UpdateFlow {
    fn offer(&self) -> Option<&Offer> {
        match &self.result {
            Some(CheckResult {
                outcome: CheckOutcome::Offer(offer),
                ..
            }) => Some(offer),
            _ => None,
        }
    }
    fn downloading(&self) -> bool {
        matches!(
            self.transfer.phase,
            UpdateDownloadPhase::Downloading | UpdateDownloadPhase::Paused
        )
    }
    /// Java `inFlight`, with a paused transfer counted as still running.
    fn busy(&self) -> bool {
        self.active_check.is_some()
            || self.active_download.is_some()
            || self.transfer.phase == UpdateDownloadPhase::Paused
            || self.installing
    }
    fn next_id(&mut self) -> u64 {
        self.next_task += 1;
        self.next_task
    }
    /// The state without a check or offer (Java `new State(false, null, null, null)`).
    fn clear(&mut self) {
        self.checking = false;
        self.origin = None;
        self.channel = None;
        self.result = None;
        self.transfer = Transfer::default();
    }
    fn remind(&mut self) {
        if !self.reminded {
            self.reminded = true;
            self.show_offer += 1;
        }
    }
}

impl Workbench {
    /// The running client, and where packages are prepared. Takes this run's automatic policy
    /// from the saved settings (Java `captureStartupPolicy`, once, before any control shows).
    pub fn set_update_installation(&mut self, installed: InstalledApp, staging: PathBuf) {
        let u = &mut self.update;
        u.installed = installed;
        u.staging = staging;
        if u.startup_captured {
            return;
        }
        u.startup_captured = true;
        let settings = self.config.update.normalized();
        u.automatic_check = settings.auto_check;
        u.automatic_download = settings.auto_download;
        u.startup = settings.auto_check.then_some(settings.channel);
    }

    /// The `AP` value of records the workbench saves by itself (automatic analysis, matches,
    /// 人机对弈, contribution games): [`record_application`] of the running client.
    pub(crate) fn record_application(&self) -> String {
        record_application(&self.update.installed.version)
    }

    /// The previous run closed to hand an update over, and it did not happen (the platform
    /// adapter learns this at start): the Windows installer did not start, the portable folder's
    /// files could not be replaced, or the program closed while the system package manager was
    /// installing a deb, which then did not install it. The program is unchanged except for
    /// [`UpdateError::Unrecovered`], [`UpdateError::UnrecoveredWorkFolder`] and
    /// [`UpdateError::PackageUnfinished`]; the prepared package
    /// stays for another 立即更新. `location` is the link or junction in the portable program's
    /// folder where the update stopped.
    pub fn update_handover_failed_last_run(&mut self, error: UpdateError, location: Option<String>) {
        self.update.handover_failed = Some((error, location));
    }

    /// The main window is ready: 启动时自动检查更新 starts its one check (`applicationReady`).
    pub fn update_application_ready(&mut self) -> UpdateStep {
        let u = &mut self.update;
        if u.startup_consumed {
            return UpdateStep::default();
        }
        u.startup_consumed = true;
        match u.startup.take() {
            Some(channel) => self.start_update_check(UpdateOrigin::Automatic, channel),
            None => UpdateStep::default(),
        }
    }

    pub fn update(&mut self, op: UpdateCommand) -> Result<UpdateStep, ApiError> {
        Ok(match op {
            UpdateCommand::Settings { settings } => self.set_update_settings(settings)?,
            UpdateCommand::Check => {
                let channel = self.config.update.channel;
                self.start_update_check(UpdateOrigin::Manual, channel)
            }
            UpdateCommand::Update { offer } if offer == self.update.result_id => self.start_update_download(true),
            UpdateCommand::Update { .. } => UpdateStep::default(),
            UpdateCommand::TogglePause => self.toggle_update_pause(),
            UpdateCommand::Cancel => self.cancel_update_download(),
            UpdateCommand::Retry => {
                let manual = self.update.manual_download;
                self.start_update_download(manual)
            }
        })
    }

    /// Java `UpdatePreferences.persistAutoCheck` / `persistAutoDownload` and
    /// `CheckUpdateDialog.persistSelection`.
    fn set_update_settings(&mut self, settings: UpdateSettings) -> Result<UpdateStep, ApiError> {
        let old = self.config.update;
        let next = settings.normalized();
        if next == old {
            return Ok(UpdateStep::default());
        }
        self.commit_config(|c| c.update = next)?;
        self.update_settings_replaced(old);
        Ok(UpdateStep::changed())
    }

    /// The saved update settings changed from `old` (the page, or a Java import): turning an
    /// automatic option off, or changing the channel, withdraws this run's automatic work at once.
    /// Turning one on waits for the next start.
    pub(super) fn update_settings_replaced(&mut self, old: UpdateSettings) {
        let next = self.config.update;
        if (old.auto_check && !next.auto_check) || old.channel != next.channel {
            self.invalidate_automatic_update();
        } else if old.auto_download && !next.auto_download {
            self.update.automatic_download = false;
            let u = &self.update;
            if u.origin == Some(UpdateOrigin::Automatic) && !u.manual_download && u.downloading() {
                self.cancel_update_download();
            }
        }
    }

    /// Java `invalidateAutomatic`: this run's automatic check and download end; a manual check,
    /// or a package 立即更新 asked for, is left alone.
    fn invalidate_automatic_update(&mut self) {
        let u = &mut self.update;
        u.automatic_check = false;
        u.automatic_download = false;
        u.startup = None;
        if u.origin != Some(UpdateOrigin::Automatic) || u.manual_download {
            return;
        }
        if let Some(active) = &u.active_download {
            active.cancel.store(true, Ordering::Release);
        }
        u.prepared = None;
        u.invalidated = true;
        u.resume_pending = false;
        let checking = u.active_check.is_some();
        u.clear();
        u.checking = checking;
        u.origin = Some(UpdateOrigin::Automatic);
    }

    fn start_update_check(&mut self, origin: UpdateOrigin, channel: UpdateChannel) -> UpdateStep {
        if self.update.busy() {
            return UpdateStep::default();
        }
        let route = self.download_route();
        let fallback = self.manifest_fallback();
        // The website mirror is an official address of 正式 under 自动 alone: 仅 GitHub, a chosen
        // accelerator and a custom address read the GitHub pointers only.
        let mirror = (route == DownloadRoute::Official).then(|| self.project_mirror().stable_manifest()).flatten();
        let accepted = self.accepted_releases();
        let id = self.update.next_id();
        let u = &mut self.update;
        u.invalidated = false;
        u.prepared = None;
        u.manual_download = false;
        u.clear();
        u.origin = Some(origin);
        u.channel = Some(channel);
        let accepted = match accepted {
            Ok(accepted) => accepted,
            Err(note) => {
                u.result = Some(CheckResult::of(CheckOutcome::Failed(FailureKind::Record)));
                u.result_id = id;
                return UpdateStep { changed: true, notes: vec![note], ..UpdateStep::default() };
            }
        };
        u.active_check = Some(id);
        u.checking = true;
        let check = ManifestCheck { installed: u.installed.clone(), channel, route, fallback, mirror, accepted };
        UpdateStep::task(Some(UpdateTask::Check(UpdateCheckJob { id, check })))
    }

    /// The record of accepted releases, or the log line saying why it cannot be read.
    fn accepted_releases(&self) -> Result<AcceptedReleases, UpdateNote> {
        let path = self.storage.update_releases_file();
        AcceptedReleases::load(&path).map_err(|e| {
            UpdateNote::Warning(format!("update check: the record of accepted releases {} cannot be read: {e}", path.display()))
        })
    }

    /// The finished check `id` (Java `complete`), judged against the record of accepted releases
    /// as it is now: an offer from 启动时自动检查更新 is prepared when 自动下载更新 is on, else
    /// shown once; a manual check's offer is shown.
    pub fn complete_update_check(&mut self, id: u64, found: Discovery) -> UpdateStep {
        let u = &mut self.update;
        if u.active_check != Some(id) {
            return UpdateStep::default();
        }
        u.active_check = None;
        u.checking = false;
        if u.origin == Some(UpdateOrigin::Automatic) && u.invalidated {
            u.clear();
            return UpdateStep::changed();
        }
        let (result, notes) = self.settle_update_check(found);
        let u = &mut self.update;
        u.result = Some(result);
        u.result_id = id;
        let mut step = if u.offer().is_none() {
            UpdateStep::changed()
        } else if u.origin == Some(UpdateOrigin::Automatic) && u.automatic_download {
            self.start_update_download(false)
        } else {
            if u.origin == Some(UpdateOrigin::Automatic) {
                u.remind();
            } else {
                u.show_offer += 1;
            }
            UpdateStep::changed()
        };
        step.notes = notes;
        step
    }

    /// What `found` comes to against the record of accepted releases now. A check that accepts a
    /// newer release saves the record first, holding its lock from reading to saving; when the
    /// record cannot be locked, read or saved, the check fails and nothing it found is used.
    fn settle_update_check(&self, found: Discovery) -> (CheckResult, Vec<UpdateNote>) {
        let failed = || CheckResult::of(CheckOutcome::Failed(FailureKind::Record));
        let path = self.storage.update_releases_file();
        let _lock = match AcceptedReleases::lock(&path) {
            Ok(lock) => lock,
            Err(e) => {
                let note = format!("update check: the record of accepted releases {} cannot be locked: {e}", path.display());
                return (failed(), vec![UpdateNote::Warning(note)]);
            }
        };
        let accepted = match self.accepted_releases() {
            Ok(accepted) => accepted,
            Err(note) => return (failed(), vec![note]),
        };
        let (result, next) = found.settle(&accepted);
        let mut notes = vec![UpdateNote::Info(format!("update check: {}", result.outcome))];
        if next != accepted {
            if let Err(e) = next.save(&path) {
                notes.push(UpdateNote::Warning(format!(
                    "update check: the record of accepted releases {} cannot be saved, so the result is not used: {e}",
                    path.display()
                )));
                return (failed(), notes);
            }
            for (channel, before, after) in [("stable", &accepted.stable, &next.stable), ("beta", &accepted.beta, &next.beta)] {
                if let Some(after) = after.as_ref().filter(|_| before != after) {
                    notes.push(UpdateNote::Info(format!("update check: accepted {channel} release #{}", after.sequence)));
                }
            }
        }
        (result, notes)
    }

    /// Java `startDownload(expected, completeWhenReady)`: `install` is 立即更新's authority to
    /// install once prepared.
    fn start_update_download(&mut self, install: bool) -> UpdateStep {
        let u = &mut self.update;
        if u.busy() || u.offer().is_none() {
            return UpdateStep::default();
        }
        if u.transfer.phase == UpdateDownloadPhase::Ready {
            if !install {
                return UpdateStep::default();
            }
            u.manual_download = true;
            return self.install_prepared_update();
        }
        u.manual_download = install;
        u.invalidated = false;
        u.prepared = None;
        u.transfer = Transfer {
            phase: UpdateDownloadPhase::Downloading,
            ..Transfer::default()
        };
        self.launch_update_download()
    }

    /// A transfer for the current offer, continuing a partial file left by an earlier one, from
    /// the package's addresses in the order the settings give now.
    fn launch_update_download(&mut self) -> UpdateStep {
        let download_settings = self.config.download.clone();
        let download_sites = self.download_sites();
        let mirror = self.project_mirror().clone();
        let id = self.update.next_id();
        let u = &mut self.update;
        let Some(offer) = u.offer().cloned() else {
            return UpdateStep::default();
        };
        // A 正式 release's package is also on the website mirror once that is approved; the plan
        // keeps such an address under 自动 alone.
        let mut mirrors = offer.asset.mirrors.clone();
        if !offer.release.prerelease {
            mirrors.extend(mirror.release_package(&offer.release.version, &offer.asset.url));
        }
        let plan = DownloadPlan::build(&offer.asset.url, &mirrors, &download_settings, &download_sites);
        let cancel = Arc::new(AtomicBool::new(false));
        u.active_download = Some(ActiveDownload {
            id,
            cancel: cancel.clone(),
        });
        u.transfer.verifying = false;
        u.transfer.error = None;
        u.transfer.detail = None;
        u.transfer.source_failure = None;
        u.transfer.local_failure = None;
        u.transfer.bytes_per_sec = None;
        u.transfer.eta_secs = None;
        u.transfer.source = None;
        u.transfer.switched = None;
        let job = UpdateDownloadJob {
            id,
            dir: u.staging.join(offer.release.version.to_string()),
            spec: DownloadSpec {
                urls: plan.urls(),
                file_name: offer.asset.file_name(),
                size: Some(offer.asset.size),
                sha256: None,
            },
            plan,
            offer,
            cancel,
        };
        UpdateStep::task(Some(UpdateTask::Download(job)))
    }

    /// Applies the current route cache and Automatic cooldowns to `job.plan` under the active
    /// network environment, returning the effective plan, hints, and the epoch/environment pair
    /// needed to commit [`Self::record_update_download_route`].
    pub fn prepare_update_download_route(
        &mut self,
        job: &UpdateDownloadJob,
    ) -> (DownloadPlan, RoutePlanHints, u64, NetworkEnvironment) {
        let now = self.resources.route_clock.now();
        let (effective, hints) = self.resources.route_memory.prepare_plan(&job.plan, now);
        let epoch = self.resources.route_memory.epoch();
        let env = self.resources.route_memory.environment().clone();
        (effective, hints, epoch, env)
    }

    /// Commits an update package download's [`RouteObservation`] when `id` is still the active,
    /// non-invalidated, non-cancelled transfer and the network environment has not changed.
    pub fn record_update_download_route(
        &mut self,
        id: u64,
        obs: &RouteObservation,
        started_epoch: u64,
        started_env: &NetworkEnvironment,
    ) -> bool {
        let active = self.update.active_download.as_ref().is_some_and(|a| a.id == id);
        // 继续 pressed before the paused transfer's worker ended: that worker was stopped too.
        if !active
            || self.update.invalidated
            || self.update.resume_pending
            || matches!(
                self.update.transfer.phase,
                UpdateDownloadPhase::Paused | UpdateDownloadPhase::Cancelled
            )
        {
            return false;
        }
        let now = self.resources.route_clock.now();
        self.resources
            .route_memory
            .record_download(obs, started_epoch, started_env, now)
    }

    /// Download progress of transfer `id`. Returns whether the view changed.
    pub fn update_download_progress(&mut self, id: u64, bytes: u64, total: Option<u64>) -> bool {
        self.update_download_transfer_progress(id, &DownloadProgress::bytes_only(bytes, total))
    }

    /// Rich transfer progress of update download `id`. Returns whether the view changed.
    pub fn update_download_transfer_progress(&mut self, id: u64, p: &DownloadProgress) -> bool {
        let u = &mut self.update;
        if u.active_download.as_ref().is_none_or(|a| a.id != id) || u.transfer.phase != UpdateDownloadPhase::Downloading
        {
            return false;
        }
        let t = &mut u.transfer;
        t.started = true;
        t.bytes = p.bytes;
        t.total = p.total.unwrap_or(t.total);
        t.verifying = false;
        if p.source.is_some() {
            t.source = p.source.clone();
        }
        t.bytes_per_sec = p.bytes_per_sec;
        t.eta_secs = p.eta_secs;
        if p.switched.is_some() {
            t.switched = p.switched.clone();
        }
        true
    }

    /// Transfer `id` is complete and its signature is being checked.
    pub fn update_download_verifying(&mut self, id: u64) -> bool {
        let u = &mut self.update;
        if u.active_download.as_ref().is_none_or(|a| a.id != id) {
            return false;
        }
        u.transfer.verifying = true;
        u.transfer.bytes = u.transfer.total.max(u.transfer.bytes);
        u.transfer.bytes_per_sec = None;
        u.transfer.eta_secs = None;
        true
    }

    /// The end of transfer `id`: the verified package, or the failure (`None`: it was stopped).
    pub fn complete_update_download(&mut self, id: u64, result: Result<PathBuf, Option<DownloadFailure>>) -> UpdateStep {
        let u = &mut self.update;
        if u.active_download.as_ref().is_none_or(|a| a.id != id) {
            return UpdateStep::default();
        }
        u.active_download = None;
        u.transfer.verifying = false;
        u.transfer.bytes_per_sec = None;
        u.transfer.eta_secs = None;
        if u.invalidated {
            u.clear();
            return UpdateStep::changed();
        }
        match result {
            Err(_) if u.resume_pending => {
                u.resume_pending = false;
                return self.launch_update_download();
            }
            // Paused or cancelled: the phase the user chose stays.
            Err(_)
                if matches!(
                    u.transfer.phase,
                    UpdateDownloadPhase::Paused | UpdateDownloadPhase::Cancelled
                ) => {}
            Err(None) => u.transfer.phase = UpdateDownloadPhase::Cancelled,
            Err(Some(failure)) => {
                u.transfer.phase = UpdateDownloadPhase::Failed;
                u.transfer.error = Some(failure.error);
                u.transfer.source_failure = failure.last;
                u.transfer.local_failure = failure.local;
            }
            Ok(_) if u.transfer.phase == UpdateDownloadPhase::Cancelled => {}
            Ok(path) => {
                u.resume_pending = false;
                u.prepared = Some(path);
                u.transfer.phase = UpdateDownloadPhase::Ready;
                u.transfer.bytes = u.transfer.total;
                if u.manual_download {
                    return self.install_prepared_update();
                }
                u.remind();
            }
        }
        UpdateStep::changed()
    }

    /// Java `togglePause`. Pausing stops the transfer and keeps what arrived; 继续 continues it.
    fn toggle_update_pause(&mut self) -> UpdateStep {
        let u = &mut self.update;
        match u.transfer.phase {
            UpdateDownloadPhase::Downloading => {
                if let Some(active) = &u.active_download {
                    active.cancel.store(true, Ordering::Release);
                }
                u.resume_pending = false;
                u.transfer.phase = UpdateDownloadPhase::Paused;
                u.transfer.bytes_per_sec = None;
                u.transfer.eta_secs = None;
                UpdateStep::changed()
            }
            UpdateDownloadPhase::Paused => {
                u.transfer.phase = UpdateDownloadPhase::Downloading;
                if u.active_download.is_some() {
                    u.resume_pending = true;
                    return UpdateStep::changed();
                }
                self.launch_update_download()
            }
            _ => UpdateStep::default(),
        }
    }

    /// Java `cancelDownload`: the transfer stops; its partial file stays for 继续.
    fn cancel_update_download(&mut self) -> UpdateStep {
        let u = &mut self.update;
        if !u.downloading() {
            return UpdateStep::default();
        }
        if let Some(active) = &u.active_download {
            active.cancel.store(true, Ordering::Release);
        }
        u.resume_pending = false;
        u.prepared = None;
        u.transfer.phase = UpdateDownloadPhase::Cancelled;
        u.transfer.bytes_per_sec = None;
        u.transfer.eta_secs = None;
        UpdateStep::changed()
    }

    /// Java `applyPrepared`. A package whose release is no longer the one accepted for its channel
    /// (another window's check accepted a later manifest, which may withdraw it) is not handed
    /// over: the program checks again, and that result replaces the offer.
    fn install_prepared_update(&mut self) -> UpdateStep {
        let u = &self.update;
        let (Some(path), Some(offer)) = (u.prepared.clone(), u.offer().cloned()) else {
            return UpdateStep::default();
        };
        if u.transfer.phase != UpdateDownloadPhase::Ready || u.invalidated || u.busy() {
            return UpdateStep::default();
        }
        if !self.still_accepted(&offer) {
            let channel = self.config.update.channel;
            return self.start_update_check(UpdateOrigin::Manual, channel);
        }
        let u = &mut self.update;
        u.installing = true;
        u.transfer.error = None;
        u.transfer.detail = None;
        u.transfer.source_failure = None;
        u.transfer.local_failure = None;
        let form = u.installed.form;
        UpdateStep::task(Some(UpdateTask::Install(UpdateInstallJob { offer, form, path })))
    }

    /// Whether `offer`'s release is the one the record of accepted releases holds for its channel.
    fn still_accepted(&self, offer: &Offer) -> bool {
        let release = &offer.release;
        let channel = if release.prerelease { UpdateChannel::Beta } else { UpdateChannel::Stable };
        self.accepted_releases()
            .is_ok_and(|a| a.get(channel).is_some_and(|r| r.sequence == release.sequence && r.sha256 == release.digest))
    }

    /// The handover failed and the installed program is unchanged. A package that no longer
    /// verifies is discarded; otherwise it stays ready for another try. `detail` is the system's
    /// own account of the failure, shown with it.
    pub fn update_install_failed(&mut self, error: UpdateError, detail: Option<String>) -> bool {
        let u = &mut self.update;
        if !u.installing {
            return false;
        }
        u.installing = false;
        u.transfer.error = Some(error);
        u.transfer.detail = detail;
        u.transfer.source_failure = None;
        u.transfer.local_failure = None;
        if error == UpdateError::Integrity {
            u.prepared = None;
            u.transfer.phase = UpdateDownloadPhase::Failed;
        }
        true
    }

    /// 查看 Release of the current offer.
    pub fn update_release_page(&self) -> Option<String> {
        self.update.offer().and_then(|o| o.release.notes_url.clone())
    }

    pub(super) fn update_view(&self) -> UpdateView {
        let u = &self.update;
        let result = u.result.as_ref().map(|r| {
            let (outcome, failure) = match &r.outcome {
                CheckOutcome::UnavailableBuild => (UpdateOutcome::UnavailableBuild, None),
                CheckOutcome::SigningNotConfigured => (UpdateOutcome::SigningNotConfigured, None),
                CheckOutcome::UnsupportedForm => (UpdateOutcome::UnsupportedForm, None),
                CheckOutcome::NoUpdate => (UpdateOutcome::NoUpdate, None),
                CheckOutcome::Unconfirmed(_) => (UpdateOutcome::Unconfirmed, None),
                CheckOutcome::NoPackage => (UpdateOutcome::NoPackage, None),
                CheckOutcome::Offer(_) => (UpdateOutcome::Offer, None),
                CheckOutcome::Failed(kind) => (UpdateOutcome::Failed, Some(*kind)),
                CheckOutcome::Conflict => (UpdateOutcome::Conflict, None),
            };
            UpdateResultView {
                outcome,
                failure,
                unconfirmed: match r.outcome {
                    CheckOutcome::Unconfirmed(why) => Some(why),
                    _ => None,
                },
                channel: u.channel.unwrap_or_default(),
                stable_candidate_failed: r.stable_failure.is_some(),
                beta_candidate_failed: r.beta_failure.is_some(),
                offer: u.offer().map(|o| UpdateOfferView {
                    id: u.result_id,
                    version: display_version(&o.release.version),
                    current_version: display_version(&u.installed.version),
                    form: u.installed.form,
                    asset_name: o.asset.file_name(),
                    size: o.asset.size,
                    notes_url: o.release.notes_url.clone(),
                }),
            }
        });
        let t = &u.transfer;
        UpdateView {
            current_version: display_version(&u.installed.version),
            settings: self.config.update,
            auto_check_active: u.automatic_check,
            auto_download_active: u.automatic_download,
            checking: u.checking,
            busy: u.busy(),
            origin: u.origin,
            result,
            download: UpdateDownloadView {
                phase: t.phase,
                bytes: t.bytes,
                total: t.total,
                started: t.started,
                verifying: t.verifying,
                error: t.error,
                detail: t.detail.clone(),
                source_failure: t.source_failure,
                local_failure: t.local_failure,
                source: t.source.clone(),
                bytes_per_sec: t.bytes_per_sec,
                eta_secs: t.eta_secs,
                switched: t.switched.clone(),
            },
            remind: u.show_offer,
            installing: u.installing,
            handover_failed: u.handover_failed.as_ref().map(|(error, _)| *error),
            handover_location: u.handover_failed.as_ref().and_then(|(_, location)| location.clone()),
        }
    }
}

//! Single writer for resource task identity, confirmation plans and persisted profiles.
use super::Workbench;
use crate::{
    api::{
        ApiError, EngineStatusView, OfficialWeightView, ResourceAccelerationView, ResourceCommand, ResourceEngineChoice,
        ResourceItem, ResourceOperation, ResourceOutcome, ResourcePlanView, ResourceRepairView, ResourceResult,
        ResourceSetupView, ResourceTaskView, ResourcesView, SetupTargetView, WeightPresence,
    },
    engine::{
        command_line::{named_file, CommandFile},
        diagnosis::HostSystem,
        gtp::split_command,
        profile::{EngineProfile, EngineSettings, EngineStartup},
        runtime::{InstanceId, Phase},
    },
    resources as r,
    settings::{DownloadSettings, DownloadSource, NetworkSettings, ProxyMode, Storage},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

/// Catalog model of the 快速曲线轻量模型 (Java `TRANSFORMER_LIGHTWEIGHT_MODEL`).
pub(super) const QUICK_MODEL: &str = "b10-lightweight";
pub(super) const HUMAN_SL_MODEL: &str = "humansl-b18c384nbt-v0";

struct Active {
    id: u64,
    cancel: Arc<AtomicBool>,
    excluded: Arc<Mutex<Vec<PathBuf>>>,
    view: ResourceTaskView,
    operation: ResourceOperation,
    success_key: &'static str,
    /// Size/SHA-256 mismatch message: weights keep Java's weight key, engine packages say package.
    integrity_key: &'static str,
    route_epoch: u64,
    network_env: r::NetworkEnvironment,
}
struct ActiveSpeedTest {
    id: u64,
    cancel: Arc<AtomicBool>,
    route_epoch: u64,
    network_env: r::NetworkEnvironment,
}
#[derive(PartialEq)]
struct WeightLaunch {
    program: Option<same_file::Handle>,
    model: Option<same_file::Handle>,
    other_files: Vec<(PathBuf, Option<same_file::Handle>)>,
}

impl WeightLaunch {
    // A bare name is searched on PATH by Command, not opened in the app's directory.
    // Resolve once per lookup so both receipt checks and the preview use the same file.
    fn program(spec: &crate::engine::gtp::LaunchSpec) -> PathBuf {
        let program = Path::new(&spec.program);
        let cwd = spec.working_dir.as_deref().unwrap_or(Path::new(""));
        if program.is_absolute() || program.parent() != Some(Path::new("")) {
            return cwd.join(program);
        }
        let Some(path) = std::env::var_os("PATH") else { return program.to_owned() };
        #[cfg(windows)]
        let program = if program.extension().is_none() { program.with_extension("exe") } else { program.to_owned() };
        let mut dirs = std::env::split_paths(&path);
        dirs.find_map(|dir| {
            let candidate = cwd.join(dir).join(&program);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if candidate.metadata().ok()?.permissions().mode() & 0o111 == 0 { return None; }
            }
            candidate.is_file().then_some(candidate)
        }).unwrap_or_else(|| PathBuf::from(&spec.program))
    }
}

struct Plan {
    id: u64,
    snapshot: Vec<EngineProfile>,
    value: r::SetupPlan,
    choice: r::SetupChoice,
    weight_launch: Option<WeightLaunch>,
}
/// What an engine's command names on this computer (`Workbench::profile_files`).
#[derive(Default)]
struct SetupFiles {
    executable: Option<String>,
    weight: Option<String>,
    model_name: Option<String>,
    config: Option<String>,
}
pub(super) struct ResourceFlow {
    revision: u64,
    sent: Option<u64>,
    next: u64,
    store: r::ResourceStore,
    catalog: r::Catalog,
    /// The system engines start on (`Workbench::set_host_system`).
    host: HostSystem,
    active: Option<Active>,
    plan: Option<Plan>,
    view: ResourcesView,
    verified: BTreeMap<String, r::EngineValidation>,
    /// Processes launched before their executable was replaced cannot verify the new files.
    superseded: Vec<InstanceId>,
    projected_profiles: Vec<EngineProfile>,
    /// The foreground engine's profile and whether it is ready (the engine status follows both).
    projected_foreground: Option<(String, bool)>,
    weight_headers: BTreeMap<String, String>,
    cuda_verified: Option<(String, String, String)>,
    projected_startup: Option<EngineStartup>,
    projected_version: Option<String>,
    pub(super) human_sl_verified: std::sync::Mutex<BTreeMap<PathBuf, super::humansl_model::VerifiedModel>>,
    /// The last loaded katagotraining network list (`WorkbenchView::official_weights` shows it)
    /// and how many lists have loaded.
    online: Vec<r::RemoteWeight>,
    online_revision: u64,
    /// What the official table last sent was made from.
    official_sent: Option<OfficialKey>,
    /// The official list load in flight.
    remote_load: Option<u64>,
    /// The accelerators 下载源 offers ([`r::builtin_download_sites`], or an acceptance build's).
    sites: Vec<r::DownloadSite>,
    /// The project's website mirror and the parts of it approved ([`r::ProjectMirror::builtin`],
    /// or an acceptance build's).
    mirror: r::ProjectMirror,
    /// Independent manual download speed test run (高级选项), never sharing `active` download state.
    speed_test_active: Option<ActiveSpeedTest>,
    /// Short-lived preferred download route cache and per-source Automatic cooldown tracker.
    pub(super) route_memory: r::RouteMemory,
    /// Shared monotonic clock for route cache and cooldown timestamps (replaceable in tests).
    pub(super) route_clock: Arc<dyn r::ProbeClock + Send + Sync>,
}
impl ResourceFlow {
    /// Replacing files invalidates only their own previous check, even if no new answer arrived.
    fn invalidate_install(&mut self, exe: &str) {
        let replaced = |path: &str| same_local_file(Path::new(path), Path::new(exe));
        self.verified.retain(|path, _| !replaced(path));
        self.view.retryable_cuda.retain(|path| !replaced(path));
        if self.cuda_verified.as_ref().is_some_and(|(program, _, _)| replaced(program)) {
            self.cuda_verified = None;
        }
        if self.view.verification_executable.as_deref().is_some_and(replaced) {
            self.view.verification_executable = None;
            self.view.verification = None;
            self.view.cuda_probe = None;
        }
    }

    pub(super) fn new(storage: &Storage, network: &NetworkSettings) -> Self {
        let catalog = r::Catalog::embedded().expect("embedded resource catalog");
        let view = ResourcesView {
            packages: catalog.assets.values().cloned().collect(),
            models: catalog.models.values().filter(|m| m.analysis).cloned().collect(),
            package_urls: catalog
                .assets
                .values()
                .map(|a| (a.id.clone(), catalog.asset_url(a).expect("trusted catalog asset")))
                .collect(),
            model_urls: catalog
                .models
                .values()
                .map(|m| (m.id.clone(), catalog.model_url(m)))
                .collect(),
            remote_status: "idle".into(),
            ..Default::default()
        };
        let mut view = view;
        let store = r::ResourceStore::new(&storage.resources_dir);
        view.acceleration = acceleration(&store, &catalog, None, &[]).unwrap_or_default();
        Self {
            revision: 1,
            sent: None,
            next: 0,
            store,
            catalog,
            host: HostSystem::default(),
            active: None,
            plan: None,
            view,
            verified: BTreeMap::new(),
            superseded: Vec::new(),
            cuda_verified: None,
            projected_profiles: Vec::new(),
            projected_foreground: None,
            weight_headers: BTreeMap::new(),
            projected_startup: None,
            projected_version: None,
            human_sl_verified: Default::default(),
            online: Vec::new(),
            online_revision: 0,
            official_sent: None,
            remote_load: None,
            sites: r::builtin_download_sites(),
            mirror: r::ProjectMirror::builtin(),
            speed_test_active: None,
            route_memory: r::RouteMemory::new(r::NetworkEnvironment::from_settings(network)),
            route_clock: Arc::new(r::MonotonicClock::new()),
        }
    }
    pub(super) fn store(&self) -> &r::ResourceStore {
        &self.store
    }
    pub(super) fn catalog(&self) -> &r::Catalog {
        &self.catalog
    }
}
impl Drop for ResourceFlow {
    fn drop(&mut self) {
        if let Some(t) = &self.active {
            t.cancel.store(true, Ordering::Release);
        }
        if let Some(s) = &self.speed_test_active {
            s.cancel.store(true, Ordering::Release);
        }
    }
}
/// An immutable off-lock manual speed test run and its cancellation token.
#[derive(Clone)]
pub struct SpeedTestJob {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
    pub target: r::ProbeTarget,
    pub candidates: Vec<r::SpeedTestCandidate>,
    pub max_bytes: u64,
    pub network: NetworkSettings,
}
/// The saved command keeps its original spelling. For display, resolve `..` through the OS:
/// it may follow a link anywhere in the preceding directory chain.
fn weight_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    if path.components().any(|c| c == std::path::Component::ParentDir) {
        if let Ok(resolved) = path.canonicalize() {
            let mut short = PathBuf::new();
            for part in path.components() {
                if part == std::path::Component::ParentDir { short.pop(); } else { short.push(part); }
            }
            if short != resolved && same_local_file(&short, &resolved) {
                return std::borrow::Cow::Owned(short);
            }
            return std::borrow::Cow::Owned(resolved);
        }
    }
    std::borrow::Cow::Borrowed(path)
}

/// One lookup per file per projection. Keep the path too: even a missing model can be assigned.
struct WeightFiles {
    paths: Vec<PathBuf>,
    files: Vec<same_file::Handle>,
}
impl WeightFiles {
    fn new(paths: Vec<PathBuf>) -> Self {
        let files = paths.iter().filter_map(|p| Self::identity(p)).collect();
        Self { paths, files }
    }
    fn identity(path: &Path) -> Option<same_file::Handle> {
        if !path.is_file() { return None; }
        same_file::Handle::from_path(path).ok()
    }
    fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|p| p == path)
            || !self.files.is_empty() && Self::identity(path).is_some_and(|id| self.files.contains(&id))
    }
}

fn same_local_file(a: &Path, b: &Path) -> bool {
    a == b || (a.is_absolute() && b.is_absolute() && a.is_file() && b.is_file()
        && same_file::is_same_file(a, b).unwrap_or(false))
}

/// An off-lock operation with live cancellation and model exclusions.
#[derive(Clone)]
pub struct ResourceJob {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
    pub operation: ResourceCommand,
    pub store: r::ResourceStore,
    pub catalog: r::Catalog,
    pub host: HostSystem,
    pub machine: Option<r::MachineFacts>,
    pub online: Vec<r::RemoteWeight>,
    pub active_executable: Option<(String, String)>,
    pub current_weight: Option<String>,
    // Candidate files for the off-lock CUDA probe, captured from the same catalog.
    setup_weights: Vec<String>,
    excluded: Arc<Mutex<Vec<PathBuf>>>,
    installed_asset: Option<String>,
    /// Where engine packages and the catalog's weights come from: 下载源 as it was when the task
    /// started.
    pub route: r::DownloadRoute,
    /// Captured 下载源 settings when the task started.
    pub download: DownloadSettings,
    /// Captured admitted accelerator sites when the task started.
    pub download_sites: Vec<r::DownloadSite>,
    /// The website mirror as it was when the task started: HumanSL's second official address.
    pub mirror: r::ProjectMirror,
    /// Snapshot of route cache & cooldowns when the task started.
    pub route_memory: r::RouteMemory,
    /// Environment epoch when the task started (prevents stale backfill after network/proxy changes).
    pub route_epoch: u64,
    /// Network and proxy environment captured when the task started.
    pub network_env: r::NetworkEnvironment,
    /// Shared monotonic clock for evaluating cache/cooldown expiry.
    pub route_clock: Arc<dyn r::ProbeClock + Send + Sync>,
}
/// An off-lock result. Only complete_resource_task may admit it into application state.
#[derive(Default)]
pub struct ResourceCompletion {
    pub machine: Option<r::MachineFacts>,
    pub inventory: r::ResourceInventory,
    pub validation: Option<(String, r::EngineValidation)>,
    pub cuda: Option<r::CudaProbeResult>,
    pub cuda_verified: Option<(String, String, String)>,
    pub chosen: Option<(ResourceEngineChoice, String)>,
    pub acceleration: Vec<ResourceAccelerationView>,
    pub cache_bytes: Option<u64>,
    pub weight_headers: BTreeMap<String, String>,
    pub runtime_present: bool,
    /// The 快速曲线轻量模型 file a download installed.
    pub quick_model: Option<String>,
    pub human_sl_model: Option<String>,
}
/// How an off-lock job ended: its result and, when it stopped or failed, the NVIDIA rows read from
/// the disk afterwards, off-lock too (a stopped download keeps its part to resume, and 清理 TensorRT
/// 缓存 can remove it at once).
pub struct ResourceRun {
    pub result: r::ResourceResult<ResourceCompletion>,
    /// Package commits survive a later failure or cancellation of the same repair.
    pub replaced: Vec<PathBuf>,
    pub acceleration: Option<Vec<ResourceAccelerationView>>,
    /// Every download address the task tried, with why it was given up (`None`: it delivered),
    /// for the log.
    pub sources: Vec<(String, Option<String>)>,
    /// The addresses of the download (or NVIDIA manifest read) the task failed in, when it failed
    /// while downloading: only such a failure is told as the addresses' or this computer's, and
    /// only a GitHub file's follows the download source. `None` for a failure after the files
    /// arrived (installing, checking) or in a task that downloads nothing.
    pub failed_download: Option<Vec<String>>,
    /// Structured sanitized probe and source-switch events for diagnostics logs.
    pub events: Vec<String>,
    /// Pure route observations from adaptive downloads in this job, committed only if the
    /// network/proxy environment has not changed since the job started.
    pub route_observations: Vec<r::RouteObservation>,
}
impl From<r::ResourceResult<ResourceCompletion>> for ResourceRun {
    fn from(result: r::ResourceResult<ResourceCompletion>) -> Self {
        Self {
            result,
            replaced: Vec::new(),
            acceleration: None,
            sources: Vec::new(),
            failed_download: None,
            events: Vec::new(),
            route_observations: Vec::new(),
        }
    }
}
fn refused(key: &str) -> ResourceResult {
    ResourceResult::Refused {
        message_key: key.into(),
    }
}
impl Workbench {
    /// The system engines start on, read through [`HostSystem::detect`] (or given by a test):
    /// from now on a packaged engine that needs a newer macOS, or a packaged Windows NVIDIA
    /// engine without its runtime, is refused at every start (Java
    /// `configureBundledProcessBuilder`, `ensureBundledRuntimeReady`) and by 校验引擎. The NVIDIA
    /// rows count the runtime files in the folders the Windows loader searches from now on too.
    pub fn set_host_system(&mut self, mut host: HostSystem) {
        host.nvidia_runtime = Some(self.resources.store.runtime_dir());
        self.engines.set_host_system(host.clone(), self.resources.catalog.clone());
        if let Ok(rows) = acceleration(
            &self.resources.store,
            &self.resources.catalog,
            self.resources.view.machine.as_ref(),
            &host.loader_dirs,
        ) {
            self.resources.view.acceleration = rows;
            self.resources.revision += 1;
        }
        self.resources.host = host;
    }
    pub(crate) fn resource_task_active(&self) -> bool {
        self.resources.active.is_some()
    }
    pub fn cancel_resource_tasks(&mut self) {
        if let Some(t) = &self.resources.active {
            t.cancel.store(true, Ordering::Release);
        }
        if let Some(s) = &self.resources.speed_test_active {
            s.cancel.store(true, Ordering::Release);
        }
    }
    pub fn resource_store(&self) -> r::ResourceStore {
        self.resources.store.clone()
    }
    pub fn resource_network(&self) -> NetworkSettings {
        self.config.network.clone()
    }
    /// Replaces the monotonic clock used by the route cache and cooldown tracker (for deterministic tests).
    pub fn set_route_clock(&mut self, clock: Arc<dyn r::ProbeClock + Send + Sync>) {
        self.resources.route_clock = clock;
    }
    /// Shared monotonic clock backing route cache and cooldown timestamps.
    pub fn route_clock(&self) -> Arc<dyn r::ProbeClock + Send + Sync> {
        self.resources.route_clock.clone()
    }
    /// Read-only access to the current route cache and cooldown state (for tests and diagnostics).
    pub fn route_memory(&self) -> &r::RouteMemory {
        &self.resources.route_memory
    }
    /// Updates the active network and proxy environment snapshot. Any change immediately clears
    /// cached preferred sources and cooldowns and advances the environment epoch so in-flight
    /// downloads or speed tests cannot backfill results.
    pub fn sync_network_environment(&mut self, env: r::NetworkEnvironment) -> bool {
        let had_entries = !self.resources.route_memory.is_empty();
        let changed = self.resources.route_memory.sync_environment(env);
        if changed && had_entries {
            self.log(
                false,
                "download route cache and cooldowns cleared: network or proxy environment changed".into(),
            );
        }
        changed
    }
    pub(super) fn sync_route_proxy(&mut self) -> bool {
        let had_entries = !self.resources.route_memory.is_empty();
        let changed = self.resources.route_memory.sync_proxy(&self.config.network);
        if changed && had_entries {
            self.log(
                false,
                "download route cache and cooldowns cleared: proxy settings changed".into(),
            );
        }
        changed
    }
    /// 下载源 as downloads take it now: engine packages, the catalog's weights and update
    /// manifests and packages. A site this version does not offer, or a custom address in another
    /// format (one saved before the format refused it), downloads from GitHub alone: no request
    /// goes to it, nor to another accelerator in its place.
    pub(super) fn download_route(&self) -> r::DownloadRoute {
        let d = &self.config.download;
        let accelerated = |prefix: Option<String>| prefix.filter(|p| !p.is_empty()).map_or(r::DownloadRoute::Github, r::DownloadRoute::Accelerated);
        match &d.source {
            DownloadSource::Auto => r::DownloadRoute::Official,
            DownloadSource::GithubOnly => r::DownloadRoute::Github,
            DownloadSource::Site { id } => accelerated(self.resources.sites.iter().find(|s| &s.id == id).map(|s| s.prefix.clone())),
            DownloadSource::Custom => accelerated(r::github_accelerator(&d.custom_prefix).ok()),
        }
    }
    /// 自动's third-party accelerators for update manifests
    /// ([`crate::update::ManifestCheck::fallback`]): every site this version offers, read only
    /// when the official addresses do not give a channel's manifest in time. None for the other
    /// choices.
    pub(super) fn manifest_fallback(&self) -> Vec<String> {
        match self.config.download.source {
            DownloadSource::Auto => self.resources.sites.iter().map(|s| s.prefix.clone()).collect(),
            _ => Vec::new(),
        }
    }
    pub(super) fn download_sites(&self) -> Vec<r::DownloadSite> {
        self.resources.sites.clone()
    }
    /// The accelerators 下载源 offers in place of [`r::builtin_download_sites`] (an acceptance
    /// build's local stand-ins). Each prefix must be one [`r::github_accelerator`] accepts.
    pub fn set_download_sites(&mut self, sites: Vec<r::DownloadSite>) {
        self.resources.sites = sites;
        self.resources.revision += 1;
    }
    pub(super) fn project_mirror(&self) -> &r::ProjectMirror {
        &self.resources.mirror
    }
    /// The website mirror in place of [`r::ProjectMirror::builtin`] (an acceptance build's local
    /// stand-in, with the parts it approves). Each root ends in `/`.
    pub fn set_project_mirror(&mut self, mirror: r::ProjectMirror) {
        self.resources.mirror = mirror;
    }
    /// 下载源 as 网络设置 or 检查更新 saves it. `expected` is the setting the sender showed: when it
    /// is no longer the saved one (the other place saved since) nothing is saved, with
    /// `Network.downloadSourceChanged`. The custom address is saved as [`r::github_accelerator`]
    /// accepts it, or refused with its reason; sent back unchanged, a saved one it refuses stays
    /// as it is. 自定义 needs an accepted address (`Network.githubAcceleratorInvalid`), and a site
    /// must be one this version offers (`Network.downloadSiteUnavailable`). A refusal changes
    /// nothing. Only downloads and checks started later take the new setting: one under way, and
    /// an update offer already found, stay as they are.
    pub fn set_download_source(&mut self, next: DownloadSettings, expected: &DownloadSettings) -> Result<ResourceResult, ApiError> {
        let saved = &self.config.download;
        let custom_prefix = if next.custom_prefix == saved.custom_prefix {
            next.custom_prefix
        } else {
            match r::github_accelerator(&next.custom_prefix) {
                Ok(prefix) => prefix,
                Err(key) => return Ok(refused(key)),
            }
        };
        let next = DownloadSettings { source: next.source, custom_prefix };
        if next == *saved {
            return Ok(ResourceResult::Done);
        }
        if expected != saved {
            return Ok(refused("Network.downloadSourceChanged"));
        }
        match &next.source {
            DownloadSource::Custom if !r::github_accelerator(&next.custom_prefix).is_ok_and(|p| !p.is_empty()) => {
                return Ok(refused("Network.githubAcceleratorInvalid"));
            }
            DownloadSource::Site { id } if next.source != saved.source && !self.resources.sites.iter().any(|s| &s.id == id) => {
                return Ok(refused("Network.downloadSiteUnavailable"));
            }
            _ => {}
        }
        self.commit_config(|c| c.download = next)?;
        self.resources.revision += 1;
        Ok(ResourceResult::Done)
    }
    /// Starts a manual speed test for `settings` without saving it, writing files or touching
    /// resource download tasks. Any earlier speed test is cancelled and its late updates ignored.
    pub fn start_download_speed_test(&mut self, settings: DownloadSettings) -> Result<SpeedTestJob, ResourceResult> {
        let target = self
            .resources
            .catalog
            .speed_test_target()
            .map_err(|_| refused("AutoSetup.failed"))?;
        let candidates = r::speed_test_candidates(&settings, &self.resources.sites, &target).map_err(refused)?;
        if let Some(prev) = self.resources.speed_test_active.take() {
            prev.cancel.store(true, Ordering::Release);
        }
        self.resources.next += 1;
        let id = self.resources.next;
        let cancel = Arc::new(AtomicBool::new(false));
        let entries = candidates.iter().map(r::SpeedTestCandidate::pending_entry).collect();
        let route_epoch = self.resources.route_memory.epoch();
        let network_env = self.resources.route_memory.environment().clone();
        self.resources.speed_test_active = Some(ActiveSpeedTest {
            id,
            cancel: cancel.clone(),
            route_epoch,
            network_env,
        });
        self.resources.view.speed_test = Some(r::SpeedTestView {
            run: id,
            running: true,
            cancelling: false,
            sample_file: target.file_name.clone(),
            max_bytes: r::MANUAL_PROBE_BYTES,
            entries,
        });
        self.resources.revision += 1;
        let destinations: Vec<&str> = candidates.iter().map(|c| c.destination.as_str()).collect();
        self.log(
            false,
            format!(
                "download speed test {id} started ({}, max {} bytes): {}",
                target.file_name,
                r::MANUAL_PROBE_BYTES,
                destinations.join(", ")
            ),
        );
        Ok(SpeedTestJob {
            id,
            cancel,
            target,
            candidates,
            max_bytes: r::MANUAL_PROBE_BYTES,
            network: self.config.network.clone(),
        })
    }
    /// Stops the running manual download speed test when `run` matches it.
    pub fn cancel_download_speed_test(&mut self, run: u64) -> ResourceResult {
        let Some(active) = self.resources.speed_test_active.as_ref().filter(|a| a.id == run) else {
            return refused("AutoSetup.taskStale");
        };
        active.cancel.store(true, Ordering::Release);
        if let Some(view) = self.resources.view.speed_test.as_mut().filter(|v| v.run == run) {
            view.cancelling = true;
        }
        self.resources.revision += 1;
        ResourceResult::Cancelled
    }
    /// Admits one entry update for speed test `run`. Stale runs and post-cancel non-cancelled
    /// updates are ignored so old results never overwrite cancelled or newer runs.
    pub fn update_download_speed_test(
        &mut self,
        run: u64,
        index: usize,
        entry: r::SpeedTestEntry,
        detail: Option<&str>,
    ) -> bool {
        let Some(active) = self.resources.speed_test_active.as_ref().filter(|a| a.id == run) else {
            return false;
        };
        if active.cancel.load(Ordering::Acquire) && entry.status != r::SpeedTestEntryStatus::Cancelled {
            return false;
        }
        let active_epoch = active.route_epoch;
        let active_env = active.network_env.clone();
        let Some(view) = self.resources.view.speed_test.as_mut().filter(|v| v.run == run) else {
            return false;
        };
        let Some(slot) = view.entries.get_mut(index) else {
            return false;
        };
        let cleared_cooldown = if entry.status == r::SpeedTestEntryStatus::Done {
            let key = r::RouteKey::from_speed_test_entry(&entry);
            self.resources
                .route_memory
                .record_manual_speed_test_success(&key, active_epoch, &active_env)
        } else {
            false
        };
        let cleared_dest = cleared_cooldown.then(|| entry.destination.clone());
        let log_line = match entry.status {
            r::SpeedTestEntryStatus::Done => Some((
                false,
                format!(
                    "download speed test {run} [{}] ok: ttfb={}ms speed={}B/s read={}B",
                    entry.destination,
                    entry.ttfb_ms.unwrap_or(0),
                    entry.bytes_per_sec.unwrap_or(0),
                    entry.bytes_read
                ),
            )),
            r::SpeedTestEntryStatus::Failed => {
                let extra = detail
                    .map(|d| safe_detail(d, &self.resources.store))
                    .unwrap_or_default();
                Some((
                    true,
                    format!(
                        "download speed test {run} [{}] failed: {:?} {}",
                        entry.destination, entry.failure, extra
                    ),
                ))
            }
            _ => None,
        };
        *slot = entry;
        self.resources.revision += 1;
        if let Some((is_err, line)) = log_line {
            self.log(is_err, line);
        }
        if let Some(dest) = cleared_dest {
            self.log(
                false,
                format!("download source cooldown cleared by manual speed test: {dest}"),
            );
        }
        true
    }
    /// Finishes speed test `run`. If `fail_all` is given (for example an invalid manual proxy
    /// before any request is sent), every unfinished entry is marked failed with that reason.
    pub fn complete_download_speed_test(&mut self, run: u64, fail_all: Option<r::SpeedTestFailure>) -> bool {
        if !self.resources.speed_test_active.as_ref().is_some_and(|a| a.id == run) {
            return false;
        }
        let active = self.resources.speed_test_active.take().expect("checked speed test");
        let cancelled = active.cancel.load(Ordering::Acquire);
        if let Some(view) = self.resources.view.speed_test.as_mut().filter(|v| v.run == run) {
            view.running = false;
            view.cancelling = false;
            for entry in &mut view.entries {
                if matches!(entry.status, r::SpeedTestEntryStatus::Pending | r::SpeedTestEntryStatus::Running) {
                    if let Some(failure) = &fail_all {
                        entry.status = r::SpeedTestEntryStatus::Failed;
                        entry.failure = Some(failure.clone());
                    } else if cancelled {
                        entry.status = r::SpeedTestEntryStatus::Cancelled;
                    }
                }
            }
        }
        self.resources.revision += 1;
        self.log(
            fail_all.is_some(),
            format!(
                "download speed test {run} {}",
                if fail_all.is_some() {
                    "failed"
                } else if cancelled {
                    "cancelled"
                } else {
                    "done"
                }
            ),
        );
        true
    }
    /// Starts one off-lock operation. Refusal never creates a task or changes settings.
    pub fn begin_resource_task(&mut self, operation: ResourceCommand) -> Result<ResourceJob, Box<ResourceResult>> {
        if self.resource_task_active() || self.benchmark_running() {
            return Err(Box::new(refused("EngineThreadPolicy.benchmarkBusy")));
        }
        let windows = self
            .resources
            .view
            .machine
            .as_ref()
            .map_or(cfg!(windows), |m| m.os == "windows");
        match &operation {
            ResourceCommand::Verify { target, weight }
                if !self.valid_resource_target(&target.asset_id, &target.executable, weight.as_deref()) => {
                return Err(Box::new(refused("AutoSetup.setupInvalid")));
            }
            ResourceCommand::ChooseLocalEngine { choice: crate::api::LocalEngineChoice { executable: Some(exe), weight, .. } }
                if !self.valid_resource_target("local", exe, weight.as_deref()) => {
                return Err(Box::new(refused("AutoSetup.setupInvalid")));
            }
            ResourceCommand::Download {
                item: ResourceItem::Package { asset, confirmed, weight, .. },
            } => {
                let a = self
                    .resources
                    .catalog
                    .assets
                    .get(asset)
                    .ok_or_else(|| refused("AutoSetup.downloadFailed"))?;
                if weight.as_deref().is_some_and(|name| {
                    let path = Path::new(name);
                    self.gomoku_weight(path) || (r::onnx_weight(path) && !self.resources.catalog.accepts_onnx(asset, None))
                }) {
                    return Err(Box::new(refused("AutoSetup.setupInvalid")));
                }
                if a.release_tier == r::SupportTier::Experimental && !confirmed {
                    return Err(Box::new(refused("AutoSetup.experimentalBackendConfirm")));
                }
                if self
                    .resources
                    .view
                    .machine
                    .as_ref()
                    .and_then(|m| m.platform())
                    .is_some_and(|p| p != a.platform)
                {
                    return Err(Box::new(refused("AutoSetup.importPackageMismatch")));
                }
            }
            ResourceCommand::ImportPackage {
                backend: Some(_),
                confirmed: false,
                ..
            } => return Err(Box::new(refused("AutoSetup.experimentalBackendConfirm"))),
            ResourceCommand::Download {
                item: ResourceItem::NvidiaRuntime { confirmed, backend },
            } => {
                if !windows {
                    return Err(Box::new(refused("AutoSetup.nvidiaRuntimeNotApplicable")));
                }
                if !matches!(backend.as_str(), "cuda" | "tensorrt") {
                    return Err(Box::new(refused("AutoSetup.nvidiaRuntimeNotApplicable")));
                }
                if !confirmed {
                    return Err(Box::new(refused("AutoSetup.tensorRtConfirmMessage")));
                }
            }
            ResourceCommand::RepairTensorRt { confirmed } => {
                if !windows {
                    return Err(Box::new(refused("AutoSetup.tensorRtNotApplicable")));
                }
                if !confirmed {
                    return Err(Box::new(refused("AutoSetup.tensorRtRepairConfirmMessage")));
                }
            }
            _ => {}
        }
        let (operation_kind, kind, item, phase) = match &operation {
            ResourceCommand::Inspect { .. } => (ResourceOperation::Inspect, "inspect", "machine".into(), "detecting"),
            ResourceCommand::Download { item } => (
                ResourceOperation::Download,
                "download",
                match item {
                    ResourceItem::Package { asset, .. } => asset.clone(),
                    ResourceItem::Model { model } => model.clone(),
                    ResourceItem::OnlineWeight { name } => name.clone(),
                    ResourceItem::NvidiaRuntime { backend, .. } => backend.clone(),
                    ResourceItem::QuickModel => QUICK_MODEL.into(),
                    ResourceItem::HumanSlModel => HUMAN_SL_MODEL.into(),
                },
                "downloading",
            ),
            ResourceCommand::Verify { .. } => (ResourceOperation::Verify, "verify", "engine".into(), "verifying"),
            ResourceCommand::ChooseLocalEngine { .. } => {
                (ResourceOperation::ChooseLocalEngine, "choose", "local".into(), "verifying")
            }
            ResourceCommand::RepairTensorRt { .. } => {
                (ResourceOperation::RepairTensorRt, "repair", "tensorrt".into(), "downloading")
            }
            ResourceCommand::CleanNvidiaCache { .. } => {
                (ResourceOperation::CleanNvidiaCache, "clean", "tensorrt".into(), "cleaning")
            }
            ResourceCommand::ImportWeight { .. } => {
                (ResourceOperation::ImportWeight, "import", "resource".into(), "installing")
            }
            ResourceCommand::ImportPackage { .. } => {
                (ResourceOperation::ImportPackage, "import", "resource".into(), "installing")
            }
            ResourceCommand::ImportHumanSlModel { .. } => {
                (ResourceOperation::ImportHumanSlModel, "import", "resource".into(), "installing")
            }
            ResourceCommand::RepairAnalysisConfig => {
                (ResourceOperation::RepairAnalysisConfig, "import", "resource".into(), "installing")
            }
            // The other commands are answered at once and run no task.
            ResourceCommand::CancelTask { .. }
            | ResourceCommand::PlanSetup { .. }
            | ResourceCommand::ApplySetup { .. }
            | ResourceCommand::RefreshRemoteWeights
            | ResourceCommand::OpenResourceFolder
            | ResourceCommand::OpenWeightSource { .. }
            | ResourceCommand::SetNetworkProxy { .. }
            | ResourceCommand::SetDownloadSource { .. }
            | ResourceCommand::StartDownloadSpeedTest { .. }
            | ResourceCommand::CancelDownloadSpeedTest { .. } => return Err(Box::new(refused("AutoSetup.failed"))),
        };
        self.resources.next += 1;
        let id = self.resources.next;
        // Package downloads and imports end with their engine check, which names the outcome.
        let success_key = match &operation {
            ResourceCommand::Inspect { .. } => "AutoSetup.inspectDone",
            ResourceCommand::ImportWeight { .. } => "AutoSetup.importWeightDone",
            ResourceCommand::ImportHumanSlModel { .. } => "AutoSetup.importHumanSlModelDoneMessage",
            ResourceCommand::RepairTensorRt { .. } => "AutoSetup.tensorRtRepairDone",
            ResourceCommand::RepairAnalysisConfig => "AutoSetup.repairAnalysisConfig",
            ResourceCommand::CleanNvidiaCache { .. } => "AutoSetup.cleanTensorRtCacheDone",
            ResourceCommand::Download {
                item: ResourceItem::NvidiaRuntime { .. },
            } => "AutoSetup.installNvidiaRuntimeDone",
            _ => "AutoSetup.downloadDone",
        };
        let integrity_key = match &operation {
            ResourceCommand::Download { item: ResourceItem::HumanSlModel }
            | ResourceCommand::ImportHumanSlModel { .. } => "AutoSetup.humanSlModelChecksumFailed",
            ResourceCommand::Download {
                item: ResourceItem::Model { .. } | ResourceItem::OnlineWeight { .. } | ResourceItem::QuickModel,
            }
            | ResourceCommand::ImportWeight { .. } => "AutoSetup.weightChecksumFailed",
            ResourceCommand::Download {
                item: ResourceItem::Package { backend: Some(_), .. },
            }
            | ResourceCommand::ImportPackage { backend: Some(_), .. } => "AutoSetup.experimentalBackendChecksumFailed",
            _ => "AutoSetup.packageChecksumFailed",
        };
        self.resources.view.detecting = matches!(operation, ResourceCommand::Inspect { .. });
        let cancel = Arc::new(AtomicBool::new(false));
        let route_epoch = self.resources.route_memory.epoch();
        let network_env = self.resources.route_memory.environment().clone();
        let program = match &operation {
            ResourceCommand::Verify { target, .. } => Some(target.executable.as_str()),
            ResourceCommand::ChooseLocalEngine { choice } => choice.executable.as_deref(),
            _ => None,
        };
        let installed_asset = program.and_then(|p| self.installed_program(Path::new(p)))
            .map(|pkg| pkg.receipt.asset_id.clone());
        let excluded = Arc::new(Mutex::new(Vec::new()));
        self.resources.active = Some(Active {
            id,
            cancel: cancel.clone(),
            excluded: excluded.clone(),
            success_key,
            integrity_key,
            operation: operation_kind,
            route_epoch,
            network_env: network_env.clone(),
            view: ResourceTaskView {
                id,
                kind: kind.into(),
                item,
                bytes: 0,
                total: None,
                phase: phase.into(),
                cancellable: true,
                source: None,
                bytes_per_sec: None,
                eta_secs: None,
                switched: None,
            },
        });
        self.resources.view.last_outcome = None;
        self.resources.revision += 1;
        let active_executable = self
            .engines
            .foreground()
            .filter(|id| self.engines.phase(*id) == Some(Phase::Ready))
            .filter(|id| !self.resources.superseded.contains(id))
            .and_then(|id| {
                let p = self.engines.profile_of(id).filter(|p| !p.is_remote())?;
                let exe = split_command(&p.command).into_iter().next()?;
                Some((exe, self.engines.identity(id).map(|(_, v, _)| v).unwrap_or_default()))
            });
        let view = self.resource_snapshot();
        let current_weight = view.current_setup.weight.filter(|path| !view.gomoku_weights.contains(path));
        *excluded.lock().unwrap() = view.gomoku_weights.into_iter().map(PathBuf::from).collect();
        Ok(ResourceJob {
            id,
            cancel,
            operation,
            store: self.resources.store.clone(),
            catalog: self.resources.catalog.clone(),
            host: self.resources.host.clone(),
            machine: self.resources.view.machine.clone(),
            online: self.resources.online.clone(),
            active_executable,
            current_weight,
            setup_weights: view.setup_targets.into_iter().filter_map(|target| target.weight).collect(),
            excluded,
            installed_asset,
            route: self.download_route(),
            download: self.config.download.clone(),
            download_sites: self.resources.sites.clone(),
            mirror: self.resources.mirror.clone(),
            route_memory: self.resources.route_memory.clone(),
            route_epoch,
            network_env,
            route_clock: self.resources.route_clock.clone(),
        })
    }
    pub fn resource_progress(&mut self, id: u64, phase: &str, bytes: u64, total: Option<u64>) -> bool {
        self.resource_download_progress(id, phase, &r::DownloadProgress::bytes_only(bytes, total))
    }
    pub fn resource_download_progress(&mut self, id: u64, phase: &str, p: &r::DownloadProgress) -> bool {
        let Some(t) = self.resources.active.as_mut().filter(|t| t.id == id) else {
            return false;
        };
        t.view.phase = phase.into();
        t.view.bytes = p.bytes;
        t.view.total = p.total;
        if phase == "downloading" {
            if p.source.is_some() {
                t.view.source = p.source.clone();
            }
            t.view.bytes_per_sec = p.bytes_per_sec;
            t.view.eta_secs = p.eta_secs;
            if p.switched.is_some() {
                t.view.switched = p.switched.clone();
            }
        } else {
            t.view.bytes_per_sec = None;
            t.view.eta_secs = None;
        }
        self.resources.revision += 1;
        true
    }
    pub fn cancel_resource_task(&mut self, id: u64) -> ResourceResult {
        let Some(t) = self.resources.active.as_mut().filter(|t| t.id == id) else {
            return refused("AutoSetup.taskStale");
        };
        t.cancel.store(true, Ordering::Release);
        t.view.cancellable = false;
        t.view.phase = "cancelling".into();
        self.resources.revision += 1;
        ResourceResult::Cancelled
    }
    /// Starts loading the official network list unless a load is running (then `None`): one
    /// request in flight, beside any resource task.
    pub fn begin_remote_weights(&mut self) -> Option<u64> {
        if self.resources.remote_load.is_some() {
            return None;
        }
        self.resources.next += 1;
        self.resources.remote_load = Some(self.resources.next);
        self.resources.view.remote_status = "refreshing".into();
        self.resources.revision += 1;
        self.resources.remote_load
    }
    /// Admits the list load `id` started. A failure keeps the last list and says why.
    pub fn complete_remote_weights(&mut self, id: u64, result: r::ResourceResult<Vec<r::RemoteWeight>>) -> bool {
        if self.resources.remote_load != Some(id) {
            return false;
        }
        self.resources.remote_load = None;
        match result {
            Ok(online) => {
                self.resources.online = online;
                self.resources.online_revision += 1;
                self.resources.view.remote_status = "done".into();
                self.resources.view.remote_detail.clear();
            }
            Err(e) => {
                let detail = safe_detail(&e.to_string(), &self.resources.store);
                self.log(true, format!("official weight list {id} failed: {detail}"));
                self.resources.view.remote_status = if self.resources.online.is_empty() {
                    "AutoSetup.remoteUnavailable"
                } else {
                    "AutoSetup.remoteRefreshFailedCached"
                }
                .into();
                self.resources.view.remote_detail = detail;
            }
        }
        self.resources.revision += 1;
        true
    }
    /// 权重管理's 来源 link: the download address of the network `name` in the last loaded official
    /// list, only when it is that name's one official address (`OpenWeightSource`).
    pub fn official_weight_source(&self, name: &str) -> Option<String> {
        self.resources
            .online
            .iter()
            .find(|w| w.name == name && r::is_official_model_url(name, &w.download_url))
            .map(|w| w.download_url.clone())
    }
    /// A stale result is discarded, including its inventory and hardware identity.
    pub fn complete_resource_task(&mut self, id: u64, run: impl Into<ResourceRun>) -> bool {
        let ResourceRun {
            result,
            replaced,
            acceleration,
            sources,
            failed_download,
            events,
            route_observations,
        } = run.into();
        let (result, kept_configs) = match result {
            Err(r::ResourceError::KeptConfigs { cause, names }) => (Err(*cause), Some(names)),
            other => (other, None),
        };
        if !self.resources.active.as_ref().is_some_and(|t| t.id == id) {
            return false;
        }
        let task = self.resources.active.take().expect("checked task");
        for path in &replaced {
            let exe = path.to_string_lossy();
            self.resources.invalidate_install(&exe);
        }
        if !replaced.is_empty() {
            let mut superseded = std::mem::take(&mut self.resources.superseded);
            superseded.retain(|id| self.engines.profile_of(*id).is_some());
            for (id, profile, _) in self.engines.running_profiles() {
                if !superseded.contains(&id) && !profile.is_remote()
                    && self.setup_program(profile).is_some_and(|p| {
                        replaced.iter().any(|path| same_local_file(Path::new(&p), path))
                    })
                {
                    superseded.push(id);
                }
            }
            self.resources.superseded = superseded;
        }
        let now = self.resources.route_clock.now();
        for obs in &route_observations {
            let _ = self
                .resources
                .route_memory
                .record_download(obs, task.route_epoch, &task.network_env, now);
        }
        self.resources.view.detecting = false;
        let stopped_import = matches!(task.operation, ResourceOperation::ImportPackage)
            && task.cancel.load(Ordering::Acquire);
        let diagnosis = result
            .as_ref()
            .ok()
            .filter(|_| !stopped_import)
            .and_then(|done| done.validation.as_ref())
            .and_then(|(_, v)| v.diagnosis.clone());
        // A package install carries the check that followed it: installed either way, it says
        // whether the engine started. A package the engine in use runs is that engine already: a
        // passed check does not point to 使用此配置….
        let installs_package = matches!(task.view.kind.as_str(), "download" | "import");
        let program_in_use = self.setup_profile().and_then(|(p, _)| split_command(&p.command).into_iter().next());
        // The failure the log keeps when the message shown is the whole explanation.
        let mut logged = None;
        // A download that failed on every address, or that this computer could not write: the
        // interface offers the way out of each (retry or change the download source; free the disk
        // or fix the folder) instead of the core's English.
        let mut source_failure = None;
        let mut local_failure = None;
        let (status, key, detail) = match result {
            Ok(done) => {
                let terminal = done
                    .validation
                    .as_ref()
                    .map(|(_, v)| match v.status {
                        r::ValidationStatus::Active => ("done", "AutoSetup.validationRunning"),
                        r::ValidationStatus::Valid => ("done", "AutoSetup.validationPassed"),
                        r::ValidationStatus::TimedOut => ("failed", "AutoSetup.validationTimedOut"),
                        r::ValidationStatus::WrongArchitecture => ("failed", "AutoSetup.validationWrongArchitecture"),
                        r::ValidationStatus::MissingDependency => ("failed", "AutoSetup.validationMissingDependency"),
                        r::ValidationStatus::StartFailed => ("failed", "AutoSetup.validationStartFailed"),
                    })
                    .map(|(status, key)| match (installs_package, status) {
                        (true, "done") if done.validation.as_ref().map(|(exe, _)| exe) == program_in_use.as_ref() => {
                            (status, "AutoSetup.packageInUseInstalledChecked")
                        }
                        (true, "done") => (status, "AutoSetup.packageInstalledChecked"),
                        (true, _) => (status, "AutoSetup.packageInstalledCheckFailed"),
                        _ => (status, key),
                    })
                    .unwrap_or(("done", task.success_key));
                let terminal_detail = done
                    .cuda
                    .as_ref()
                    .filter(|p| !p.passed)
                    .map(|p| p.detail.as_str())
                    .or_else(|| done.validation.as_ref().map(|(_, v)| v.detail.as_str()))
                    .map(|s| safe_detail(s, &self.resources.store))
                    .unwrap_or_else(|| {
                        done.cache_bytes
                            .map(|bytes| format!("{bytes} bytes"))
                            .unwrap_or_default()
                    });
                self.resources.weight_headers.extend(done.weight_headers);
                if let Some(facts) = done.machine {
                    self.set_measured_hardware(
                        facts
                            .best_gpu()
                            .and_then(|g| Some((g.name.clone(), g.driver.clone()?, g.memory_mib?))),
                    );
                    self.resources.view.recommendation = Some(r::recommend(&facts, &self.resources.catalog));
                    self.resources.view.machine = Some(facts);
                }
                self.resources.view.inventory = done.inventory;
                self.resources.view.acceleration = done.acceleration;
                // A stopped import can report a completed version failure on the package row.
                // A pass or a CUDA probe would also grant permission to continue setup.
                let validation = done.validation.filter(|(_, v)| {
                    !stopped_import || (done.cuda.is_none()
                        && !matches!(v.status, r::ValidationStatus::Valid | r::ValidationStatus::Active))
                });
                if let Some((exe, mut validation)) = validation {
                    if !stopped_import {
                        self.resources.cuda_verified = done.cuda_verified;
                    }
                    validation.detail = safe_detail(&validation.detail, &self.resources.store);
                    self.resources.view.verification_executable = Some(exe.clone());
                    let retries = &mut self.resources.view.retryable_cuda;
                    retries.retain(|path| path != &exe);
                    if done.cuda.as_ref().is_some_and(|probe| !probe.passed) {
                        retries.push(exe.clone());
                    }
                    self.resources.verified.insert(exe, validation.clone());
                    self.resources.view.verification = Some(validation);
                    // This belongs to the verification, not to the last inventory refresh.
                    self.resources.view.cuda_probe = done.cuda.map(|mut p| {
                        p.detail = safe_detail(&p.detail, &self.resources.store);
                        p
                    });
                }
                if let Some((engine, weight)) = done.chosen {
                    self.resources.view.chosen_engine = Some(engine);
                    self.resources.view.chosen_weight = Some(weight);
                }
                // `rememberQuickAnalysisModel(target, true)`: the downloaded model is used.
                if let Some(path) = done.quick_model {
                    self.quick_model_downloaded(std::path::Path::new(&path));
                    let _ = self.commit_config(|c| {
                        c.quick_model.path = Some(path);
                        c.quick_model.enabled = true;
                    });
                    // `refreshAutomaticQuickAnalysisModelSelection`.
                    self.warmup_stop();
                    self.quick_drop_warm();
                }
                if let Some(path) = done.human_sl_model {
                    let _ = self.commit_config(|c| c.human_sl.model_path = Some(path));
                }
                if done.runtime_present {
                    self.engines.set_library_dirs(vec![self.resources.store.runtime_dir()]);
                }
                // A failed check has a key of its own: what the engine printed goes to the log.
                if stopped_import {
                    ("cancelled", "AutoSetup.downloadCancelled", String::new())
                } else if terminal.0 == "failed" {
                    logged = Some(terminal_detail);
                    (terminal.0, terminal.1, String::new())
                } else {
                    (terminal.0, terminal.1, terminal_detail)
                }
            }
            Err(r::ResourceError::Cancelled) => ("cancelled", "AutoSetup.downloadCancelled", String::new()),
            // The message names the location in the interface's language: the whole location is
            // the detail it shows, the log keeps its file name.
            Err(r::ResourceError::ConfigBlocked(path)) => {
                logged = path.file_name().map(|name| name.to_string_lossy().into_owned());
                ("failed", "AutoSetup.packageConfigBlocked", path.to_string_lossy().into_owned())
            }
            Err(e) => {
                // Only a download's own failure (packages, weights, the NVIDIA runtime, also within a
                // repair) reads as the addresses' or this computer's: installing what arrived does not.
                let downloading = failed_download.is_some();
                match &e {
                    r::ResourceError::Io(io) if downloading => local_failure = Some(crate::api::LocalFailure::of(io)),
                    r::ResourceError::Unreachable(_)
                    | r::ResourceError::TimedOut(_)
                    | r::ResourceError::Http(_)
                    | r::ResourceError::Interrupted(_)
                    | r::ResourceError::Intercepted(_)
                    | r::ResourceError::Tls(_)
                    | r::ResourceError::RedirectRefused(_)
                    | r::ResourceError::InvalidRange(_)
                    | r::ResourceError::UnexpectedContent(_)
                        if downloading =>
                    {
                        source_failure = Some(crate::api::SourceFailure::of(&e))
                    }
                    _ => {}
                }
                let key = match &e {
                    r::ResourceError::ImportMismatch => "AutoSetup.importPackageMismatch",
                    r::ResourceError::ExperimentalPackage => "AutoSetup.importPackageExperimental",
                    r::ResourceError::Invalid(key) if key == "AutoSetup.humanSlModelChecksumFailed" =>
                        "AutoSetup.humanSlModelChecksumFailed",
                    r::ResourceError::Invalid(key) if key == "AutoSetup.importHumanSlModelInvalid" =>
                        "AutoSetup.importHumanSlModelInvalid",
                    r::ResourceError::Integrity { expected, .. }
                        if task.integrity_key == "AutoSetup.humanSlModelChecksumFailed" && expected.ends_with(" bytes") =>
                        "AutoSetup.humanSlModelIncomplete",
                    r::ResourceError::Integrity { .. } => task.integrity_key,
                    r::ResourceError::Intercepted(_) => "AutoSetup.httpsIntercepted",
                    r::ResourceError::UnsupportedWeight => "AutoSetup.weightUnsupported",
                    _ if source_failure.is_some() => "AutoSetup.downloadSourcesFailed",
                    _ if local_failure.is_some() => "AutoSetup.downloadLocalFailed",
                    _ => "AutoSetup.failed",
                };
                let text = safe_detail(&e.to_string(), &self.resources.store);
                // A key of its own says why in the interface's language: the core's English goes
                // to the log. Only the general failure shows it.
                if key == "AutoSetup.failed" {
                    ("failed", key, text)
                } else {
                    logged = Some(text);
                    ("failed", key, String::new())
                }
            }
        };
        if let Some(rows) = acceleration {
            self.resources.view.acceleration = rows;
        }
        self.resources.view.last_outcome = Some(ResourceOutcome {
            task: id,
            status: status.into(),
            message_key: key.into(),
            operation: task.operation,
            detail: detail.clone(),
            kept_configs,
            diagnosis,
            source_failure,
            follows_download_source: source_failure.is_some()
                && failed_download.iter().flatten().any(|url| url.contains("https://github.com/")),
            local_failure,
        });
        for (url, failure) in &sources {
            let safe = r::safe_log_url(url);
            match failure {
                None => self.log(false, format!("resource task {id} downloaded from {safe}")),
                Some(why) => self.log(true, format!("resource task {id} gave up {safe}: {why}")),
            }
        }
        for line in &events {
            self.log(false, format!("resource task {id}: {line}"));
        }
        self.log(
            status == "failed",
            format!("resource task {id} {status}: {key} {}", logged.as_deref().unwrap_or(&detail)),
        );
        self.resources.revision += 1;
        true
    }
    fn valid_resource_target(&self, asset: &str, program: &str, weight: Option<&str>) -> bool {
        !crate::engine::tuning::is_katagomo_program(program)
            && weight.is_none_or(|path| self.resource_weight_allowed(asset, Path::new(program), Path::new(path)))
    }

    /// Resolve relative program names with the same roots as the eventual launch. Keep the
    /// original name in the command: weight replacement never rewrites the program.
    fn setup_program(&self, profile: &EngineProfile) -> Option<String> {
        let program = named_file(&profile.command, CommandFile::Program)?.path;
        if Path::new(&program).is_absolute() { return Some(program); }
        let spec = crate::engine::gtp::prepare_launch(&profile.command, self.engines.roots())?;
        Some(WeightLaunch::program(&spec).to_string_lossy().into_owned())
    }

    fn installed_program(&self, executable: &Path) -> Option<&r::InstalledPackage> {
        let packages = &self.resources.view.inventory.packages;
        packages.iter().find(|pkg| pkg.usable && pkg.executable == executable)
            .or_else(|| packages.iter().find(|pkg| pkg.usable && same_local_file(&pkg.executable, executable)))
    }

    // A check or weight-only replacement can name a downloaded program through the local picker.
    // Trust the installed receipt first, then the original managed program (not an edited path).
    fn program_accepts_onnx(&self, asset: &str, executable: &Path, version: Option<&str>) -> bool {
        let catalog = &self.resources.catalog;
        if let Some(pkg) = self.installed_program(executable) {
            return catalog.accepts_onnx(&pkg.receipt.asset_id, version.or(Some(&pkg.receipt.version)));
        }
        let asset = if asset == "local" {
            self.config.engine.engines.iter().filter(|p| !p.is_remote_managed()).find_map(|p| {
                let marker = p.managed.as_ref()?;
                let program = named_file(&marker.command, CommandFile::Program)?;
                (same_local_file(Path::new(&program.path), executable) && catalog.assets.contains_key(&marker.asset_id))
                    .then_some(marker.asset_id.as_str())
            }).unwrap_or(asset)
        } else {
            asset
        };
        catalog.accepts_onnx(asset, version)
    }

    /// Shared by the resource commands and the engine list's unsaved profile.
    pub fn resource_weight_allowed(&self, asset: &str, executable: &Path, weight: &Path) -> bool {
        self.weight_allowed(asset, executable, weight, None)
    }

    fn weight_allowed(&self, asset: &str, executable: &Path, weight: &Path, version: Option<&str>) -> bool {
        if self.gomoku_weight(weight) { return false; }
        if !r::onnx_weight(weight) { return true; }
        let verified = self.resource_verified_version(&executable.to_string_lossy());
        self.program_accepts_onnx(asset, executable, verified.as_deref().or(version))
    }

    fn setup_allowed(&self, choice: &r::SetupChoice) -> bool {
        if choice.scope == r::SetupScope::Engine && self.resources.view.machine.as_ref()
            .is_some_and(|m| m.cuda_compatibility == r::CudaCompatibility::ProbeRequired)
        {
            let asset = self.installed_program(&choice.executable)
                .map_or(&choice.asset_id, |p| &p.receipt.asset_id);
            if self.resources.catalog.assets.get(asset).is_some_and(|a| a.backend == "cuda")
                && !self.resources.cuda_verified.as_ref().is_some_and(|(program, config, weight)| {
                    Path::new(program) == choice.executable && Path::new(config) == choice.config && Path::new(weight) == choice.weight
                })
            {
                return false;
            }
        }
        self.weight_allowed(&choice.asset_id, &choice.executable, &choice.weight, choice.engine_version.as_deref())
    }

    /// A weight-only preview must keep the program and all other launch files, even when
    /// the new model changes which relative launch root wins. Keep identities
    /// until confirmation: equal path strings alone cannot detect a moved link.
    fn weight_launch(&self, profile: &EngineProfile, choice: &r::SetupChoice) -> Option<WeightLaunch> {
        let spec = crate::engine::gtp::prepare_launch(&profile.command, self.engines.roots())?;
        let program = WeightLaunch::program(&spec);
        if program != choice.executable { return None; }
        let args = crate::engine::tuning::split_option_values(&spec.args);
        let other_files = args.windows(2)
            .filter(|pair| {
                let option = pair[0].as_str();
                crate::engine::gtp::FILE_PATH_OPTIONS.contains(&option) && !matches!(option, "-model" | "--model")
            })
            .map(|pair| {
                let path = spec.working_dir.as_deref().unwrap_or(Path::new("")).join(&pair[1]);
                let file = WeightFiles::identity(&path);
                (path, file)
            }).collect();
        Some(WeightLaunch {
            program: WeightFiles::identity(&program),
            model: WeightFiles::identity(&choice.weight),
            other_files,
        })
    }

    pub fn plan_resource_setup(&mut self, mut choice: r::SetupChoice) -> ResourceResult {
        choice.set_as_default = false;
        choice.switch_now = false;
        if choice.weight.is_relative() {
            let Ok(path) = std::path::absolute(&choice.weight) else { return refused("AutoSetup.setupInvalid") };
            choice.weight = path;
        }
        self.resources.revision += 1;
        if let Some(name) = &choice.model_name {
            self.resources
                .weight_headers
                .insert(choice.weight.to_string_lossy().into_owned(), name.clone());
        }
        // 使用此权重 keeps the profile's own program: its version decides the weight's compatibility,
        // from its check or the running engine, else the receipt of the package it belongs to.
        if choice.scope == r::SetupScope::Weight {
            if let Some(p) = choice
                .update_profile_id
                .as_ref()
                .and_then(|id| self.config.engine.engines.iter().find(|p| &p.id == id))
            {
                let Some(program) = self.setup_program(p) else {
                    return refused(r::SetupRefusal::NotATarget.message_key());
                };
                choice.asset_id = "local".into();
                choice.executable = PathBuf::from(&program);
                choice.engine_version = self.resource_verified_version(&program).or_else(|| {
                    self.installed_program(&choice.executable).map(|pkg| pkg.receipt.version.clone())
                });
            }
        }
        if !self.setup_allowed(&choice) {
            return refused("AutoSetup.setupInvalid");
        }
        let plan = match r::plan_setup(&self.config.engine.engines, &choice, self.resources.store.root()) {
            Ok(p) => p,
            Err(refusal) => return refused(refusal.message_key()),
        };
        let weight_launch = if choice.scope == r::SetupScope::Weight {
            let Some(previous) = self.config.engine.engines.iter().find(|p| p.id == plan.profile.id) else {
                return refused("AutoSetup.setupInvalid");
            };
            let preview = self.weight_launch(&plan.profile, &choice);
            if preview.is_none() || preview != self.weight_launch(previous, &choice) {
                return refused("AutoSetup.setupInvalid");
            }
            preview
        } else {
            None
        };
        self.resources.next += 1;
        let id = self.resources.next;
        let view = ResourcePlanView {
            id,
            replaces_profile_id: plan.replaces_profile_id.clone(),
            previous_command: plan.previous_command.clone(),
            name: plan.profile.name.clone(),
            command: plan.profile.command.clone(),
            is_default: plan.profile.is_default,
        };
        self.resources.plan = Some(Plan {
            id,
            snapshot: self.config.engine.engines.clone(),
            value: plan,
            choice,
            weight_launch,
        });
        ResourceResult::Plan { plan: view }
    }
    pub fn resource_verified_version(&self, executable: &str) -> Option<String> {
        self.resources
            .verified
            .get(executable)
            .filter(|v| matches!(v.status, r::ValidationStatus::Valid | r::ValidationStatus::Active))
            .and_then(|v| v.version.clone())
            .or_else(|| {
                let id = self.engines.foreground()?;
                if self.resources.superseded.contains(&id) {
                    return None;
                }
                if self.engines.phase(id) != Some(Phase::Ready) || !self.engines.is_katago(id) {
                    return None;
                }
                let profile = self.engines.profile_of(id).filter(|p| !p.is_remote())?;
                let original = split_command(&profile.command);
                if original.first().is_none_or(|p| p != executable) && self.setup_program(profile).as_deref() != Some(executable) {
                    return None;
                }
                self.engines
                    .identity(id)
                    .map(|(_, version, _)| version)
                    .filter(|version| !version.is_empty())
            })
    }
    /// Header identity of a weight already read: installed inventory, or the off-lock header cache.
    pub(super) fn weight_model_name(&self, path: &str) -> Option<String> {
        self.resources
            .view
            .inventory
            .weights
            .iter()
            .find(|i| i.path == Path::new(path))
            .and_then(|w| w.model_name.clone())
            .or_else(|| self.resources.weight_headers.get(path).cloned())
    }
    /// Saved profiles' weights, and those of the current setup and the engine status, whose model
    /// header has not been read yet (read off-lock by the shell).
    pub fn unread_weight_headers(&self) -> Vec<String> {
        let setup = self.setup_profile().and_then(|(p, _)| self.profile_files(p).weight);
        let mut unread: Vec<String> = self
            .tuning_view()
            .profiles
            .into_iter()
            .map(|p| p.model)
            .chain(setup)
            .chain(self.engine_status().and_then(|s| s.weight))
            .filter(|m| !m.is_empty() && self.weight_model_name(m).is_none())
            .chain(self.profile_weights().filter_map(|(_, path, name)| (name.is_none() && !path.is_empty()).then_some(path)))
            .collect();
        unread.sort_unstable();
        unread.dedup();
        unread
    }
    /// The file the weight path `path` of `command` names when the engine starts: a relative path is
    /// opened from the working directory [`prepare_launch`](crate::engine::gtp::prepare_launch) gives
    /// the command (the candidate root its relative files are under, or the absolute program's
    /// folder), written with this system's separators (on Windows a `/` in the command is one
    /// too), as the folder's own listing names the file; with none, or for an absolute path, it is
    /// as written.
    fn launch_path(&self, command: &str, path: String) -> String {
        if Path::new(&path).is_absolute() {
            return path;
        }
        match crate::engine::gtp::prepare_launch(command, self.engines.roots()).and_then(|l| l.working_dir) {
            Some(dir) => dir.join(Path::new(&path).iter().collect::<PathBuf>()).to_string_lossy().into_owned(),
            None if Path::new(&path).is_file() => std::path::absolute(&path)
                .map(|p| p.to_string_lossy().into_owned()).unwrap_or(path),
            None => path,
        }
    }
    pub fn record_weight_headers(&mut self, headers: BTreeMap<String, String>) {
        self.resources.weight_headers.extend(headers);
        self.resources.revision += 1;
        self.refresh_tuning();
    }
    /// Commits plan `id`. `name` names an added profile; blank keeps the plan's default name.
    pub fn apply_resource_setup(
        &mut self,
        id: u64,
        make_default: bool,
        switch_now: bool,
        name: Option<&str>,
    ) -> Result<ResourceResult, ApiError> {
        if self.resource_task_active() || self.benchmark_running() {
            return Ok(refused("EngineThreadPolicy.benchmarkBusy"));
        }
        let Some(plan) = self.resources.plan.as_ref().filter(|p| p.id == id) else {
            return Ok(refused("AutoSetup.planStale"));
        };
        // The profiles are as planned, so the updated one is still there and still a target.
        if plan.snapshot != self.config.engine.engines || !self.setup_allowed(&plan.choice)
            || (plan.weight_launch.is_some() && plan.weight_launch != self.weight_launch(&plan.value.profile, &plan.choice))
        {
            return Ok(refused("AutoSetup.planStale"));
        }
        if switch_now && self.occupies_secondary(&plan.value.profile.id) {
            return Ok(refused("EngineManager.sameEngineHint"));
        }
        let mut profile = plan.value.profile.clone();
        let index = match &plan.value.replaces_profile_id {
            Some(target) => match self.config.engine.engines.iter().position(|p| &p.id == target) {
                Some(i) => i,
                None => return Ok(refused("AutoSetup.planStale")),
            },
            None => {
                if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
                    profile.name = name.to_owned();
                }
                self.config.engine.engines.len()
            }
        };
        let updating = index < self.config.engine.engines.len();
        let profile_id = profile.id.clone();
        self.commit_config(|c| {
            if updating {
                c.engine.engines[index] = profile;
            } else {
                c.engine.engines.push(profile);
            }
            if make_default {
                EngineSettings::make_default(&mut c.engine.engines, index);
            }
            EngineSettings::group(&mut c.engine.engines, c.engine.category_order);
        })?;
        let index = self.config.engine.index_of(&profile_id).unwrap_or(index);
        self.resources.plan = None;
        self.resources.revision += 1;
        let switched = if switch_now { self.switch_configured_engine(index).map(drop) } else { Ok(()) };
        // A record held for an entry that is another engine now is tried whether the switch was
        // made or refused.
        self.quick_start_untied();
        switched?;
        Ok(ResourceResult::Done)
    }
    pub fn set_resource_proxy(&mut self, settings: NetworkSettings) -> Result<ResourceResult, ApiError> {
        if settings.proxy_mode == ProxyMode::Manual {
            if settings.proxy_host.trim().is_empty() {
                return Ok(refused("ConfigDialog2.modern.proxy.hostRequired"));
            }
            if settings.proxy_port == 0 {
                return Ok(refused("ConfigDialog2.modern.proxy.invalidPort"));
            }
        }
        self.commit_config(|c| c.network = settings)?;
        self.sync_route_proxy();
        self.resources.revision += 1;
        Ok(ResourceResult::Done)
    }
    pub fn resource_repair_context(&self, command: &str) -> Option<ResourceRepairView> {
        let p = self
            .config
            .engine
            .engines
            .iter()
            .find(|p| p.command == command && r::is_managed(p))?;
        let asset = self.resources.catalog.assets.get(&p.managed.as_ref()?.asset_id)?;
        if !cfg!(windows) || !matches!(asset.backend.as_str(), "cuda" | "tensorrt") {
            return None;
        }
        let row = self
            .resources
            .view
            .acceleration
            .iter()
            .find(|v| v.backend == asset.backend && !v.missing.is_empty())?;
        Some(ResourceRepairView {
            profile_id: p.id.clone(),
            backend: asset.backend.clone(),
            missing: row.missing.clone(),
            message_key: "EngineFailedMessage.openTensorRtRepair".into(),
        })
    }
    pub fn resource_snapshot(&self) -> ResourcesView {
        self.resource_projection().0
    }
    pub(super) fn inspect_resources(&self) -> (ResourcesView, Vec<OfficialWeightView>) {
        let (view, mut used) = self.resource_projection();
        let official = self.official_weights_view(&view, &mut used, None);
        (view, official)
    }
    /// Keep the profile weights observed for the cards with the view until the table is decided.
    fn resource_projection(&self) -> (ResourcesView, WeightUsage) {
        let mut v = self.resources.view.clone();
        // Installation and repair refresh acceleration independently of machine detection.
        if let Some(recommendation) = &mut v.recommendation {
            for row in v.acceleration.iter().filter(|a| a.applicable && !a.missing.is_empty()) {
                for option in &mut recommendation.packages {
                    if self.resources.catalog.assets[&option.asset_id].backend == row.backend {
                        add_missing_runtimes(option, row);
                    }
                }
            }
        }
        v.task = self.resources.active.as_ref().map(|t| t.view.clone());
        v.network = self.config.network.clone();
        v.download = self.config.download.clone();
        v.download_sites = self.resources.sites.clone();
        v.startup_needs_repair = self.config.engine.startup != EngineStartup::Empty
            && !self.config.engine.engines.iter().any(|p| !p.command.trim().is_empty());
        if let Some((p, foreground)) = self.setup_profile() {
            let files = self.profile_files(p);
            v.current_setup = ResourceSetupView {
                profile_id: Some(p.id.clone()),
                engine_version: files
                    .executable
                    .as_deref()
                    .and_then(|executable| self.resource_verified_version(executable)),
                b11: files.model_name.as_deref().is_some_and(r::is_b11_model),
                executable: files.executable,
                weight: files.weight,
                model_name: files.model_name,
                config: files.config,
                analysis_config: v
                    .inventory
                    .analysis_config
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                managed: r::is_managed(p),
                discovery_source: if foreground { "foreground" } else { "default" }.into(),
            };
        }
        v.engine_status = self.engine_status();
        let mut used = WeightUsage::default();
        for (p, path, model_name) in self.profile_weights() {
            let users = v.weight_users.entry(path.clone()).or_default();
            let exists = if users.is_empty() { Path::new(&path).is_file() } else { used.file_exists(Path::new(&path)) };
            users.push(p.id.clone());
            used.profiles.push(UsedWeight {
                gomoku: crate::engine::tuning::is_gomoku_profile(p),
                profile_id: p.id.clone(),
                exists,
                path,
                model_name,
            });
        }
        for m in &v.models {
            let presence = presence(&v.inventory.weights, &mut used, m.model_name(), Some(&m.sha256), None);
            v.model_presence.insert(m.id.clone(), presence);
        }
        v.setup_targets = self
            .config
            .engine
            .engines
            .iter()
            .filter_map(|p| {
                Some(SetupTargetView {
                    profile_id: p.id.clone(),
                    name: p.name.clone(),
                    kind: r::setup_target(p)?,
                    weight: self.profile_files(p).weight,
                    executable: self.setup_program(p)?,
                    replaces_weight: named_file(&p.command, CommandFile::Model).is_some(),
                })
            })
            .collect();
        self.project_weight_choices(&mut v, &used.profiles);
        v.verifications = self.resources.verified.clone();
        (v, used)
    }
    /// A local Go setup is a suggestion for package operations, never a write target.
    fn setup_profile(&self) -> Option<(&EngineProfile, bool)> {
        let foreground = self.engines.foreground().and_then(|i| self.engines.profile_of(i));
        foreground
            .map(|p| (p, true))
            .or_else(|| {
                let default = self.config.engine.default_index().and_then(|i| self.config.engine.engines.get(i));
                default.map(|p| (p, false))
            })
            .filter(|(p, _)| crate::engine::tuning::local_go_profile(p))
    }
    fn project_weight_choices(&self, v: &mut ResourcesView, used: &[UsedWeight]) {
        let excluded = WeightFiles::new(used.iter().filter(|u| u.gomoku).map(|u| PathBuf::from(&u.path)).collect());
        let paths = v.inventory.weights.iter().filter_map(|w| w.path.to_str())
            .chain(v.weight_users.keys().chain(&v.chosen_weight).chain(&v.current_setup.weight).map(String::as_str));
        for name in paths.collect::<std::collections::BTreeSet<_>>() {
            let path = Path::new(name);
            if excluded.contains(path) {
                v.gomoku_weights.push(name.to_owned());
            } else if r::onnx_weight(path) {
                v.onnx_weights.push(name.to_owned());
            }
        }
        if v.onnx_weights.is_empty() { return; }
        let programs = v.inventory.packages.iter().filter(|pkg| pkg.usable).filter_map(|pkg| pkg.executable.to_str())
            .chain(v.setup_targets.iter().map(|p| p.executable.as_str()))
            .chain(v.chosen_engine.iter().map(|p| p.executable.as_str()));
        for exe in programs.collect::<std::collections::BTreeSet<_>>() {
            if !self.program_accepts_onnx("local", Path::new(exe), self.resource_verified_version(exe).as_deref()) {
                v.non_onnx_programs.push(exe.to_owned());
            }
        }
    }

    fn gomoku_paths(&self) -> Vec<PathBuf> {
        self.config.engine.engines.iter()
            .filter(|p| !p.is_remote_managed() && crate::engine::tuning::is_gomoku_profile(p))
            .filter_map(|p| self.profile_files(p).weight.map(PathBuf::from)).collect()
    }

    /// Launches run off-lock. Publish saved and detected category changes to a download
    /// already in progress; file identities are checked when its probe chooses a model.
    pub(super) fn refresh_probe_exclusions(&self) {
        if let Some(active) = &self.resources.active {
            let paths = self.gomoku_paths();
            *active.excluded.lock().unwrap() = paths;
        }
    }

    pub fn gomoku_weight(&self, weight: &Path) -> bool {
        WeightFiles::new(self.gomoku_paths()).contains(weight)
    }
    /// Local profiles in list order, with the file each opens and its header when known.
    /// A remote engine's files (SSH, 远程算力, an `ssh` or `plink` command) are on its host.
    fn profile_weights(&self) -> impl Iterator<Item = (&EngineProfile, String, Option<String>)> {
        self.config.engine.engines.iter().filter(|p| !p.is_remote_managed()).filter_map(|p| {
            let files = self.profile_files(p);
            Some((p, files.weight?, files.model_name))
        })
    }
    /// The files `p`'s command names, as Java `inspectSavedEngine` reads them: aliases count, the
    /// first config and the last model win; the weight is the file the engine opens.
    fn profile_files(&self, p: &EngineProfile) -> SetupFiles {
        let parts = crate::engine::tuning::split_option_values(&split_command(&p.command));
        let (mut weight, mut config) = (None, None);
        let mut i = 1;
        while i + 1 < parts.len() {
            match parts[i].as_str() {
                "-config" | "--config" => {
                    config.get_or_insert_with(|| parts[i + 1].clone());
                    i += 1;
                }
                "-model" | "--model" | "-weights" | "--weights" => {
                    weight = Some(parts[i + 1].clone());
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        // The command keeps the path as written.
        let weight = weight.map(|w| {
            let file = self.launch_path(&p.command, w);
            match weight_path(Path::new(&file)) {
                std::borrow::Cow::Borrowed(_) => file,
                std::borrow::Cow::Owned(resolved) => resolved.to_string_lossy().into_owned(),
            }
        });
        let model_name = weight.as_deref().and_then(|w| self.weight_model_name(w));
        SetupFiles {
            executable: parts.into_iter().next(),
            weight,
            model_name,
            config,
        }
    }
    /// GLOSSARY 运行中的引擎, else 默认引擎: the foreground engine once it is ready (identified and
    /// synced), else the global default even while another engine is still loading.
    fn engine_status(&self) -> Option<EngineStatusView> {
        let list = &self.config.engine;
        let default_index = list.default_index()?;
        let default_name = list.engines[default_index].name.clone();
        let running = self
            .engines
            .foreground()
            .filter(|_| self.engines.foreground_complete())
            .and_then(|f| Some((f, self.engines.profile_of(f)?)))
            .and_then(|(f, p)| Some((f, p, list.index_of(&p.id)?)));
        let (index, profile, name, katago) = match running {
            Some((f, p, index)) => {
                let name = Some(list.engines[index].name.clone())
                    .filter(|n| !n.is_empty())
                    .or_else(|| self.engines.display_name(f))
                    .unwrap_or_default();
                (index, p, name, self.engines.is_katago(f))
            }
            None => {
                let p = &list.engines[default_index];
                (default_index, p, default_name.clone(), crate::engine::tuning::is_local_katago(&p.command))
            }
        };
        let remote = profile.is_remote_managed();
        let files = if remote { SetupFiles::default() } else { self.profile_files(profile) };
        Some(EngineStatusView {
            index: index as u32,
            name,
            running: running.is_some(),
            default_index: default_index as u32,
            default_name,
            remote,
            katago,
            executable: files.executable,
            weight: files.weight,
            model_name: files.model_name,
            config: files.config,
        })
    }
    /// The official table for this projection: the loaded list without the
    /// recommendation cards' weights, each with its presence. katagotraining's strongest and latest
    /// networks stay even when a card offers them, so the table always shows its two markers.
    fn official_weights_view(
        &self,
        view: &ResourcesView,
        used: &mut WeightUsage,
        mut row_files: Option<&mut RowFiles>,
    ) -> Vec<OfficialWeightView> {
        let cards: Vec<&r::Model> = view
            .recommendation
            .iter()
            .flat_map(|rec| &rec.models)
            .filter_map(|card| self.resources.catalog.models.get(&card.id))
            .collect();
        self.resources
            .online
            .iter()
            .filter(|w| {
                w.recommended
                    || w.latest
                    || !cards.iter().any(|m| {
                        m.model_name().eq_ignore_ascii_case(&w.name)
                            || w.sha256.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&m.sha256))
                    })
            })
            .map(|w| OfficialWeightView {
                weight: w.clone(),
                presence: presence(&view.inventory.weights, used, &w.name, w.sha256.as_deref(), row_files.as_deref_mut()),
            })
            .collect()
    }
    pub(super) fn take_resources_view(&mut self, full: bool) -> (Option<ResourcesView>, Option<Vec<OfficialWeightView>>) {
        let fg = self
            .engines
            .foreground()
            .and_then(|i| self.engines.profile_of(i))
            .map(|p| (p.id.clone(), self.engines.foreground_complete()));
        let version = self
            .engines
            .foreground()
            .and_then(|id| self.engines.profile_of(id).filter(|p| !p.is_remote()))
            .and_then(|profile| split_command(&profile.command).into_iter().next())
            .and_then(|executable| self.resource_verified_version(&executable));
        if self.resources.projected_version != version {
            self.resources.projected_version = version;
            self.resources.revision += 1;
        }
        if self.resources.projected_startup != Some(self.config.engine.startup) {
            self.resources.projected_startup = Some(self.config.engine.startup);
            self.resources.revision += 1;
        }
        if self.resources.projected_profiles != self.config.engine.engines || self.resources.projected_foreground != fg
        {
            self.resources.projected_profiles = self.config.engine.engines.clone();
            self.resources.projected_foreground = fg;
            self.resources.revision += 1;
        }
        if !full && self.resources.sent == Some(self.resources.revision) {
            return (None, None);
        }
        self.resources.sent = Some(self.resources.revision);
        let (v, mut used) = self.resource_projection();
        self.resources.view.last_outcome = None;
        // Task progress changes the resources view several times a second; the table (about a
        // thousand rows) goes again only when the list or what decides its presence changed.
        let list = self.resources.online_revision;
        if !full && self.resources.official_sent.as_ref().is_some_and(|sent| sent.matches(list, &v, &mut used)) {
            return (Some(v), None);
        }
        let mut row_files = RowFiles::default();
        let official = self.official_weights_view(&v, &mut used, Some(&mut row_files));
        self.resources.official_sent = Some(OfficialKey {
            list,
            weights: v.inventory.weights.clone(),
            profiles: used.profiles,
            cards: v.recommendation.iter().flat_map(|rec| rec.models.iter().map(|m| m.id.clone())).collect(),
            row_files,
        });
        (Some(v), Some(official))
    }
}
/// Cards, the incremental check and table rows share one observation per inventory copy.
#[derive(Default)]
struct WeightUsage {
    profiles: Vec<UsedWeight>,
    files: BTreeMap<usize, bool>,
}
impl WeightUsage {
    fn file_exists(&self, path: &Path) -> bool {
        // Path equality ignores a trailing separator, but opening a regular file does not.
        self.profiles.iter().find(|u| path.as_os_str() == u.path.as_str()).map_or_else(|| path.is_file(), |u| u.exists)
    }
    fn available(&mut self, index: usize, path: &Path) -> bool {
        if let Some(&exists) = self.files.get(&index) {
            return exists;
        }
        let exists = self.file_exists(path);
        self.files.insert(index, exists);
        exists
    }
}
/// A local engine profile's weight: the file it opens, that file's model header when read, and
/// whether the file is there.
struct UsedWeight {
    gomoku: bool,
    profile_id: String,
    path: String,
    model_name: Option<String>,
    exists: bool,
}
impl UsedWeight {
    fn reference(&self) -> (&str, &str, Option<&str>) {
        (&self.profile_id, &self.path, self.model_name.as_deref())
    }
}
/// Each row depends on the copies it skipped and the first one it found. A card can stop
/// at a different copy. Profiles after a hit still count as users, but not as fallbacks.
#[derive(Default)]
struct RowFiles {
    inventory: BTreeMap<usize, bool>,
    fallbacks: std::collections::BTreeSet<usize>,
}
/// Where the weight `name` (digest `sha256` when the listing has one) is, by model identity, and
/// the profiles of `used` whose weight it is: a matching file in the weights folder that is still
/// there, else a profile's weight that is there, wherever it is. A profile naming a file that is
/// gone still uses the weight, but its path is no file of it.
fn presence(
    weights: &[r::InstalledWeight],
    used: &mut WeightUsage,
    name: &str,
    sha256: Option<&str>,
    mut row_files: Option<&mut RowFiles>,
) -> WeightPresence {
    let digest = |path: &str| weights.iter().find(|w| w.path == Path::new(path)).and_then(|w| w.sha256.as_deref());
    let mut path = weights
        .iter()
        .enumerate()
        .filter(|(_, w)| r::is_same_weight(name, sha256, &w.path, w.model_name.as_deref(), w.sha256.as_deref()))
        .find(|(i, w)| {
            let exists = used.available(*i, &w.path);
            if let Some(files) = &mut row_files {
                files.inventory.insert(*i, exists);
            }
            exists
        })
        .map(|(_, w)| w.path.to_string_lossy().into_owned());
    let mut used_by = Vec::new();
    for (i, u) in used.profiles.iter().enumerate() {
        if r::is_same_weight(name, sha256, Path::new(&u.path), u.model_name.as_deref(), digest(&u.path)) {
            used_by.push(u.profile_id.clone());
            if path.is_none() {
                if let Some(files) = &mut row_files {
                    files.fallbacks.insert(i);
                }
                if u.exists {
                    path = Some(u.path.clone());
                }
            }
        }
    }
    WeightPresence { path, used_by }
}
/// What the official table last sent was made from: the list load and the presence inputs.
struct OfficialKey {
    list: u64,
    weights: Vec<r::InstalledWeight>,
    profiles: Vec<UsedWeight>,
    cards: Vec<String>,
    row_files: RowFiles,
}
impl OfficialKey {
    fn matches(&self, list: u64, view: &ResourcesView, used: &mut WeightUsage) -> bool {
        self.list == list
            && self.weights == view.inventory.weights
            && self.profiles.iter().map(UsedWeight::reference).eq(used.profiles.iter().map(UsedWeight::reference))
            && self.cards.iter().eq(view.recommendation.iter().flat_map(|rec| rec.models.iter().map(|m| &m.id)))
            && self.row_files.fallbacks.iter().all(|&i| self.profiles[i].exists == used.profiles[i].exists)
            && self.row_files.inventory.iter().all(|(&i, &exists)| used.available(i, &self.weights[i].path) == exists)
    }
}
/// Reads user-selected paths outside the workbench lock before pure profile planning. `version`
/// is the chosen executable's (None when it has not been checked; planning then refuses a setup
/// that runs it). 使用此权重 on a profile keeps that profile's program, so only the weight must be
/// there.
pub fn prepare_resource_setup(
    engine: ResourceEngineChoice,
    weight: String,
    version: Option<String>,
    scope: r::SetupScope,
) -> r::ResourceResult<r::SetupChoice> {
    let executable = PathBuf::from(&engine.executable);
    let config = PathBuf::from(&engine.config);
    let weight = PathBuf::from(weight);
    let keeps_program = scope == r::SetupScope::Weight;
    if !weight.is_file() || !keeps_program && (!executable.is_file() || !config.is_file()) {
        return Err(r::ResourceError::Invalid("Selected setup file is missing".into()));
    }
    let model_name = r::read_weight_model_name(&weight);
    let model_display_name = model_name
        .clone()
        .unwrap_or_else(|| weight.file_name().unwrap_or_default().to_string_lossy().into_owned());
    Ok(r::SetupChoice {
        asset_id: engine.asset_id,
        executable,
        weight,
        config,
        model_display_name,
        model_name,
        engine_version: version,
        experimental_backend: engine.backend,
        update_profile_id: engine.update_profile_id,
        scope,
        set_as_default: false,
        switch_now: false,
    })
}
fn safe_detail(text: &str, store: &r::ResourceStore) -> String {
    let sanitized = crate::sanitize::sanitize(text);
    let root = store.root().to_string_lossy();
    sanitized
        .split_whitespace()
        .map(|s| {
            if (s.contains('/') || s.contains('\\')) && !s.starts_with(root.as_ref()) {
                "[path-or-url]"
            } else {
                s
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(512)
        .collect()
}
fn fetch_text(fetch: &dyn r::Fetch, url: &str) -> r::ResourceResult<String> {
    let clock = r::MonotonicClock::new();
    let cancel = AtomicBool::new(false);
    fetch_text_bounded(fetch, &clock, url, &cancel, r::STALL_TIMEOUT)
}

fn fetch_text_bounded(
    fetch: &dyn r::Fetch,
    clock: &dyn r::ProbeClock,
    url: &str,
    cancel: &AtomicBool,
    stall_timeout: std::time::Duration,
) -> r::ResourceResult<String> {
    if cancel.load(Ordering::Acquire) {
        return Err(r::ResourceError::Cancelled);
    }
    let mut response = fetch.get(url, None)?;
    if response.status != 200 {
        return Err(r::ResourceError::Http(response.status));
    }
    const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    let mut last_data = clock.now();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(r::ResourceError::Cancelled);
        }
        match response.body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_METADATA_BYTES {
                    return Err(r::ResourceError::Invalid("Remote metadata too large".into()));
                }
                raw.extend_from_slice(&buf[..n]);
                last_data = clock.now();
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if cancel.load(Ordering::Acquire) {
                    return Err(r::ResourceError::Cancelled);
                }
                if clock.now().saturating_sub(last_data) >= stall_timeout {
                    return Err(r::ResourceError::TimedOut(
                        "Timed out reading remote metadata".into(),
                    ));
                }
            }
            Err(e) => {
                if cancel.load(Ordering::Acquire) {
                    return Err(r::ResourceError::Cancelled);
                }
                return Err(r::ResourceError::Interrupted(e.to_string()));
            }
        }
    }
    String::from_utf8(raw).map_err(|_| r::ResourceError::Invalid("Remote metadata is not valid UTF-8".into()))
}
/// Loads the official network list: katagotraining's networks table in its order, with the
/// strongest network's digest and size from its API (Java `fetchOfficialWeights`). The table must
/// load. The strongest API is optional; when it answers, its network is the one marked strongest
/// (leading the list when the table lacks it), else the table's own badge stays.
pub fn fetch_remote_weights(fetch: &dyn r::Fetch) -> r::ResourceResult<Vec<r::RemoteWeight>> {
    let mut rows = r::parse_official_weight_table(&fetch_text(fetch, r::NETWORKS_URL)?)?;
    if let Ok(strongest) = fetch_text(fetch, r::STRONGEST_URL).and_then(|body| r::parse_official_strongest(&body)) {
        for row in &mut rows {
            row.recommended = row.name.eq_ignore_ascii_case(&strongest.name);
        }
        match rows.iter_mut().find(|w| w.recommended) {
            Some(row) => {
                row.sha256 = strongest.sha256;
                row.size_bytes = strongest.size_bytes;
            }
            None => rows.insert(0, strongest),
        }
    }
    Ok(rows)
}
/// Executes the real acquisition/verification seam with either native or deterministic adapters.
/// Downloads go through [`r::download_adaptive`] with the task's captured 下载源 settings and
/// admitted sites; NVIDIA manifests use [`r::RetryingFetch`].
pub fn run_resource_job(
    job: &ResourceJob,
    fetch: &(dyn r::Fetch + Sync),
    probe: &dyn r::Probe,
    mut progress: impl FnMut(&str, u64, Option<u64>),
) -> ResourceRun {
    let policy = r::AdaptivePolicy::default();
    run_resource_job_adaptive(job, fetch, job.route_clock.as_ref(), &policy, probe, |phase, p| {
        progress(phase, p.bytes, p.total)
    })
}

/// Executes a resource job with explicit [`r::ProbeClock`], [`r::AdaptivePolicy`] and rich
/// [`r::DownloadProgress`] callbacks (used by the Tauri shell and controlled-clock tests).
pub fn run_resource_job_adaptive(
    job: &ResourceJob,
    fetch: &(dyn r::Fetch + Sync),
    clock: &(dyn r::ProbeClock + Sync),
    policy: &r::AdaptivePolicy,
    probe: &dyn r::Probe,
    progress: impl FnMut(&str, r::DownloadProgress),
) -> ResourceRun {
    let mut sources = Vec::new();
    let mut events = Vec::new();
    let mut route_observations = Vec::new();
    let failed_download = RefCell::new(None);
    let mut installed_packages = Vec::new();
    let result = run_job(
        job,
        fetch,
        clock,
        policy,
        probe,
        progress,
        &mut sources,
        &failed_download,
        &mut events,
        &mut route_observations,
        &mut installed_packages,
    );
    let acceleration = result
        .is_err()
        .then(|| acceleration(&job.store, &job.catalog, job.machine.as_ref(), &job.host.loader_dirs).ok())
        .flatten();
    ResourceRun {
        result,
        replaced: installed_packages.into_iter().map(|package| package.executable).collect(),
        acceleration,
        sources,
        failed_download: failed_download.into_inner(),
        events,
        route_observations,
    }
}

pub(crate) fn format_download_event(ev: &r::DownloadEvent) -> Option<String> {
    match ev {
        r::DownloadEvent::CacheReused { source, age_secs, .. } => Some(format!(
            "route cache reused {} (age {}s)",
            source.destination, age_secs
        )),
        r::DownloadEvent::SourceSkippedCooldown { source, .. } => Some(format!(
            "skipped cooled-down source {}",
            source.destination
        )),
        r::DownloadEvent::ProbeSucceeded { source, sample, .. } => Some(format!(
            "probe ok {} ({} B/s, ttfb {} ms, {} B)",
            source.destination, sample.bytes_per_sec, sample.ttfb_ms, sample.bytes_read
        )),
        r::DownloadEvent::ProbeFailed {
            source,
            failure,
            detail,
            ..
        } => Some(format!(
            "probe failed {} ({failure:?}: {})",
            source.destination,
            crate::sanitize::sanitize(detail)
        )),
        r::DownloadEvent::Switched {
            notice,
            from_bps,
            to_bps,
        } => {
            let from = notice
                .from
                .as_ref()
                .map_or("initial", |s| s.destination.as_str());
            Some(format!(
                "switch #{} {} -> {} (reason={:?}, from_bps={:?}, to_bps={:?})",
                notice.seq, from, notice.to.destination, notice.reason, from_bps, to_bps
            ))
        }
        r::DownloadEvent::SourceAttemptEnded { .. } => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_job(
    job: &ResourceJob,
    fetch: &(dyn r::Fetch + Sync),
    clock: &(dyn r::ProbeClock + Sync),
    policy: &r::AdaptivePolicy,
    probe: &dyn r::Probe,
    mut progress: impl FnMut(&str, r::DownloadProgress),
    sources: &mut Vec<(String, Option<String>)>,
    failed_download: &RefCell<Option<Vec<String>>>,
    events: &mut Vec<String>,
    route_observations: &mut Vec<r::RouteObservation>,
    installed_packages: &mut Vec<r::InstalledPackage>,
) -> r::ResourceResult<ResourceCompletion> {
    if job.cancel.load(Ordering::Acquire) {
        return Err(r::ResourceError::Cancelled);
    }
    let manifest_fetch = r::RetryingFetch::new(fetch, &job.cancel);
    let mut route_memory = job.route_memory.clone();
    let mut record_event = |ev: r::DownloadEvent| {
        if let Some(line) = format_download_event(&ev) {
            events.push(line);
        }
        if let r::DownloadEvent::SourceAttemptEnded { url, error, .. } = ev {
            sources.push((url, error));
        }
    };
    let mut run_download = |dir: &Path,
                            spec: &r::DownloadSpec,
                            plan: &r::DownloadPlan,
                            progress: &mut dyn FnMut(&str, r::DownloadProgress)|
     -> r::ResourceResult<r::Downloaded> {
        let now = clock.now();
        let (effective_plan, hints) = route_memory.prepare_plan(plan, now);
        let (res, obs) = r::download_adaptive_with_route(
            fetch,
            clock,
            dir,
            spec,
            &effective_plan,
            &hints,
            policy,
            &job.cancel,
            |p| progress("downloading", p),
            &mut record_event,
        );
        let _ = route_memory.record_download(&obs, job.route_epoch, &job.network_env, clock.now());
        route_observations.push(obs);
        if res.is_err() {
            *failed_download.borrow_mut() = Some(spec.urls.clone());
        }
        res
    };
    let mut out = ResourceCompletion::default();
    let mut quick_model = None;
    let mut human_sl_model = None;
    let mut download_item =
        |item: &ResourceItem, progress: &mut dyn FnMut(&str, r::DownloadProgress)| -> r::ResourceResult<()> {
            match item {
                ResourceItem::Package { asset, backend, .. } => {
                    let a = job.catalog.asset(asset)?;
                    let plan = r::DownloadPlan::build(
                        &job.catalog.asset_url(a)?,
                        &[],
                        &job.download,
                        &job.download_sites,
                    );
                    let spec = r::DownloadSpec {
                        urls: plan.urls(),
                        file_name: a.asset_name.clone(),
                        size: Some(a.size_bytes),
                        sha256: Some(a.sha256.clone()),
                    };
                    let d = run_download(&job.store.downloads_dir(), &spec, &plan, progress)?;
                    progress("installing", r::DownloadProgress::bytes_only(d.size, Some(d.size)));
                    installed_packages.push(job.store.install_package(
                        &job.catalog,
                        asset,
                        &d.path,
                        r::ResourceSource::Download,
                        *backend,
                        &job.cancel,
                    )?);
                }
                ResourceItem::Model { model } => {
                    let m = job.catalog.model(model)?;
                    if !m.analysis {
                        return Err(r::ResourceError::Invalid("Not an analysis weight".into()));
                    }
                    let plan = r::DownloadPlan::build(
                        &job.catalog.model_url(m),
                        &[],
                        &job.download,
                        &job.download_sites,
                    );
                    let spec = r::DownloadSpec {
                        urls: plan.urls(),
                        file_name: m.file_name.clone(),
                        size: Some(m.size_bytes),
                        sha256: Some(m.sha256.clone()),
                    };
                    let d = run_download(&job.store.weights_dir(), &spec, &plan, progress)?;
                    job.store.register_weight(&job.catalog, &d)?;
                }
                ResourceItem::OnlineWeight { name } => {
                    let m = job
                        .online
                        .iter()
                        .find(|m| &m.name == name)
                        .ok_or_else(|| r::ResourceError::Invalid("Network is not in the official cache".into()))?;
                    let plan = r::DownloadPlan::build(&m.download_url, &[], &job.download, &job.download_sites);
                    let spec = r::DownloadSpec {
                        urls: plan.urls(),
                        file_name: m.file_name(),
                        size: m.size_bytes,
                        sha256: m.sha256.clone(),
                    };
                    let d = run_download(&job.store.weights_dir(), &spec, &plan, progress)?;
                    job.store.register_weight(&job.catalog, &d)?;
                }
                ResourceItem::QuickModel => {
                    let m = job.catalog.model(QUICK_MODEL)?;
                    let plan = r::DownloadPlan::build(
                        &job.catalog.model_url(m),
                        &[],
                        &job.download,
                        &job.download_sites,
                    );
                    let spec = r::DownloadSpec {
                        urls: plan.urls(),
                        file_name: m.file_name.clone(),
                        size: Some(m.size_bytes),
                        sha256: Some(m.sha256.clone()),
                    };
                    let d = run_download(&job.store.quick_models_dir(), &spec, &plan, progress)?;
                    quick_model = Some(d.path.to_string_lossy().into_owned());
                }
                ResourceItem::HumanSlModel => {
                    let m = job.catalog.model(HUMAN_SL_MODEL)?;
                    let directory = job.store.human_sl_models_dir();
                    // HumanSL is not on GitHub: no accelerator, and whatever 下载源 says, its KataGo
                    // address and, once approved, the website mirror's copy of the same file.
                    let mirrors: Vec<String> = job.mirror.human_sl_model(&m.file_name).into_iter().collect();
                    let plan = r::DownloadPlan::build(
                        &job.catalog.model_url(m),
                        &mirrors,
                        &job.download,
                        &job.download_sites,
                    );
                    let spec = r::DownloadSpec {
                        urls: plan.urls(),
                        file_name: m.file_name.clone(),
                        size: Some(m.size_bytes),
                        sha256: Some(m.sha256.clone()),
                    };
                    let result = run_download(&directory, &spec, &plan, progress);
                    if result.is_err() && !matches!(result, Err(r::ResourceError::Cancelled)) {
                        let _ = std::fs::remove_file(directory.join(format!("{}.part", m.file_name)));
                    }
                    human_sl_model = Some(result?.path.to_string_lossy().into_owned());
                }
                ResourceItem::NvidiaRuntime { backend, .. } => {
                    // The manifests are downloads too: a failed read is told as its address's.
                    let manifest = |url: &str| {
                        fetch_text_bounded(&manifest_fetch, clock, url, &job.cancel, policy.stall_timeout).inspect_err(|_| {
                            *failed_download.borrow_mut() = Some(vec![url.to_string()]);
                        })
                    };
                    let cuda = manifest(r::CUDA_MANIFEST_URL)?;
                    let cudnn = manifest(r::CUDNN_MANIFEST_URL)?;
                    let packages = r::nvidia_runtime_packages(&cuda, &cudnn, backend)?;
                    let mut archives = Vec::new();
                    for p in packages {
                        let spec = p.download_spec()?;
                        let plan = r::DownloadPlan::build(&p.url, &[], &job.download, &job.download_sites);
                        let d = run_download(&job.store.runtime_downloads_dir(), &spec, &plan, progress)?;
                        archives.push((p, d.path));
                    }
                    progress("installing", r::DownloadProgress::bytes_only(0, None));
                    job.store.install_nvidia_runtime(&archives, &job.cancel)?;
                }
            }
            Ok(())
        };
    match &job.operation {
        ResourceCommand::Inspect { refresh } => {
            out.machine = if *refresh || job.machine.is_none() {
                Some(r::detect_machine(probe, std::env::consts::OS, std::env::consts::ARCH))
            } else {
                job.machine.clone()
            };
        }
        ResourceCommand::Download { item } => download_item(item, &mut progress)?,
        ResourceCommand::RepairTensorRt { .. } => {
            download_item(
                &ResourceItem::Package {
                    asset: "windows-nvidia".into(),
                    confirmed: true,
                    backend: None,
                    weight: None,
                },
                &mut progress,
            )?;
            download_item(
                &ResourceItem::Package {
                    asset: "windows-tensorrt".into(),
                    confirmed: true,
                    backend: None,
                    weight: None,
                },
                &mut progress,
            )?;
            download_item(
                &ResourceItem::NvidiaRuntime {
                    backend: "tensorrt".into(),
                    confirmed: true,
                },
                &mut progress,
            )?;
        }
        ResourceCommand::ImportPackage {
            path: Some(path),
            backend,
            confirmed,
        } => {
            let platform = job
                .machine
                .as_ref()
                .and_then(|m| m.platform())
                .ok_or_else(|| r::ResourceError::Invalid("Detect the machine before importing".into()))?;
            if !confirmed {
                let size = std::fs::metadata(path)?.len();
                let experimental = job
                    .catalog
                    .assets_for_platform(platform)
                    .filter(|a| a.size_bytes == size && a.release_tier == r::SupportTier::Experimental)
                    .collect::<Vec<_>>();
                if !experimental.is_empty() {
                    let digest = r::sha256_file(Path::new(path))?;
                    if experimental.iter().any(|a| a.sha256.eq_ignore_ascii_case(&digest)) {
                        return Err(r::ResourceError::ExperimentalPackage);
                    }
                }
            }
            installed_packages.push(job.store.import_package(
                &job.catalog,
                platform,
                Path::new(path),
                *backend,
                &job.cancel,
            )?);
        }
        ResourceCommand::ImportWeight { path: Some(path) } => {
            job.store.import_weight(&job.catalog, Path::new(path), &job.cancel)?;
        }
        ResourceCommand::ImportHumanSlModel { path: Some(path) } => {
            human_sl_model = Some(job.store.import_human_sl_model(
                job.catalog.model(HUMAN_SL_MODEL)?, Path::new(path), &job.cancel,
            )?.to_string_lossy().into_owned());
        }
        ResourceCommand::Verify { target, weight } => {
            verify_target(job, probe, target, weight.as_deref(), false, &mut out);
        }
        ResourceCommand::ChooseLocalEngine { choice } => {
            let engine = ResourceEngineChoice {
                asset_id: "local".into(),
                executable: choice
                    .executable
                    .clone()
                    .ok_or_else(|| r::ResourceError::Invalid("Executable selection missing".into()))?,
                config: choice
                    .config
                    .clone()
                    .ok_or_else(|| r::ResourceError::Invalid("Config selection missing".into()))?,
                backend: None,
                update_profile_id: None,
            };
            let weight = choice
                .weight
                .clone()
                .ok_or_else(|| r::ResourceError::Invalid("Weight selection missing".into()))?;
            verify_target(job, probe, &engine, Some(&weight), false, &mut out);
            out.chosen = Some((engine, weight));
        }
        ResourceCommand::RepairAnalysisConfig => {
            job.store.repair_analysis_config()?;
        }
        ResourceCommand::CleanNvidiaCache { confirmed } => {
            out.cache_bytes = Some(if *confirmed {
                job.store.clean_runtime_cache(true)?
            } else {
                job.store.runtime_cache_size()?
            });
        }
        _ => {
            return Err(r::ResourceError::Invalid(
                "Unsupported off-lock resource operation".into(),
            ))
        }
    }
    // A package the user asked for is checked as soon as it is installed: the engine is started for
    // its version (and the required CUDA probe), so the page shows whether it runs.
    if let Some(package) = installed_packages.last().filter(|_| {
        matches!(
            job.operation,
            ResourceCommand::Download { item: ResourceItem::Package { .. } } | ResourceCommand::ImportPackage { .. }
        )
    }) {
        progress("verifying", r::DownloadProgress::bytes_only(0, None));
        let accepts_onnx = job.catalog.accepts_onnx(&package.receipt.asset_id, Some(&package.receipt.version));
        let paths = job.excluded.lock().unwrap().clone();
        let excluded = WeightFiles::new(paths);
        let suitable = |path: &Path| (accepts_onnx || !r::onnx_weight(path)) && !excluded.contains(path);
        let usable = |path: &&String| suitable(Path::new(path)) && Path::new(path).is_file();
        let weight = if let ResourceCommand::Download {
            item: ResourceItem::Package { weight: Some(path), .. },
        } = &job.operation {
            // The guide confirms a particular pair. Never substitute a model from another entry.
            if !usable(&path) {
                return Err(r::ResourceError::Invalid("Selected setup weight unavailable".into()));
            }
            Some(path.clone())
        } else {
            job.current_weight.iter().chain(&job.setup_weights).find(usable).cloned().or_else(|| {
                let weights = job.store.inventory().ok()?.weights;
                weights.iter()
                    .filter(|w| suitable(&w.path))
                    .min_by_key(|w| w.catalog_model_id.is_none())
                    .map(|w| w.path.to_string_lossy().into_owned())
            })
        };
        let target = ResourceEngineChoice {
            asset_id: package.receipt.asset_id.clone(),
            executable: package.executable.to_string_lossy().into_owned(),
            config: job.store.gtp_config().to_string_lossy().into_owned(),
            backend: package.receipt.experimental_backend,
            update_profile_id: None,
        };
        // A reinstalled package the foreground engine runs is new files: they are started too.
        verify_target(job, probe, &target, weight.as_deref(), true, &mut out);
    }
    out.quick_model = quick_model;
    out.human_sl_model = human_sl_model;
    if job.cancel.load(Ordering::Acquire)
        && matches!(
            job.operation,
            ResourceCommand::Inspect { .. }
                | ResourceCommand::Verify { .. }
                | ResourceCommand::ChooseLocalEngine { .. }
        )
    {
        return Err(r::ResourceError::Cancelled);
    }
    for weight in job.current_weight.iter().chain(out.chosen.iter().map(|(_, w)| w)) {
        if let Some(name) = r::read_weight_model_name(Path::new(weight)) {
            out.weight_headers.insert(weight.clone(), name);
        }
    }
    out.inventory = job.store.inventory()?;
    out.acceleration = acceleration(
        &job.store,
        &job.catalog,
        out.machine.as_ref().or(job.machine.as_ref()),
        &job.host.loader_dirs,
    )?;
    out.runtime_present = job.store.runtime_dir().is_dir();
    Ok(out)
}
/// `installed`: the target's files were just installed, so the running engine (started from the
/// files before) says nothing about them.
fn verify_target(
    job: &ResourceJob,
    probe: &dyn r::Probe,
    target: &ResourceEngineChoice,
    weight: Option<&str>,
    installed: bool,
    out: &mut ResourceCompletion,
) {
    let backend = job
        .catalog
        .assets
        .get(job.installed_asset.as_ref().unwrap_or(&target.asset_id))
        .map(|a| a.backend.as_str())
        .unwrap_or("");
    let active = job
        .active_executable
        .as_ref()
        // An explicit NVIDIA activation checks the installed program and selected model,
        // even when a foreground process uses the same executable path.
        .filter(|(exe, _)| !installed && !matches!(backend, "cuda" | "tensorrt") && exe == &target.executable);
    // Java validates through `configureBundledProcessBuilder`, whose macOS refusal escaped the
    // check and left it unanswered; here the refusal is the check's answer.
    let refusal = active
        .is_none()
        .then(|| job.host.refuse_engine(&job.catalog, Path::new(&target.executable)))
        .flatten();
    if let Some(refusal) = refusal {
        // A missing runtime is a missing dependency; a system too old is no start at all.
        let status = match refusal {
            crate::engine::diagnosis::StartupDiagnosis::NvidiaRuntimeMissing { .. } => {
                r::ValidationStatus::MissingDependency
            }
            _ => r::ValidationStatus::StartFailed,
        };
        out.validation = Some((
            target.executable.clone(),
            r::EngineValidation {
                status,
                version: None,
                detail: refusal.to_string(),
                diagnosis: Some(refusal),
            },
        ));
        return;
    }
    let mut validation = match r::verify_engine(
        probe,
        Path::new(&target.executable),
        matches!(backend, "cuda" | "tensorrt"),
        active.is_some(),
    ) {
        Ok(answer) => answer,
        Err(_) if matches!(job.operation, ResourceCommand::ImportPackage { .. })
            && job.cancel.load(Ordering::Acquire) => return,
        Err(error) => r::classify_version(Err(error), false),
    };
    if let Some((_, version)) = active {
        validation.version = Some(version.clone());
    }
    if active.is_none()
        && matches!(validation.status, r::ValidationStatus::Valid)
        && backend == "cuda"
        && job
            .machine
            .as_ref()
            .is_some_and(|m| m.cuda_compatibility == r::CudaCompatibility::ProbeRequired)
    {
        let paths = job.excluded.lock().unwrap().clone();
        let excluded = WeightFiles::new(paths);
        out.cuda = Some(if let Some(weight) = weight.filter(|w| !excluded.contains(Path::new(w))) {
            r::verify_cuda(
                probe,
                Path::new(&target.executable),
                Path::new(&target.config),
                Path::new(weight),
            )
        } else {
            r::CudaProbeResult {
                passed: false,
                timed_out: false,
                detail: "CUDA probe requires a weight".into(),
            }
        });
        if let Some(weight) = weight.filter(|_| out.cuda.as_ref().is_some_and(|p| p.passed)) {
            out.cuda_verified = Some((target.executable.clone(), target.config.clone(), weight.to_owned()));
        }
    }
    if out.cuda.as_ref().is_some_and(|p| !p.passed) {
        validation.status = r::ValidationStatus::MissingDependency;
    }
    out.validation = Some((target.executable.clone(), validation));
}
fn add_missing_runtimes(option: &mut r::PackageOption, row: &ResourceAccelerationView) {
    // TensorRT also needs the shared CUDA files. Report only the groups actually missing.
    let cuda = r::windows_nvidia_runtime_files("cuda");
    if row.missing.iter().any(|file| cuda.contains(&file.as_str())) {
        option.missing_dependencies.push(r::MissingDependency::WindowsNvidiaRuntime);
    }
    if row.backend == "tensorrt" && row.missing.iter().any(|file| !cuda.contains(&file.as_str())) {
        option.missing_dependencies.push(r::MissingDependency::TensorRtRuntime);
    }
}

/// The NVIDIA rows of 英伟达显卡提速组件: on Windows, the runtime files neither this app's runtime
/// nor the `loader_dirs` hold (the files a packaged engine is refused without).
fn acceleration(
    store: &r::ResourceStore,
    catalog: &r::Catalog,
    machine: Option<&r::MachineFacts>,
    loader_dirs: &[std::path::PathBuf],
) -> r::ResourceResult<Vec<ResourceAccelerationView>> {
    let windows = machine.map_or(cfg!(windows), |m| m.os == "windows");
    let dirs: Vec<_> = std::iter::once(store.runtime_dir()).chain(loader_dirs.iter().cloned()).collect();
    let cache = store.runtime_cache_size()?;
    let mut rows = Vec::new();
    for backend in ["cuda", "tensorrt"] {
        rows.push(ResourceAccelerationView {
            backend: backend.into(),
            applicable: windows,
            missing: if windows {
                r::missing_windows_nvidia_runtime(backend, &dirs)
                    .into_iter()
                    .map(str::to_string)
                    .collect()
            } else {
                Vec::new()
            },
            cache_bytes: cache,
            experimental: false,
        });
    }
    if let Some(facts) = machine.filter(|m| m.os == "linux") {
        if let Some(cuda) = rows.iter_mut().find(|r| r.backend == "cuda") {
            let recommendation = r::recommend(facts, catalog);
            let asset = recommendation
                .packages
                .iter()
                .find(|p| p.recommended)
                .and_then(|p| catalog.assets.get(&p.asset_id))
                .filter(|a| a.backend == "cuda")
                .or_else(|| catalog.assets_for_platform("linux-x64").find(|a| a.backend == "cuda"));
            cuda.missing = match (&facts.loader_libraries, asset) {
                (Some(found), Some(asset)) => asset
                    .external_libraries
                    .iter()
                    .filter(|lib| !found.contains(lib))
                    .cloned()
                    .collect(),
                (None, _) => vec!["loader-cache-unknown".into()],
                _ => Vec::new(),
            };
        }
    }
    for backend in ["directml", "openvino", "rocm"] {
        rows.push(ResourceAccelerationView {
            backend: backend.into(),
            applicable: windows,
            missing: Vec::new(),
            cache_bytes: 0,
            experimental: true,
        });
    }
    Ok(rows)
}

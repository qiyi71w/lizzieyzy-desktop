//! 自动棋谱快析 (Java `AutomaticQuickAnalysisTask`, `AutomaticQuickAnalysisEngineAdapter`): after
//! a record is opened, its main-trunk moves without analysis are analysed in the background, by a
//! KataGo analysis process or by borrowing the foreground engine (the foreground lease).
//!
//! A task belongs to one document. It makes attempts: an attempt asks for every missing move and
//! ends when the answers are in (completed), when something fails (the task retries later with a
//! growing delay; the foreground engine may analyse meanwhile) or when the task is cancelled. The
//! foreground engine stays idle while a task is active, and resumes when the task ends unless the
//! user paused analysis or the borrowed engine could not be given back.
//!
//! The user's pause cancels the task of that document for good: resuming analysis does not bring
//! it back; opening a record starts afresh. Results go to the node they were asked for, in the
//! document they were asked for, as the foreground engine's results do; they never mark the
//! document changed.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use super::analysis::{fill_pv_captures, node_analysis, AnalysisStore, BorrowRefusal};
use super::resources::QUICK_MODEL;
use super::Workbench;
use crate::api::{
    AnalysisUnfit, ApiError, LeaseAvailabilityView, QuickAnalysisView, QuickModelStatus, QuickModelView,
    UnrestoredReason,
};
use crate::engine::dialect::{self, EngineCategory};
use crate::engine::analysis_command::{self, recommended_threads, AnalysisConfig, MadeCommand};
use crate::engine::gtp::{join_command, prepare_launch, InfoLine};
use crate::engine::kata_analysis::{self, QueryOptions, Response};
use crate::engine::profile::EngineProfile;
use crate::engine::runtime::{InstanceId, LaunchError, LeaseAvailability, LeaseFailure, Phase, RulesOutcome, RuntimeEvent};
use crate::engine::ssh::SshSettings;
use crate::formats::ReadError;
use crate::record::{GameRecord, GameType, NodeId, RecordFormat, Stone, ROOT};
use crate::resources as r;
use crate::settings::{AnalysisEngineSettings, PvVisitsMode};

mod preload;

/// Java `RETRY_MILLIS`, `MAX_RETRY_MILLIS`, `WATCHDOG_MILLIS`, `NAVIGATION_MILLIS`.
const RETRY: Duration = Duration::from_millis(1800);
const MAX_RETRY: Duration = Duration::from_millis(30_000);
const WATCHDOG: Duration = Duration::from_millis(30_000);
const NAVIGATION: Duration = Duration::from_millis(700);
/// Visits a borrowed engine searches per position (Java `FLASH_ANALYSIS_MIN_VISITS`).
const LEASE_VISITS: u64 = 16;
/// A borrowed engine first analyses an overview of longer games (first, last, every 8th move).
const OVERVIEW_MIN: usize = 24;
const OVERVIEW_STEP: usize = 8;
/// Managed Windows NVIDIA engines whose GPU an analysis process would compete for
/// (`isBundledNvidiaCommand`, `isBundledTensorRtCommand`).
const NVIDIA_ASSETS: [&str; 2] = ["windows-nvidia", "windows-tensorrt"];
const TENSORRT_ASSET: &str = "windows-tensorrt";

/// An open whose record waits until the borrowed engine is given back.
pub(super) type DeferredOpen = (u64, Result<(RecordFormat, GameRecord), ReadError>);

#[derive(Default)]
pub(super) struct QuickFlow {
    task: Option<Task>,
    next_task: u64,
    /// The document whose quick analysis the user's pause cancelled (`userCancelledQuickAnalysisRoot`).
    cancelled_doc: Option<u64>,
    /// A cancelled task's borrowed engine still being given back.
    releasing: Option<u64>,
    deferred_open: Option<DeferredOpen>,
    /// A task starts here after browsing, when the open record still lacks analysis.
    start_at: Option<Instant>,
    /// A preloaded analysis process and its command (`analysis-engine-preload`).
    warm: Option<(InstanceId, String)>,
    /// A dedicated worker can outlive its source's foreground seat.
    worker_source: Option<(InstanceId, String)>,
    /// 启动Lizzie时预加载引擎 waiting for its conditions.
    warmup: Option<preload::Warmup>,
    /// Lightweight model files checked against the catalog digest, by path
    /// (`isValidQuickAnalysisModelFile`); a changed size or time is checked again.
    verified: Mutex<HashMap<PathBuf, Verified>>,
    /// The missing analysis engine was reported (Java logs it once per run of the application).
    missing_engine_logged: bool,
    /// The analysis engine refused a document's rules while its command was the user's own
    /// ([`Workbench::analysis_rules_refused`]): the document, the command before tuning and the
    /// rules refused. It is not asked the same again.
    refused: Option<(u64, String, serde_json::Value)>,
    /// The document whose task ended because the analysis engine does not analyse it
    /// ([`Workbench::analysis_unfit`]), and why: shown until a task of it can run.
    held: Option<(u64, AnalysisUnfit)>,
    /// A record lost its hold with the tie between the analysis command and its engine entry
    /// ([`Workbench::analysis_source_untied`]) and is tried again once whoever replaced the
    /// entries is done with the engines ([`Workbench::quick_start_untied`]), on the next tick
    /// at the latest.
    untied: bool,
}

struct Verified {
    size: u64,
    modified: Option<SystemTime>,
    sha256: String,
    valid: bool,
}

/// What a request's rules depend on besides the record (`currentAnalysisRulesSignature`).
pub(super) type RulesSignature = (bool, String, bool, String);

struct Task {
    doc: u64,
    failures: u32,
    retry_at: Option<Instant>,
    navigation_until: Option<Instant>,
    watchdog: Option<Instant>,
    attempt: Option<Attempt>,
    /// A failed attempt let the foreground engine analyse until the next attempt.
    foreground_resumed: bool,
    borrowed: bool,
    /// The rules settings the current attempt asks under; answers under others are dropped.
    rules: RulesSignature,
}

enum Attempt {
    Process {
        instance: InstanceId,
        /// The command it was started with: a hand-over keeps the process for 闪电分析.
        command: String,
        queries: HashMap<String, Query>,
        failed: bool,
    },
    Lease {
        lease: u64,
        queue: VecDeque<NodeId>,
        /// Giving the engine back after the attempt ended (failed or not).
        closing: Option<bool>,
    },
}

/// What a dedicated query, or a borrowed engine's search, was asked for.
pub(super) struct Query {
    pub(super) request: Option<crate::engine::runtime::WorkerRequest>,
    pub(super) node: NodeId,
    pub(super) stamp: u64,
    pub(super) komi: f64,
    /// The 和棋归属 a borrowed engine searched a Gomoku record with ([`Target::draw_bias`](crate::engine::runtime::Target::draw_bias));
    /// `None` for an analysis process, whose query carries none.
    pub(super) draw_bias: Option<i8>,
    pub(super) rules_rev: u64,
    pub(super) to_play: Stone,
}

impl Query {
    pub(super) fn answered(&mut self, diagnostics: &crate::diagnostics::Diagnostics, bytes: usize, result: Option<&InfoLine>) {
        if let Some(request) = self.request.take() {
            request.answer(diagnostics, bytes, result.map(|line| line.root_visits.unwrap_or_else(|| line.candidates.iter().map(|c| c.visits).sum())));
        }
    }
}

enum Readiness {
    Ready,
    Wait,
    Stop,
}

/// Which analysis asks to borrow the foreground engine (`AnalysisResourceCoordinator.Purpose`):
/// automatic quick analysis, or one the user started (整盘速览, 局部精析, 批量精析, 整盘精析).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnalysisPurpose {
    AutoQuick,
    Manual,
}

/// Why an analysis borrows the foreground engine ([`Workbench::analysis_borrow`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Borrow {
    /// 复用当前前台引擎.
    Chosen,
    /// The foreground engine is a cloud engine.
    Cloud,
    /// A managed Windows NVIDIA engine whose GPU an analysis process would compete for.
    Nvidia,
    /// The analysis command's program no longer exists.
    MissingEngine,
}

/// `major.minor` of a version text like `1.16.3` or `v1.17.0`.
fn version_at_least(version: &str, major: u32, minor: u32) -> Option<bool> {
    let digits = version.trim().trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut parts = digits.split(|c: char| !c.is_ascii_digit());
    let a: u32 = parts.next()?.parse().ok()?;
    let b: u32 = parts.next()?.parse().ok()?;
    Some((a, b) >= (major, minor))
}

/// The order a borrowed engine searches in: the overview first for longer games, then the rest.
fn lease_order(nodes: Vec<NodeId>) -> VecDeque<NodeId> {
    if nodes.len() < OVERVIEW_MIN {
        return nodes.into();
    }
    let last = nodes.len() - 1;
    let overview: Vec<usize> = [0, last]
        .into_iter()
        .chain((OVERVIEW_STEP..last).step_by(OVERVIEW_STEP))
        .collect();
    let mut order: VecDeque<NodeId> = overview.iter().map(|&i| nodes[i]).collect();
    order.extend(
        nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| !overview.contains(i))
            .map(|(_, &n)| n),
    );
    order
}

fn new_task(doc: u64) -> Task {
    Task {
        doc,
        failures: 0,
        retry_at: None,
        navigation_until: None,
        watchdog: None,
        attempt: None,
        foreground_resumed: false,
        borrowed: false,
        rules: Default::default(),
    }
}

impl Workbench {
    // -------------------------------------------------------------------- state

    /// The foreground engine leaves the position to a running quick analysis.
    pub(super) fn quick_holds_foreground(&self) -> bool {
        self.quick.task.as_ref().is_some_and(|t| !t.foreground_resumed)
    }

    /// Main-trunk moves and passes (not placeholders) without analysis (`hasMissingMainlineAnalysis`).
    pub(super) fn quick_missing(&self) -> Vec<NodeId> {
        let rec = &self.doc.record;
        rec.path_to(rec.line_end(ROOT))
            .into_iter()
            .filter(|&n| rec.node(n).kind.is_action())
            .filter(|&n| self.store.get(rec, n).is_none_or(|a| a.visits == 0))
            .collect()
    }

    /// `canContinueQuickAnalysisAfterHistoryNavigation`, the user's cancellation, and no manual
    /// flash analysis using the analysis engine.
    pub(super) fn quick_allowed(&self) -> bool {
        self.config.record.auto_quick_analyze_on_load
            && !self.paused
            && self.quick.cancelled_doc != Some(self.doc.id)
            && !self.flash_active()
            && !self.auto_analysis_active()
            && !self.whole_game_active()
            && !self.batch_engaged()
            && !self.tsumego_active()
            && !(self.engines.local_off().is_some() && self.analysis_runs_here(AnalysisPurpose::AutoQuick))
    }

    fn quick_readiness(&self, borrow: bool) -> Readiness {
        if !self.quick_allowed() {
            return Readiness::Stop;
        }
        // Which path applies depends on the foreground engine: wait while it starts.
        let foreground = self.engines.foreground();
        if foreground.is_some_and(|f| self.engines.phase(f) == Some(Phase::Starting)) {
            return Readiness::Wait;
        }
        if self.kifu_sync_pending() {
            return Readiness::Wait;
        }
        if !borrow {
            return Readiness::Ready;
        }
        // 棋类不符 waits for an engine of the record's 棋类.
        match self.borrow_availability() {
            Ok(()) => Readiness::Ready,
            Err(BorrowRefusal::Lease(LeaseAvailability::EngineNotReady | LeaseAvailability::ExistingLease))
            | Err(BorrowRefusal::Mismatch(_)) => Readiness::Wait,
            Err(BorrowRefusal::Lease(_)) => Readiness::Stop,
        }
    }

    /// The record's declared rules have not reached the foreground engine yet
    /// (`kifuEngineSyncPending`).
    fn kifu_sync_pending(&self) -> bool {
        match (self.engines.foreground(), self.target_rules()) {
            (Some(f), Some(rules)) => self.engines.rules_outcome(f, rules, self.rules_revision) == RulesOutcome::Pending,
            _ => false,
        }
    }

    // -------------------------------------------------------------------- engine choice

    /// The installed 快速曲线轻量模型: the configured file, else the one in the models folder,
    /// with the catalog's name, size and digest.
    pub(super) fn quick_model_path(&self) -> Option<PathBuf> {
        let model = self.resources.catalog().models.get(QUICK_MODEL)?;
        let installed = self.resources.store().quick_models_dir().join(&model.file_name);
        self.config
            .quick_model
            .path
            .as_ref()
            .map(PathBuf::from)
            .into_iter()
            .chain(std::iter::once(installed))
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&model.file_name))
                    && self.quick_model_valid(p, model.size_bytes, &model.sha256)
            })
    }

    /// Whether `path` is the catalog's file; its digest is computed once per size and time.
    fn quick_model_valid(&self, path: &Path, size: u64, sha256: &str) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() || meta.len() != size {
            return false;
        }
        let modified = meta.modified().ok();
        let mut verified = self.quick.verified.lock().unwrap();
        if let Some(v) = verified
            .get(path)
            .filter(|v| v.size == size && v.modified == modified && v.sha256 == sha256)
        {
            return v.valid;
        }
        let valid = r::sha256_file(path).is_ok_and(|d| d.eq_ignore_ascii_case(sha256));
        verified.insert(
            path.to_path_buf(),
            Verified {
                size,
                modified,
                sha256: sha256.to_string(),
                valid,
            },
        );
        valid
    }

    /// A download verified the lightweight model at `path` against the catalog.
    pub(super) fn quick_model_downloaded(&self, path: &Path) {
        let (Some(model), Ok(meta)) = (
            self.resources.catalog().models.get(QUICK_MODEL),
            std::fs::metadata(path),
        ) else {
            return;
        };
        self.quick.verified.lock().unwrap().insert(
            path.to_path_buf(),
            Verified {
                size: meta.len(),
                modified: meta.modified().ok(),
                sha256: model.sha256.clone(),
                valid: true,
            },
        );
    }

    /// Whether the foreground engine is KataGo 1.17 or later; `None` when unknown.
    fn foreground_katago_version_ok(&self) -> Option<bool> {
        let fg = self.engines.foreground()?;
        if !self.engines.is_katago(fg) {
            return Some(false);
        }
        let (_, version, _) = self.engines.identity(fg)?;
        version_at_least(&version, 1, 17)
    }

    /// The local KataGo, the model and the backend settings a lightweight quick analysis runs,
    /// when it is wanted and possible (`resolveQuickAnalysisEngineCommand`). The backend settings
    /// are the foreground engine's (`experimentalBackendOverrides`): the same KataGo build runs on
    /// the same backend. A remote foreground engine has no local KataGo.
    fn quick_light_parts(&self) -> Option<(String, PathBuf, Option<String>)> {
        if !self.config.quick_model.enabled || self.foreground_katago_version_ok() != Some(true) {
            return None;
        }
        let model = self.quick_model_path()?;
        let profile = self.engines.profile_of(self.engines.foreground()?)?;
        if profile.is_remote() {
            return None;
        }
        let exe = prepare_launch(&profile.command, self.engines.roots())?.program;
        Some((exe, model, analysis_command::backend_overrides(&profile.command)))
    }

    /// 精析设置's 远程引擎 when it is on (`analysis-engine-ssh-info.useJavaSSH`).
    pub(super) fn analysis_ssh(&self) -> Option<&SshSettings> {
        let a = &self.config.analysis_engine;
        a.use_ssh.then_some(&a.ssh)
    }

    /// Starts the analysis engine process for `command`, on the SSH host when 远程引擎 is on.
    fn start_analysis_worker(&mut self, command: &str, light: bool) -> Result<InstanceId, LaunchError> {
        let ssh = self.analysis_ssh().cloned();
        let worker = self.engines.start_worker_on(command, ssh.as_ref())?;
        let source = if light {
            self.engines.foreground().and_then(|f| self.engines.profile_of(f)).map(|p| p.id.as_str())
        } else { self.analysis_entry_id() };
        self.quick.worker_source = source.map(|id| (worker, id.to_owned()));
        Ok(worker)
    }

    pub(super) fn analysis_entry_id(&self) -> Option<&str> {
        let a = &self.config.analysis_engine;
        if a.command_customized { a.command_source.as_deref() }
        else { self.analysis_source(None).ok().map(|p| p.id.as_str()) }
    }

    pub(super) fn analysis_uses_entry(&self, id: &str) -> bool {
        // Leases use a normal engine instance. Only a dedicated process reserves
        // another entry, and it keeps its launch source across foreground changes.
        self.whole_game_uses_entry(id) || self.quick.worker_source.as_ref().is_some_and(|(worker, source)| {
            source == id && self.engines.worker_alive(*worker)
        })
    }

    /// `QuickAnalysisPrimaryReuse`: the one rule for whether an analysis borrows the foreground
    /// engine (the foreground lease) instead of running an analysis process, and why.
    ///
    /// - 复用当前前台引擎 borrows for every analysis.
    /// - A cloud foreground engine is borrowed by automatic quick analysis, and by the manual
    ///   analyses (整盘速览, 局部精析, 批量精析, 整盘精析) unless the analysis command is
    ///   customized or runs on 精析设置's SSH host (`shouldReuseForManualAnalysis`).
    /// - Automatic quick analysis also borrows a managed Windows NVIDIA engine (TensorRT always,
    ///   CUDA unless the lightweight model runs), and the foreground engine when the analysis
    ///   command's program no longer exists and the lightweight model does not run
    ///   (`analysisEngineMissing`).
    pub(super) fn analysis_borrow(&self, purpose: AnalysisPurpose) -> Option<Borrow> {
        let a = &self.config.analysis_engine;
        if a.reuse_current_engine {
            return Some(Borrow::Chosen);
        }
        let foreground = self.engines.foreground().and_then(|f| self.engines.profile_of(f));
        if foreground.is_some_and(|p| p.cloud.is_some())
            && (purpose == AnalysisPurpose::AutoQuick || (!a.command_customized && self.analysis_ssh().is_none()))
        {
            return Some(Borrow::Cloud);
        }
        if purpose != AnalysisPurpose::AutoQuick {
            return None;
        }
        if let Some(marker) = foreground.filter(|p| r::is_managed(p)).and_then(|p| p.managed.as_ref()) {
            if NVIDIA_ASSETS.contains(&marker.asset_id.as_str())
                && (marker.asset_id == TENSORRT_ASSET || self.quick_light_parts().is_none())
            {
                return Some(Borrow::Nvidia);
            }
        }
        (self.analysis_ssh().is_none()
            && self.quick_light_parts().is_none()
            && analysis_command::missing_local_program(&self.analysis_command_base(false), self.engines.roots()))
        .then_some(Borrow::MissingEngine)
    }

    /// The engine an analysis command is made from: the entry with id `engine` (a removed one is
    /// not replaced by another), else the foreground engine, else the default one.
    pub(super) fn analysis_source(&self, engine: Option<&str>) -> Result<&EngineProfile, &'static str> {
        let engines = &self.config.engine;
        match engine {
            Some(id) => engines.engines.iter().find(|p| p.id == id).ok_or(super::play::ENGINE_GONE),
            None => self
                .engines
                .foreground()
                .and_then(|f| self.engines.profile_of(f))
                .or_else(|| self.record_default_index().and_then(|i| engines.engines.get(i)))
                .ok_or("AnalysisEngineCommandHelper.noDefaultEngine"),
        }
    }

    /// 自动生成 / 选择引擎: the analysis command made from the entry with id `engine` (the
    /// foreground engine, else the default one), creating the `analysis.cfg` it names when missing.
    /// A Windows engine's `analysis.cfg` named as Windows does, while this program does not run
    /// on Windows, is found here through [`Self::set_windows_path_converter`]; one that cannot be,
    /// or one named relative to a starting folder that is not known, is reported unchecked, the
    /// command made all the same.
    pub fn generate_analysis_command(&self, engine: Option<&str>) -> Result<MadeCommand, &'static str> {
        let profile = self.analysis_source(engine)?;
        if profile.is_remote() {
            return Err("AnalysisEngineCommandHelper.remoteUnsupported");
        }
        let generated = analysis_command::from_engine_command(&profile.command, self.engines.roots())?;
        let (file, unchecked_config) = match generated.config {
            Some(AnalysisConfig::Host(path)) => (Some(path), None),
            Some(AnalysisConfig::Windows(path)) => match (self.windows_paths)(&path).filter(|p| p.is_absolute()) {
                Some(here) => (Some(here), None),
                None => (None, Some(path)),
            },
            Some(AnalysisConfig::Unresolved(path)) => (None, Some(path)),
            None => (None, None),
        };
        let created_config = match file {
            Some(path) if !path.exists() => {
                self.make_analysis_config(&path).ok_or("AnalysisEngineCommandHelper.generateConfigFailed")?;
                Some(path.to_string_lossy().into_owned())
            }
            _ => None,
        };
        Ok(MadeCommand { command: generated.command, created_config, unchecked_config })
    }

    /// Makes the missing `analysis.cfg` at `path`, unless it is in the 引擎与棋谱文件夹 and that
    /// takes no files now.
    fn make_analysis_config(&self, path: &Path) -> Option<()> {
        self.folder_guard().make_dir(path.parent()?).ok()?;
        r::create_file_once(path, r::ANALYSIS_EXAMPLE).ok()
    }

    /// How a Windows path names a file here while this program does not run on Windows (WSL's
    /// [`analysis_command::wslpath`]): `None` when it names none. Without one, a Windows engine's
    /// `analysis.cfg` named as Windows does is not checked.
    pub fn set_windows_path_converter(&mut self, convert: Box<dyn Fn(&str) -> Option<PathBuf> + Send>) {
        self.windows_paths = convert;
    }

    /// The analysis engine command before tuning ([`Self::analysis_command_origin`]).
    pub(super) fn analysis_command_base(&self, light: bool) -> String {
        self.analysis_command_origin(light).0
    }

    /// The analysis engine command before tuning, and the engine entry it is made from (its name
    /// and 引擎类别) when one is known: the lightweight model (when `light` and it is wanted) with
    /// the foreground engine's program and backend settings; the customized command, which
    /// 选择引擎 made from an entry or the user wrote (no entry: a removed one or one saved as
    /// another engine since ([`Self::analysis_source_untie`]), a changed or imported command); or
    /// one made from the current engine (else the saved one, from no entry). An entry not
    /// identified yet is not known. The lightweight model is a file of
    /// this machine: with 精析设置's 远程引擎 the configured remote command runs instead (Java
    /// sent the local paths to the SSH host).
    /// The final flag records whether this launch actually uses the lightweight model.
    fn analysis_command_origin(&self, light: bool) -> (String, Option<(&EngineProfile, EngineCategory)>, bool) {
        let a = &self.config.analysis_engine;
        fn entry(p: &EngineProfile) -> Option<(&EngineProfile, EngineCategory)> {
            p.category.map(|c| (p, c.category))
        }
        let light = (light && self.analysis_ssh().is_none())
            .then(|| self.quick_light_parts())
            .flatten()
            .and_then(|(exe, model, backend)| {
                let config = self.resources.store().analysis_config();
                if !config.is_file() {
                    self.make_analysis_config(&config)?;
                }
                let mut parts = vec![
                    exe,
                    "analysis".into(),
                    "-model".into(),
                    model.to_string_lossy().into_owned(),
                    "-config".into(),
                    config.to_string_lossy().into_owned(),
                ];
                if let Some(backend) = backend {
                    parts.extend(["-override-config".into(), backend]);
                }
                parts.push("-quit-without-waiting".into());
                join_command(&parts)
            });
        if let Some(command) = light {
            let foreground = self.engines.foreground();
            let entry = foreground
                .and_then(|f| self.engines.profile_of(f))
                .zip(foreground.and_then(|f| self.known_category(f)));
            return (command, entry, true);
        }
        if a.command_customized {
            let source = a
                .command_source
                .as_deref()
                .and_then(|id| self.config.engine.engines.iter().find(|p| p.id == id));
            return (a.command.clone(), source.and_then(entry), false);
        }
        match self.generate_analysis_command(None) {
            Ok(made) => (made.command, self.analysis_source(None).ok().and_then(entry), false),
            Err(_) => (a.command.clone(), None, false),
        }
    }

    /// 棋类不符 known before the analysis process starts: its command comes from an engine entry
    /// of another 引擎类别 than `record` needs. The one rule of automatic quick analysis, 闪电分析
    /// and 批量精析 (each for its own record); a command of no known entry is not judged here.
    pub(super) fn analysis_category_mismatch(&self, light: bool, record: &GameRecord) -> Option<AnalysisUnfit> {
        self.entry_mismatch(self.analysis_command_origin(light).1?, record)
    }

    /// [`Self::analysis_category_mismatch`] of a command made from `entry`.
    fn entry_mismatch(&self, entry: (&EngineProfile, EngineCategory), record: &GameRecord) -> Option<AnalysisUnfit> {
        let (profile, engine) = entry;
        let record = EngineCategory::of_record(record);
        (engine != record).then(|| AnalysisUnfit::Category {
            record,
            engine,
            name: self.entry_label(profile),
        })
    }

    /// What an engine entry is called: its name, else `Engine <position>` as 选择引擎 lists it.
    fn entry_label(&self, profile: &EngineProfile) -> String {
        let name = profile.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        let at = self.config.engine.engines.iter().position(|p| p.id == profile.id).map_or(0, |i| i + 1);
        format!("Engine {at}")
    }

    /// An analysis process refused a query's rules (`rules`: the refusal named them): whether
    /// that counts as 可能棋类不符, which it does for a command of no known engine entry. An entry's
    /// command was judged before the start, so its refusal is an ordinary failed request.
    pub(super) fn analysis_rules_refused(&self, light: bool, rules: bool) -> bool {
        rules && self.analysis_command_origin(light).1.is_none()
    }

    /// The rules a query of the open record carries: a Gomoku record's own, else the analysis
    /// rules ([`Self::quick_rules`]).
    fn quick_query_rules(&self) -> serde_json::Value {
        dialect::analysis_rules(&self.doc.record).unwrap_or_else(|| self.quick_rules())
    }

    /// The analysis process refused the rules of document `doc` ([`Self::analysis_rules_refused`]):
    /// while it is the open record with the same command and rules, automatic quick analysis
    /// does not ask again.
    pub(super) fn analysis_refusal_noted(&mut self, doc: u64, light: bool) {
        if doc == self.doc.id {
            self.quick.refused = Some((doc, self.analysis_command_base(light), self.quick_query_rules()));
        }
    }

    /// Why the analysis process does not analyse the open record, when it is known: 棋类不符
    /// ([`Self::analysis_category_mismatch`]), or its refusal of these rules
    /// ([`Self::analysis_refusal_noted`]). Not asked while the foreground engine is borrowed
    /// instead ([`Self::analysis_borrow`]).
    fn analysis_unfit(&self, light: bool) -> Option<AnalysisUnfit> {
        let (command, entry, _) = self.analysis_command_origin(light);
        if let Some(entry) = entry {
            return self.entry_mismatch(entry, &self.doc.record);
        }
        self.quick
            .refused
            .as_ref()
            .is_some_and(|(doc, refused, rules)| {
                *doc == self.doc.id && *refused == command && *rules == self.quick_query_rules()
            })
            .then_some(AnalysisUnfit::RulesRefused)
    }

    /// The analysis engine does not analyse the open record: its task ends without a retry, and
    /// the view says why until a task of the record can run.
    fn quick_hold(&mut self, unfit: AnalysisUnfit) {
        self.quick.held = Some((self.doc.id, unfit));
        self.quick_settle();
    }

    /// What decided [`Self::analysis_unfit`] may have changed (精析设置, the lightweight model): a
    /// refusal is forgotten, and a record held for it is tried again.
    fn quick_unfit_reconsider(&mut self) {
        self.quick.refused = None;
        if self.quick.held.take().is_some() || std::mem::take(&mut self.quick.untied) {
            self.quick_start();
        }
    }

    /// An engine entry's 引擎类别 changed in engine management: a record held for the analysis
    /// engine is judged again, and an active task whose analysis engine is now unfit stops and
    /// enters the unfit state.
    pub(super) fn quick_category_changed(&mut self) {
        self.quick.refused = None;
        let was_held = self.quick.held.take().is_some();
        let now_unfit = self.analysis_borrow(AnalysisPurpose::AutoQuick).is_none()
            && self.analysis_unfit(true).is_some();
        if now_unfit {
            self.quick_cancel();
        }
        if was_held || now_unfit {
            self.quick.untied = false;
            self.quick.start_at = None;
            self.quick_start();
        }
    }

    /// `AnalysisEngineLaunchCommand.build`: one more visit than 单步计算量, the PV length,
    /// threads and the batch size.
    pub(super) fn tuned_analysis_command(&self, base: &str) -> String {
        self.tuned_command_for(base, self.config.analysis_engine.max_visits.max(1) + 1)
    }

    /// [`Self::tuned_analysis_command`] for requests of `visits` (批量精析's
    /// `max(2, batch-analysis-playouts)`).
    pub(super) fn tuned_command_for(&self, base: &str, visits: u32) -> String {
        // Apple Silicon runs this application's KataGo with its own thread profile; like Java's
        // `optimizeAnalysisEngineCommand`, also for 远程引擎's command naming that program.
        let apple = (cfg!(target_os = "macos") && cfg!(target_arch = "aarch64"))
            .then(|| prepare_launch(base, self.engines.roots()))
            .flatten()
            .filter(|spec| PathBuf::from(&spec.program).starts_with(self.resources.store().root()))
            .map(|_| recommended_threads(std::thread::available_parallelism().map_or(1, |n| n.get() as u32)));
        let tuned = analysis_command::optimize(base, visits, self.config.engine.analysis.limit_branch_length, apple);
        analysis_command::size_padded_batches(&tuned, self.engines.roots())
    }

    /// 整盘精析's analysis process command: the throughput profile and the batch size
    /// (`AnalysisEngineLaunchCommand.build` for the whole-game workload).
    pub(super) fn whole_game_command(&self, base: &str) -> String {
        let threads = recommended_threads(std::thread::available_parallelism().map_or(1, |n| n.get() as u32));
        let tuned = analysis_command::whole_game(base, self.config.engine.analysis.limit_branch_length, threads);
        analysis_command::size_padded_batches(&tuned, self.engines.roots())
    }

    /// `resolveLocalAnalysisRules`.
    pub(super) fn quick_rules(&self) -> serde_json::Value {
        let a = &self.config.analysis_engine;
        let parse = |text: &str| {
            serde_json::from_str::<serde_json::Value>(text)
                .ok()
                .filter(|v| v.is_object())
        };
        let rules = if !a.use_current_rules {
            parse(&a.specific_rules)
        } else {
            self.engines
                .foreground()
                .and_then(|f| self.engines.confirmed_rules(f))
                .and_then(|r| parse(&r.to_gtp_argument()))
                .or_else(|| {
                    let e = &self.config.engine;
                    (e.auto_load_kata_rules && !e.kata_rules.trim().is_empty())
                        .then(|| parse(&e.kata_rules))
                        .flatten()
                })
        };
        rules.unwrap_or_else(|| serde_json::json!("tromp-taylor"))
    }

    /// The rules a borrowed engine searches with (`resolveRemoteGtpRules`): 使用指定规则, else
    /// the record's session rules.
    pub(super) fn quick_lease_rules(&self) -> Option<String> {
        let a = &self.config.analysis_engine;
        if a.use_current_rules {
            return self.target_rules().map(|r| r.to_gtp_argument());
        }
        let rules = a.specific_rules.trim();
        Some(if rules.is_empty() { "tromp-taylor" } else { rules }.to_string())
    }

    pub(super) fn quick_rules_signature(&self) -> RulesSignature {
        let (a, e) = (&self.config.analysis_engine, &self.config.engine);
        (
            a.use_current_rules,
            a.specific_rules.clone(),
            e.auto_load_kata_rules,
            e.kata_rules.clone(),
        )
    }

    // -------------------------------------------------------------------- lifecycle

    /// A quick analysis task runs (or waits to start).
    pub(super) fn quick_busy(&self) -> bool {
        self.quick.task.is_some()
    }

    /// Starts a task for the open record when the settings allow and a main-trunk move lacks
    /// analysis.
    pub(super) fn quick_start(&mut self) {
        if self.quick.task.is_none() && self.quick_allowed() && !self.quick_missing().is_empty() {
            self.quick.next_task += 1;
            self.quick.task = Some(new_task(self.doc.id));
            self.quick_progress(Instant::now());
        }
    }

    /// A record was adopted: a new analysis context (`GAME_CHANGED` for the previous task).
    pub(super) fn quick_after_load(&mut self) {
        self.quick_cancel();
        self.quick.cancelled_doc = None;
        self.quick.refused = None;
        self.quick.held = None;
        self.quick_start();
    }

    /// The browsing position changed: an active task waits for browsing to settle before its
    /// next attempt; without one, analysis that is still missing starts once it settles.
    pub(super) fn quick_navigated(&mut self) {
        let now = Instant::now();
        if let Some(t) = self.quick.task.as_mut() {
            t.navigation_until = Some(now + NAVIGATION);
            if t.attempt.is_none() {
                t.retry_at = Some(now + NAVIGATION);
            }
        } else if self.quick_allowed() && !self.quick_missing().is_empty() {
            self.quick.start_at = Some(now + NAVIGATION);
        }
    }

    /// Ends the task without resuming anything (`cancel`): a process stops at once, a borrowed
    /// engine is given back and that is awaited (`releasing`).
    pub(super) fn quick_cancel(&mut self) {
        self.quick_end(false);
    }

    /// 闪电分析 takes over (`MANUAL_FLASH`): the task ends without the foreground engine resuming
    /// in between; its analysis process stays for the flash analysis, a borrowed engine is given
    /// back first (`returnAutomaticQuickAnalysisUse`).
    pub(super) fn quick_hand_over(&mut self) {
        self.quick_end(true);
    }

    fn quick_end(&mut self, keep_process: bool) {
        self.quick.start_at = None;
        let Some(mut task) = self.quick.task.take() else {
            return;
        };
        match task.attempt.take() {
            Some(Attempt::Process { instance, command, .. }) if keep_process => {
                self.keep_analysis_process(instance, command)
            }
            Some(Attempt::Process { instance, .. }) => self.engines.terminate(instance),
            Some(Attempt::Lease { lease, closing, .. }) => {
                if closing.is_none() {
                    self.engines.end_lease(lease);
                }
                if self.engines.lease_alive(lease) {
                    self.quick.releasing = Some(lease);
                }
            }
            None => {}
        }
        self.drain_engine_events();
    }

    /// The idle analysis process (Java's one `analysisEngine`): kept for the next quick or flash
    /// analysis with the same command; one it replaces ends.
    pub(super) fn keep_analysis_process(&mut self, instance: InstanceId, command: String) {
        if let Some((old, _)) = self.quick.warm.replace((instance, command)) {
            if old != instance {
                self.engines.terminate(old);
            }
        }
    }

    /// 整盘精析 owns a distinct workload; an idle quick/flash process must not survive takeover.
    pub(super) fn discard_analysis_process(&mut self) {
        if let Some((instance, _)) = self.quick.warm.take() { self.engines.terminate(instance); }
    }

    /// An analysis process running `command`: the idle one when it matches (`isAnalysisEngineReusable`)
    /// and runs where 远程引擎 says, else a new one (an idle one with another command ends).
    pub(super) fn take_analysis_process(&mut self, command: &str) -> Result<InstanceId, LaunchError> {
        self.take_analysis_process_for(command, false)
    }

    fn take_analysis_process_for(&mut self, command: &str, light: bool) -> Result<InstanceId, LaunchError> {
        match self.quick.warm.take() {
            Some((id, warm))
                if warm == command
                    && self.engines.worker_alive(id)
                    && self.engines.worker_remote(id) == self.analysis_ssh() =>
            {
                Ok(id)
            }
            Some((id, _)) => {
                self.engines.terminate(id);
                self.start_analysis_worker(command, light)
            }
            None => self.start_analysis_worker(command, light),
        }
    }

    /// Space / 暂停 while a quick analysis runs: the pause also cancels this document's quick
    /// analysis. Resuming while the borrowed engine is given back waits for it; a failed hand-back
    /// keeps the pause. Returns whether the toggle was handled here.
    pub(super) fn quick_toggle_pause(&mut self) -> bool {
        if !self.paused && self.quick.task.is_some() {
            self.paused = true;
            self.quick.cancelled_doc = Some(self.doc.id);
            self.quick_cancel();
            true
        } else if self.paused && self.quick.releasing.is_some() {
            self.paused = false;
            true
        } else {
            false
        }
    }

    /// The engine was switched, restarted or closed: the quick analysis ends (`ENGINE_SWITCH`),
    /// as do flash and whole-game analyses borrowing it, and a waiting warm-up
    /// (`runAfterAutomaticQuickAnalysisReleased`).
    pub(super) fn quick_engine_changed(&mut self) {
        self.warmup_stop();
        self.quick_cancel();
        self.flash_engine_changed();
        self.whole_game_engine_changed();
        self.batch_engine_changed();
        // A record held for the analysis engine is judged again once the change has settled: a
        // command that follows the current engine is another one now.
        if self.quick.held.take().is_some() {
            self.quick.start_at = Some(Instant::now() + NAVIGATION);
        }
    }

    /// The engines on this computer are about to stop, the foreground one with them when `front`.
    /// What needs one of them ends, and an analysis on another host goes on: whether a quick
    /// analysis ended, and whether an idle process did or was waited for.
    pub(super) fn quick_stop_here(&mut self, front: bool) -> (bool, bool) {
        let goes_on = self.quick.task.as_ref().is_some_and(|task| match &task.attempt {
            Some(Attempt::Process { instance, .. }) => !self.engines.worker_here(*instance),
            Some(Attempt::Lease { .. }) => !front,
            None => false,
        });
        let quick = !goes_on && (self.quick.task.is_some() || self.quick.start_at.is_some());
        if quick {
            self.quick_cancel();
        }
        let warm = self.quick.warm.as_ref().is_some_and(|(id, _)| self.engines.worker_here(*id));
        if warm {
            self.quick_drop_warm();
        }
        (quick, self.quick.warmup.take().is_some() || warm)
    }

    /// A cancelled task's borrowed engine is still being given back.
    pub(super) fn quick_releasing(&self) -> bool {
        self.quick.releasing.is_some()
    }

    /// A finished read waits while a borrowed engine is being given back (background analyses
    /// of the record end first); returns the read when it can be adopted now.
    pub(super) fn quick_defer_open(&mut self, open: DeferredOpen) -> Option<DeferredOpen> {
        if self
            .quick
            .task
            .as_ref()
            .is_some_and(|t| matches!(t.attempt, Some(Attempt::Lease { .. })))
        {
            self.quick_cancel();
        }
        self.flash_document_closing();
        self.whole_game_document_closing();
        if self.quick.releasing.is_some() || self.flash_releasing() || self.whole_game_releasing() {
            self.quick.deferred_open = Some(open);
            None
        } else {
            Some(open)
        }
    }

    /// A borrowed engine came back: a read waiting for it is adopted once no other one is out.
    pub(super) fn complete_deferred_open(&mut self) {
        if self.quick.releasing.is_none() && !self.flash_releasing() && !self.whole_game_releasing() {
            if let Some((ticket, result)) = self.quick.deferred_open.take() {
                self.complete_open(ticket, result);
            }
        }
    }

    /// The read waiting as `ticket` was withdrawn.
    pub(super) fn quick_drop_deferred_open(&mut self, ticket: u64) {
        self.quick.deferred_open.take_if(|(t, _)| *t == ticket);
    }

    fn quick_settle(&mut self) {
        self.quick.task = None;
        // Completed or unavailable: the foreground engine resumes (unless paused).
        self.sync_engine();
    }

    fn quick_progress(&mut self, now: Instant) {
        let Some(t) = self.quick.task.as_ref() else { return };
        if t.attempt.is_some() {
            return;
        }
        if t.doc != self.doc.id {
            return self.quick_settle();
        }
        let reason = self.analysis_borrow(AnalysisPurpose::AutoQuick);
        let borrow = reason.is_some();
        let readiness = self.quick_readiness(borrow);
        if matches!(readiness, Readiness::Stop) {
            return self.quick_settle();
        }
        let missing = self.quick_missing();
        if missing.is_empty() {
            return self.quick_settle();
        }
        let rules = self.quick_rules_signature();
        let t = self.quick.task.as_mut().unwrap();
        if let Some(until) = t.navigation_until.filter(|&u| u > now) {
            t.retry_at = Some(until);
            return;
        }
        if matches!(readiness, Readiness::Wait) {
            t.retry_at = Some(now + RETRY);
            return;
        }
        // An analysis process that does not analyse this record is not started, nor asked again.
        let unfit = if borrow { None } else { self.analysis_unfit(true) };
        if let Some(unfit) = unfit {
            return self.quick_hold(unfit);
        }
        self.quick.held = None;
        let t = self.quick.task.as_mut().unwrap();
        t.retry_at = None;
        t.borrowed = borrow;
        t.watchdog = Some(now + WATCHDOG);
        // Each attempt takes the position from the foreground engine again
        // (`pauseForegroundAnalysisForRequest`).
        t.foreground_resumed = false;
        t.rules = rules;
        if borrow {
            if reason == Some(Borrow::MissingEngine) && !self.quick.missing_engine_logged {
                self.quick.missing_engine_logged = true;
                self.log(true, crate::diagnostics::journal::Notice::AnalysisFallback);
            }
            // `shouldReplaceAutomaticQuickAnalysisEngine`: borrowing the foreground ends the idle
            // analysis process.
            self.quick_drop_warm();
            match self.begin_borrow() {
                Ok(lease) => {
                    self.quick.task.as_mut().unwrap().attempt = Some(Attempt::Lease {
                        lease,
                        queue: lease_order(missing),
                        closing: None,
                    });
                }
                Err(_) => return self.quick_released(true, false, now),
            }
        } else {
            self.quick_start_process(missing, now);
        }
        self.sync_engine();
    }

    fn quick_start_process(&mut self, missing: Vec<NodeId>, now: Instant) {
        let (base, _, light) = self.analysis_command_origin(true);
        let command = self.tuned_analysis_command(&base);
        let instance = match self.take_analysis_process_for(&command, light) {
            Ok(id) => id,
            Err(_) => {
                self.log(true, crate::diagnostics::journal::Notice::AnalysisStartFailed);
                return self.quick_released(true, false, now);
            }
        };
        let prefix = format!("quick{}", self.quick.next_task);
        let (queries, sent) = self.send_analysis_queries(instance, &missing, &prefix);
        self.quick.task.as_mut().unwrap().attempt = Some(Attempt::Process {
            instance,
            command,
            queries,
            failed: false,
        });
        if !sent {
            self.quick_finish_attempt(true, now);
        }
    }

    /// One query per node to analysis process `instance` (ids `<prefix>-<node>`), under the
    /// current komi and analysis rules; returns what each asked for and whether all were written.
    pub(super) fn send_analysis_queries(
        &mut self,
        instance: InstanceId,
        nodes: &[NodeId],
        prefix: &str,
    ) -> (HashMap<String, Query>, bool) {
        let rec = self.doc.record.clone();
        let (komi, rules_rev) = (self.komi, self.rules_revision);
        let visits = self.config.analysis_engine.max_visits.max(1) + 1;
        let rules = self.quick_rules();
        self.send_record_queries(instance, &rec, komi, rules_rev, visits, nodes, prefix, rules)
    }

    /// [`Self::send_analysis_queries`] for any record: `rec` under `komi` and `rules`, searching
    /// `visits`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_record_queries(
        &mut self,
        instance: InstanceId,
        rec: &GameRecord,
        komi: f64,
        rules_rev: u64,
        visits: u32,
        nodes: &[NodeId],
        prefix: &str,
        rules: serde_json::Value,
    ) -> (HashMap<String, Query>, bool) {
        let options = QueryOptions {
            max_visits: visits,
            komi,
            rules,
            pv_visits: self.config.display.pv_visits != PvVisitsMode::Off,
            ownership: false,
            moves_ownership: false,
        };
        let mut queries = HashMap::new();
        let mut sent = true;
        for &node in nodes {
            let id = format!("{prefix}-{node}");
            let request = self.engines.worker_query(instance, &kata_analysis::query(&id, rec, node, &options));
            sent &= request.is_some();
            let n = rec.node(node);
            queries.insert(
                id,
                Query {
                    request,
                    node,
                    stamp: n.stamp,
                    komi,
                    draw_bias: None,
                    rules_rev,
                    to_play: n.to_play,
                },
            );
        }
        (queries, sent)
    }

    /// The attempt ended: its process stops; a borrowed engine is given back first. An attempt
    /// that got every answer reached Java's `setResult`
    /// ([`Workbench::analysis_request_completed`]).
    fn quick_finish_attempt(&mut self, failed: bool, now: Instant) {
        let Some(t) = self.quick.task.as_mut() else { return };
        t.watchdog = None;
        if !failed && matches!(t.attempt, Some(Attempt::Process { .. } | Attempt::Lease { closing: None, .. })) {
            let doc = t.doc;
            self.analysis_request_completed(doc);
        }
        let Some(t) = self.quick.task.as_mut() else { return };
        match t.attempt.take() {
            Some(Attempt::Process { instance, .. }) => {
                // An automatic quick analysis never keeps its process (`isAutomaticBackgroundTask`).
                self.engines.terminate(instance);
                self.quick_released(failed, false, now);
            }
            Some(Attempt::Lease {
                lease,
                queue,
                closing: None,
            }) if self.engines.lease_alive(lease) => {
                t.attempt = Some(Attempt::Lease {
                    lease,
                    queue,
                    closing: Some(failed),
                });
                self.engines.end_lease(lease);
                self.drain_engine_events();
            }
            Some(Attempt::Lease { closing, .. }) => self.quick_released(closing.unwrap_or(failed), false, now),
            None => {}
        }
    }

    /// `released`: the attempt's engine is back (or gone); the task ends or retries.
    fn quick_released(&mut self, failed: bool, restore_failed: bool, now: Instant) {
        let Some(t) = self.quick.task.as_ref() else { return };
        let borrow = self.analysis_borrow(AnalysisPurpose::AutoQuick).is_some();
        if t.doc != self.doc.id || matches!(self.quick_readiness(borrow), Readiness::Stop) {
            return self.quick_settle();
        }
        // The process refused the record's rules: the task ends instead of retrying.
        if let Some(unfit) = (!borrow).then(|| self.analysis_unfit(true)).flatten() {
            return self.quick_hold(unfit);
        }
        let t = self.quick.task.as_mut().unwrap();
        if failed {
            t.failures = (t.failures + 1).min(4);
            // A failed attempt is the foreground engine's opportunity, unless its restore failed.
            if !restore_failed {
                t.foreground_resumed = true;
            }
        } else {
            t.failures = 0;
        }
        if self.quick_missing().is_empty() {
            return self.quick_settle();
        }
        let t = self.quick.task.as_mut().unwrap();
        let delay = (RETRY * (1 << t.failures)).min(MAX_RETRY);
        let navigation = t
            .navigation_until
            .map_or(Duration::ZERO, |u| u.saturating_duration_since(now));
        t.retry_at = Some(now + delay.max(navigation));
        self.sync_engine();
    }

    /// Asks the borrowed engine about the next missing move, or ends the attempt.
    fn quick_lease_next(&mut self, now: Instant) {
        loop {
            let Some(Task {
                attempt: Some(Attempt::Lease { lease, queue, .. }),
                ..
            }) = self.quick.task.as_mut()
            else {
                return;
            };
            let lease = *lease;
            let Some(node) = queue.pop_front() else {
                return self.quick_finish_attempt(false, now);
            };
            let rec = &self.doc.record;
            if !rec.contains(node) || self.store.get(rec, node).is_some_and(|a| a.visits > 0) {
                continue;
            }
            let mut target = self.analysis_target();
            target.node = node;
            let rules = self.quick_lease_rules();
            // A rule changed during the attempt can make the engine 棋类不符: it is given back
            // unsearched and the task waits (`quick_readiness`) as for a failed search.
            if !self
                .borrowed_search(lease, &target, LEASE_VISITS, rules.as_deref(), false)
                .unwrap_or(false)
            {
                return self.quick_finish_attempt(true, now);
            }
            if let Some(t) = self.quick.task.as_mut() {
                t.watchdog = Some(now + WATCHDOG);
            }
            return;
        }
    }

    /// Stores a quick-analysis result where it was asked for, while the task still asks under
    /// the same rules settings.
    fn quick_store(&mut self, doc: u64, q: &Query, line: InfoLine, borrowed: bool) {
        if self
            .quick
            .task
            .as_ref()
            .is_none_or(|t| t.rules != self.quick_rules_signature())
        {
            return;
        }
        self.store_background_result(doc, q, line, borrowed);
    }

    /// A borrowed search of a Gomoku record asked for under another 和棋归属 than the session's
    /// now: not the record's result, like the foreground engine's own (`RuntimeEvent::Analysis`).
    pub(super) fn draw_bias_stale(&self, q: &Query) -> bool {
        q.draw_bias.is_some_and(|b| self.doc.record.game_type() == GameType::Gomoku && b != self.draw_bias)
    }

    /// Stores a quick or flash analysis result where it was asked for, if that still applies; a
    /// stored result is replaced only by one with more visits unless 总是覆盖 is set. Its
    /// playouts are the root's visits when reported; a borrowed search also takes the root's own
    /// winrate and score (`AnalysisEngine.parseResult`, `completeRemoteGtpJob`).
    pub(super) fn store_background_result(&mut self, doc: u64, q: &Query, line: InfoLine, borrowed: bool) {
        if doc != self.doc.id || doc != self.store.doc() || q.komi != self.komi || q.rules_rev != self.rules_revision
            || self.draw_bias_stale(q)
        {
            return;
        }
        let rec = self.doc.record.clone();
        let mut store = std::mem::take(&mut self.store);
        self.absorb_background_result(&mut store, &rec, q, line, borrowed);
        self.store = store;
    }

    /// Stores a background result for `rec` in `store` when its node still has the position it
    /// was asked for.
    pub(super) fn absorb_background_result(
        &self,
        store: &mut AnalysisStore,
        rec: &GameRecord,
        q: &Query,
        line: InfoLine,
        borrowed: bool,
    ) {
        if !rec.contains(q.node) || rec.node(q.node).stamp != q.stamp {
            return;
        }
        let name = super::exporting::java_text(self.active_language, "AnalysisEngine.flashAnalyze");
        let (root_visits, root_winrate, root_score) = (line.root_visits, line.root_winrate, line.root_score_lead);
        let Some((mut result, ownership)) = node_analysis(q.node, q.to_play, q.komi, name, line) else {
            return;
        };
        if let Some(visits) = root_visits.filter(|v| *v > 0) {
            result.visits = visits;
        }
        if borrowed {
            if let Some(w) = root_winrate.filter(|w| w.is_finite()) {
                result.winrate = w;
            }
            if let Some(s) = root_score.filter(|s| s.is_finite()) {
                result.score_lead = Some(s);
            }
        }
        // A borrowed foreground engine searches with its own PDA; the analysis process uses none.
        let pda = if borrowed { self.engines.foreground().map_or(0.0, |f| self.engine_pda(f)) } else { 0.0 };
        let replace = self.config.analysis_engine.always_override
            || store.takes_place(rec, q.node, &result, self.config.engine.analysis.enable_lizzie_cache, pda);
        if replace {
            let limit = self.config.engine.analysis.limit_branch_length;
            fill_pv_captures(&mut result, rec, q.node, limit);
            let tracked = if std::ptr::eq(rec, &*self.doc.record) { self.attended_points(q.node) } else { Vec::new() };
            store.update(q.node, q.stamp, result, ownership, self.suggestion_limit(), &tracked);
            // Analysis-process and borrowed results alike record no breadth (Java publishes
            // them without a source engine, `tryToSetBestMovesWithStatus(..., false, ...)`).
            store.made_with(q.node, pda, None);
        }
    }

    /// Runtime events of quick analysis; any other event is handed back.
    pub(super) fn quick_event(&mut self, ev: RuntimeEvent) -> Option<RuntimeEvent> {
        let now = Instant::now();
        let current_lease = match self.quick.task.as_ref().and_then(|t| t.attempt.as_ref()) {
            Some(Attempt::Lease { lease, closing, .. }) => Some((*lease, closing.is_some())),
            _ => None,
        };
        let current_process = match self.quick.task.as_ref().and_then(|t| t.attempt.as_ref()) {
            Some(Attempt::Process { instance, .. }) => Some(*instance),
            _ => None,
        };
        let ours = |lease: u64| current_lease.is_some_and(|(l, _)| l == lease);
        match ev {
            RuntimeEvent::LeaseReady { lease } if ours(lease) => {
                if current_lease == Some((lease, false)) {
                    self.quick_lease_next(now);
                }
            }
            RuntimeEvent::LeaseResult {
                lease,
                doc,
                node,
                stamp,
                komi,
                draw_bias,
                rules_rev,
                to_play,
                line,
                ..
            } if ours(lease) => {
                if current_lease == Some((lease, false)) {
                    let q = Query {
                        request: None,
                        node,
                        stamp,
                        komi,
                        draw_bias: Some(draw_bias),
                        rules_rev,
                        to_play,
                    };
                    self.quick_store(doc, &q, line, true);
                    self.quick_lease_next(now);
                }
            }
            RuntimeEvent::LeaseSearchFailed { lease } if ours(lease) => {
                if current_lease == Some((lease, false)) {
                    self.quick_finish_attempt(true, now);
                }
            }
            RuntimeEvent::LeaseEnded { lease, failure } if ours(lease) || self.quick.releasing == Some(lease) => {
                let restore_failed = failure.is_some_and(LeaseFailure::unrestores);
                if failure.is_some() {
                    self.log(true, crate::diagnostics::journal::Notice::LeaseFailed);
                }
                if self.quick.releasing == Some(lease) {
                    self.quick.releasing = None;
                    // `finishUserAnalysisPauseCleanup`: an engine not given back keeps the pause.
                    // A closed one is gone (switched, restarted or ended): its successor owes
                    // nothing to it.
                    if restore_failed && failure != Some(LeaseFailure::TransportClosed) {
                        self.paused = true;
                    }
                    self.borrowed_engine_returned();
                    self.sync_engine();
                } else {
                    let closing = match self.quick.task.as_mut().and_then(|t| t.attempt.take()) {
                        Some(Attempt::Lease { closing, .. }) => closing,
                        _ => None,
                    };
                    // An end the attempt did not ask for is a failure.
                    let failed = closing.unwrap_or(true) || failure.is_some();
                    self.quick_released(failed, restore_failed, now);
                }
            }
            RuntimeEvent::WorkerLine { instance, line } if current_process == Some(instance) => {
                self.quick_worker_line(instance, &line, now)
            }
            RuntimeEvent::WorkerExited { instance, .. } if current_process == Some(instance)
                || self.quick.warm.as_ref().is_some_and(|(id, _)| *id == instance) =>
            {
                if self.quick.warm.take_if(|(id, _)| *id == instance).is_some() {
                    // An idle (preloaded) process that ends is only logged (`isPreLoad`).
                    self.log(true, crate::diagnostics::journal::Notice::IdleAnalysisExited);
                }
                if current_process == Some(instance) {
                    self.log(true, crate::diagnostics::journal::Notice::AnalysisExited);
                    if let Some(t) = self.quick.task.as_mut() {
                        t.attempt = None; // already gone
                        t.watchdog = None;
                    }
                    self.quick_released(true, false, now);
                }
            }
            other => return Some(other),
        }
        None
    }

    fn quick_worker_line(&mut self, instance: InstanceId, line: &str, now: Instant) {
        let size = self.doc.record.size;
        let Some(Task {
            attempt:
                Some(Attempt::Process {
                    instance: own,
                    queries,
                    failed,
                    ..
                }),
            doc,
            watchdog,
            ..
        }) = self.quick.task.as_mut()
        else {
            return;
        };
        if *own != instance {
            return;
        }
        let doc = *doc;
        let bytes = line.len();
        match kata_analysis::parse(line, size) {
            Response::Result { id, line } => {
                self.engines.worker_answered(instance);
                if let Some(mut q) = queries.remove(&id) {
                    q.answered(&self.diagnostics, bytes, Some(&line));
                    *watchdog = Some(now + WATCHDOG);
                    self.quick_store(doc, &q, line, false);
                }
            }
            Response::Error { id, rules, .. } => {
                let mut known = id.as_ref().and_then(|id| queries.remove(id));
                if let Some(q) = &mut known { q.answered(&self.diagnostics, bytes, None); }
                *failed = true;
                self.log(true, crate::diagnostics::journal::Notice::AnalysisFailed);
                if self.analysis_rules_refused(true, rules) {
                    self.analysis_refusal_noted(doc, true);
                    return self.quick_finish_attempt(true, now);
                }
                if known.is_none() {
                    return self.quick_finish_attempt(true, now);
                }
            }
            Response::Other => return,
        }
        if let Some(Task {
            attempt: Some(Attempt::Process { queries, failed, .. }),
            ..
        }) = self.quick.task.as_ref()
        {
            if queries.is_empty() {
                let failed = *failed;
                self.quick_finish_attempt(failed, now);
            }
        }
    }

    /// `AutomaticQuickAnalysisEngineAdapter.preload` (a `PRELOADED_QUICK_ANALYSIS` engine): the
    /// idle analysis process starts with the configured command, unless one is idle already or
    /// an analysis holds one; none starts when the analyses it would serve borrow the foreground
    /// engine ([`Self::analysis_borrow`]). A failure is only logged.
    fn quick_preload(&mut self) {
        if self.analysis_borrow(AnalysisPurpose::Manual).is_some()
            || self.quick.warm.is_some()
            || self.quick.task.is_some()
            || self.flash_active()
            || self.whole_game_active()
            || self.batch_flash_engaged()
        {
            return;
        }
        let command = self.tuned_analysis_command(&self.analysis_command_base(false));
        match self.start_analysis_worker(&command, false) {
            Ok(id) => self.quick.warm = Some((id, command)),
            Err(_) => self.log(true, crate::diagnostics::journal::Notice::AnalysisPreloadFailed),
        }
    }

    /// The analysis engine or lightweight model settings changed: an idle preloaded process no
    /// longer applies.
    pub(super) fn quick_drop_warm(&mut self) {
        if let Some((id, _)) = self.quick.warm.take() {
            self.engines.terminate(id);
        }
    }

    // -------------------------------------------------------------------- timers

    pub(super) fn quick_deadline(&self) -> Option<Instant> {
        let task = self.quick.task.as_ref();
        [
            // A released record nobody tried yet ([`Self::quick_start_untied`]) is due at once.
            self.quick.untied.then(Instant::now),
            self.quick.start_at,
            task.and_then(|t| t.retry_at),
            task.and_then(|t| t.watchdog),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Timed quick-analysis work due at `now`; returns whether anything changed.
    pub(super) fn quick_tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if self.quick.start_at.is_some_and(|at| at <= now) {
            self.quick.start_at = None;
            self.quick_start();
            changed = true;
        }
        if self.quick.untied {
            self.quick_start_untied();
            changed = true;
        }
        if let Some(t) = self.quick.task.as_mut() {
            if t.retry_at.is_some_and(|at| at <= now) {
                t.retry_at = None;
                self.quick_progress(now);
                changed = true;
            }
        }
        if self
            .quick
            .task
            .as_ref()
            .and_then(|t| t.watchdog)
            .is_some_and(|at| at <= now)
        {
            // `armWatchdog`: an attempt still in progress gets more time.
            let in_progress = match self.quick.task.as_ref().and_then(|t| t.attempt.as_ref()) {
                Some(Attempt::Process { instance, queries, .. }) => {
                    self.engines.worker_alive(*instance) && !queries.is_empty()
                }
                Some(Attempt::Lease { lease, .. }) => self.engines.lease_alive(*lease),
                None => false,
            };
            if in_progress {
                self.quick.task.as_mut().unwrap().watchdog = Some(now + WATCHDOG);
            } else {
                self.quick_finish_attempt(true, now);
                changed = true;
            }
        }
        changed
    }

    // -------------------------------------------------------------------- settings

    pub fn set_auto_quick_analyze(&mut self, enabled: bool) -> Result<bool, ApiError> {
        if self.config.record.auto_quick_analyze_on_load == enabled {
            return Ok(false);
        }
        self.commit_config(|c| c.record.auto_quick_analyze_on_load = enabled)?;
        if !enabled {
            self.quick.held = None;
            self.quick_cancel();
            self.sync_engine();
        }
        Ok(true)
    }

    /// 精析设置 > 确定 (`AnalysisSettings.saveConfig`). The command counts as customized once it
    /// was edited or differs from the one shown, unless the current engine is reused. Its
    /// `command_source` (the entry 选择引擎 made it from) is kept only for a customized command that
    /// is the one the entry makes, or the saved one already kept for that entry: a command changed
    /// by hand has none. Refused (`Err` key) without a command unless the current engine is reused.
    pub fn save_analysis_engine_settings(
        &mut self,
        mut settings: AnalysisEngineSettings,
        shown_command: &str,
        edited: bool,
    ) -> Result<Result<bool, &'static str>, ApiError> {
        settings.command = settings.command.trim().to_string();
        self.actual_paths().analysis(&mut settings);
        if !settings.reuse_current_engine && settings.command.is_empty() {
            return Ok(Err("AnalysisSettings.commandRequired"));
        }
        settings.max_visits = settings.max_visits.max(1);
        let previous = &self.config.analysis_engine;
        settings.command_customized = previous.command_customized
            || (!settings.reuse_current_engine && (edited || settings.command != shown_command.trim()));
        let source = settings
            .command_source
            .take()
            .filter(|id| settings.command_customized && self.command_made_from(id, &settings.command));
        settings.command_source = source;
        if *previous == settings {
            return Ok(Ok(false));
        }
        let restart = previous.command != settings.command
            || previous.reuse_current_engine != settings.reuse_current_engine
            || previous.use_ssh != settings.use_ssh
            || (settings.use_ssh && previous.ssh != settings.ssh);
        let preload = settings.preload;
        self.commit_config(|c| c.analysis_engine = settings)?;
        if restart {
            self.quick_drop_warm();
        }
        // Unticked 启动Lizzie时预加载引擎 ends a waiting preload; saving never asks for one.
        if !preload {
            self.warmup_stop();
        }
        self.quick_unfit_reconsider();
        Ok(Ok(true))
    }

    /// `next` is about to take the current configuration's place, however it was made (a settings
    /// change, an engine set up from resources, an import): whether the tie between the analysis
    /// command and the entry 选择引擎 made it from (`command_source`) ends, in which case `next`
    /// has no tie to that entry. That happens when `next` already dropped or replaced
    /// `command_source` (for example a Java import bringing an analysis command), or when that
    /// entry makes another analysis command than before, or is there on one side only: it is then
    /// another engine under the same id, whose 引擎类别 says nothing about the command made
    /// earlier, which is one of no entry from then on, as a command written by hand is. An entry
    /// renamed, or changed in what its analysis command does not take from it, keeps the tie. Once
    /// `next` is the configuration, [`Self::analysis_source_untied`] follows.
    pub(super) fn analysis_source_untie(&self, next: &mut crate::settings::Config) -> bool {
        let Some(id) = self.config.analysis_engine.command_source.as_deref() else {
            return false;
        };
        if next.analysis_engine.command_source.as_deref() != Some(id) {
            return true;
        }
        fn command<'a>(list: &'a [EngineProfile], id: &str) -> Option<&'a str> {
            list.iter().find(|p| p.id == id).map(|p| p.command.as_str())
        }
        let made = |command: &str| {
            analysis_command::from_engine_command(command, self.engines.roots()).ok().map(|made| made.command)
        };
        let tied = match (command(&self.config.engine.engines, id), command(&next.engine.engines, id)) {
            (Some(was), Some(is)) => was == is || made(was) == made(is),
            (None, None) => true,
            _ => false,
        };
        if !tied {
            next.analysis_engine.command_source = None;
        }
        !tied
    }

    /// The configuration that took effect lost the tie ([`Self::analysis_source_untie`]): what
    /// the entry's 引擎类别 decided for the open record is forgotten at once, and a record held
    /// for it is tried again ([`Self::quick_start_untied`]).
    pub(super) fn analysis_source_untied(&mut self) {
        self.quick.untied |= self.clear_analysis_judgment();
    }

    /// Engine-only import invalidates the old decision without scheduling a retry.
    pub(super) fn clear_analysis_judgment(&mut self) -> bool {
        self.quick.refused = None;
        self.quick.held.take().is_some()
    }

    /// Tries the record again that [`Self::analysis_source_untied`] released. Whoever replaced
    /// the engine entries calls it when the engines are as the new entries say; the next tick
    /// does otherwise, so nothing that fails after the configuration took effect leaves it out.
    pub(super) fn quick_start_untied(&mut self) {
        if std::mem::take(&mut self.quick.untied) {
            self.quick_start();
        }
    }

    /// Whether `command` is the analysis command the engine entry with id `id` makes, or the saved
    /// command already known to come from it (that entry was not replaced by another engine
    /// since: [`Self::analysis_source_untie`]).
    fn command_made_from(&self, id: &str, command: &str) -> bool {
        let a = &self.config.analysis_engine;
        (a.command_source.as_deref() == Some(id) && a.command == command)
            || self
                .config
                .engine
                .engines
                .iter()
                .find(|p| p.id == id && !p.is_remote())
                .and_then(|p| analysis_command::from_engine_command(&p.command, self.engines.roots()).ok())
                .is_some_and(|made| made.command == command)
    }

    pub fn set_quick_model_enabled(&mut self, enabled: bool) -> Result<bool, ApiError> {
        if self.config.quick_model.enabled == enabled {
            return Ok(false);
        }
        self.commit_config(|c| c.quick_model.enabled = enabled)?;
        // `refreshAutomaticQuickAnalysisModelSelection`.
        self.warmup_stop();
        self.quick_drop_warm();
        self.quick_unfit_reconsider();
        Ok(true)
    }

    // -------------------------------------------------------------------- projection

    pub(super) fn quick_view(&self) -> QuickAnalysisView {
        let task = self.quick.task.as_ref();
        QuickAnalysisView {
            running: task.is_some() || self.quick.releasing.is_some(),
            retrying: task.is_some_and(|t| t.retry_at.is_some()),
            borrowed: task.is_some_and(|t| t.borrowed && t.attempt.is_some()) || self.quick.releasing.is_some(),
            unfit: self.quick.held.as_ref().filter(|(doc, _)| *doc == self.doc.id).map(|(_, unfit)| unfit.clone()),
        }
    }

    /// Background analysis of the record is under way (`isAnalysisInProgress`).
    pub(super) fn quick_running(&self) -> bool {
        self.quick.task.is_some()
    }

    pub(super) fn quick_model_view(&self) -> QuickModelView {
        let path = self.quick_model_path();
        let enabled = self.config.quick_model.enabled;
        let status = match &path {
            None => QuickModelStatus::Missing,
            Some(_) if self.foreground_katago_version_ok() == Some(false) => QuickModelStatus::RequiresKataGo117,
            Some(_) if enabled => QuickModelStatus::Enabled,
            Some(_) => QuickModelStatus::Installed,
        };
        QuickModelView {
            status,
            path: path.map(|p| p.to_string_lossy().into_owned()),
            enabled,
        }
    }

    pub(super) fn lease_view(&self) -> (LeaseAvailabilityView, Option<UnrestoredReason>) {
        let availability = match self.engines.lease_availability() {
            LeaseAvailability::Available => LeaseAvailabilityView::Available,
            LeaseAvailability::NoForegroundEngine => LeaseAvailabilityView::NoForegroundEngine,
            LeaseAvailability::EngineNotReady => LeaseAvailabilityView::EngineNotReady,
            LeaseAvailability::NotKatago => LeaseAvailabilityView::NotKatago,
            LeaseAvailability::MissingCapability => LeaseAvailabilityView::MissingCapability,
            LeaseAvailability::ExistingLease => LeaseAvailabilityView::ExistingLease,
            LeaseAvailability::EngineStateUnrestored => LeaseAvailabilityView::EngineStateUnrestored,
            LeaseAvailability::PlayMode => LeaseAvailabilityView::PlayMode,
            LeaseAvailability::ApplicationExclusive => LeaseAvailabilityView::ApplicationExclusive,
            LeaseAvailability::HumanSlGame => LeaseAvailabilityView::HumanSlGame,
            LeaseAvailability::ReadBoardGma => LeaseAvailabilityView::ReadBoardGma,
        };
        let unrestored = self
            .engines
            .foreground()
            .and_then(|f| self.engines.unrestored(f))
            .map(|f| match f {
                LeaseFailure::RestoreFailed | LeaseFailure::TransportClosed => UnrestoredReason::Restore,
                _ => UnrestoredReason::Stop,
            });
        (availability, unrestored)
    }
}

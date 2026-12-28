//! Confirmed engine-resource operations. Detection never downloads or changes a profile.
use crate::{
    resources::*,
    settings::{DownloadSettings, NetworkSettings},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A user-selected acquisition, never an arbitrary download URL.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum ResourceItem {
    /// Trusted engine archive.
    Package {
        /// Catalog asset identifier.
        asset: String,
        /// Explicit experimental-install confirmation.
        confirmed: bool,
        /// Optional experimental device variant.
        backend: Option<ExperimentalBackend>,
        /// Explicit model for the first-use guide's installation check.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        weight: Option<String>,
    },
    /// Pinned model.
    Model {
        /// Catalog model identifier.
        model: String,
    },
    /// A network of the last loaded official list.
    OnlineWeight {
        /// Network name, not a URL.
        name: String,
    },
    /// Windows-only NVIDIA redistributables.
    NvidiaRuntime {
        /// `cuda` or `tensorrt`.
        backend: String,
        /// Explicit runtime-install confirmation.
        confirmed: bool,
    },
    /// 快速曲线轻量模型 (`downloadQuickAnalysisModel`): the catalog's lightweight model, kept in
    /// `quick-analysis-models/` apart from the weights list.
    QuickModel,
    /// HumanSL training model, stored separately from analysis weights.
    HumanSlModel,
}
/// Engine and supporting files chosen by the user; absent paths invoke native choosers.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalEngineChoice {
    /// Executable path; None opens the executable chooser.
    pub executable: Option<String>,
    /// GTP config; discovered beside the executable before asking.
    pub config: Option<String>,
    /// Model; discovered beside the executable before asking.
    pub weight: Option<String>,
}
/// Verified executable to use for planning or explicit verification.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceEngineChoice {
    /// Installed asset identity, or `local` for an explicitly chosen executable.
    pub asset_id: String,
    /// Absolute executable path.
    pub executable: String,
    /// GTP config path.
    pub config: String,
    /// Experimental device command overrides.
    pub backend: Option<ExperimentalBackend>,
    /// Managed profile to update; None adds a new profile.
    pub update_profile_id: Option<String>,
}
/// Workbench commands; destructive/acquisition actions originate from explicit user clicks.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum ResourceCommand {
    /// Detect facts and read the bounded resource inventory.
    Inspect {
        /// Re-probe even when cached.
        refresh: bool,
    },
    /// Download and install the selected resource.
    Download {
        /// Catalog or cached item.
        item: ResourceItem,
    },
    /// Cancel only this current task.
    CancelTask {
        /// Workbench-assigned identity.
        task: u64,
    },
    /// Import a trusted package matching the detected platform.
    ImportPackage {
        /// None opens the zip chooser.
        path: Option<String>,
        /// Experimental device variant.
        backend: Option<ExperimentalBackend>,
        /// Confirmation for experimental packages.
        confirmed: bool,
    },
    /// Copy a local .bin.gz/.txt.gz into the resource store.
    ImportWeight {
        /// None opens the gzip chooser.
        path: Option<String>,
    },
    /// Import a HumanSL .bin.gz/.txt.gz model; None opens the gzip chooser.
    ImportHumanSlModel { path: Option<String> },
    /// Choose executable/supporting files and explicitly check its version.
    ChooseLocalEngine {
        /// Paths or chooser requests.
        choice: LocalEngineChoice,
    },
    /// Explicit version verification and required CUDA inference probe.
    Verify {
        /// Engine selection.
        target: ResourceEngineChoice,
        /// Weight for a required CUDA probe.
        weight: Option<String>,
    },
    /// Preview exactly one profile addition/update without saving anything.
    PlanSetup {
        /// Engine/config selection.
        engine: ResourceEngineChoice,
        /// Installed or explicitly chosen weight path.
        weight: String,
        /// What an update of an existing profile changes.
        scope: SetupScope,
    },
    /// Commit the preview if its captured profile snapshot still matches.
    ApplySetup {
        /// Plan identity.
        plan: u64,
        /// Set the committed profile as default.
        make_default: bool,
        /// Start through the normal switch-engine path.
        switch_now: bool,
        /// An added profile's name; None or blank keeps the plan's default name. An update keeps
        /// the profile's own name.
        name: Option<String>,
    },
    /// Load the katagotraining network list (strongest API and networks table) beside any resource
    /// task; nothing new starts while a load runs, and a failure keeps the last list.
    RefreshRemoteWeights,
    /// Restore a missing analysis config without overwriting user edits.
    RepairAnalysisConfig,
    /// Open the per-user resource directory.
    OpenResourceFolder,
    /// Open the download address of the official network `name` (权重管理's 来源 link) in the
    /// system browser; only a network of the loaded list at its one official address.
    OpenWeightSource {
        /// The network's name as the official list gives it.
        name: String,
    },
    /// Return cache size, or delete only after confirmation.
    CleanNvidiaCache {
        /// False inspects; true confirms deletion.
        confirmed: bool,
    },
    /// Windows-only, confirmed TensorRT engine/runtime repair.
    RepairTensorRt {
        /// Explicit download/install confirmation.
        confirmed: bool,
    },
    /// Save Java-compatible network proxy settings.
    SetNetworkProxy {
        /// Direct/System/Manual configuration.
        settings: NetworkSettings,
    },
    /// Save 下载源, which 网络设置 and 检查更新 share. `expected` is the setting the sender showed:
    /// when the other place saved another since, nothing is saved and the refusal is
    /// `Network.downloadSourceChanged`. A custom address in another format is refused with
    /// `Network.githubAcceleratorInvalid` (one already saved, sent back unchanged, stays), as is
    /// 自定义 without an address; a site this version does not offer with
    /// `Network.downloadSiteUnavailable`. A refusal saves nothing.
    SetDownloadSource {
        settings: DownloadSettings,
        expected: DownloadSettings,
    },
    /// Manually probe each source permitted by `settings`, reading at most 1 MiB of an actual
    /// catalog Release file per source. Does not save `settings`, write download targets or touch
    /// download task progress. Starting a new run cancels any earlier run; stale results from an
    /// earlier run are discarded.
    StartDownloadSpeedTest {
        settings: DownloadSettings,
    },
    /// Stop the running manual download speed test when `run` matches it.
    CancelDownloadSpeedTest {
        run: u64,
    },
}
/// Preview requiring a separate ApplySetup confirmation.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePlanView {
    /// Opaque workbench plan identity.
    pub id: u64,
    /// Profile the plan updates, or None for addition.
    pub replaces_profile_id: Option<String>,
    /// The updated profile's command as it is now; None for addition.
    pub previous_command: Option<String>,
    /// Name that will be saved (an addition's default when left blank).
    pub name: String,
    /// Exact launch command that will be saved.
    pub command: String,
    /// Whether the target is currently the default.
    pub is_default: bool,
}
/// Completion of a resource command (long operations return Started).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum ResourceResult {
    /// Immediate operation completed.
    Done,
    /// Background operation accepted.
    Started {
        /// Task identity.
        task: u64,
    },
    /// Profile change preview.
    Plan {
        /// Exact changes awaiting confirmation.
        plan: ResourcePlanView,
    },
    /// Native choosers completed (also delivered in the view after asynchronous verification).
    Chosen {
        /// Complete engine selection.
        engine: ResourceEngineChoice,
        /// Selected model.
        weight: String,
    },
    /// Cancellation requested or chooser dismissed.
    Cancelled,
    /// Cache inspection for a separate confirmation.
    CacheSize {
        /// Bytes in the NVIDIA download cache only.
        bytes: u64,
    },
    /// Operation did not change resources or settings.
    Refused {
        /// Java localization key.
        message_key: String,
    },
}
/// One running task; all updates are keyed by id and stale updates are ignored.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceTaskView {
    /// Workbench-assigned identity.
    pub id: u64,
    /// Operation category.
    pub kind: String,
    /// Safe catalog identity, never a URL or personal path.
    pub item: String,
    /// Bytes received.
    pub bytes: u64,
    /// Entire resource size, if known.
    pub total: Option<u64>,
    /// Current phase (detecting/downloading/installing/verifying).
    pub phase: String,
    /// Whether cancellation may be requested.
    pub cancellable: bool,
    /// Active download source, when downloading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<DownloadSourceInfo>,
    /// Recent download throughput in bytes/sec (`None` when insufficient data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bytes_per_sec: Option<u64>,
    /// Estimated remaining time in seconds (`None` when total or speed is unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub eta_secs: Option<u64>,
    /// Latest source switch notice during this download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub switched: Option<DownloadSwitchNotice>,
}
/// What a resource task does, as the user asked for it (the task commands of
/// [`ResourceCommand`], under the same names). A failure is titled by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ResourceOperation {
    Inspect,
    Download,
    Verify,
    ChooseLocalEngine,
    RepairTensorRt,
    CleanNvidiaCache,
    ImportWeight,
    ImportPackage,
    ImportHumanSlModel,
    RepairAnalysisConfig,
}
/// A terminal state delivered once in incremental views.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceOutcome {
    /// Task identity.
    pub task: u64,
    /// done / cancelled / failed.
    pub status: String,
    /// Java localization key.
    pub message_key: String,
    /// What the task did.
    pub operation: ResourceOperation,
    /// Sanitized bounded diagnostic, without personal paths or credentials. Empty for a failure
    /// whose message says why: the core's own wording of it goes to the log only.
    pub detail: String,
    /// Config names relative to configs/ left by this package rollback.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kept_configs: Option<Vec<String>>,
    /// The engine check refused the engine with its own explanation, which replaces the key's
    /// text.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub diagnosis: Option<crate::engine::diagnosis::StartupDiagnosis>,
    /// A download no address could deliver: why the last one failed. The download can be retried.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_failure: Option<super::SourceFailure>,
    /// The addresses tried were the download source's (a file on GitHub), so changing it may
    /// help; a file with addresses of its own (katagotraining.org, NVIDIA) does not follow it.
    pub follows_download_source: bool,
    /// A download this computer could not write (disk full, no permission); no address was
    /// blamed for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub local_failure: Option<super::LocalFailure>,
}
/// A profile the setup confirmation can update.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupTargetView {
    /// Profile identity.
    pub profile_id: String,
    /// Profile name.
    pub name: String,
    /// Managed, or a local KataGo the user wrote.
    pub kind: SetupTargetKind,
    /// 使用此权重 can replace its weights: the command names `-model` exactly once.
    pub replaces_weight: bool,
    /// Program kept when replacing only the weight.
    pub executable: String,
    /// The entry's resolved model for explicit package selection.
    pub weight: Option<String>,
}
/// The engine 引擎设置 describes (GLOSSARY 运行中的引擎, 默认引擎): the foreground engine once it is
/// ready, else the default engine (the one marked default, else the first), also while another
/// engine is still loading in the foreground. 总览's status shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatusView {
    /// Position in the engine list.
    pub index: u32,
    /// The entry's name; the running engine's GTP name when the entry has none.
    pub name: String,
    /// It is the running engine; otherwise it is the default engine and does not run.
    pub running: bool,
    /// The default engine's position and name: another entry than this one while a non-default
    /// engine runs.
    pub default_index: u32,
    pub default_name: String,
    /// It runs on another computer (an SSH or 远程算力 engine, or an `ssh …` command): its files
    /// are not on this one, and the next fields are empty.
    pub remote: bool,
    /// A KataGo: as the running engine identified itself, else by its program's name.
    pub katago: bool,
    /// Its program on this computer.
    pub executable: Option<String>,
    /// The weight file it opens (a KataGo's last `-model`), as a path on this computer.
    pub weight: Option<String>,
    /// The model name read from that weight's header, once read.
    pub model_name: Option<String>,
    /// Its GTP config (the first `-config`).
    pub config: Option<String>,
}
/// The profile the setup operations start from (the foreground engine's, else the default one's).
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSetupView {
    /// Selected profile identity.
    pub profile_id: Option<String>,
    /// Executable path.
    pub executable: Option<String>,
    /// Explicitly verified version or the ready foreground KataGo's GTP identity; no probe is started.
    pub engine_version: Option<String>,
    /// Weight path.
    pub weight: Option<String>,
    /// Identity read from the weight header.
    pub model_name: Option<String>,
    /// B11 transformer notice applies.
    pub b11: bool,
    /// GTP config path.
    pub config: Option<String>,
    /// Analysis config path.
    pub analysis_config: Option<String>,
    /// The command still matches its store-owned marker.
    pub managed: bool,
    /// foreground / default / local / downloaded / imported.
    pub discovery_source: String,
}
/// Acceleration status, kept separate from runnable/fastest claims.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceAccelerationView {
    /// Backend identifier.
    pub backend: String,
    /// Platform supports the installer.
    pub applicable: bool,
    /// Required missing runtime file patterns.
    pub missing: Vec<String>,
    /// Bytes safe to delete after confirmation.
    pub cache_bytes: u64,
    /// Experimental packages are never automatic recommendations.
    pub experimental: bool,
}
/// Where a listed weight is on this computer, by model identity
/// ([`is_same_weight`]), and the engine profiles that use it: a file in the weights folder, or a
/// profile's weight wherever it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeightPresence {
    /// The file of this weight here: one in the weights folder, else a profile's that is there.
    pub path: Option<String>,
    /// The local engine profiles (by identity, in list order) whose weight is this one.
    pub used_by: Vec<String>,
}
/// One row of the official weight table: a katagotraining network and where it is here.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OfficialWeightView {
    /// The network as katagotraining lists it.
    pub weight: RemoteWeight,
    /// Where it is on this computer.
    pub presence: WeightPresence,
}
/// Resource repair action attached to a managed NVIDIA engine failure.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRepairView {
    /// Failed managed profile.
    pub profile_id: String,
    /// CUDA or TensorRT backend.
    pub backend: String,
    /// Missing runtime items.
    pub missing: Vec<String>,
    /// Java action label.
    pub message_key: String,
}
/// Complete resources projection; omitted from WorkbenchView when unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourcesView {
    /// Last detected facts; None means not yet detected.
    pub machine: Option<MachineFacts>,
    /// Detection currently running.
    pub detecting: bool,
    /// Structured package/model recommendations.
    pub recommendation: Option<Recommendation>,
    /// Trusted package descriptions, licenses, source and capabilities.
    pub packages: Vec<Asset>,
    /// Pinned model descriptions, licenses, source and capabilities.
    pub models: Vec<Model>,
    /// Catalog asset identity to trusted download URL.
    pub package_urls: std::collections::BTreeMap<String, String>,
    /// Catalog model identity to trusted download URL.
    pub model_urls: std::collections::BTreeMap<String, String>,
    /// Bounded store inventory including receipts and header identities.
    pub inventory: ResourceInventory,
    /// The official list's load: idle / refreshing / done, or after a failure
    /// `AutoSetup.remoteUnavailable` (nothing loaded yet) or `AutoSetup.remoteRefreshFailedCached`
    /// (the last list is kept).
    pub remote_status: String,
    /// Why the last load failed (sanitized), empty otherwise.
    pub remote_detail: String,
    /// Catalog analysis model id → where that model is on this computer (the recommendation cards).
    pub model_presence: std::collections::BTreeMap<String, WeightPresence>,
    /// The weight file each local engine profile opens → those profiles (by identity, in list
    /// order).
    pub weight_users: std::collections::BTreeMap<String, Vec<String>>,
    /// Local models already assigned to Gomoku or Caro, not Go package inputs.
    pub gomoku_weights: Vec<String>,
    /// ONNX models among the available weight paths.
    pub onnx_weights: Vec<String>,
    /// Known programs that cannot load ONNX models.
    pub non_onnx_programs: Vec<String>,
    /// Current foreground/default setup.
    pub current_setup: ResourceSetupView,
    /// The running engine, else the default engine; none without engine entries.
    pub engine_status: Option<EngineStatusView>,
    /// CUDA, TensorRT and experimental status rows.
    pub acceleration: Vec<ResourceAccelerationView>,
    /// Current operation.
    pub task: Option<ResourceTaskView>,
    /// Last terminal outcome, consumed once in incremental delivery.
    pub last_outcome: Option<ResourceOutcome>,
    /// Last explicitly verified executable and result.
    pub verification: Option<EngineValidation>,
    /// Executable associated with `verification`; both are updated atomically on task completion.
    pub verification_executable: Option<String>,
    /// Each checked executable's last check (a package row shows its own); a CUDA probe that failed
    /// is in its status.
    pub verifications: std::collections::BTreeMap<String, EngineValidation>,
    /// Required CUDA inference result.
    pub cuda_probe: Option<CudaProbeResult>,
    pub retryable_cuda: Vec<String>,
    /// Complete local selection after native choosers.
    pub chosen_engine: Option<ResourceEngineChoice>,
    /// Complete local weight selection.
    pub chosen_weight: Option<String>,
    /// No configured command and startup is not Empty (Java banner has no dismiss).
    pub startup_needs_repair: bool,
    /// Persisted network configuration.
    pub network: NetworkSettings,
    /// The saved 下载源 and custom accelerator address.
    pub download: DownloadSettings,
    /// The accelerators 下载源 offers, in the order shown.
    pub download_sites: Vec<DownloadSite>,
    /// Current or last manual download speed test (高级选项); separate from resource downloads.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub speed_test: Option<SpeedTestView>,
    /// Saved profiles a setup may update, in list order.
    pub setup_targets: Vec<SetupTargetView>,
}

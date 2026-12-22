//! Engine performance operations. Engine ids are saved profile ids, never list indices.
use crate::engine::command_line::CommandFile;
use crate::engine::tuning::{GtpConfiguration, ThreadPolicy, ThreadSource};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum TuningCommand {
    /// Refresh the profile summaries without starting work.
    Refresh,
    /// Advanced settings opt-in; false by default. Never starts work immediately on toggle.
    SetStartupBenchmark { enabled: bool },
    /// Explicit official optimization; experimental=true requires Apple Silicon confirmation in UI.
    StartBenchmark { engine_id: String, experimental: bool },
    /// Cancel the current benchmark; the shell kills its process before completion.
    StopBenchmark,
    /// Closing the automatic notice cancels that task and remembers dismissal for its environment.
    DismissStartupNotice { task_id: u64 },
    /// Select CFG or BENCHMARK (BENCHMARK requires a stored positive recommendation).
    SetThreadSource { engine_id: String, source: ThreadSource },
    /// Remove measured scene overlays without modifying the command or benchmark policy.
    RestoreMeasured { engine_id: String },
    /// Probe an isolated engine for the zengtp-config v1 schema.
    InspectGtpConfiguration { engine_id: String },
    /// Validate, set and save the engine-owned profile using the probed schema.
    SaveGtpConfiguration {
        engine_id: String,
        configuration: GtpConfiguration,
    },
    /// Scan helper chooser; engine_type is KataGo, KataGomo, LeelaZero, ikatago or other.
    /// `analysis`: a KataGo analysis engine line (`analysis … -quit-without-waiting`, 精析设置 >
    /// 自动生成).
    Scan {
        engine_type: String,
        analysis: bool,
        text: ScanChooserText,
    },
    /// ikatago Scan prompts for platform/account in UI, then chooses its executable in the shell.
    /// The password goes to the system credential store (else it is kept for this run only) and
    /// the command carries `--password "{saved-password}"`: answered `IkatagoScanned`. The
    /// password is staged for the saving of the engine list: the user name keeps its previous
    /// password until [`TuningCommand::SettleIkatagoPassword`].
    ScanIkatago {
        platform: String,
        user_name: String,
        password: String,
        text: ScanChooserText,
    },
    /// Where the password of the iKataGo command `command` is kept, for a command with the
    /// saved-password placeholder: answered `IkatagoPassword`; `Done` for any other command.
    IkatagoPasswordState { command: String },
    /// Ends the staging of a [`TuningCommand::ScanIkatago`] password of `user_name`: `keep` once
    /// the engine list was saved, otherwise the user name gets its previous password back.
    /// Answered `IkatagoPassword`.
    SettleIkatagoPassword { user_name: String, keep: bool },
    /// 引擎列表 更换…: the chooser for `file` of the uncommitted command line `command` (the weights
    /// and config start in the current file's folder); the line with only that file's value
    /// replaced comes back as `Scanned`. Refused with `product.commandFileMissing` when the line
    /// does not name `file` exactly once, `product.commandFileUnquotable` when the chosen path
    /// cannot be written in it.
    ReplaceCommandFile {
        command: String,
        file: CommandFile,
        text: ScanChooserText,
    },
}
/// The interface-language text of Scan's native choosers (the shell has no interface text).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
pub struct ScanChooserText {
    /// Title of the executable chooser.
    pub engine: String,
    /// Name of its executable filter (Windows: *.exe, *.bat).
    pub engine_filter: String,
    /// Name of the filter listing every file, after the executable filter.
    pub all_files: String,
    /// Title of the weight (model) chooser.
    pub weight: String,
    /// Title of the KataGo config chooser.
    pub config: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum TuningResult {
    /// Synchronous operation finished; updated state is published as a view.
    Done,
    /// Benchmark was accepted and now runs in the background.
    Started { task_id: u64 },
    /// A chooser was dismissed; no state changed.
    Cancelled,
    /// Probe outcome. schema=null means this engine does not support visual configuration.
    GtpSchema {
        engine_id: String,
        #[ts(type = "Record<string, unknown> | null")]
        schema: Option<Value>,
    },
    /// A command line to place in the uncommitted 引擎列表 form (Scan, ReplaceCommandFile).
    Scanned { command: String },
    /// [`TuningCommand::ScanIkatago`]: the command line for the form, and where the password of
    /// its user name went (`Stored`; `Session` when the system credential store is unavailable).
    IkatagoScanned { command: String, password: crate::api::SshPasswordState },
    /// Where the password of `user_name` is kept; `user_name` is `None` for a command that
    /// names no `--username` (no password can be found for it).
    IkatagoPassword { user_name: Option<String>, state: crate::api::SshPasswordState },
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TuningProfileView {
    /// Stable saved engine identity.
    pub engine_id: String,
    /// Saved display name.
    pub name: String,
    /// Only local KataGo profiles can use thread tuning.
    pub eligible: bool,
    /// Full saved policy, including benchmark metadata and measured scene presence.
    pub policy: ThreadPolicy,
    /// Java message key when the environment changed or cannot be fingerprinted.
    pub environment_status: Option<String>,
    /// Resolved executable / configuration / network metadata for the performance card.
    pub engine: String,
    /// Resolved GTP configuration path.
    pub config: String,
    /// Resolved neural network path.
    pub model: String,
    /// Java's B11 speed notice applies: the network's model header names the official B11.
    pub b11: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkTaskView {
    /// Workbench-assigned identity used to reject stale progress and completion.
    pub id: u64,
    /// Profile captured when the run started.
    pub engine_id: String,
    /// Whether the experimental Apple topology search was explicitly requested.
    pub experimental: bool,
    /// Automatic opt-in startup run; display the non-modal Java benchmark notice.
    pub automatic: bool,
    /// Progress in thousandths, from real KataGo positions output.
    pub permille: u16,
    /// Stop requested; remains active until the process has been reaped.
    pub cancelling: bool,
}
/// Most benchmark output lines kept for one run. An official run prints about 170 lines (its
/// config and startup, then 7 lines per thread count tried); the longest run, the experimental
/// Apple search, starts up to 23 benchmark processes, at most about 3,900 lines. So a whole run is
/// kept, while a runaway process cannot grow the log without bound: at 300 characters per line
/// the kept log is at most 1.5 million characters.
pub const BENCHMARK_OUTPUT_LINES: usize = 5000;
/// A benchmark's sanitized process output (not analysis output): the current run's, or the last
/// run's after it ended, until the next run starts. Published as an append-only delta.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkOutput {
    /// The run the lines belong to; another id starts another output.
    pub task_id: u64,
    /// Number of the first line of `lines`, counting the run's first line as 0.
    pub start: u64,
    /// Lines from `start` on: every kept line in a full view, otherwise only the lines not
    /// published before. Each is cut at 300 characters.
    pub lines: Vec<String>,
    /// The oldest lines no longer kept (over [`BENCHMARK_OUTPUT_LINES`]); the kept lines start at
    /// this number.
    pub omitted: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TuningOutcome {
    /// Completed task identity.
    pub task_id: u64,
    /// Profile targeted by the task.
    pub engine_id: String,
    /// Java message key for successful, cancelled or failed outcome.
    pub key: String,
    /// Sanitized explanatory detail.
    pub detail: String,
    /// True only when a valid result was committed.
    pub success: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TuningView {
    /// Saved engine policies, including profiles without a result.
    pub profiles: Vec<TuningProfileView>,
    /// At most one active benchmark.
    pub task: Option<BenchmarkTaskView>,
    /// Automatic run notice (same task identity/progress); closing it cancels, it never hides work.
    pub startup_notice: Option<BenchmarkTaskView>,
    /// Terminal outcome sent once, not replayed by unrelated updates.
    pub outcome: Option<TuningOutcome>,
    /// Output lines not published before (all kept lines with a full view); none when unchanged.
    pub output: Option<BenchmarkOutput>,
    /// Enables the experimental button only on native macOS arm64.
    pub apple_silicon: bool,
}

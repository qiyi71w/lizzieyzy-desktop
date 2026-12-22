//! Engine runtime (引擎运行): engine instances, their protocol streams, command order and
//! confirmation, request ownership and process exit.
//!
//! The runtime does no I/O of its own: a [`Launcher`] starts processes and hands back an
//! [`EngineIo`] for writing; whatever the process prints comes back through [`Engines::input`]
//! with the instance it belongs to. Every command carries a GTP id and waits for its own answer,
//! so the runtime knows which position an engine holds and which request an analysis line
//! answers. Output of an instance that has been retired is ignored.
//!
//! The application flow says what it wants ([`Engines::want`]): the position the foreground
//! engine should hold and whether to analyse it. The runtime brings the engine there with at
//! most one batch of commands in flight; a newer wish made meanwhile replaces the pending one,
//! so quick navigation does not queue a command batch per step.

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::hash::BuildHasher;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::diagnosis::{HostSystem, StartupDiagnosis};
use super::dialect::{CategoryChoice, EngineCategory, KomiChannel};
use super::gtp::{self, Dialect, Frame, Framer, InfoLine, LaunchSpec};
use super::profile::{CustomPdaMode, CustomPdaSettings, EngineProfile};
use super::raw_net::{self, RawNetMode, RawNetView};
use super::rules::KataRules;
use super::ssh::{RemoteFailure, SshSettings};
use crate::diagnostics::{DiagnosticModule, Diagnostics, TraceScope};
use crate::record::{BoardSize, GameRecord, GameType, GomokuRule, NodeId, NodeKind, Point, Stone, ROOT};
use crate::resources::Catalog;

mod game;
mod fox;
mod import_source;
pub(super) use import_source::socket_route;
pub(super) mod reading;
mod speed_model;
pub use game::GenmoveReply;
pub use speed_model::{ModelIdentity, ModelLookup};

pub type InstanceId = u64;

/// What a process produced.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineInput {
    Stdout(String),
    Stderr(String),
    /// The process ended (exit code if known).
    Exited(Option<i32>),
    /// A remote engine could not start, its command ended or its connection was lost; the
    /// instance is gone.
    Remote(super::ssh::RemoteFailure),
    /// This cloud transport has retired itself; rebuild a session and replay the current board.
    CloudRecovery { message: String },
    /// A 智子 engine never became ready; the instance is gone.
    CloudStartFailed(super::cloud::CloudStartFailure),
}

/// Writing side of a running engine process.
pub trait EngineIo: Send {
    /// Writes one line; must not block on a slow reader.
    fn send(&mut self, line: &str) -> std::io::Result<()>;
    /// Asynchronous adapters carry this permit through each queue until transport handoff.
    #[doc(hidden)]
    fn send_reading(&mut self, line: &str, permit: &ReadingPermit) -> std::io::Result<()> {
        if permit.allows() { self.send(line) } else { Ok(()) }
    }
    /// Provenance supplied by the process adapter, not by the engine's identification.
    #[doc(hidden)]
    fn verified_import_local(&self) -> bool { false }
    /// Zhizi selects its connected endpoint through the token resolver after launch.
    #[doc(hidden)]
    fn connected_import_route(&self) -> Option<String> { None }
    /// Only a result admitted by its consumer proves progress (not merely received output).
    fn analysis_progress_accepted(&mut self, _total: u64) {}
    /// Ends the process: `quit`, then a forced kill if it has not exited in time. Returns at
    /// once.
    fn terminate(self: Box<Self>);
}

/// The lease and its queued writes share a permit that cannot be reopened once revoked.
#[derive(Clone)]
pub struct ReadingPermit(Arc<ReadingPermitState>);

struct ReadingPermitState {
    revoked: tokio::sync::watch::Sender<bool>,
    deadline: std::sync::OnceLock<Instant>,
}

impl ReadingPermit {
    pub(super) fn new() -> Self {
        Self(Arc::new(ReadingPermitState {
            revoked: tokio::sync::watch::Sender::new(false),
            deadline: std::sync::OnceLock::new(),
        }))
    }

    fn deadline(&self) -> Option<Instant> { self.0.deadline.get().copied() }

    pub(super) fn revoke(&self) {
        self.0.revoked.send_if_modified(|revoked| !std::mem::replace(revoked, true));
    }

    #[doc(hidden)]
    pub fn allows(&self) -> bool {
        !*self.0.revoked.borrow() && self.deadline().is_none_or(|deadline| Instant::now() < deadline)
    }

    /// Claim a nonblocking handoff against revocation. Never call the sink or block here:
    /// the workbench revokes the permit while holding its runtime lock.
    pub(super) fn handoff<T>(&self, send: impl FnOnce() -> T) -> Option<T> {
        let revoked = self.0.revoked.borrow();
        if *revoked || self.deadline().is_some_and(|deadline| Instant::now() >= deadline) {
            return None;
        }
        let result = send();
        drop(revoked);
        Some(result)
    }

    pub(super) async fn revoked(&self) {
        let mut revoked = self.0.revoked.subscribe();
        if let Some(deadline) = self.deadline() {
            tokio::select! {
                _ = revoked.wait_for(|revoked| *revoked) => {},
                _ = tokio::time::sleep_until(deadline.into()) => {},
            }
        } else {
            let _ = revoked.wait_for(|revoked| *revoked).await;
        }
    }
}

pub(super) struct QueuedGtp {
    pub line: String,
    pub permit: Option<ReadingPermit>,
}

impl QueuedGtp {
    pub(super) fn new(line: &str, permit: Option<&ReadingPermit>) -> Self {
        Self { line: line.into(), permit: permit.cloned() }
    }

    pub(super) fn allows(&self) -> bool { self.permit.as_ref().is_none_or(ReadingPermit::allows) }
}

/// Starts engine processes. The real launcher spawns OS processes; tests use a controlled one.
pub trait Launcher: Send {
    fn launch(&self, instance: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>>;
}

/// Why [`Engines`] could not start a process: the log text, and the explanation when the start
/// was refused before the process existed (Java `configureBundledProcessBuilder`).
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchError {
    pub message: String,
    pub diagnosis: Option<StartupDiagnosis>,
}

impl LaunchError {
    fn failed(message: impl Into<String>) -> LaunchError {
        LaunchError { message: message.into(), diagnosis: None }
    }

    fn refused(diagnosis: StartupDiagnosis) -> LaunchError {
        LaunchError { message: diagnosis.to_string(), diagnosis: Some(diagnosis) }
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// The engine kind decided from `name` (`checkNameAndVersionForCurrentReader`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    KataGo,
    LeelaZero,
    Sayuri,
    Sai,
    Leela011,
    Other,
}

/// A Leela Zero / Sai option of the 引擎参数 window (`SetLeelaEngines`, `lz-setoption`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeelaOption {
    Memory,
    Visits,
    Lagbuffer,
    Resign,
}

impl LeelaOption {
    pub const ALL: [LeelaOption; 4] = [LeelaOption::Memory, LeelaOption::Visits, LeelaOption::Lagbuffer, LeelaOption::Resign];

    pub fn gtp_name(self) -> &'static str {
        match self {
            LeelaOption::Memory => "Maximum Memory Use (MiB)",
            LeelaOption::Visits => "Visits",
            LeelaOption::Lagbuffer => "Lagbuffer",
            LeelaOption::Resign => "Resign Percentage",
        }
    }

    /// `lz-setoption name <option> value <value>` with the value as typed: Java checks no range
    /// (`SetLeelaEngines.java:76-92`). `None` for an empty value, which sends nothing, or one
    /// with a line break, which would end the command early.
    pub fn command(self, value: &str) -> Option<String> {
        let value = value.trim();
        (!value.is_empty() && !value.chars().any(char::is_control))
            .then(|| format!("lz-setoption name {} value {value}", self.gtp_name()))
    }
}

/// The `Visits` value among `options` that [`LeelaOption::command`] sends, as sent.
fn sent_visits(options: &[(LeelaOption, String)]) -> Option<String> {
    options
        .iter()
        .find(|(o, v)| *o == LeelaOption::Visits && o.command(v).is_some())
        .map(|(_, v)| v.trim().to_string())
}

/// A KataGo search parameter of the toolbar and the 引擎参数 window (`kata-set-param`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum KataParam {
    /// `playoutDoublingAdvantage` (激进度).
    Pda,
    /// `analysisWideRootNoise` (广度).
    Wrn,
}

impl KataParam {
    pub fn gtp_name(self) -> &'static str {
        match self {
            KataParam::Pda => "playoutDoublingAdvantage",
            KataParam::Wrn => "analysisWideRootNoise",
        }
    }

    fn named(name: &str) -> Option<KataParam> {
        [KataParam::Pda, KataParam::Wrn].into_iter().find(|p| p.gtp_name() == name)
    }
}

/// The `kata-set-param` parameter naming the side the 激进度 favours.
const PDA_SIDE_PARAM: &str = "playoutDoublingAdvantagePla";

/// The KataGo setting that makes genmove use the dynamic PDA (`gtp.cpp`: the static 激进度 takes
/// precedence only while the configuration does not set it; `kata-set-param` cannot).
const DYNAMIC_PDA_SETTING: &str = "dynamicPlayoutDoublingAdvantageCapPerOppLead";

/// `kata-set-param playoutDoublingAdvantagePla`: the 激进度 favours `side` whoever is to move.
/// Once set, only a write without a value returns KataGo to favouring the side to move.
pub fn pda_side_command(side: Stone) -> String {
    let side = match side {
        Stone::Black => "BLACK",
        Stone::White => "WHITE",
    };
    format!("kata-set-param {PDA_SIDE_PARAM} {side}")
}

/// The side a `playoutDoublingAdvantagePla` value names, as KataGo reads a player.
fn pda_side_value(value: &str) -> Option<Stone> {
    match value.to_ascii_lowercase().as_str() {
        "b" | "black" => Some(Stone::Black),
        "w" | "white" => Some(Stone::White),
        _ => None,
    }
}

/// `command` as KataGo reads it: `CommandLoop::processSingleCommandLine`, which its GTP loop runs
/// on every line, trims it, keeps only printable ASCII and tabs, cuts it at the first `#` (a
/// comment, even inside a JSON string), turns tabs into spaces and trims again.
fn gtp_line_as_read(command: &str) -> Cow<'_, str> {
    let command = command.trim();
    if command.bytes().all(|b| (b' '..=b'~').contains(&b) && b != b'#') {
        return Cow::Borrowed(command);
    }
    let kept: String = command.chars().filter(|&c| matches!(c, ' '..='~' | '\t')).collect();
    let line = kept.split('#').next().unwrap_or_default().replace('\t', " ");
    Cow::Owned(line.trim().to_string())
}

/// The values an engine last confirmed for the [`KataParam`]s: an accepted `kata-set-param` or
/// a `kata-get-param` answer, whoever sent it. `None` until one is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KataParams {
    pub pda: Option<f64>,
    pub wrn: Option<f64>,
    /// Start-up `kata-get-param` answers taken so far: a read-back (`readKataParameters`), which
    /// the toolbar shows, as opposed to a confirmed set or another reader's answer (a game's,
    /// the console's), which only record what the engine holds.
    pub reads: u32,
}

impl KataParams {
    pub fn get(&self, param: KataParam) -> Option<f64> {
        match param {
            KataParam::Pda => self.pda,
            KataParam::Wrn => self.wrn,
        }
    }

    fn set(&mut self, param: KataParam, value: f64) -> bool {
        let slot = match param {
            KataParam::Pda => &mut self.pda,
            KataParam::Wrn => &mut self.wrn,
        };
        let changed = *slot != Some(value);
        *slot = Some(value);
        changed
    }
}

/// Whether a process's `numSearchThreads` was changed from the 引擎参数 window (Java
/// `RuntimeThreadOverrideState`). It belongs to one process: a restarted or another engine
/// starts `Off`, and a remote-managed one `Unknown` (its host may have changed it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ThreadOverride {
    Off,
    On,
    Unknown,
}

/// A `kata-get-param` / `kata-set-param numSearchThreads` in flight: the value set (`None` for a
/// read), the caller's ticket and when the caller stops waiting.
#[derive(Clone, Copy, Debug)]
struct ThreadRequest {
    set: Option<u32>,
    ticket: u64,
    deadline: Instant,
}

/// Java `runtimeSearchThreadsTimeoutMillis`.
const THREAD_TIMEOUT: Duration = Duration::from_secs(8);

/// The position an engine should hold: one node of one document at a komi, and the rules the
/// session requires (`None`: whatever the engine has). The node's [`stamp`](crate::record::Node::stamp)
/// is part of its identity: a node edited in place is another position.
#[derive(Clone)]
pub struct Target {
    pub doc: u64,
    pub node: NodeId,
    pub record: Arc<GameRecord>,
    pub komi: f64,
    /// The session's 和棋归属, which the `komi` channel carries for a Gomoku record or a Gomoku /
    /// Caro engine ([`EngineCategory::komi`]).
    pub draw_bias: i8,
    pub rules: Option<KataRules>,
    /// Generation of the session rules this position is analysed under; results of another
    /// generation are not this target's.
    pub rules_rev: u64,
}

/// Progress of making an engine use the session rules (`SessionRulesSynchronizer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulesOutcome {
    /// The engine confirmed exactly these rules.
    Confirmed,
    /// `kata-set-rules` / `kata-get-rules` not answered yet (or not sent).
    Pending,
    /// Java `SessionRulesSynchronizer.Failure` name.
    Failed(&'static str),
}

/// Session rules sent to an engine: the rules, the session rules revision ([`Target::rules_rev`])
/// that asked for them last, and how that went.
struct RulesRequest {
    rules: KataRules,
    rev: u64,
    outcome: RulesOutcome,
}

impl RulesRequest {
    /// Whether this is the answer to `rules` asked for at revision `rev`. A failure answers only
    /// the revision it was sent for: a later request of the same rules (another 确定 in the 规则面板,
    /// another record declaring them) tries them again.
    fn answers(&self, rules: &KataRules, rev: u64) -> bool {
        self.rules == *rules && (self.rev == rev || !matches!(self.outcome, RulesOutcome::Failed(_)))
    }
}

impl Target {
    fn key(&self) -> TargetKey {
        TargetKey {
            doc: self.doc,
            node: self.node,
            stamp: self.record.node(self.node).stamp,
            komi_bits: self.komi.to_bits(),
            // A Go record's position does not depend on it.
            draw_bias: if self.record.game_type() == GameType::Gomoku { self.draw_bias } else { 0 },
            rules_rev: self.rules_rev,
        }
    }

    /// What the `komi` channel carries to an engine of `category` for this position.
    fn komi_for(&self, category: EngineCategory) -> KomiChannel {
        category.komi(self.record.game_type(), self.komi, self.draw_bias)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TargetKey {
    doc: u64,
    node: NodeId,
    stamp: u64,
    komi_bits: u64,
    draw_bias: i8,
    rules_rev: u64,
}

/// Why an engine failed, for the failure dialog and the log.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineFailure {
    pub instance: InstanceId,
    pub profile_id: String,
    pub engine_name: String,
    pub command: String,
    /// Whether it failed before it was ready.
    pub during_startup: bool,
    pub message: String,
    /// Last lines the engine printed (stderr and non-analysis stdout).
    pub output: Vec<String>,
    /// A remote engine's connection failure or end.
    pub remote: Option<super::ssh::RemoteFailure>,
    /// Why a 智子 engine never became ready.
    pub cloud: Option<super::cloud::CloudStartFailure>,
    /// The start was refused for a reason with its own explanation (a packaged engine too new
    /// for this macOS, or a packaged Windows NVIDIA engine without its runtime).
    pub diagnosis: Option<StartupDiagnosis>,
    /// It held the foreground seat when it ended.
    pub foreground: bool,
    /// It held the 双引擎模式 secondary seat when it ended, or was being started for it.
    pub secondary: bool,
    /// When it ended, its state belonged to a holder other than the seat's wish: lent to a
    /// background task (the lease, its restore included), being given back by a play mode or
    /// HumanSL, reserved by a ReadBoard GMA hand or its restore, or left unrestored by such a
    /// return (Java's exclusive GTP session, foreground restore, `readBoardGmaReservation` /
    /// restore barrier and `engineStateUnrestored`).
    pub held: bool,
    /// Within `held`: reserved by a ReadBoard GMA hand or its restore or by Web 试下, or left
    /// unrestored. No automatic restart takes such an engine, the cloud transport recovery
    /// included (Java `beginAutomaticRestartAttempt(false)`, Leelaz.java:2121-2146, whose
    /// lifecycle reservation Web 试下 refuses, 15190-15198; `restartRemoteEngineInBackground`
    /// goes through it too).
    pub reserved: bool,
    pub cloud_recovery: bool,
}

/// Something the application flow must act on.
#[derive(Clone, Debug, PartialEq)]
pub enum RuntimeEvent {
    /// The engine finished start-up (identification and initial commands answered).
    Ready { instance: InstanceId },
    /// One analysis line of a request, for the position the request was made for.
    Analysis {
        instance: InstanceId,
        doc: u64,
        node: NodeId,
        /// The node's stamp when the request was made.
        stamp: u64,
        komi: f64,
        /// The 和棋归属 the request was made with.
        draw_bias: i8,
        rules_rev: u64,
        to_play: Stone,
        engine_name: String,
        line: InfoLine,
        /// Time since the request started.
        elapsed: Duration,
    },
    /// The engine answered `kata-get-rules` or refused session rules: whether analysis may run
    /// can have changed.
    Rules { instance: InstanceId },
    /// The engine of an entry without a 引擎类别 reported its category ([`CategoryChoice::detect`]);
    /// it is spoken to in that category's dialect from now on. The entry `profile` takes it.
    Category { instance: InstanceId, profile: String, choice: CategoryChoice },
    /// The engine confirmed a new value of a [`KataParam`].
    KataParams { instance: InstanceId },
    /// The foreground KataGo answered a numSearchThreads request
    /// ([`Engines::request_search_threads`]), or it timed out: the value it confirmed, or why
    /// not.
    SearchThreads { instance: InstanceId, ticket: u64, result: Result<u32, String> },
    /// A complete pure-network answer became available for the current foreground target.
    RawNet { instance: InstanceId },
    /// The process failed to start or ended unexpectedly; the instance is gone.
    Failed(EngineFailure),
    /// A `KataGoPda` engine reported its PDA or cap (`getpda` / `getdympdacap` answer, or an
    /// unsolicited `pda:` / `PDACap:` line).
    CustomPda { instance: InstanceId },
    /// An engine still starting printed a line on stderr: what [`Engines::startup`] reports of it
    /// changed.
    StartupLine { instance: InstanceId },
    /// The foreground engine was asked to search a position (Java `Leelaz.ponder` of the
    /// primary engine, which calls `onMainEnginePonder`).
    Pondering { instance: InstanceId },
    /// The engine answered its first board sync, or refused one: whether it is complete
    /// ([`Engines::complete`]) or refused its wish ([`Engines::sync_refused`]) changed.
    Synced { instance: InstanceId },
    /// The borrowed foreground engine stopped and its rules were captured: searches may start.
    LeaseReady { lease: u64 },
    /// An intermediate report for the specialized, borrowed local-reading search only.
    LeaseReading { lease: u64, line: InfoLine },
    /// A finite search of the borrowed engine reached its visits, for the position it was made
    /// for.
    LeaseResult {
        lease: u64,
        doc: u64,
        node: NodeId,
        stamp: u64,
        komi: f64,
        /// The 和棋归属 a Gomoku record's position was searched with (0 for other records).
        draw_bias: i8,
        rules_rev: u64,
        to_play: Stone,
        line: InfoLine,
        /// 整盘速览 already searches the position it was told to follow
        /// ([`Engines::lease_overview_follow`]): the moves to it replaced the `stop`.
        continued: bool,
    },
    /// A finite search of the borrowed engine stalled, was refused or produced nothing.
    LeaseSearchFailed { lease: u64 },
    /// The lease is over: the engine was given back (`None`), or giving it back failed.
    LeaseEnded { lease: u64, failure: Option<LeaseFailure> },
    /// One stdout line of an analysis process.
    WorkerLine { instance: InstanceId, line: String },
    /// One stderr line of an analysis process whose consumer asked for stderr separately
    /// ([`Engines::report_worker_stderr`]).
    WorkerErrorLine { instance: InstanceId, line: String },
    /// A deferred analysis worker's fingerprint check and process launch completed.
    WorkerReady { instance: InstanceId },
    /// `diagnosis`: the launch was refused for a reason with its own explanation.
    WorkerLaunchFailed { instance: InstanceId, message: String, diagnosis: Option<StartupDiagnosis> },
    /// An analysis process ended by itself (or could not be written to); it is gone.
    WorkerExited {
        instance: InstanceId,
        message: String,
        output: Vec<String>,
        /// A remote process's connection failure or end.
        remote: Option<RemoteFailure>,
        /// It never answered a query ([`Engines::worker_answered`]): it ended while starting up.
        during_startup: bool,
    },
    /// The focus points an instance's analysis stream searches changed: a stream with them was
    /// accepted, or the stream that searched them ended.
    FocusConfirmed { instance: InstanceId },
    /// The answer to a command a play mode sent ([`Engines::game_send`]).
    GameReply { game: u64, command: u64, ok: bool, text: String },
    /// The engine's answer to a move request ([`Engines::genmove`]), for the position it was
    /// asked at.
    Genmove {
        game: u64,
        request: u64,
        doc: u64,
        node: NodeId,
        stamp: u64,
        reply: GenmoveReply,
    },
    /// The play mode's reservation is over: the engine confirmed its restore (`None`), or it is
    /// gone or did not confirm in time.
    GameReleased { game: u64, failure: Option<LeaseFailure> },
}

/// Whether the foreground engine can be borrowed (Java `ExclusiveGtpLeaseAvailability`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseAvailability {
    Available,
    NoForegroundEngine,
    EngineNotReady,
    NotKatago,
    MissingCapability,
    ExistingLease,
    EngineStateUnrestored,
    /// A play mode holds the engine (Java `PLAY_MODE`).
    PlayMode,
    /// An application mode follows the foreground engine itself (Java
    /// `APPLICATION_EXCLUSIVE_MODE`: Web 试下).
    ApplicationExclusive,
    HumanSlGame,
    /// ReadBoard's GMA auto-play holds the engine (Java `READBOARD_GMA`, returned while
    /// `ReadBoard.isReadBoardGmaEngineBusy()`).
    ReadBoardGma,
}

/// How borrowing or giving back the foreground engine failed (Java
/// `ForegroundAnalysisLeaseFailure`). The `Final*`, `RestoreFailed` and `TransportClosed` ones
/// leave the engine unrestored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseFailure {
    InitialStopError,
    InitialStopTimeout,
    FinalStopError,
    FinalStopTimeout,
    RestoreFailed,
    TransportClosed,
}

impl LeaseFailure {
    /// Whether the engine's state is unknown afterwards.
    pub fn unrestores(self) -> bool {
        !matches!(self, LeaseFailure::InitialStopError | LeaseFailure::InitialStopTimeout)
    }
}

/// Commands a borrowed engine needs (Java `FLASH_ANALYSIS_GTP_COMMANDS`).
const LEASE_COMMANDS: [&str; 9] = [
    "stop",
    "boardsize",
    "komi",
    "kata-get-rules",
    "kata-set-rules",
    "clear_board",
    "play",
    "set_position",
    "kata-analyze",
];
/// Java `FOREGROUND_INITIAL_STOP_TIMEOUT_MILLIS`, `REMOTE_GTP_SETUP_ACK_TIMEOUT_MILLIS`,
/// `REMOTE_GTP_ANALYZE_STALL_TIMEOUT_MILLIS`, `FOREGROUND_RELEASE_STOP_TIMEOUT_MILLIS`.
const LEASE_ACK: Duration = Duration::from_millis(8000);
/// Java `REMOTE_GTP_STOP_ACK_TIMEOUT_MILLIS`.
const LEASE_STOP_ACK: Duration = Duration::from_millis(1200);
/// Java's foreground restore watchdog.
const LEASE_RESTORE: Duration = Duration::from_millis(30_000);
/// Java `REMOTE_GTP_PREPARATION_WINDOW`: replayed moves of 整盘速览 written before their answers.
const OVERVIEW_WINDOW: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaseStep {
    /// The `stop` that takes the engine over.
    InitialStop(u64),
    /// `kata-get-rules`, kept for giving the engine back.
    Capture(u64),
    Idle,
    /// A fenced position setup; search starts only once everything was accepted.
    Setup,
    /// A finite search in flight.
    Search,
    /// The `stop` that ends a search.
    SearchStop(u64),
    /// 整盘速览's finished search `finished` ended by the move `play` to the next position, whose
    /// search is written behind it: the finished one is published once its stream `ended` and
    /// the move was answered (`acked`), in either order.
    Advance {
        finished: u64,
        play: u64,
        ended: bool,
        acked: Option<bool>,
    },
    /// The `stop` that starts giving the engine back.
    FinalStop(u64),
    /// Rules and position restored; `name` confirms the engine follows again.
    Restore(u64),
}

struct LeaseSearch {
    analyze: u64,
    request: Request,
    target_visits: u64,
    best: Option<InfoLine>,
    failed: bool,
    /// When the search last reported (Java `remoteGtpLastCompletionActivityMillis`), from its
    /// start: its stall deadline counts idle time from here.
    last_activity: Instant,
}

/// A search written once its position is set up.
struct Prepared {
    command: String,
    request: Request,
    target_visits: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupCheck { Ack, Play, ReadingProbe, ReadingHistory, ReadingRules, ReadingKomi }

/// 整盘速览's protocol on a borrowed 智子 engine (Java `usesManualZhiziOverview`).
#[derive(Default)]
struct Overview {
    /// Setup not written yet for the search being prepared, and that search.
    pending: VecDeque<String>,
    prepared: Option<Prepared>,
    /// Setup written and not answered yet: GTP id and what its response establishes.
    in_flight: VecDeque<(u64, SetupCheck)>,
    /// A setup command was refused or could not be written: the search is not written.
    failed: bool,
    /// The position the search in flight may advance to instead of stopping.
    follow: Option<Target>,
    /// The search ended by the move to the next position, while its boundaries are awaited.
    finished: Option<LeaseSearch>,
    /// The `kata-set-rules` argument this lease gave the engine.
    rules: Option<String>,
    /// The engine holds a position an overview search of this lease set up.
    positioned: bool,
}

/// The foreground engine lent to a background task (Java `ForegroundAnalysisLease`): the seat's
/// wish is not followed until the engine is given back.
struct Lease {
    id: u64,
    instance: InstanceId,
    step: LeaseStep,
    deadline: Option<Instant>,
    captured_rules: Option<String>,
    rules_changed: bool,
    releasing: bool,
    restore_failed: bool,
    search: Option<LeaseSearch>,
    reading: Option<reading::Reading>,
    reading_permit: Option<ReadingPermit>,
    retire: bool,
    overview: Option<Overview>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(permit) = &self.reading_permit { permit.revoke(); }
    }
}

/// A KataGo analysis process (`katago analysis`): JSON lines in and out, no GTP.
struct Worker {
    id: InstanceId,
    name: String,
    io: Option<Box<dyn EngineIo>>,
    tail: VecDeque<String>,
    queued: Option<Vec<String>>,
    report_diagnostics: bool,
    /// Report stderr as its own event (stdout and stderr stay distinguishable); its exit output
    /// is then its stderr alone.
    separate_stderr: bool,
    /// The SSH host it runs on (精析设置's 远程引擎).
    remote: Option<SshSettings>,
    /// A consumer read an answer from it ([`Engines::worker_answered`]).
    answered: bool,
}

/// A console entry (GtpConsolePane): sent commands, engine output and errors.
#[derive(Clone, Debug, PartialEq)]
pub struct ConsoleLine {
    pub seq: u64,
    pub engine: String,
    pub kind: ConsoleKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleKind {
    Sent,
    Output,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Process running; identification / initial commands not all answered yet.
    Starting,
    Ready,
}

#[derive(Clone, Copy, Debug)]
enum Purpose {
    Name,
    Version,
    ListCommands,
    Setup,
    /// KataGoPda `getpda` / `getdympdacap`.
    GetPda,
    GetPdaCap,
    GetRules,
    SetRules,
    Sync,
    Analyze,
    RawNet,
    /// Leela 0.11 starts pondering with an ordinary, immediately answered GTP command.
    Ponder,
    /// Ends a pondering cycle to obtain its stderr summary, without changing its owner.
    Probe,
    Stop,
    User,
    /// A command of the foreground lease; its answer goes to the lease.
    Lease,
    /// The start-up probe `kata-analyze … focus pass 0`: its answer decides [`FocusCapability`].
    FocusProbe,
    /// A play mode's command; its answer goes to the play mode.
    Game,
    /// A play mode's move request (`genmove` and its analysing forms).
    Genmove,
}

/// What the engine will hold once it has processed every command sent so far: the anchor
/// position and the actions after it, by node stamp (a removed or edited node never matches a
/// node of the current record).
#[derive(Clone, Debug, PartialEq)]
struct EngineBoard {
    doc: u64,
    size: BoardSize,
    komi_bits: u64,
    anchor: u64,
    actions: Vec<u64>,
}

/// An analysis request: which position it is for.
#[derive(Clone, Copy)]
struct Request {
    key: TargetKey,
    to_play: Stone,
    size: BoardSize,
    started: Instant,
}

/// Leela prints its heatmap on stderr and acknowledges on stdout. Hold the command fence
/// until both arrive: the two reader threads may deliver them in either order, but no later
/// position may claim this unnumbered table.
struct RawRequest {
    id: u64,
    request: Request,
    revision: u64,
    mode: RawNetMode,
    text: String,
    response: Option<bool>,
    complete: bool,
}

struct Instance {
    id: InstanceId,
    profile: EngineProfile,
    launch_threads: u32,
    fox_pda_compatibility: &'static str,
    /// Its configuration sets `dynamicPlayoutDoublingAdvantageCapPerOppLead`: KataGo then chooses
    /// its own moves (genmove) with the dynamic PDA, which favours the side behind whatever the
    /// 激进度 and its side are; its analysis keeps both.
    dynamic_pda: bool,
    /// This incarnation loads an official B11 model (`Leelaz.usesB11ForSpeedNotice`); false
    /// while its [`ModelLookup`] is outstanding.
    b11: bool,
    io: Option<Box<dyn EngineIo>>,
    import_source: import_source::ImportSource,
    /// Lines written before the process exists (its launch waits for a [`LaunchCheck`]).
    queued: Option<Vec<String>>,
    phase: Phase,
    gtp_name: String,
    version: String,
    /// Known launch perspective for per-move ownership in a specialized reading report.
    reading_perspective: reading::Perspective,
    reading_unsupported: bool,
    kind: EngineKind,
    no_analyze: bool,
    commands: Vec<String>,
    next_id: u64,
    waiting: HashMap<u64, Purpose>,
    /// GTP 摘要: the name of each numbered command and when it was written, while it waits.
    sent: HashMap<u64, (String, Instant)>,
    framer: Framer,
    boot: Option<Bootstrap>,
    ready_fence: Option<u64>,
    /// The last command of the batch in flight; no new batch is sent until it is answered.
    fence: Option<u64>,
    board: Option<EngineBoard>,
    /// GTP id of the analysis stream the engine is producing (or about to).
    stream: Option<u64>,
    /// How many analysis searches the instance began for its seat's wish
    /// ([`Engines::search`]).
    searches: u64,
    /// What the stream was asked to report besides the candidates (KataGo).
    stream_options: StreamOptions,
    /// Analysis requests by GTP id, so late lines still reach the position they were for.
    requests: VecDeque<(u64, Request)>,
    /// One summary per Leela 0.11 pondering cycle, retained across stop/navigation: stderr
    /// has no command ids, so its tables must be consumed in engine order, not reassigned.
    summaries: VecDeque<(u64, Request, InfoLine)>,
    ponder_due: Option<Instant>,
    /// A position whose sync the engine refused; not retried until the wish changes.
    rejected: Option<TargetKey>,
    /// The position the sync commands in flight are for.
    syncing: Option<TargetKey>,
    synced: bool,
    output_tail: VecDeque<String>,
    /// When the start was asked for (the loading hint's elapsed time).
    started_at: SystemTime,
    /// While starting: the last line it printed on stderr, KataGo's log time stamp removed.
    startup_line: Option<String>,
    /// While starting it tunes for this GPU ([`StartupProgress::tuning`]).
    tuning: bool,
    /// The process ended with this exit code (none: a signal ended it).
    exited: Option<Option<i32>>,
    /// Rules the engine last reported (`kata-get-rules`).
    confirmed_rules: Option<KataRules>,
    /// Session rules sent to it and how that went.
    rules_request: Option<RulesRequest>,
    /// Session rules, and their session rules revision, whose asker stopped waiting before they
    /// were sent to it ([`Engines::give_up_rules`]): they failed for that revision, whatever it
    /// answers to other rules or reported before.
    rules_given_up: Option<(KataRules, u64)>,
    /// The rules it had reported when the asker of session rules stopped waiting while rules
    /// sent to it were unanswered ([`Engines::give_up_rules`]): it is set back to them should
    /// it take the others late, and `confirmed_rules` stays what it is until it has them again.
    rules_restore: Option<KataRules>,
    /// The rule command a Gomoku engine was last given ([`EngineCategory::rule_command`]).
    rule_command: Option<&'static str>,
    /// The basic rule a Gomoku engine reported (`kata-get-rules`).
    reported_rule: Option<GomokuRule>,
    /// Start-up KataGo rules and the 选点重点研究 probe, held back from an engine not identified
    /// yet while a Gomoku record was open: sent once it turns out to be a Go engine.
    deferred_rules: Option<KataRules>,
    deferred_probe: bool,
    raw_mode: RawNetMode,
    raw_revision: u64,
    raw_requested: Option<(TargetKey, u64)>,
    raw_request: Option<RawRequest>,
    raw_data: Option<(TargetKey, RawNetView)>,
    /// Giving the engine back after a lease failed: its state is unknown and it no longer
    /// follows the seat's wish until it is restarted.
    unrestored: Option<LeaseFailure>,
    /// Whether this process accepts `focus` (its own start-up probe decided it).
    focus: FocusCapability,
    /// The probe in flight: its GTP id and the arguments sent after `kata-analyze`.
    focus_probe: Option<(u64, String)>,
    /// Region and focus arguments of the analysis stream, its region arguments alone, and the
    /// focus points it asked for.
    stream_args: String,
    stream_region: String,
    stream_focus: Vec<Point>,
    /// Focus points the engine accepted (the header of the stream that asked for them arrived)
    /// and the request that asked for them; empty once that stream ended.
    installed_focus: Vec<Point>,
    installed_from: Option<u64>,
    /// PDA and WRN as the engine last confirmed them.
    kata_params: KataParams,
    /// The [`KataParam`] values a `kata-set-param(s)` in flight sets, by GTP id.
    param_writes: HashMap<u64, Vec<(KataParam, f64)>>,
    param_reads: HashMap<u64, KataParam>,
    /// The 激进度 side this process took: the last side write it accepted, this program's
    /// ([`pda_side_command`]) or a raw one (the GTP console); `Some(None)` while it holds none, before
    /// it accepted one (an engine that refuses the parameter never does) or after an accepted write
    /// naming no side (an empty value returns KataGo to favouring the side to move); `None` while
    /// it is not given one (a `KataGoPda` engine, an engine started for an engine match).
    pda_side: Option<Option<Stone>>,
    /// `kata-set-param(s) playoutDoublingAdvantagePla` in flight, by GTP id: the side it asks for,
    /// `None` for a value naming no side.
    pda_side_writes: HashMap<u64, Option<Stone>>,
    /// KataGoPda's dedicated settings and what its private answers last reported.
    custom_pda: CustomPdaSettings,
    pda: Option<f64>,
    pda_cap: Option<f64>,
    pda_mode: Option<CustomPdaMode>,
    /// Start-up `getpda` / `getdympdacap` answers still expected.
    pda_queries: u8,
    /// The start-up answers were followed by the 自动套用 commands.
    pda_autoloaded: bool,
    /// The Leela Zero / Sai `Visits` value this process was last given by its start-up options
    /// or the 引擎参数 window; `None` while it runs on its launch default.
    lz_visits: Option<String>,
    /// `numSearchThreads` this process confirmed to the 引擎参数 window, and whether that window
    /// changed it (Java `RuntimeSearchThreads`, bound to the process).
    threads_overridden: bool,
    threads_confirmed: Option<u32>,
    /// Those requests in flight, by GTP id.
    thread_requests: HashMap<u64, ThreadRequest>,
}

/// How far an engine that is still starting got ([`Engines::startup`]): engines report no
/// percentage, so this is what the loading hint can show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartupProgress<'a> {
    /// When the start was asked for.
    pub since: SystemTime,
    /// The last line it printed on stderr, KataGo's log time stamp removed.
    pub line: Option<&'a str>,
    /// It tunes for this GPU before it can answer: it said so, or it is a TensorRT KataGo that
    /// finds no tuning cache ([`super::gpu_tuning`]). A first run with a backend, model and GPU
    /// does, and that can take minutes.
    pub tuning: bool,
}

/// KataGo's stderr announcing that it tunes for the GPU before it can answer: OpenCL autotuning
/// (opencltuner.cpp, also printed when the log does not go to stderr) and a new TensorRT timing
/// or plan cache (trtbackend.cpp, on stderr only with `logToStderr = true`; otherwise the cache
/// check at launch tells).
const TUNING_MARKERS: [&str; 4] =
    ["Performing autotuning", "Beginning GPU tuning", "Creating new timing cache", "Creating new plan cache"];

/// The start this program refuses for a Benchmark thread policy without a recommendation.
pub const INVALID_RECOMMENDATION: &str = "EngineThreadPolicy.invalidRecommendation";

/// `line` without the time stamp KataGo's log puts before each line on stderr
/// (`2026-11-30 10:00:00+0800: Loaded model …`).
fn without_log_stamp(line: &str) -> &str {
    let b = line.as_bytes();
    let stamped = b.len() > 19
        && b[..19].iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    if !stamped {
        return line;
    }
    line[19..].find(": ").map_or(line, |at| &line[19 + at + 2..])
}

/// Why the foreground engine is down (引擎未成功加载): free text as it was written (the view
/// sanitizes it), program-owned causes by kind so the interface words them in its language.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum DownReason {
    /// It ended while starting; this was the last line it printed on stderr (KataGo's log time
    /// stamp removed).
    Output { text: String },
    /// The process ended (printing nothing while starting, or after it was ready): its exit
    /// code, none when a signal ended it.
    Exited { code: Option<i32> },
    /// This program refused to start it, for the reason the resource key names.
    Refused { key: String },
    /// A remote engine's connection failure or end.
    Remote { failure: RemoteFailure },
    /// A 智子 engine never became ready.
    Cloud { failure: super::cloud::CloudStartFailure },
    /// This program refused to start it for a reason with its own explanation (a packaged engine
    /// too new for this macOS).
    Diagnosis { diagnosis: StartupDiagnosis },
    /// Any other failure: a launch error from the system, an answer the start could not use.
    Message { text: String },
}

impl DownReason {
    /// Why `failure` ended the engine. A start this program refused with an explanation is down
    /// for that explanation. A process that exited while starting is explained by its last
    /// startup line, when it printed one; a start that failed otherwise (a refused `name`, a lost
    /// connection) by that failure, not by the benign line before it.
    fn of(failure: &EngineFailure, exited: Option<Option<i32>>, startup_line: Option<&str>) -> DownReason {
        if let Some(failure) = &failure.remote {
            return DownReason::Remote { failure: failure.clone() };
        }
        if let Some(failure) = &failure.cloud {
            return DownReason::Cloud { failure: failure.clone() };
        }
        if let Some(diagnosis) = &failure.diagnosis {
            return DownReason::Diagnosis { diagnosis: diagnosis.clone() };
        }
        match (exited, startup_line) {
            (Some(_), Some(line)) if failure.during_startup => DownReason::Output { text: line.to_string() },
            (Some(code), _) => DownReason::Exited { code },
            _ if failure.message == INVALID_RECOMMENDATION => DownReason::Refused { key: failure.message.clone() },
            _ => DownReason::Message { text: failure.message.clone() },
        }
    }
}

/// The foreground engine that failed, why, and which failure it was: every failure of the seat
/// has its own number, so one the user dismissed does not hide the next.
struct FailedSeat {
    profile: EngineProfile,
    reason: DownReason,
    number: u64,
    /// It failed before it was ready ([`EngineFailure::during_startup`]).
    during_startup: bool,
}

const OUTPUT_TAIL: usize = 40;
const REQUEST_MEMORY: usize = 16;
const CONSOLE_LIMIT: usize = 2000;
const PONDER_INTERVAL: Duration = Duration::from_millis(1000);
/// Commands that change the engine's board (`Leelaz.analysisStateMutation`, genmove forms); the
/// console does not pass them through because the record, not the engine, owns the position.
const BOARD_COMMANDS: [&str; 16] = [
    "play",
    "genmove",
    "lz-genmove",
    "kata-genmove",
    "genmove_analyze",
    "lz-genmove_analyze",
    "kata-genmove_analyze",
    "undo",
    "clear_board",
    "boardsize",
    "rectangular_boardsize",
    "loadsgf",
    "set_position",
    "fixed_handicap",
    "place_free_handicap",
    "set_free_handicap",
];

/// Start-up settings that come from the application, not the profile.
#[derive(Clone, Debug)]
pub struct Bootstrap {
    pub komi: f64,
    /// The open record's 棋类 and the session's 和棋归属: the start-up `komi` is the draw bias for
    /// a Gomoku record or a Gomoku / Caro engine.
    pub game_type: GameType,
    pub draw_bias: i8,
    /// Rules applied to KataGo at start-up (`auto-load-kata-rules`).
    pub rules: Option<KataRules>,
    /// PDA and WRN set on KataGo after start-up (`autoload-kata-engine-pda` / `-wrn`); the PDA
    /// is not sent to a `KataGoPda` engine (`Leelaz.setKataEnginePara`).
    pub pda: Option<f64>,
    pub wrn: Option<f64>,
    /// The 激进度 side every ordinary KataGo gets first ([`pda_side_command`]); `None` sends none.
    pub pda_side: Option<Stone>,
    /// Options set on Leela Zero / Sai after start-up (`setLeelaSaiEnginePara`: 修改 and
    /// 自动加载 both checked).
    pub leela_options: Vec<(LeelaOption, String)>,
    /// KataGoPda 激进参数PDA设置, applied after the start-up `getpda` / `getdympdacap` answers
    /// when 自动套用 is checked, and on a handicap game's first White move.
    pub custom_pda: CustomPdaSettings,
}

/// A start whose launch overlays depend on artifact content (measured or Apple tuning). Java
/// `MeasuredKataGoTuning.verifyFingerprint` requires a worker thread, so the caller runs
/// [`LaunchCheck::run`] off the workbench and hands the result to [`Engines::finish_launch`].
pub struct LaunchCheck {
    instance: InstanceId,
    command: String,
    policy: super::tuning::ThreadPolicy,
    roots: Vec<PathBuf>,
    spec: LaunchSpec,
    apple: Option<serde_json::Value>,
    measured: Option<(String, String, u64)>,
    /// Saved GTP command when checking a whole-game analysis worker instead of a live engine.
    whole_game: Option<String>,
}

/// The launch a [`LaunchCheck`] decided, for the instance it was made for.
pub struct CheckedLaunch {
    instance: InstanceId,
    spec: LaunchSpec,
}

impl LaunchCheck {
    /// Reads the engine, model and configuration and applies the overlays that still match.
    pub fn run(self) -> CheckedLaunch {
        let mut spec = self.spec;
        if let Some(hardware) = &self.apple {
            super::tuning::apply_apple_launch_policy(&self.command, &self.policy, &mut spec, hardware);
        }
        if let Some(hardware) = &self.measured {
            if let Some(saved) = &self.whole_game {
                super::tuning::apply_measured_whole_game(&self.command, saved, &self.policy, &self.roots,
                    &mut spec, hardware);
            } else {
                super::tuning::apply_measured_live(&self.command, &self.policy, &self.roots, &mut spec,
                    &hardware.0, &hardware.1, hardware.2);
            }
        }
        CheckedLaunch {
            instance: self.instance,
            spec,
        }
    }
}

/// The search threads a launch forces; `kata-set-param` repeats them once the engine is ready.
fn launch_threads(command: &str, spec: &LaunchSpec) -> u32 {
    if super::tuning::has_search_threads(command) {
        0
    } else {
        super::tuning::overrides(&spec.args)
            .get("numsearchthreads")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserCommandError {
    Empty,
    NoEngine,
    /// The command would change the engine's board behind the record's back.
    ChangesBoard,
}

/// Optional `kata-analyze` reports (`Leelaz.addKataTag`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StreamOptions {
    pv_visits: bool,
    ownership: bool,
    moves_ownership: bool,
}

/// Whether an engine accepts `kata-analyze … focus` (选点重点研究). Each process is probed during
/// its own start-up, whatever the analysis pause; the capability is never inferred from a version
/// or a download source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub enum FocusCapability {
    /// Not decided: still starting, or not a KataGo speaking `kata-analyze`.
    #[default]
    Unknown,
    Supported,
    /// The engine rejected the `focus` option (`unknown analyze option focus` or KataGo's
    /// argument error for exactly the probe's arguments).
    Unsupported,
    /// The probe was answered with another error: unknown until the engine starts again.
    Failed,
}

/// 强制计算区域 (`LizzieFrame.allowcoords` / `avoidcoords`): the foreground engine's analysis
/// only considers (`allow`) or never considers (`avoid`) these points for both colours, up to
/// `until_move` moves deep (Java sends at least 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchRegion {
    pub allow: bool,
    pub points: Vec<Point>,
    pub until_move: u32,
}

/// 选点重点研究: extra search directed into `points` (`focus … 0.5`), for one instance and one
/// position (document, node and its stamp). It is sent only to that instance, only while it
/// holds that position and only when the instance supports `focus`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchFocus {
    pub instance: InstanceId,
    pub doc: u64,
    pub node: NodeId,
    pub stamp: u64,
    pub points: Vec<Point>,
}

/// The region and focus arguments of one analysis request.
#[derive(Default)]
struct StreamArgs {
    region: String,
    focus: String,
    focus_points: Vec<Point>,
}

impl StreamArgs {
    fn text(&self) -> String {
        format!("{}{}", self.region, self.focus)
    }
}

pub struct Engines {
    launcher: Box<dyn Launcher>,
    roots: Vec<PathBuf>,
    library_dirs: Vec<PathBuf>,
    /// The system processes start on and the catalog of what packaged engines need of it.
    host: Option<(HostSystem, Catalog)>,
    /// Where the passwords of iKataGo commands are kept ([`super::ikatago`]).
    ikatago_passwords: Option<Arc<dyn super::ikatago::PasswordPort>>,
    measured_hardware: Option<(String, String, u64)>,
    apple_hardware: Option<serde_json::Value>,
    instances: Vec<Instance>,
    checks: Vec<LaunchCheck>,
    model_lookups: Vec<ModelLookup>,
    next_instance: InstanceId,
    foreground: Option<InstanceId>,
    import_epoch: u64,
    /// The entry of the engine that took the foreground seat last, kept after it ended.
    last_foreground_profile: Option<String>,
    /// The foreground engine that failed, while nothing took its seat since (Java's primary
    /// engine `isDownWithError && !isStarted()`).
    failed_foreground: Option<FailedSeat>,
    /// Failures of the foreground seat so far: the number of the latest ([`FailedSeat::number`]).
    seat_failures: u64,
    wish: Option<(Target, bool)>,
    /// Without a wish: what the idle foreground engine takes the rules of ([`Self::want_rules`]).
    idle_rules: Option<Target>,
    /// 双引擎模式's secondary engine (Java `Lizzie.leelaz2`): never the foreground engine. It
    /// holds the position of its own wish; results name their instance, so they are never taken
    /// for the foreground engine's.
    secondary: Option<InstanceId>,
    secondary_wish: Option<(Target, bool)>,
    interval_centisec: u32,
    interval_centisec_ssh: u32,
    /// What KataGo analysis also reports: `show-pv-visits` (each variation move's visits) and
    /// Kata形势 (`ownership`, with 按选点显示评估 `movesOwnership`).
    options: StreamOptions,
    console: VecDeque<ConsoleLine>,
    console_seq: u64,
    /// `ui.always-gtp`: the console records while it is hidden.
    always_gtp: bool,
    /// The GTP console is shown (`gtpConsole.isVisible()`).
    console_visible: bool,
    /// 诊断与日志: the 引擎 and GTP 摘要 records and the 引擎/GTP full log.
    diagnostics: Diagnostics,
    lease: Option<Lease>,
    next_lease: u64,
    workers: Vec<Worker>,
    /// Events produced outside engine output, handed out with the next events.
    pending: Vec<RuntimeEvent>,
    /// The foreground engine's 强制计算区域 and 选点重点研究.
    region: Option<SearchRegion>,
    focus: Option<SearchFocus>,
    /// The play mode holding the foreground engine.
    games: Vec<game::GameSeat>,
    human_sl: bool,
    human_sl_restore: Option<u64>,
    /// ReadBoard GMA is armed or busy (Java `isReadBoardGmaEngineBusy`): the foreground engine is
    /// not lent and no other mode reserves it; GMA's own hands reserve it through
    /// [`reserve_readboard_gma`](Self::reserve_readboard_gma).
    readboard_gma: bool,
    /// Web 试下 drives the foreground engine (`isWebTrialEngineBusy`).
    application_exclusive: bool,
}

impl Instance {
    fn display_name(&self) -> String {
        if self.profile.name.is_empty() {
            self.gtp_name.clone()
        } else {
            self.profile.name.clone()
        }
    }

    fn has(&self, command: &str) -> bool {
        self.commands.iter().any(|c| c == command)
    }

    /// Its entry's 引擎类别; Go while the entry has none.
    fn category(&self) -> EngineCategory {
        self.profile.category.map_or(EngineCategory::Go, |c| c.category)
    }

    /// Leela Zero and Sai take `lz-setoption` (the Leela 引擎参数 window, `SetLeelaEngines`).
    /// Pachi, which Java counts as Leela for analysis, is not one of them.
    fn takes_lz_options(&self) -> bool {
        matches!(self.kind, EngineKind::LeelaZero | EngineKind::Sai) && !self.gtp_name.to_lowercase().starts_with("pachi")
    }

    /// Reads a `pda:` / `PDACap:` line, as a `getpda` / `getdympdacap` answer body or an
    /// unsolicited line of a private setter (`Leelaz` parses both while `isCheckingPda`).
    /// Returns whether a value changed.
    fn note_pda_text(&mut self, text: &str) -> bool {
        match parse_pda_label(text) {
            Some(PdaLabel::Pda(value)) => std::mem::replace(&mut self.pda, Some(value)) != Some(value),
            Some(PdaLabel::Cap(value)) => std::mem::replace(&mut self.pda_cap, Some(value)) != Some(value),
            None => false,
        }
    }

    fn dialect(&self) -> Option<Dialect> {
        if self.no_analyze {
            return None;
        }
        match self.kind {
            EngineKind::Sayuri => Some(Dialect::Sayuri),
            EngineKind::Sai => Some(Dialect::Sai),
            EngineKind::Leela011 => Some(Dialect::Leela011),
            _ if self.has("kata-analyze") => Some(Dialect::Kata),
            _ if self.has("lz-analyze") => Some(Dialect::Leela),
            _ => None,
        }
    }

    /// `supportMovesOwnership`: KataGo after 1.10 (`Leelaz.java:6298-6304`).
    fn supports_moves_ownership(&self) -> bool {
        let v: Vec<u32> = self
            .version
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .take(2)
            .filter_map(|s| s.parse().ok())
            .collect();
        self.kind == EngineKind::KataGo && self.category().is_go() && v.len() == 2 && (v[0] > 1 || v[1] > 10)
    }

    /// `supportRootInfo`: KataGo 1.16.4 and later report `rootInfo`. KataGomo refuses the
    /// argument whatever version it reports.
    fn supports_root_info(&self) -> bool {
        let v: Vec<u32> = self
            .version
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .take(3)
            .filter_map(|s| s.parse().ok())
            .collect();
        let (major, minor, patch) = (
            v.first().copied().unwrap_or(0),
            v.get(1).copied().unwrap_or(0),
            v.get(2).copied().unwrap_or(0),
        );
        self.kind == EngineKind::KataGo
            && self.category().is_go()
            && (major > 1 || (major == 1 && (minor > 16 || (minor == 16 && patch >= 4))))
    }

    fn request(&self, n: u64) -> Option<Request> {
        self.requests.iter().find(|(id, _)| *id == n).map(|(_, r)| *r)
    }

    fn failure(&self, message: String) -> EngineFailure {
        EngineFailure {
            instance: self.id,
            profile_id: self.profile.id.clone(),
            engine_name: self.display_name(),
            command: self.profile.command.clone(),
            during_startup: self.phase == Phase::Starting,
            message,
            output: self.output_tail.iter().cloned().collect(),
            remote: None,
            cloud: None,
            diagnosis: None,
            // Filled in by `Engines::fail`, which knows the seats.
            foreground: false,
            secondary: false,
            held: false,
            reserved: false,
            cloud_recovery: false,
        }
    }
}

impl Engines {
    /// `roots`: directories relative engine paths are looked up in (Java's candidate roots).
    pub fn new(launcher: Box<dyn Launcher>, roots: Vec<PathBuf>) -> Engines {
        Engines {
            launcher,
            roots,
            library_dirs: Vec::new(),
            host: None,
            ikatago_passwords: None,
            measured_hardware: None,
            apple_hardware: None,
            instances: Vec::new(),
            checks: Vec::new(),
            model_lookups: Vec::new(),
            next_instance: 1,
            foreground: None,
            import_epoch: 0,
            last_foreground_profile: None,
            failed_foreground: None,
            seat_failures: 0,
            wish: None,
            idle_rules: None,
            secondary: None,
            secondary_wish: None,
            interval_centisec: 10,
            interval_centisec_ssh: 10,
            options: StreamOptions::default(),
            console: VecDeque::new(),
            console_seq: 0,
            always_gtp: true,
            console_visible: false,
            diagnostics: Diagnostics::default(),
            lease: None,
            next_lease: 1,
            workers: Vec::new(),
            pending: Vec::new(),
            region: None,
            focus: None,
            games: Vec::new(),
            human_sl: false,
            human_sl_restore: None,
            readboard_gma: false,
            application_exclusive: false,
        }
    }

    fn get(&self, id: InstanceId) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id)
    }

    fn get_mut(&mut self, id: InstanceId) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|i| i.id == id)
    }

    // -------------------------------------------------------------------- queries

    pub fn foreground(&self) -> Option<InstanceId> {
        self.foreground
    }

    /// `None` is unidentified, empty is verified direct local, otherwise a sanitized remote label.
    pub(crate) fn import_route(&self, id: InstanceId) -> Option<String> {
        let inst = self.get(id)?;
        let io = inst.io.as_ref()?;
        match &inst.import_source {
            import_source::ImportSource::Direct => io.verified_import_local().then(String::new),
            import_source::ImportSource::Zhizi => io.connected_import_route(),
            import_source::ImportSource::Remote(route) => Some(route.clone()),
            import_source::ImportSource::Unknown => None,
        }
    }

    pub(crate) fn import_epoch(&self) -> u64 { self.import_epoch }

    fn replace_foreground(&mut self, id: Option<InstanceId>) {
        if self.foreground != id {
            self.foreground = id;
            self.import_epoch += 1;
        }
    }

    /// The entry of the engine that took the foreground seat last, also once it ended.
    pub fn last_foreground_profile(&self) -> Option<&str> {
        self.last_foreground_profile.as_deref()
    }

    /// The profile of the foreground engine that failed, while no engine took its seat since.
    pub fn foreground_failure(&self) -> Option<&EngineProfile> {
        self.failed_foreground.as_ref().map(|f| &f.profile)
    }

    /// Why that engine failed, the failure's number (each failure of the seat has a new one) and
    /// whether it failed before it was ready.
    pub fn foreground_failure_reason(&self) -> Option<(&DownReason, u64, bool)> {
        self.failed_foreground.as_ref().map(|f| (&f.reason, f.number, f.during_startup))
    }

    /// The engine chosen as the foreground engine could not even be launched (`failure`): like
    /// one that failed in its seat, it is the failed primary until an engine takes the seat.
    pub fn foreground_launch_failed(&mut self, profile: &EngineProfile, failure: &EngineFailure) {
        self.seat_failed(profile.clone(), DownReason::of(failure, None, None), failure.during_startup);
    }

    fn seat_failed(&mut self, profile: EngineProfile, reason: DownReason, during_startup: bool) {
        self.seat_failures += 1;
        self.failed_foreground = Some(FailedSeat { profile, reason, number: self.seat_failures, during_startup });
    }

    /// How far `id` got while it is still starting; `None` once it is ready.
    pub fn startup(&self, id: InstanceId) -> Option<StartupProgress<'_>> {
        self.get(id).filter(|i| i.phase == Phase::Starting).map(|i| StartupProgress {
            since: i.started_at,
            line: i.startup_line.as_deref(),
            tuning: i.tuning,
        })
    }

    pub fn fox_pda_unavailable(&self, id: InstanceId) -> &'static str {
        let Some(inst) = self.get(id) else { return "Fox.pdaUnknown"; };
        let name = inst.gtp_name.to_ascii_lowercase();
        if name.contains("dym") || name.contains("katagopda") { "Fox.pdaDynamic" }
        else if name.contains("custom") { "Fox.pdaUnknown" }
        else { inst.fox_pda_compatibility }
    }

    pub fn secondary(&self) -> Option<InstanceId> {
        self.secondary
    }

    /// The foreground or the secondary engine: an instance the runtime drives to a wished
    /// position.
    fn seated(&self, id: InstanceId) -> bool {
        self.foreground == Some(id) || self.secondary == Some(id)
    }

    /// What the seat of `id` should do; nothing for an unseated (kept or preloaded) instance.
    fn wish_of(&self, id: InstanceId) -> Option<&(Target, bool)> {
        if self.foreground == Some(id) {
            self.wish.as_ref()
        } else if self.secondary == Some(id) {
            self.secondary_wish.as_ref()
        } else {
            None
        }
    }

    pub fn instance_of(&self, profile_id: &str) -> Option<InstanceId> {
        self.instances.iter().find(|i| i.profile.id == profile_id && !self.retiring(i.id)).map(|i| i.id)
    }

    pub fn profile_of(&self, id: InstanceId) -> Option<&EngineProfile> {
        self.get(id).map(|i| &i.profile)
    }

    /// Every running instance: profile id and phase.
    pub fn running(&self) -> Vec<(InstanceId, String, Phase)> {
        self.instances
            .iter()
            .filter(|i| !self.retiring(i.id))
            .map(|i| (i.id, i.profile.id.clone(), i.phase))
            .collect()
    }

    /// Every running instance: its profile and phase, borrowed.
    pub fn running_profiles(&self) -> impl Iterator<Item = (InstanceId, &EngineProfile, Phase)> {
        self.instances.iter().filter(|i| !self.retiring(i.id)).map(|i| (i.id, &i.profile, i.phase))
    }

    pub fn phase(&self, id: InstanceId) -> Option<Phase> {
        self.get(id).map(|i| i.phase)
    }

    /// The 五子棋规则 a Gomoku or Caro engine plays now: Caro for a Caro engine; for a Gomoku
    /// engine the basic rule it was last given, else the one it reported. `None` for a Go engine
    /// or a Gomoku engine that told none.
    pub fn gomoku_rule(&self, id: InstanceId) -> Option<GomokuRule> {
        let inst = self.get(id)?;
        match inst.category() {
            EngineCategory::Go => None,
            EngineCategory::Caro => Some(GomokuRule::Caro),
            EngineCategory::Gomoku => inst.rule_command.and_then(super::dialect::basic_rule).or(inst.reported_rule),
        }
    }

    /// GTP `name` and `version` answers and the kind decided from them.
    pub fn identity(&self, id: InstanceId) -> Option<(String, String, EngineKind)> {
        self.get(id).map(|i| (i.gtp_name.clone(), i.version.clone(), i.kind))
    }

    pub fn display_name(&self, id: InstanceId) -> Option<String> {
        self.get(id).map(Instance::display_name)
    }

    /// Foreground switch complete: identified, start-up answered and the board synced to the
    /// wished position at least once.
    pub fn foreground_complete(&self) -> bool {
        self.foreground.is_some_and(|id| self.complete(id))
    }

    /// Identified, start-up answered and synced to its wished position at least once.
    pub fn complete(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.phase == Phase::Ready && i.synced)
    }

    /// Whether the foreground engine is analysing this node (Java `isPondering`).
    pub fn analysing(&self, doc: u64, node: NodeId) -> bool {
        self.foreground.is_some_and(|id| self.analysing_by(id, doc, node))
    }

    pub(crate) fn foreground_rejected(&self, doc: u64, node: NodeId) -> bool {
        let Some((target, _)) = &self.wish else { return false };
        target.doc == doc && target.node == node
            && self.foreground.and_then(|id| self.get(id)).is_some_and(|i| i.rejected == Some(target.key()))
    }

    /// When the foreground engine's current search of this node began: its results' `elapsed`
    /// counts from it. `None` while it does not search this node.
    pub fn search_started(&self, doc: u64, node: NodeId) -> Option<Instant> {
        let i = self.get(self.foreground?)?;
        let request = i.stream.and_then(|n| i.request(n))?;
        (request.key.doc == doc && request.key.node == node).then_some(request.started)
    }

    /// Whether the foreground engine is told to analyse this node (the latest
    /// [`want`](Self::want)), whether or not the engine has answered yet.
    pub fn wants_analysis(&self, doc: u64, node: NodeId) -> bool {
        self.wish
            .as_ref()
            .is_some_and(|(target, analyse)| *analyse && target.doc == doc && target.node == node)
    }

    /// Whether instance `id` is analysing this node: its stream is this node's, or its seat wishes
    /// to analyse this node and the batch it sent before is still unanswered (stepping through the
    /// moves quickly), so the next batch starts the stream here.
    pub fn analysing_by(&self, id: InstanceId, doc: u64, node: NodeId) -> bool {
        let Some(i) = self.get(id) else { return false };
        let here = |key: TargetKey| key.doc == doc && key.node == node;
        i.stream.and_then(|n| i.request(n)).is_some_and(|r| here(r.key))
            || self.wish_of(id).is_some_and(|(target, analyse)| {
                let key = target.key();
                *analyse
                    && here(key)
                    && i.fence.is_some()
                    && i.phase == Phase::Ready
                    && i.dialect().is_some()
                    && i.unrestored.is_none()
                    && i.rejected != Some(key)
                    && i.raw_mode == RawNetMode::Off
                    && !self.leased(id)
                    && !self.in_game(id)
            })
    }

    /// Whether the identified engine supports local analysis.
    pub fn can_analyse(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.dialect().is_some())
    }

    pub fn is_katago(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.kind == EngineKind::KataGo)
    }

    /// KataGo or Sai, the engines whose results carry a score (Java `isKatago || isSai`).
    pub fn reports_score(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| matches!(i.kind, EngineKind::KataGo | EngineKind::Sai))
    }

    /// The 自建算力 engine (Java `RemoteComputeConfig.isCustomWebSocketEngineCommand`): its
    /// WebSocket analysis service has no background pondering.
    pub fn is_custom_websocket(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| {
            i.profile.cloud.as_ref().is_some_and(|c| c.provider == super::cloud::CloudProvider::Custom)
        })
    }

    /// Leela Zero or Sai, which take `lz-setoption`.
    pub fn takes_lz_options(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(Instance::takes_lz_options)
    }

    /// The `Visits` value Leela Zero / Sai `id` was last given by its start-up options or the
    /// 引擎参数 window, as sent; `None` while it runs on its launch default.
    pub fn leela_visits(&self, id: InstanceId) -> Option<&str> {
        self.get(id).and_then(|i| i.lz_visits.as_deref())
    }

    pub fn supports(&self, id: InstanceId, command: &str) -> bool {
        self.get(id).is_some_and(|i| i.has(command))
    }

    /// What instance `id`'s start-up probe found about `focus`.
    pub fn focus_capability(&self, id: InstanceId) -> FocusCapability {
        self.get(id).map_or(FocusCapability::Unknown, |i| i.focus)
    }

    /// The focus points instance `id`'s current analysis stream was accepted with.
    pub fn installed_focus(&self, id: InstanceId) -> &[Point] {
        self.get(id).map_or(&[], |i| &i.installed_focus)
    }

    /// `list_commands` of the engine (GtpConsolePane 常用命令).
    pub fn known_commands(&self, id: InstanceId) -> Vec<String> {
        self.get(id).map(|i| i.commands.clone()).unwrap_or_default()
    }

    pub fn console_seq(&self) -> u64 {
        self.console_seq
    }

    pub fn console_since(&self, seq: u64) -> Vec<ConsoleLine> {
        self.console.iter().filter(|l| l.seq > seq).cloned().collect()
    }

    // -------------------------------------------------------------------- settings
    /// Java `KataGoRuntimeHelper`: Windows NVIDIA DLL lookup for subsequent starts.
    pub fn set_library_dirs(&mut self, dirs: Vec<PathBuf>) {
        self.library_dirs = dirs;
    }
    /// The system engine processes start on, and the resource catalog that records what the
    /// packaged engines need of it: every later start of a packaged engine is checked against it.
    pub fn set_host_system(&mut self, host: HostSystem, catalog: Catalog) {
        self.host = Some((host, catalog));
    }
    /// Where the passwords of iKataGo commands come from when one starts; without it an iKataGo
    /// command with the saved-password placeholder is refused.
    pub fn set_ikatago_passwords(&mut self, passwords: Arc<dyn super::ikatago::PasswordPort>) {
        self.ikatago_passwords = Some(passwords);
    }
    /// Where iKataGo passwords are kept, once set.
    pub fn ikatago_passwords(&self) -> Option<&dyn super::ikatago::PasswordPort> {
        self.ikatago_passwords.as_deref()
    }

    /// The explanation that refuses to start `spec` before its process exists, if any: Java
    /// `MacOsEngineCompatibility` / `ensureBundledRuntimeReady` for a packaged engine on this
    /// system, and an iKataGo command whose saved password is missing. Engine processes this
    /// runtime does not start itself (benchmarks, the GTP configuration) ask before they start.
    pub fn launch_refusal(&self, spec: &LaunchSpec) -> Option<StartupDiagnosis> {
        self.packaged_refusal(spec)
            .or_else(|| super::ikatago::launch_spec(spec, self.ikatago_passwords.as_deref()).err())
    }

    fn packaged_refusal(&self, spec: &LaunchSpec) -> Option<StartupDiagnosis> {
        if spec.remote.is_some() || spec.cloud.is_some() {
            return None;
        }
        let (host, catalog) = self.host.as_ref()?;
        host.refuse_engine(catalog, std::path::Path::new(&spec.program))
    }

    /// Every engine process of this runtime starts here, after the checks of
    /// [`Self::launch_refusal`] (Java `configureBundledProcessBuilder`): a refused engine's
    /// process never exists. An iKataGo client gets its saved password in its arguments here
    /// only; `spec`, kept for messages and logs, keeps the placeholder.
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> Result<Box<dyn EngineIo>, LaunchError> {
        if let Some(refusal) = self.packaged_refusal(spec) {
            return Err(LaunchError::refused(refusal));
        }
        let spec = super::ikatago::launch_spec(spec, self.ikatago_passwords.as_deref()).map_err(LaunchError::refused)?;
        self.launcher.launch(id, &spec).map_err(|e| LaunchError::failed(e.to_string()))
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
    pub fn library_dirs(&self) -> &[PathBuf] {
        &self.library_dirs
    }
    /// Session GPU identity captured off-lock by the shell (resources detection can refresh it).
    pub fn set_measured_hardware(&mut self, hardware: Option<(String, String, u64)>) -> bool {
        if self.measured_hardware == hardware {
            return false;
        }
        self.measured_hardware = hardware;
        true
    }
    pub fn set_apple_hardware(&mut self, hardware: Option<serde_json::Value>) -> bool {
        if self.apple_hardware == hardware {
            return false;
        }
        self.apple_hardware = hardware;
        true
    }
    pub fn apple_hardware(&self) -> Option<&serde_json::Value> {
        self.apple_hardware.as_ref()
    }

    /// Update the running policy; launch-only changes require the caller to reload.
    pub fn apply_thread_policy(&mut self, profile: &EngineProfile) {
        let Some(id) = self.instance_of(&profile.id) else {
            return;
        };
        let threads = profile
            .thread_policy
            .as_ref()
            .map_or(0, |p| p.threads_for_launch(&profile.command));
        if let Some(inst) = self.get_mut(id) {
            inst.profile.thread_policy = profile.thread_policy.clone();
            inst.launch_threads = threads;
        }
        if threads > 0 && self.is_katago(id) {
            self.send(
                id,
                &format!("kata-set-param numSearchThreads {threads}"),
                Purpose::Setup,
            );
            self.fence_last(id);
        }
    }
    pub fn apply_gtp_configuration(&mut self, profile: &EngineProfile) {
        let Some(id) = self.instance_of(&profile.id) else {
            return;
        };
        if let Some(configuration) = &profile.gtp_configuration {
            if configuration.protocol == "zengtp-config" {
                if let Ok(json) = serde_json::to_string(&configuration.profile) {
                    self.send(id, &format!("zengtp_config_set {json}"), Purpose::Setup);
                    self.fence_last(id);
                }
            }
        }
        if let Some(inst) = self.get_mut(id) {
            inst.profile.gtp_configuration = profile.gtp_configuration.clone();
        }
    }

    /// The analysis update intervals of local engines and of engines that run over SSH (a
    /// remote engine or an `ssh` / `plink` command); 0 means 10 (`ConfigDialog2`).
    pub fn set_interval(&mut self, centisec: u32, ssh: u32) {
        self.interval_centisec = if centisec == 0 { 10 } else { centisec };
        self.interval_centisec_ssh = if ssh == 0 { 10 } else { ssh };
    }

    /// `Leelaz.getInterval`: `isSSH || useJavaSSH` use the SSH interval.
    fn interval_of(&self, inst: &Instance) -> u32 {
        if inst.profile.is_remote_managed() {
            self.interval_centisec_ssh
        } else {
            self.interval_centisec
        }
    }

    /// `show-pv-visits` (`Leelaz` adds ` pvVisits true` to `kata-analyze`); a KataGo stream asked
    /// with the other choice is requested again.
    pub fn set_pv_visits(&mut self, on: bool) {
        if self.options.pv_visits != on {
            self.options.pv_visits = on;
            self.pump();
        }
    }

    /// Kata形势 (`ownership true`) and 按选点显示评估 (`movesOwnership true`, KataGo after 1.10)
    /// (`Leelaz.java:20068-20074`); a KataGo stream asked otherwise is requested again
    /// (`Leelaz.ponder`).
    pub fn set_ownership(&mut self, ownership: bool, moves_ownership: bool) {
        let moves_ownership = ownership && moves_ownership;
        if (self.options.ownership, self.options.moves_ownership) != (ownership, moves_ownership) {
            self.options.ownership = ownership;
            self.options.moves_ownership = moves_ownership;
            self.pump();
        }
    }

    /// 强制计算区域 and 选点重点研究 of the foreground engine, taking effect with the next
    /// [`want`](Self::want): a request whose arguments differ is sent again. When only the focus
    /// changes, the same analysis request is re-sent with other `focus` points, which KataGo
    /// continues with the same search tree (no restart, no `clear_board`).
    pub fn set_search(&mut self, region: Option<SearchRegion>, focus: Option<SearchFocus>) {
        self.region = region;
        self.focus = focus;
    }

    /// The region and focus arguments for a request of instance `id` at `target`: only the
    /// foreground engine has them, a region only for engines whose analysis command takes
    /// `allow` / `avoid`, the focus only for its own instance, position and a supporting engine.
    fn search_args(&self, id: InstanceId, target: &Target, inst: &Instance) -> StreamArgs {
        let mut args = StreamArgs::default();
        if self.foreground != Some(id) {
            return args;
        }
        let size = target.record.size;
        let names = |points: &[Point]| {
            let mut names: Vec<String> = points
                .iter()
                .filter(|p| p.x < size.width && p.y < size.height)
                .map(|&p| gtp::vertex(size, p))
                .collect();
            names.dedup();
            names
        };
        if let Some(region) = &self.region {
            let list = names(&region.points);
            if !list.is_empty() && !matches!(inst.dialect(), None | Some(Dialect::Leela011)) {
                let kind = if region.allow { "allow" } else { "avoid" };
                let (list, until) = (list.join(","), region.until_move.max(1));
                args.region = format!(" {kind} b {list} {until} {kind} w {list} {until}");
            }
        }
        if let Some(focus) = self.focus.as_ref().filter(|f| {
            f.instance == id
                && inst.focus == FocusCapability::Supported
                && inst.dialect() == Some(Dialect::Kata)
                && f.doc == target.doc
                && f.node == target.node
                && target.record.node(target.node).stamp == f.stamp
        }) {
            let mut list = names(&focus.points);
            list.sort();
            list.dedup();
            if !list.is_empty() {
                args.focus = format!(" focus {} 0.5", list.join(","));
                args.focus_points = focus.points.clone();
            }
        }
        args
    }

    /// The stream options for `inst`: what it can report of what is wanted. A Gomoku or Caro
    /// engine is never asked for ownership.
    fn options_for(&self, inst: &Instance) -> StreamOptions {
        if !inst.category().is_go() {
            return StreamOptions { ownership: false, moves_ownership: false, ..self.options };
        }
        StreamOptions { moves_ownership: self.options.moves_ownership && inst.supports_moves_ownership(), ..self.options }
    }

    /// Where the engines' diagnostic records and full log go.
    pub fn set_diagnostics(&mut self, diagnostics: Diagnostics) {
        self.diagnostics = diagnostics;
    }

    /// 完整日志 (engine GTP scope): every line to and from engines.
    fn trace(&self, engine: &str, dir: &str, text: &str) {
        self.diagnostics.trace(TraceScope::EngineGtp, || format!("[{engine}] {dir} {text}"));
    }

    /// Java `EngineObservation.recordRecentStderr` when an engine ends: its last output lines.
    fn record_recent_output(&self, engine: &str, tail: &VecDeque<String>) {
        if tail.is_empty() {
            return;
        }
        self.diagnostics.debug(DiagnosticModule::Engine, || {
            let facts: Vec<&str> = tail.iter().map(String::as_str).collect();
            format!("engine event=stderr engine={engine} facts={}", facts.join(" / "))
        });
    }

    /// Java `EngineObservation.recordCommandOutcome` (GTP 摘要) for a numbered answer.
    fn record_answer(&mut self, id: InstanceId, n: u64, ok: bool) {
        let Some(inst) = self.get_mut(id) else { return };
        let Some((command, sent)) = inst.sent.remove(&n) else { return };
        let name = inst.display_name();
        let latency = sent.elapsed().as_millis();
        let outcome = if ok { "ok" } else { "error" };
        self.diagnostics.debug(DiagnosticModule::GtpSummary, || {
            format!("gtp command={command} outcome={outcome} latencyMs={latency} engine={name}")
        });
    }

    /// `ui.always-gtp` (控制台隐藏时仍记录 GTP).
    pub fn set_always_gtp(&mut self, always: bool) {
        self.always_gtp = always;
    }

    /// Whether the GTP console is shown.
    pub fn set_console_visible(&mut self, visible: bool) {
        self.console_visible = visible;
    }

    /// A GTP engine's command or output line: with `always-gtp` off a hidden console records
    /// only an engine that is still starting (`Leelaz.isLoaded` false).
    fn console_record(&mut self, engine: String, phase: Phase, kind: ConsoleKind, text: String) {
        if self.always_gtp || self.console_visible || phase != Phase::Ready {
            self.console_push(engine, kind, text);
        }
    }

    fn console_push(&mut self, engine: String, kind: ConsoleKind, text: String) {
        self.console_seq += 1;
        self.console.push_back(ConsoleLine {
            seq: self.console_seq,
            engine,
            kind,
            text,
        });
        while self.console.len() > CONSOLE_LIMIT {
            self.console.pop_front();
        }
    }

    // -------------------------------------------------------------------- lifecycle

    /// Starts an engine for `profile` and sends the identification commands. A launch failure
    /// is returned and nothing is kept.
    pub fn start(&mut self, profile: &EngineProfile, boot: Bootstrap) -> Result<InstanceId, Box<EngineFailure>> {
        self.start_after(profile, boot, Duration::ZERO)
    }

    /// [`Self::start`] for a cloud engine whose transport connects only after `wait`
    /// ([`LaunchSpec::cloud_wait`]); the engine is starting meanwhile.
    pub fn start_after(
        &mut self,
        profile: &EngineProfile,
        boot: Bootstrap,
        wait: Duration,
    ) -> Result<InstanceId, Box<EngineFailure>> {
        let id = self.next_instance;
        self.next_instance += 1;
        let fail = |message: String| EngineFailure {
            instance: id,
            profile_id: profile.id.clone(),
            engine_name: profile.name.clone(),
            command: profile.command.clone(),
            during_startup: true,
            message,
            output: Vec::new(),
            remote: None,
            cloud: None,
            diagnosis: None,
            foreground: false,
            secondary: false,
            held: false,
            reserved: false,
            cloud_recovery: false,
        };
        // A remote engine's command runs on its host as written: no local paths, thread policy
        // or launch overlays apply (Java `EngineThreadPolicy.isRemoteManaged`). A cloud engine
        // starts as an engine of the entry's 引擎类别.
        let (spec, check) = if let Some(cloud) = &profile.cloud {
            (LaunchSpec { cloud: Some(cloud.for_category(profile.engine_category())), cloud_wait: wait, ..LaunchSpec::default() }, None)
        } else if let Some(ssh) = &profile.ssh {
            if profile.command.trim().is_empty() {
                return Err(Box::new(fail("empty command".into())));
            }
            (gtp::LaunchSpec::remote(&profile.command, ssh), None)
        } else {
            let mut spec =
                gtp::prepare_launch(&profile.command, &self.roots).ok_or_else(|| fail("empty command".into()))?;
            // `EngineThreadPolicy.invalidRecommendation`: a Benchmark source without a recommendation.
            if profile
                .thread_policy
                .as_ref()
                .is_some_and(|p| p.source == super::tuning::ThreadSource::BENCHMARK && p.threads == 0)
                && super::tuning::is_local_katago(&profile.command)
                && !super::tuning::has_search_threads(&profile.command)
            {
                return Err(Box::new(fail(INVALID_RECOMMENDATION.into())));
            }
            spec.library_dirs = self.library_dirs.clone();
            super::tuning::apply_launch_policy(&profile.command, profile.thread_policy.as_ref(), &mut spec);
            // Overlays that need artifact fingerprints wait for an off-workbench check; commands
            // queue until the process exists.
            let check = profile.thread_policy.as_ref().and_then(|policy| {
                let apple = self.apple_hardware.clone().filter(|_| policy.tuning_profiles.is_some());
                let measured = self
                    .measured_hardware
                    .clone()
                    .filter(|_| policy.measured_scenes.as_ref().is_some_and(|s| s.get("live").is_some()));
                (apple.is_some() || measured.is_some()).then(|| LaunchCheck {
                    instance: id,
                    command: profile.command.clone(),
                    policy: policy.clone(),
                    roots: self.roots.clone(),
                    spec: spec.clone(),
                    apple,
                    measured,
                    whole_game: None,
                })
            });
            (spec, check)
        };
        let speed = speed_model::identify(id, profile, &spec);
        let tuning = profile.cloud.is_none() && profile.ssh.is_none() && super::gpu_tuning::tensorrt_without_cache(profile, &spec);
        // Java FoxPdaCompatibility: only a physical local launch is inspected (Leelaz.java:1333, 1529).
        let fox_pda_compatibility = if profile.cloud.is_none() && profile.ssh.is_none() && check.is_none() {
            fox::inspect(&spec)
        } else {
            "Fox.pdaUnknown"
        };
        let (io, queued) = match check {
            Some(check) => {
                self.checks.push(check);
                (None, Some(Vec::new()))
            }
            None => (
                Some(self.launch(id, &spec).map_err(|e| {
                    let mut failure = fail(e.message);
                    failure.diagnosis = e.diagnosis;
                    failure
                })?),
                None,
            ),
        };
        self.instances.push(Instance {
            id,
            profile: profile.clone(),
            launch_threads: launch_threads(&profile.command, &spec),
            dynamic_pda: spec.katago_setting(DYNAMIC_PDA_SETTING).is_some(),
            fox_pda_compatibility,
            b11: matches!(speed, speed_model::SpeedModel::Known(true)),
            io,
            queued,
            import_source: import_source::ImportSource::from_launch(&spec),
            phase: Phase::Starting,
            gtp_name: String::new(),
            version: String::new(),
            reading_perspective: reading::Perspective::from_launch(&spec),
            reading_unsupported: false,
            kind: EngineKind::Other,
            no_analyze: false,
            commands: Vec::new(),
            next_id: 1,
            waiting: HashMap::new(),
            framer: Framer::default(),
            boot: Some(boot),
            ready_fence: None,
            fence: None,
            board: None,
            stream: None,
            requests: VecDeque::new(),
            summaries: VecDeque::new(),
            ponder_due: None,
            rejected: None,
            syncing: None,
            synced: false,
            output_tail: VecDeque::new(),
            started_at: SystemTime::now(),
            startup_line: None,
            tuning,
            exited: None,
            sent: HashMap::new(),
            confirmed_rules: None,
            rules_request: None,
            rules_given_up: None,
            rules_restore: None,
            rule_command: None,
            reported_rule: None,
            deferred_rules: None,
            deferred_probe: false,
            raw_mode: RawNetMode::Off,
            raw_revision: 0,
            raw_requested: None,
            raw_request: None,
            raw_data: None,
            stream_options: StreamOptions::default(),
            unrestored: None,
            focus: FocusCapability::Unknown,
            focus_probe: None,
            stream_args: String::new(),
            stream_region: String::new(),
            stream_focus: Vec::new(),
            installed_focus: Vec::new(),
            installed_from: None,
            kata_params: KataParams::default(),
            param_writes: HashMap::new(),
            param_reads: HashMap::new(),
            pda_side: None,
            pda_side_writes: HashMap::new(),
            custom_pda: CustomPdaSettings::default(),
            pda: None,
            pda_cap: None,
            pda_mode: None,
            pda_queries: 0,
            pda_autoloaded: false,
            lz_visits: None,
            threads_overridden: false,
            threads_confirmed: None,
            thread_requests: HashMap::new(),
            searches: 0,
        });
        if let speed_model::SpeedModel::Lookup(lookup) = speed {
            self.model_lookups.push(lookup);
        }
        let name = profile.name.clone();
        self.trace(&name, "--", &format!("start {}", profile.command));
        self.send(id, "name", Purpose::Name);
        self.send(id, "version", Purpose::Version);
        self.send(id, "list_commands", Purpose::ListCommands);
        Ok(id)
    }

    /// Hands out the pending launch checks once each; the caller runs them off the workbench.
    pub fn take_launch_checks(&mut self) -> Vec<LaunchCheck> {
        std::mem::take(&mut self.checks)
    }

    /// Hands out the pending model header reads once each; the caller runs them off the workbench.
    pub fn take_model_lookups(&mut self) -> Vec<ModelLookup> {
        std::mem::take(&mut self.model_lookups)
    }

    /// Records what a [`ModelLookup`] found; a retired instance's late answer is ignored.
    /// Returns whether the instance's identity changed.
    pub fn finish_model_lookup(&mut self, found: ModelIdentity) -> bool {
        match self.instances.iter_mut().find(|i| i.id == found.instance) {
            Some(instance) if instance.b11 != found.b11 => {
                instance.b11 = found.b11;
                true
            }
            _ => false,
        }
    }

    /// The engine runs an official B11 model, for the title's speed notice.
    pub fn uses_b11(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.b11)
    }

    /// The analysis search instance `id` runs for its seat's wish, or ran last: a new number
    /// whenever it begins one, as for another position, komi, rules or parameter, 重算 or a
    /// resumed analysis, and the same while that search goes on (a request changing only its
    /// focus continues it). Totals of different searches are not one sequence.
    pub fn search(&self, id: InstanceId) -> Option<u64> {
        self.get(id).map(|i| i.searches)
    }

    /// Starts the instance a check was made for and writes the commands queued meanwhile. A
    /// retired instance's check is ignored; a launch failure is reported like an exit during
    /// start-up.
    pub fn finish_launch(&mut self, checked: CheckedLaunch) -> Vec<RuntimeEvent> {
        let id = checked.instance;
        if let Some(index) = self.workers.iter().position(|w| w.id == id && w.queued.is_some()) {
            let launched = self.launch(id, &checked.spec);
            match launched {
                Ok(mut io) => {
                    for line in self.workers[index].queued.take().unwrap_or_default() {
                        if let Err(e) = io.send(&line) {
                            io.terminate(); self.terminate(id);
                            return vec![RuntimeEvent::WorkerExited { instance: id, message: e.to_string(), output: vec![], remote: None, during_startup: true }];
                        }
                    }
                    self.workers[index].io = Some(io);
                    return vec![RuntimeEvent::WorkerReady { instance: id }];
                }
                Err(e) => {
                    self.terminate(id);
                    return vec![RuntimeEvent::WorkerLaunchFailed { instance: id, message: e.message, diagnosis: e.diagnosis }];
                }
            }
        }
        let Some(name) = self.get(id).filter(|i| i.queued.is_some()).map(Instance::display_name) else {
            return Vec::new();
        };
        let fox_pda_compatibility = fox::inspect(&checked.spec);
        let launched = self.launch(id, &checked.spec);
        let Some(inst) = self.get_mut(id) else {
            return Vec::new();
        };
        match launched {
            Err(e) => {
                let mut failure = inst.failure(e.message.clone());
                failure.diagnosis = e.diagnosis;
                self.trace(&name, "--", &format!("launch failed: {}", e.message));
                vec![self.fail(id, failure)]
            }
            Ok(mut io) => {
                inst.launch_threads = launch_threads(&inst.profile.command, &checked.spec);
                inst.dynamic_pda = checked.spec.katago_setting(DYNAMIC_PDA_SETTING).is_some();
                inst.reading_perspective = reading::Perspective::from_launch(&checked.spec);
                inst.import_source = import_source::ImportSource::from_launch(&checked.spec);
                inst.fox_pda_compatibility = fox_pda_compatibility;
                for line in inst.queued.take().unwrap_or_default() {
                    if io.send(&line).is_err() {
                        break;
                    }
                }
                inst.io = Some(io);
                Vec::new()
            }
        }
    }

    /// Makes `id` (or nothing) the foreground engine. The previous foreground engine stops
    /// analysing; it keeps running when `keep_previous` (fast engine change) and is ended
    /// otherwise. An instance taken from the secondary seat leaves it.
    pub fn set_foreground(&mut self, id: Option<InstanceId>, keep_previous: bool) {
        let previous = self.foreground;
        if previous == id {
            return;
        }
        if id.is_some() && id == self.secondary {
            self.secondary = None;
            self.secondary_wish = None;
        }
        self.replace_foreground(id);
        if let Some(id) = id {
            self.failed_foreground = None;
            if let Some(i) = self.get(id) {
                self.last_foreground_profile = Some(i.profile.id.clone());
            }
        }
        self.seat(previous, id, keep_previous);
    }

    /// Makes `id` (or nothing) the 双引擎模式 secondary engine; the foreground engine cannot be
    /// it. The previous secondary engine stops analysing; it keeps running when `keep_previous`
    /// and is ended otherwise. Its wish is set separately ([`want_secondary`](Self::want_secondary)).
    pub fn set_secondary(&mut self, id: Option<InstanceId>, keep_previous: bool) {
        let previous = self.secondary;
        if previous == id || (id.is_some() && id == self.foreground) {
            return;
        }
        self.secondary = id;
        self.seat(previous, id, keep_previous);
    }

    fn seat(&mut self, previous: Option<InstanceId>, id: Option<InstanceId>, keep_previous: bool) {
        if let Some(p) = previous {
            if let Some(l) = self.lease.as_mut().filter(|l| l.instance == p && l.reading_permit.is_some()) {
                // Drain the numbered stop on its original transport before disconnecting.
                l.retire = !keep_previous;
                let lease = l.id;
                self.end_lease(lease);
            } else if keep_previous {
                self.stop_stream(p);
            } else {
                self.terminate(p);
            }
        }
        if let Some(i) = id.and_then(|id| self.get_mut(id)) {
            i.synced = false;
            i.raw_mode = RawNetMode::Off;
            i.raw_revision += 1;
            i.raw_data = None;
            i.rejected = None;
        }
        self.pump();
    }

    /// Ends instance `id` that failed: a foreground engine's failure is remembered. The failure
    /// says which seat the instance held and whether a holder owned its state at that moment.
    fn fail(&mut self, id: InstanceId, mut failure: EngineFailure) -> RuntimeEvent {
        failure.foreground = self.foreground == Some(id);
        failure.secondary = self.secondary == Some(id);
        failure.reserved = self.get(id).is_some_and(|i| i.unrestored.is_some())
            || self.readboard_gma_holds(id)
            || self.exclusive_session_holds(id)
            || (failure.foreground && self.application_exclusive);
        failure.held = failure.reserved || self.leased(id) || self.game_restoring(id);
        if failure.foreground {
            if let Some(i) = self.get(id) {
                let reason = DownReason::of(&failure, i.exited, i.startup_line.as_deref());
                self.seat_failed(i.profile.clone(), reason, failure.during_startup);
            }
        }
        self.terminate(id);
        RuntimeEvent::Failed(failure)
    }

    fn retiring(&self, id: InstanceId) -> bool {
        self.lease.as_ref().is_some_and(|l| l.instance == id && l.retire)
    }

    /// A user restart or close drops the seat immediately, but keeps the old
    /// transport private to the reading lease until its stop is acknowledged.
    pub(crate) fn retire(&mut self, id: InstanceId) {
        if let Some(l) = self.lease.as_mut().filter(|l| l.instance == id && l.reading_permit.is_some()) {
            l.retire = true;
            let lease = l.id;
            if self.foreground == Some(id) { self.replace_foreground(None); }
            if self.secondary == Some(id) { self.secondary = None; }
            self.end_lease(lease);
        } else {
            self.terminate(id);
        }
    }

    /// Ends one instance (an engine or an analysis process). Its later output is ignored; a seat
    /// it held is empty, and a lease of it ends as [`LeaseFailure::TransportClosed`] (reported by
    /// [`take_events`](Self::take_events)).
    pub fn terminate(&mut self, id: InstanceId) {
        self.checks.retain(|c| c.instance != id);
        if let Some(at) = self.workers.iter().position(|w| w.id == id) {
            let mut w = self.workers.remove(at);
            self.trace(&w.name, "--", "terminate");
            // Java `AnalysisResourceCoordinator` `process-stopped`.
            self.diagnostics.debug(DiagnosticModule::Engine, || {
                format!("engine event=process-stopped purpose={} pid=-1 command=", w.name)
            });
            self.record_recent_output(&w.name, &w.tail);
            if let Some(io) = w.io.take() {
                io.terminate();
            }
            return;
        }
        let Some(at) = self.instances.iter().position(|i| i.id == id) else {
            return;
        };
        let mut inst = self.instances.remove(at);
        if self.foreground == Some(id) {
            self.replace_foreground(None);
        }
        if self.secondary == Some(id) {
            self.secondary = None;
            self.secondary_wish = None;
        }
        self.game_instance_ended(id);
        if let Some(lease) = self.lease.take_if(|l| l.instance == id) {
            if let Some(permit) = &lease.reading_permit { permit.revoke(); }
            self.pending.push(RuntimeEvent::LeaseEnded {
                lease: lease.id,
                failure: Some(LeaseFailure::TransportClosed),
            });
        }
        let name = inst.display_name();
        self.trace(&name, "--", "terminate");
        self.record_recent_output(&name, &inst.output_tail);
        if let Some(io) = inst.io.take() {
            io.terminate();
        }
    }

    pub fn terminate_all(&mut self) {
        let ids: Vec<InstanceId> = self
            .instances
            .iter()
            .map(|i| i.id)
            .chain(self.workers.iter().map(|w| w.id))
            .collect();
        for id in ids {
            self.terminate(id);
        }
    }

    /// Events produced outside engine output (a lease lost with its terminated engine).
    pub fn take_events(&mut self) -> Vec<RuntimeEvent> {
        std::mem::take(&mut self.pending)
    }

    // -------------------------------------------------------------------- wishes

    /// What the foreground engine should do: hold `target` (synced even while not analysing, so
    /// a switch completes) and analyse it when `analyse`. `None` stops and leaves the board.
    pub fn want(&mut self, target: Option<Target>, analyse: bool) {
        self.idle_rules = None;
        self.rest(target, analyse);
    }

    /// Stops the foreground engine and leaves its board, as [`Self::want`] with `None`, but keeps
    /// it on the rules of `target`: an engine that starts meanwhile has its own. No position is
    /// set up for them.
    pub fn want_rules(&mut self, target: Target) {
        self.idle_rules = Some(target);
        self.rest(None, false);
    }

    fn rest(&mut self, target: Option<Target>, analyse: bool) {
        let wish = target.map(|t| (t, analyse));
        Self::rewish(
            self.foreground
                .and_then(|id| self.instances.iter_mut().find(|i| i.id == id)),
            &self.wish,
            &wish,
        );
        self.wish = wish;
        self.pump();
    }

    /// The same for the secondary engine. `None` stops its analysis and keeps it running
    /// (`nameCmdfornoponder` when leaving 双引擎模式).
    pub fn want_secondary(&mut self, target: Option<Target>, analyse: bool) {
        let wish = target.map(|t| (t, analyse));
        Self::rewish(
            self.secondary
                .and_then(|id| self.instances.iter_mut().find(|i| i.id == id)),
            &self.secondary_wish,
            &wish,
        );
        self.secondary_wish = wish;
        // Only the secondary seat's wish changed: the foreground engine waits for its own `want`.
        if let Some(id) = self.secondary {
            self.pump_seat(id);
        }
    }

    /// A seat's new wish: another position drops its pure-network answer; a pondering cycle
    /// continues only for the position it is analysing.
    fn rewish(inst: Option<&mut Instance>, old: &Option<(Target, bool)>, new: &Option<(Target, bool)>) {
        let Some(inst) = inst else { return };
        if old.as_ref().map(|(t, _)| t.key()) != new.as_ref().map(|(t, _)| t.key()) {
            inst.raw_revision += 1;
            inst.raw_data = None;
        }
        let keep_pondering = new.as_ref().is_some_and(|(target, analyse)| {
            *analyse
                && inst
                    .stream
                    .and_then(|n| inst.request(n))
                    .is_some_and(|r| r.key == target.key())
        });
        if !keep_pondering {
            inst.ponder_due = None;
        }
    }

    /// Pure network (H) belongs to the foreground instance, not the document or profile. With
    /// `mirror` (双引擎模式, Java `toggleHeatmapSub`) the secondary engine follows: the same state,
    /// its policy instead of an ownership it cannot report.
    pub fn toggle_raw_net(&mut self, mirror: bool) -> bool {
        let Some(inst) = self.foreground.and_then(|id| self.instances.iter_mut().find(|i| i.id == id)) else { return false };
        inst.raw_mode = match inst.raw_mode {
            RawNetMode::Off => RawNetMode::Policy,
            RawNetMode::Policy if inst.kind == EngineKind::KataGo => RawNetMode::Ownership,
            _ => RawNetMode::Off,
        };
        inst.raw_revision += 1;
        inst.raw_data = None;
        let mode = inst.raw_mode;
        if mirror {
            if let Some(sec) = self
                .secondary
                .and_then(|id| self.instances.iter_mut().find(|i| i.id == id))
            {
                sec.raw_mode = match mode {
                    RawNetMode::Ownership if sec.kind != EngineKind::KataGo => RawNetMode::Policy,
                    m => m,
                };
                sec.raw_revision += 1;
                sec.raw_data = None;
            }
        }
        true
    }

    pub fn stop_raw_net(&mut self) -> bool {
        let Some(inst) = self.foreground.and_then(|id| self.instances.iter_mut().find(|i| i.id == id)) else { return false };
        if inst.raw_mode == RawNetMode::Off { return false; }
        inst.raw_mode = RawNetMode::Off;
        inst.raw_revision += 1;
        inst.raw_data = None;
        if let Some(sec) = self
            .secondary
            .and_then(|id| self.instances.iter_mut().find(|i| i.id == id))
        {
            sec.raw_mode = RawNetMode::Off;
            sec.raw_revision += 1;
            sec.raw_data = None;
        }
        true
    }

    pub fn raw_net_active(&self) -> bool {
        self.foreground.and_then(|id| self.get(id)).is_some_and(|i| i.raw_mode != RawNetMode::Off)
    }

    /// The foreground engine's pure-network answer for `target`.
    pub fn raw_net_view(&self, target: &Target) -> Option<RawNetView> {
        self.raw_net_view_of(self.foreground?, target)
    }

    /// Instance `id`'s pure-network answer for `target` (pending until it answers that position).
    pub fn raw_net_view_of(&self, id: InstanceId, target: &Target) -> Option<RawNetView> {
        let inst = self.get(id)?;
        if inst.raw_mode == RawNetMode::Off { return None; }
        let key = target.key();
        Some(inst.raw_data.as_ref().filter(|(k, _)| *k == key).map_or_else(
            || RawNetView::pending(inst.raw_mode, target.node), |(_, view)| view.clone()))
    }

    /// A seated instance's next Leela 0.11 pondering probe.
    fn due(&self, id: Option<InstanceId>) -> Option<Instant> {
        let inst = self.get(id?)?;
        if inst.fence.is_none() && inst.stream.is_some() {
            inst.ponder_due
        } else {
            None
        }
    }

    /// When [`tick`](Self::tick) has work next (a Leela 0.11 pondering probe, a lease deadline),
    /// if ever.
    pub fn next_tick(&self) -> Option<Instant> {
        [
            self.due(self.foreground),
            self.due(self.secondary),
            self.lease.as_ref().and_then(|l| l.deadline),
            self.active_reading_deadline(),
            self.game_deadline(),
            self.instances.iter().flat_map(|i| i.thread_requests.values().map(|r| r.deadline)).min(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Advances timed engine work without owning a thread: the platform calls this at
    /// [`next_tick`](Self::next_tick); controlled-protocol tests supply a later instant directly.
    pub fn tick(&mut self, now: Instant) -> Vec<RuntimeEvent> {
        for id in [self.foreground, self.secondary].into_iter().flatten() {
            if self.due(Some(id)).is_some_and(|due| now >= due) {
                self.get_mut(id).unwrap().ponder_due = None;
                self.send(id, "name", Purpose::Probe);
                self.fence_last(id);
            }
        }
        let mut events = Vec::new();
        // A numSearchThreads request that timed out fails; its late answer is ignored.
        for inst in &mut self.instances {
            let expired: Vec<u64> = inst.thread_requests.iter().filter(|(_, r)| now >= r.deadline).map(|(n, _)| *n).collect();
            for n in expired {
                let request = inst.thread_requests.remove(&n).unwrap();
                events.push(RuntimeEvent::SearchThreads {
                    instance: inst.id,
                    ticket: request.ticket,
                    result: Err("Timed out waiting for KataGo thread response".to_string()),
                });
            }
        }
        if !self.expire_reading(now) && self.lease.as_ref().and_then(|l| l.deadline).is_some_and(|d| now >= d) {
            self.lease_timeout(now, &mut events);
        }
        self.game_timeout(now, &mut events);
        events.append(&mut self.pending);
        events
    }

    fn stop_stream(&mut self, id: InstanceId) -> bool {
        let Some(inst) = self.get(id) else { return false };
        if inst.stream.is_none() {
            return false;
        }
        // `nameCmdfornoponder`: KataGo stops with `stop`, others with `name`.
        let stop = if inst.kind == EngineKind::KataGo {
            "stop"
        } else {
            "name"
        };
        self.send(id, stop, Purpose::Stop);
        true
    }

    /// Sends the next batch for each seat's wish when nothing is in flight for it.
    fn pump(&mut self) {
        for id in [self.foreground, self.secondary].into_iter().flatten() {
            self.pump_seat(id);
        }
    }

    /// Sends the next batch of a seated instance (the foreground or the secondary engine) for
    /// its wish when nothing is in flight.
    fn pump_seat(&mut self, id: InstanceId) {
        let Some(inst) = self.get(id) else { return };
        let interval = self.interval_of(inst);
        if inst.phase != Phase::Ready || inst.fence.is_some() || inst.unrestored.is_some() || self.leased(id) {
            return;
        }
        if self.game_pump(id) {
            return;
        }
        let first_new = self.get(id).unwrap().next_id;
        match self.wish_of(id).cloned() {
            None => {
                self.stop_stream(id);
                // Without a known board, rules after a refused position would set one up.
                let settled = self.get(id).is_some_and(|i| i.board.is_some() || i.rejected.is_none());
                if let Some(target) = self.idle_rules.clone().filter(|_| settled && self.foreground == Some(id)) {
                    self.request_rules(id, &target);
                }
            }
            Some((target, analyse)) => {
                let key = target.key();
                self.request_rules(id, &target);
                let inst = self.get(id).unwrap();
                if inst.rejected == Some(key) {
                    self.stop_stream(id);
                } else {
                    let (commands, board) = sync_commands(inst, &target);
                    let options = self.options_for(inst);
                    let args = self.search_args(id, &target, inst);
                    // The stream searching this position with the same options and region: a
                    // request changing only its focus continues that search, and its time.
                    let same_search = inst.stream.and_then(|n| inst.request(n)).filter(|r| {
                        r.key == key
                            && (inst.dialect() != Some(Dialect::Kata) || inst.stream_options == options)
                            && inst.stream_region == args.region
                    });
                    let streaming_here = same_search.is_some() && inst.stream_args == args.text();
                    let started = same_search.filter(|_| commands.is_empty()).map(|r| r.started);
                    let dialect = inst.dialect();
                    let root_info = inst.supports_root_info();
                    if commands.is_empty() {
                        self.get_mut(id).unwrap().synced = true;
                    } else {
                        let i = self.get_mut(id).unwrap();
                        i.board = Some(board);
                        i.syncing = Some(key);
                        for c in commands {
                            self.send(id, &c, Purpose::Sync);
                        }
                    }
                    let streaming_here = streaming_here && self.get(id).unwrap().stream.is_some();
                    let raw_mode = self.get(id).unwrap().raw_mode;
                    if raw_mode != RawNetMode::Off {
                        self.stop_stream(id);
                        let inst = self.get(id).unwrap();
                        let revision = inst.raw_revision;
                        if analyse && inst.raw_requested != Some((key, revision)) {
                            let request = Request {
                                key, to_play: target.record.node(target.node).to_play,
                                size: target.record.size, started: Instant::now(),
                            };
                            let command = if inst.kind == EngineKind::KataGo {
                                let symmetry =
                                    std::collections::hash_map::RandomState::new().hash_one((id, first_new)) % 8;
                                format!("kata-raw-nn {symmetry}")
                            } else { "heatmap".to_string() };
                            if let Some(n) = self.send(id, &command, Purpose::RawNet) {
                                let inst = self.get_mut(id).unwrap();
                                inst.raw_requested = Some((key, revision));
                                inst.raw_request = Some(RawRequest {
                                    id: n, request, revision, mode: raw_mode,
                                    text: String::new(), response: None, complete: false,
                                });
                            }
                        }
                        let inst = self.get_mut(id).unwrap();
                        if inst.next_id > first_new { inst.fence = Some(inst.next_id - 1); }
                        return;
                    }
                    match (analyse, dialect) {
                        (true, Some(d)) if !streaming_here => {
                            let to_play = target.record.node(target.node).to_play;
                            let color = if to_play == Stone::Black { "B" } else { "W" };
                            let cmd = match d {
                                Dialect::Kata => format!(
                                    "kata-analyze {color} {interval}{}{}{}{}{}{}{}",
                                    args.region,
                                    if root_info { " rootInfo true" } else { "" },
                                    if options.ownership { " ownership true" } else { "" },
                                    if options.pv_visits { " pvVisits true" } else { "" },
                                    if options.moves_ownership { " movesOwnership true" } else { "" },
                                    if !args.focus.is_empty() && !root_info { " rootInfo true" } else { "" },
                                    args.focus
                                ),
                                Dialect::Leela | Dialect::Sai => format!("lz-analyze {color} {interval}{}", args.region),
                                Dialect::Sayuri => format!("analyze {color} {interval}{}", args.region),
                                Dialect::Leela011 => "time_left b 0 0".to_string(),
                            };
                            let request = Request {
                                key,
                                to_play,
                                size: target.record.size,
                                started: started.unwrap_or_else(Instant::now),
                            };
                            let purpose = if d == Dialect::Leela011 {
                                Purpose::Ponder
                            } else {
                                Purpose::Analyze
                            };
                            if let Some(n) = self.send(id, &cmd, purpose) {
                                let i = self.get_mut(id).unwrap();
                                if started.is_none() {
                                    i.searches += 1;
                                }
                                // A changed region is another search of the same position: the old
                                // stream's late lines, searched without it, are not published.
                                if let Some(old) = i.stream.filter(|_| i.stream_region != args.region) {
                                    i.requests.retain(|(r, q)| *r != old || q.key != key);
                                }
                                i.stream = Some(n);
                                i.stream_options = options;
                                i.stream_args = args.text();
                                i.stream_region = args.region;
                                i.stream_focus = args.focus_points;
                                i.requests.push_back((n, request));
                                if d == Dialect::Leela011 {
                                    i.summaries.push_back((n, request, InfoLine::default()));
                                    i.ponder_due = Some(Instant::now() + PONDER_INTERVAL);
                                }
                                while i.requests.len() > REQUEST_MEMORY {
                                    i.requests.pop_front();
                                }
                                // Java's Leela 0.11 cycle returns before `onMainEnginePonder`.
                                if self.foreground == Some(id) && d != Dialect::Leela011 {
                                    self.pending.push(RuntimeEvent::Pondering { instance: id });
                                }
                            }
                        }
                        (true, Some(Dialect::Leela011)) => {
                            let i = self.get(id).unwrap();
                            let n = i.stream.unwrap();
                            // A completed table starts the next cycle for the same request;
                            // its elapsed time and position ownership do not restart.
                            if i.ponder_due.is_none() && !i.summaries.iter().any(|(owner, _, _)| *owner == n) {
                                let request = i.request(n).unwrap();
                                if self.send(id, "time_left b 0 0", Purpose::Ponder).is_some() {
                                    let i = self.get_mut(id).unwrap();
                                    i.summaries.push_back((n, request, InfoLine::default()));
                                    i.ponder_due = Some(Instant::now() + PONDER_INTERVAL);
                                }
                            }
                        }
                        (false, _) | (true, None) => {
                            self.stop_stream(id);
                        }
                        _ => {}
                    }
                }
            }
        }
        let i = self.get_mut(id).unwrap();
        if i.next_id > first_new {
            i.fence = Some(i.next_id - 1);
        }
    }

    /// Writes a numbered command. A non-analysis command ends the current stream, except
    /// Leela 0.11 cycle commands, whose table retains the original request owner.
    fn send(&mut self, id: InstanceId, command: &str, purpose: Purpose) -> Option<u64> {
        self.send_numbered(id, command, purpose, false)
    }

    fn send_lease_position(&mut self, id: InstanceId, command: &str) -> Option<u64> {
        self.send_numbered(id, command, Purpose::Lease, true)
    }

    fn send_numbered(&mut self, id: InstanceId, command: &str, purpose: Purpose, guard_reading: bool) -> Option<u64> {
        if !matches!(purpose, Purpose::Lease) && reading::reserved(command) { return None; }
        let permit = if guard_reading { self.lease.as_ref().and_then(|l| l.reading_permit.as_ref()) } else { None };
        if permit.is_some_and(|permit| !permit.allows()) { return None; }
        let summary = self.diagnostics.records(DiagnosticModule::GtpSummary);
        let inst = self.instances.iter_mut().find(|i| i.id == id)?;
        // Only a ready, launched instance can run a reading lease.
        if permit.is_some() && inst.queued.is_some() { return None; }
        let n = inst.next_id;
        inst.next_id += 1;
        if !matches!(purpose, Purpose::Analyze | Purpose::Ponder | Purpose::Probe) {
            inst.stream = None;
            inst.ponder_due = None;
        }
        let line = format!("{n} {command}");
        let ok = match (inst.queued.as_mut(), inst.io.as_mut(), permit) {
            (Some(queue), _, None) => {
                queue.push(line.clone());
                true
            }
            (None, Some(io), Some(permit)) => io.send_reading(&line, permit).is_ok(),
            (None, Some(io), None) => io.send(&line).is_ok(),
            _ => false,
        };
        inst.waiting.insert(n, purpose);
        let command_name = command.split_whitespace().next().unwrap_or_default().to_string();
        if summary {
            inst.sent.insert(n, (command_name.clone(), Instant::now()));
        }
        // Whoever sets or reads PDA / WRN or sets the 激进度 side, the answer tells what the engine
        // holds: read the command as KataGo does.
        let as_read = gtp_line_as_read(command);
        let mut words = as_read.split_whitespace();
        match (words.next(), words.next(), words.next(), words.next()) {
            // KataGo refuses a value it cannot read as a player, except none (or an empty one),
            // which makes it favour the side to move again: no side, so the saved one goes back.
            (Some("kata-set-param"), Some(PDA_SIDE_PARAM), value, None) => {
                inst.pda_side_writes.insert(n, value.and_then(pda_side_value));
            }
            // KataGo applies the JSON object's keys as `kata-set-param` would (a string value as
            // is, any other as its JSON text, never a player), all of them or none; malformed JSON
            // gets no `=`.
            (Some("kata-set-params"), Some(_), _, _) => {
                let json = as_read.strip_prefix("kata-set-params").unwrap_or_default();
                if let Ok(serde_json::Value::Object(settings)) = serde_json::from_str(json) {
                    if let Some(value) = settings.get(PDA_SIDE_PARAM) {
                        inst.pda_side_writes.insert(n, value.as_str().and_then(pda_side_value));
                    }
                    let values: Vec<(KataParam, f64)> = settings
                        .iter()
                        .filter_map(|(name, value)| {
                            let value = match value {
                                serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
                                v => v.as_f64(),
                            };
                            KataParam::named(name).zip(value)
                        })
                        .collect();
                    if !values.is_empty() {
                        inst.param_writes.insert(n, values);
                    }
                }
            }
            (Some("kata-set-param"), Some(name), Some(value), None) => {
                if let (Some(param), Ok(value)) = (KataParam::named(name), value.parse::<f64>()) {
                    inst.param_writes.insert(n, vec![(param, value)]);
                }
            }
            (Some("kata-get-param"), Some(name), None, None) => {
                if let Some(param) = KataParam::named(name) {
                    inst.param_reads.insert(n, param);
                }
            }
            _ => {}
        }
        let (name, phase) = (inst.display_name(), inst.phase);
        self.trace(&name, ">>", &line);
        // Java `EngineObservation.recordCommandSent` (GTP 摘要).
        self.diagnostics.debug(DiagnosticModule::GtpSummary, || format!("gtp command={command_name} outcome=sent engine={name}"));
        self.console_record(name, phase, ConsoleKind::Sent, command.to_string());
        ok.then_some(n)
    }

    /// Marks a batch the caller sent outside `pump` as the one in flight.
    fn fence_last(&mut self, id: InstanceId) {
        if let Some(i) = self.get_mut(id) {
            i.fence = i.next_id.checked_sub(1);
        }
    }

    // -------------------------------------------------------------------- console and rules

    /// GtpConsolePane send: a raw command to the foreground engine, and with `mirror` (双引擎模式,
    /// Java `sendRawConsoleCommand` mirrors to `leelaz2`) to the secondary engine too.
    /// Board-changing commands are refused because the record owns the position. After its
    /// answer, analysis resumes.
    pub fn send_user(&mut self, command: &str, mirror: bool) -> Result<(), UserCommandError> {
        let command = command.trim();
        if command.is_empty() {
            return Err(UserCommandError::Empty);
        }
        let Some(fg) = self.foreground.filter(|&f| self.get(f).is_some()) else {
            return Err(UserCommandError::NoEngine);
        };
        if reading::reserved(command) || self.lease.as_ref().is_some_and(|l| l.reading.is_some()
            && (l.instance == fg || (mirror && self.secondary == Some(l.instance)))) {
            return Err(UserCommandError::ChangesBoard);
        }
        let word = command.split_whitespace().next().unwrap_or("");
        if BOARD_COMMANDS.contains(&word) {
            return Err(UserCommandError::ChangesBoard);
        }
        let secondary = self.secondary.filter(|_| mirror);
        for id in std::iter::once(fg).chain(secondary) {
            self.send(id, command, Purpose::User);
            self.fence_last(id);
        }
        Ok(())
    }

    /// PDA and WRN as instance `id` last confirmed them.
    pub fn kata_params(&self, id: InstanceId) -> KataParams {
        self.get(id).map_or_else(KataParams::default, |i| i.kata_params)
    }

    /// The foreground `KataGoPda`'s current PDA and cap (`getpda` / `getdympdacap` answers or
    /// the private setters' own `pda:` / `PDACap:` lines), `None` before one.
    pub fn custom_pda(&self, id: InstanceId) -> (Option<f64>, Option<f64>, Option<CustomPdaMode>) {
        self.get(id).map_or((None, None, None), |i| (i.pda, i.pda_cap, i.pda_mode))
    }

    /// The GTP `name` starts with `KataGoPda` (`Leelaz.isKataGoPda`): the only engines that
    /// speak `pda`, `dympdacap`, `getpda` and `getdympdacap`.
    pub fn is_kata_go_pda(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.gtp_name.starts_with("KataGoPda"))
    }

    /// `KataGoCustom` or `KataGoPda` (`Leelaz.isKatagoCustom`, which `KataGoPda` also sets):
    /// the engines whose right-click menu shows 优先分析此点.
    pub fn supports_custom_policy(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.gtp_name.starts_with("KataGoCustom") || i.gtp_name.starts_with("KataGoPda"))
    }

    /// Sends a `KataGoPda`'s private settings to the foreground engine: the dialog's 确定
    /// ([`CustomPdaSettings::commands`]) or, when `automatic`, a handicap game's re-apply
    /// ([`CustomPdaSettings::auto_commands`], which leaves a 动态 engine's own PDA). Commands go
    /// only to a ready, unrestored `KataGoPda`; a missing numeric value sends nothing. Returns
    /// whether anything was sent.
    pub fn apply_custom_pda(&mut self, settings: &CustomPdaSettings, automatic: bool) -> bool {
        let Some(id) = self.foreground else { return false };
        self.apply_custom_pda_to(id, settings, automatic)
    }

    /// [`Self::apply_custom_pda`] for instance `id`, such as an engine game's `KataGoPda`
    /// participant while the other one is in front.
    pub fn apply_custom_pda_to(&mut self, id: InstanceId, settings: &CustomPdaSettings, automatic: bool) -> bool {
        let Some(inst) = self.get(id) else { return false };
        if !inst.gtp_name.starts_with("KataGoPda")
            || inst.phase != Phase::Ready
            || inst.unrestored.is_some()
            || self.leased(id)
        {
            return false;
        }
        let commands = if automatic { settings.auto_commands() } else { settings.commands() };
        if commands.is_empty() {
            return false;
        }
        for command in &commands {
            self.send(id, command, Purpose::Setup);
        }
        self.fence_last(id);
        let inst = self.get_mut(id).unwrap();
        inst.pda_mode = Some(settings.mode);
        match settings.mode {
            super::profile::CustomPdaMode::Disabled => inst.pda = Some(0.0),
            super::profile::CustomPdaMode::Dynamic if !automatic => inst.pda = Some(0.0),
            super::profile::CustomPdaMode::Dynamic => {}
            super::profile::CustomPdaMode::Fixed => inst.pda = settings.fixed_value,
        }
        if settings.mode == super::profile::CustomPdaMode::Dynamic {
            if let Some(cap) = settings.dynamic_cap.filter(|cap| cap.is_finite() && *cap != 0.0) {
                inst.pda_cap = Some(cap);
            }
        }
        self.pending.push(RuntimeEvent::CustomPda { instance: id });
        true
    }

    /// `setmaxpolicy <vertex> 1.1` for 优先分析此点, to a ready `KataGoCustom` / `KataGoPda`
    /// foreground engine. Returns whether the command was sent.
    pub fn set_priority_point(&mut self, point: Point, size: BoardSize) -> bool {
        let Some(id) = self.foreground else { return false };
        let Some(inst) = self.get(id) else { return false };
        if !self.supports_custom_policy(id)
            || inst.phase != Phase::Ready
            || inst.unrestored.is_some()
            || self.leased(id)
        {
            return false;
        }
        self.send(id, &format!("setmaxpolicy {} 1.1", gtp::vertex(size, point)), Purpose::Setup);
        self.fence_last(id);
        true
    }

    /// `clearpolicy` for 清除优先分析, to the same engines. Returns whether it was sent.
    pub fn clear_priority_points(&mut self) -> bool {
        let Some(id) = self.foreground else { return false };
        let Some(inst) = self.get(id) else { return false };
        if !self.supports_custom_policy(id)
            || inst.phase != Phase::Ready
            || inst.unrestored.is_some()
            || self.leased(id)
        {
            return false;
        }
        self.send(id, "clearpolicy", Purpose::Setup);
        self.fence_last(id);
        true
    }

    /// 自动套用 after both start-up answers (`Leelaz` sends the stored command once `pda:` and
    /// `PDACap:` arrived). The commands go after the queries, before the start-up fence closes.
    fn custom_pda_after_startup(&mut self, id: InstanceId, events: &mut Vec<RuntimeEvent>) {
        let commands = {
            let Some(inst) = self.get_mut(id) else { return };
            if inst.pda_queries != 0 || inst.pda_autoloaded || !inst.gtp_name.starts_with("KataGoPda") {
                return;
            }
            inst.pda_autoloaded = true;
            inst.pda_mode = if inst.pda_cap.is_some_and(|cap| cap != 0.0) {
                Some(CustomPdaMode::Dynamic)
            } else {
                inst.pda.map(|pda| if pda == 0.0 { CustomPdaMode::Disabled } else { CustomPdaMode::Fixed })
            };
            if inst.custom_pda.auto_apply { inst.custom_pda.auto_commands() } else { Vec::new() }
        };
        for command in &commands {
            self.send(id, command, Purpose::Setup);
        }
        let inst = self.get_mut(id).unwrap();
        if !commands.is_empty() {
            inst.pda_mode = Some(inst.custom_pda.mode);
            inst.ready_fence = inst.next_id.checked_sub(1);
            match inst.custom_pda.mode {
                super::profile::CustomPdaMode::Disabled => inst.pda = Some(0.0),
                super::profile::CustomPdaMode::Dynamic => {
                    if let Some(cap) = inst.custom_pda.dynamic_cap.filter(|cap| cap.is_finite() && *cap != 0.0) {
                        inst.pda_cap = Some(cap);
                    }
                }
                super::profile::CustomPdaMode::Fixed => inst.pda = inst.custom_pda.fixed_value,
            }
            events.push(RuntimeEvent::CustomPda { instance: id });
        }
    }

    /// The toolbar's and the 引擎参数 window's `kata-set-param` to the foreground engine, when it
    /// is free for it ([`Self::exclusive_gtp_availability`]; the 激进度 does not need the borrowing
    /// commands, as Java's `setPda` is not admitted like 广度). A search it is running stops and,
    /// once the engine answered, the seat's wish searches again with the new value; the stopped
    /// search's late lines are not published. Returns whether the command was sent.
    pub fn set_kata_param(&mut self, param: KataParam, value: f64) -> bool {
        value.is_finite() && self.set_search_param(&format!("kata-set-param {} {value}", param.gtp_name()), param == KataParam::Pda)
    }

    /// The toolbar's and the 引擎参数 window's 激进度 side ([`pda_side_command`]) to the foreground
    /// engine, as [`Self::set_kata_param`] sends the 激进度. The side is a Go KataGo parameter: a
    /// Gomoku or Caro engine gets none, as at start-up and when it takes the seat again
    /// ([`Self::sync_pda_side`]). Returns whether the command was sent.
    pub fn set_kata_pda_side(&mut self, side: Stone) -> bool {
        if !self.foreground.is_some_and(|f| self.speaks_go(f)) || !self.set_search_param(&pda_side_command(side), true) {
            return false;
        }
        if let Some(inst) = self.foreground.and_then(|f| self.get_mut(f)) {
            // Held once the engine accepts it.
            inst.pda_side.get_or_insert(None);
        }
        true
    }

    /// Whether instance `id` is spoken to as a Go engine: its entry's 引擎类别 is 围棋, or it is
    /// not identified yet.
    pub fn speaks_go(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.category().is_go())
    }

    /// Before running instance `id` takes the foreground seat again (fast engine change, a
    /// preloaded engine): it gets the 激进度 side `side` unless the side it will hold is already
    /// `side` (the last side write in flight, else the one it holds), ahead of its first analysis
    /// there. One still starting takes `side` with its start-up commands. A process that is not
    /// given a side (`KataGoPda`, an engine-match engine, a Gomoku or Caro engine) gets none, nor
    /// does one identified as Gomoku or Caro since: the side is a Go KataGo parameter.
    pub fn sync_pda_side(&mut self, id: InstanceId, side: Stone) {
        let Some(inst) = self.get_mut(id) else { return };
        if let Some(boot) = inst.boot.as_mut() {
            if boot.pda_side.is_some() {
                boot.pda_side = Some(side);
            }
            return;
        }
        if inst.pda_side.is_none() || !inst.category().is_go() || self.pda_side_to_hold(id) == Some(side) {
            return;
        }
        self.send(id, &pda_side_command(side), Purpose::Setup);
    }

    /// The 激进度 side instance `id` took (it accepted the write); `None` for one that holds none
    /// or is not given one (`KataGoPda`, an engine-match engine).
    pub fn pda_side(&self, id: InstanceId) -> Option<Stone> {
        self.get(id).and_then(|i| i.pda_side.flatten())
    }

    /// The 激进度 side instance `id` will hold once its side writes in flight are answered: the
    /// last one, else the side it took; `None` for one that will hold none.
    pub fn pda_side_to_hold(&self, id: InstanceId) -> Option<Stone> {
        let inst = self.get(id)?;
        inst.pda_side_writes.iter().max_by_key(|(n, _)| **n).map_or(inst.pda_side.flatten(), |(_, &w)| w)
    }

    /// Whether instance `id` chooses its own moves with KataGo's dynamic PDA (its configuration
    /// sets the cap), which neither the 激进度 nor its side changes.
    pub fn dynamic_pda(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.dynamic_pda)
    }

    /// Sends `command` to the foreground engine when it is free for it, stopping the search it is
    /// running ([`Self::set_kata_param`]); `pda` admits an engine missing the borrowing commands.
    fn set_search_param(&mut self, command: &str, pda: bool) -> bool {
        let Some(id) = self.foreground else { return false };
        let free = match self.exclusive_gtp_availability() {
            LeaseAvailability::Available => true,
            LeaseAvailability::MissingCapability => pda,
            _ => false,
        };
        if !free {
            return false;
        }
        let inst = self.get_mut(id).unwrap();
        if let Some(old) = inst.stream {
            inst.requests.retain(|(r, _)| *r != old);
        }
        self.send(id, command, Purpose::Setup);
        self.fence_last(id);
        true
    }

    /// Instance `id`'s numSearchThreads override and the value it last confirmed to the 引擎参数
    /// window; `None` unless it is a KataGo.
    pub fn search_threads(&self, id: InstanceId) -> Option<(ThreadOverride, Option<u32>)> {
        let inst = self.get(id).filter(|i| i.kind == EngineKind::KataGo)?;
        let state = if inst.threads_overridden {
            ThreadOverride::On
        } else if inst.profile.is_remote_managed() {
            ThreadOverride::Unknown
        } else {
            ThreadOverride::Off
        };
        Some((state, inst.threads_confirmed))
    }

    /// Reads (`set: None`) or sets the numSearchThreads of `id`, a ready foreground KataGo (Java
    /// `requestRuntimeSearchThreads`); the caller decides whether the engine is free for it. The
    /// answer, or a timeout after 8 s, arrives as [`RuntimeEvent::SearchThreads`]
    /// with `ticket`; a later answer is ignored. A search it is running stops and the seat's wish
    /// searches again once the engine answered. Returns whether the command was sent.
    pub fn request_search_threads(&mut self, id: InstanceId, set: Option<u32>, ticket: u64) -> bool {
        if self.foreground != Some(id)
            || !self.get(id).is_some_and(|i| i.phase == Phase::Ready && i.kind == EngineKind::KataGo)
        {
            return false;
        }
        let inst = self.get_mut(id).unwrap();
        if let Some(old) = inst.stream {
            inst.requests.retain(|(r, _)| *r != old);
        }
        let command = match set {
            Some(threads) => format!("kata-set-param numSearchThreads {threads}"),
            None => "kata-get-param numSearchThreads".to_string(),
        };
        let Some(n) = self.send(id, &command, Purpose::Setup) else { return false };
        self.fence_last(id);
        let request = ThreadRequest { set, ticket, deadline: Instant::now() + THREAD_TIMEOUT };
        self.get_mut(id).unwrap().thread_requests.insert(n, request);
        true
    }

    /// The Leela 引擎参数 window's `lz-setoption`s to the foreground engine, when it is a ready
    /// Leela Zero / Sai that nothing else holds (not unrestored, not held by GMA). A search it is
    /// running stops and, once the engine answered, the seat's wish searches again
    /// (`SetLeelaEngines`: `isPondering` → `ponder`). Returns whether anything was sent.
    pub fn set_leela_options(&mut self, options: &[(LeelaOption, String)]) -> bool {
        let Some(id) = self.foreground else { return false };
        // A free, ready engine that is not KataGo gets no further than `NotKatago`.
        if !self.takes_lz_options(id) || self.exclusive_gtp_availability() != LeaseAvailability::NotKatago {
            return false;
        }
        let commands: Vec<String> = options.iter().filter_map(|(o, v)| o.command(v)).collect();
        if commands.is_empty() {
            return false;
        }
        let inst = self.get_mut(id).unwrap();
        if let Some(visits) = sent_visits(options) {
            inst.lz_visits = Some(visits);
        }
        if let Some(old) = inst.stream {
            inst.requests.retain(|(r, _)| *r != old);
        }
        for c in commands {
            self.send(id, &c, Purpose::Setup);
        }
        self.fence_last(id);
        true
    }

    /// `refreshCurrentMove` for seat `id`: the engine drops its search cache (`clear_cache`,
    /// only when it lists the command), and an analysis it is running starts again
    /// (`ponder`). Nothing goes to an engine that is starting, lent out, unrestored or playing.
    pub fn refresh_analysis(&mut self, id: InstanceId) {
        let Some(inst) = self.get(id) else { return };
        if inst.phase != Phase::Ready
            || inst.unrestored.is_some()
            || self.leased(id)
            || self.in_game(id)
        {
            return;
        }
        let clear_cache = inst.has("clear_cache");
        // The new search is another search of the same position: the stopped stream's late
        // lines, written before the engine reads the next command, are not published.
        let inst = self.get_mut(id).unwrap();
        if let Some(old) = inst.stream {
            inst.requests.retain(|(r, _)| *r != old);
        }
        if clear_cache {
            self.send(id, "clear_cache", Purpose::Setup);
        } else if !self.stop_stream(id) {
            return;
        }
        // Its answer lets the wish be sent again: a new search when the seat analyses.
        self.fence_last(id);
    }

    /// Gives the engine the rules `target` is analysed under, in its category's dialect.
    ///
    /// A Gomoku engine takes the record's rule as a basic-rule command whenever it differs from
    /// the one it was last given ([`EngineCategory::rule_command`]): `renju` and the like change
    /// only the basic rule, so the VCN rule, `mm` and `fpw` set in the GTP console stay. A Gomoku
    /// or Caro engine takes no KataGo rules (`OPERATION_REJECTED`).
    ///
    /// A Go engine gets `kata-set-rules` and the confirming `kata-get-rules` once per requested
    /// rules value, again for a later request of rules that failed; an engine without the
    /// commands fails at once (`OPERATION_REJECTED`). A new komi of the same game goes first
    /// (`RulesQuickSwitch.apply`), so the engine never holds the new rules with the old komi; when
    /// its board is unknown (an earlier position was refused) the position, with its komi, is set
    /// up first, unless it is the refused one.
    fn request_rules(&mut self, id: InstanceId, target: &Target) {
        let Some(inst) = self.get_mut(id) else { return };
        let category = inst.category();
        if let Some(command) = category.rule_command(&target.record).filter(|c| inst.rule_command != Some(*c)) {
            inst.rule_command = Some(command);
            self.send(id, command, Purpose::Setup);
        }
        let Some(rules) = &target.rules else { return };
        let Some(inst) = self.get_mut(id) else { return };
        let rev = target.rules_rev;
        let request = |outcome| Some(RulesRequest { rules: rules.clone(), rev, outcome });
        if inst.rules_given_up.as_ref().is_some_and(|(r, v)| r == rules && *v == rev) {
            return;
        }
        if inst.confirmed_rules.as_ref() == Some(rules) {
            inst.rules_request = request(RulesOutcome::Confirmed);
            return;
        }
        if let Some(sent) = inst.rules_request.as_mut().filter(|r| r.answers(rules, rev)) {
            // Its answer is this revision's too.
            sent.rev = rev;
            if sent.outcome == RulesOutcome::Pending {
                // They are wanted, so the engine keeps them once it takes them.
                inst.rules_restore = None;
            }
            return;
        }
        if inst.kind != EngineKind::KataGo
            || !category.is_go()
            || !inst.has("kata-set-rules")
            || !inst.has("kata-get-rules")
        {
            inst.rules_request = request(RulesOutcome::Failed("OPERATION_REJECTED"));
            return;
        }
        inst.rules_request = request(RulesOutcome::Pending);
        inst.rules_restore = None;
        let key = target.key();
        let komi = target.komi_for(category);
        let komi_bits = komi.value().to_bits();
        if inst.board.is_none() && inst.rejected.is_some() && inst.rejected != Some(key) {
            let (commands, board) = rebuild_commands(inst, target);
            inst.board = Some(board);
            inst.syncing = Some(key);
            for c in commands {
                self.send(id, &c, Purpose::Sync);
            }
        } else if let Some(board) = inst.board.as_mut().filter(|b| b.doc == target.doc && b.komi_bits != komi_bits) {
            board.komi_bits = komi_bits;
            // It syncs this position: a refusal is this target's, which is then not tried again.
            inst.syncing = Some(key);
            self.send(id, &format!("komi {}", komi.text()), Purpose::Sync);
        }
        self.send(
            id,
            &format!("kata-set-rules {}", rules.to_gtp_argument()),
            Purpose::SetRules,
        );
        self.send(id, "kata-get-rules", Purpose::GetRules);
    }

    /// How making engine `id` use `rules`, asked for at session rules revision `rev`, went. While
    /// other rules sent to it are unanswered, what it holds is not known: rules it confirmed
    /// before do not count until it answered those. Rules given up for the revision
    /// ([`Self::give_up_rules`]) failed for it.
    pub fn rules_outcome(&self, id: InstanceId, rules: &KataRules, rev: u64) -> RulesOutcome {
        let Some(inst) = self.get(id) else {
            return RulesOutcome::Failed("ENGINE_UNAVAILABLE");
        };
        if inst.rules_given_up.as_ref().is_some_and(|(r, v)| r == rules && *v == rev) {
            return RulesOutcome::Failed("UNCONFIRMED");
        }
        match &inst.rules_request {
            Some(r) if r.outcome == RulesOutcome::Pending && r.rules != *rules => RulesOutcome::Pending,
            _ if inst.confirmed_rules.as_ref() == Some(rules) => RulesOutcome::Confirmed,
            Some(r) if r.answers(rules, rev) => r.outcome,
            _ => RulesOutcome::Pending,
        }
    }

    /// The asker of `rules` at session rules revision `rev` stops waiting for engine `id` to
    /// answer them: they failed for that revision (`UNCONFIRMED`) and are not sent for it any
    /// more. An engine that was sent them, or other rules it has not answered, may still take
    /// those once it answers; it is then set back to the rules it reported before, so that it
    /// holds what it is known to hold.
    pub fn give_up_rules(&mut self, id: InstanceId, rules: &KataRules, rev: u64) {
        let Some(inst) = self.get_mut(id) else { return };
        match inst.rules_request.as_mut().filter(|r| r.answers(rules, rev)) {
            Some(r) if r.outcome == RulesOutcome::Pending => {
                r.outcome = RulesOutcome::Failed("UNCONFIRMED");
                r.rev = rev;
                inst.rules_restore = inst.confirmed_rules.clone();
            }
            Some(_) => {}
            None => {
                if inst.rules_request.as_ref().is_some_and(|r| r.outcome == RulesOutcome::Pending) {
                    inst.rules_restore = inst.confirmed_rules.clone();
                }
                inst.rules_given_up = Some((rules.clone(), rev));
            }
        }
    }

    /// The rules engine `id` last reported.
    pub fn confirmed_rules(&self, id: InstanceId) -> Option<&KataRules> {
        self.get(id)?.confirmed_rules.as_ref()
    }

    /// `Leelaz.canSuicidal`: the engine reported rules that allow suicide.
    pub fn allows_suicide(&self, id: InstanceId) -> bool {
        self.confirmed_rules(id)
            .and_then(|r| r.field("suicide"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }

    /// `Leelaz.canAddPlayer`: the engine analyses for either side to play, so 交换落子顺序 can
    /// change the side to play instead of passing. Java sets it from the GTP name (KataGo, Leela
    /// Zero / Pachi, `llzero`, Sayuri) and clears it for a non-KataGo version `x.15`.
    pub fn can_add_player(&self, id: InstanceId) -> bool {
        let Some(i) = self.get(id).filter(|i| i.phase == Phase::Ready) else {
            return false;
        };
        let named = matches!(i.kind, EngineKind::KataGo | EngineKind::LeelaZero | EngineKind::Sayuri)
            || i.gtp_name.to_lowercase().starts_with("llzero");
        let minor_15 = i.kind != EngineKind::KataGo
            && i.version.split('.').nth(1).and_then(|m| m.trim().parse::<u32>().ok()) == Some(15);
        named && !minor_15
    }

    // -------------------------------------------------------------------- input

    /// Output of instance `id`, read at `now`. Returns what the application flow must act on.
    pub fn input(&mut self, id: InstanceId, input: EngineInput, now: Instant) -> Vec<RuntimeEvent> {
        let mut events = std::mem::take(&mut self.pending);
        if self.workers.iter().any(|w| w.id == id) {
            self.worker_input(id, input, &mut events);
            return events;
        }
        let Some(inst) = self.get_mut(id) else {
            return events; // a retired instance
        };
        let (name, phase) = (inst.display_name(), inst.phase);
        match input {
            EngineInput::Stderr(line) => {
                push_tail(&mut inst.output_tail, &line);
                if phase == Phase::Starting {
                    let shown = without_log_stamp(&line).trim();
                    if !shown.is_empty() {
                        inst.tuning |= TUNING_MARKERS.iter().any(|m| shown.contains(m));
                        inst.startup_line = Some(shown.to_string());
                        events.push(RuntimeEvent::StartupLine { instance: id });
                    }
                }
                if inst.kind != EngineKind::KataGo {
                    if let Some(raw) = inst.raw_request.as_mut() {
                        if !raw.complete {
                            let row = line.split_whitespace().count() == usize::from(raw.request.size.width)
                                && line.split_whitespace().all(|s| s.parse::<u32>().is_ok());
                            if row || line.contains("winrate:") {
                                raw.text.push_str(&line);
                                raw.text.push('\n');
                            }
                            if line.contains("winrate:") { raw.complete = true; }
                        }
                    }
                }
                self.finish_raw(id, &mut events);
                self.summary(id, &line, &mut events);
                self.trace(&name, "!!", &line);
                self.console_record(name, phase, ConsoleKind::Error, line);
            }
            EngineInput::Exited(code) => {
                let message = match code {
                    Some(c) => format!("exit code {c}"),
                    None => "terminated".to_string(),
                };
                inst.exited = Some(code);
                let failure = inst.failure(message.clone());
                self.trace(&name, "--", &format!("exited: {message}"));
                events.push(self.fail(id, failure));
            }
            EngineInput::Remote(remote) => {
                let message = remote.to_string();
                let mut failure = inst.failure(message.clone());
                failure.remote = Some(remote);
                self.trace(&name, "--", &message);
                events.push(self.fail(id, failure));
            }
            EngineInput::CloudRecovery { message } => {
                let mut failure = inst.failure(message);
                failure.cloud_recovery = true;
                events.push(self.fail(id, failure));
            }
            EngineInput::CloudStartFailed(reason) => {
                let message = reason.to_string();
                let mut failure = inst.failure(message.clone());
                failure.cloud = Some(reason);
                self.trace(&name, "--", &message);
                events.push(self.fail(id, failure));
            }
            EngineInput::Stdout(line) => {
                let mut frames = Vec::new();
                // A private setter echoes `pda:` / `PDACap:` outside a response frame; the
                // answer body itself is read in `Frame::Response`.
                if inst.note_pda_text(&line) {
                    events.push(RuntimeEvent::CustomPda { instance: id });
                }
                inst.framer.feed(&line, &mut frames);
                let is_info = line.starts_with("info ");
                if !is_info {
                    push_tail(&mut inst.output_tail, &line);
                }
                self.trace(&name, "<<", &line);
                if !is_info && !line.trim().is_empty() {
                    self.console_record(name, phase, ConsoleKind::Output, line);
                }
                for f in frames {
                    if let Frame::Response { id: n, ok, .. } = &f {
                        self.record_answer(id, *n, *ok);
                    }
                    self.frame(id, f, now, &mut events);
                }
            }
        }
        // Lease steps that could not be written report through `pending`.
        events.append(&mut self.pending);
        events
    }

    fn finish_raw(&mut self, id: InstanceId, events: &mut Vec<RuntimeEvent>) {
        let current = self.wish_of(id).map(|(t, _)| t.key());
        let seated = self.seated(id);
        let Some(inst) = self.get_mut(id) else { return };
        if !inst.raw_request.as_ref().is_some_and(|r| r.response.is_some() && r.complete) { return; }
        let raw = inst.raw_request.take().unwrap();
        let request = raw.request;
        if raw.response == Some(true)
            && seated
            && current == Some(request.key)
            && raw.revision == inst.raw_revision
            && raw.mode == inst.raw_mode
            && inst.rejected != Some(request.key)
        {
            let parsed = if inst.kind == EngineKind::KataGo {
                raw_net::parse_kata(&raw.text, request.size, raw.mode, request.key.node)
            } else {
                raw_net::parse_leela(&raw.text, request.size, request.key.node, request.to_play)
            };
            if let Some(view) = parsed {
                inst.raw_data = Some((request.key, view));
                events.push(RuntimeEvent::RawNet { instance: id });
            }
        }
        self.answered(id, raw.id, events);
    }

    /// Leela 0.11's stderr has no GTP ids. Each `time_left` cycle owns exactly one table,
    /// including a late table produced by the command that stopped an old position.
    fn summary(&mut self, id: InstanceId, line: &str, events: &mut Vec<RuntimeEvent>) {
        let Some(inst) = self.get_mut(id) else { return };
        let Some((_, request, table)) = inst.summaries.front_mut() else {
            return;
        };
        if !line.starts_with("=====") {
            if let Some(mut candidate) = gtp::parse_leela011_summary(line, request.size) {
                candidate.order = table.candidates.len() as u32;
                table.candidates.push(candidate);
            }
            return;
        }
        let (owner, request, table) = inst.summaries.pop_front().unwrap();
        if inst.stream == Some(owner) {
            inst.ponder_due = None;
        }
        // Keep rejected cycles in the stderr queue until their delimiter, so their late
        // rows cannot become the next request's table, but never publish their payload.
        if inst.request(owner).is_none() {
            self.pump();
            return;
        }
        events.push(RuntimeEvent::Analysis {
            instance: id,
            doc: request.key.doc,
            node: request.key.node,
            stamp: request.key.stamp,
            komi: f64::from_bits(request.key.komi_bits),
            draw_bias: request.key.draw_bias,
            rules_rev: request.key.rules_rev,
            to_play: request.to_play,
            engine_name: inst.display_name(),
            line: table,
            elapsed: request.started.elapsed(),
        });
        self.pump();
    }

    fn frame(&mut self, id: InstanceId, frame: Frame, now: Instant, events: &mut Vec<RuntimeEvent>) {
        if self.lease.as_ref().is_some_and(|l| l.instance == id) { self.expire_reading(now); }
        if self.lease.as_ref().is_some_and(|l| l.instance == id) && self.lease_frame(&frame, now, events) {
            return;
        }
        // Only the foreground process takes a numSearchThreads answer (Java `target.isCurrent()`).
        let foreground = self.foreground == Some(id);
        let Some(inst) = self.get_mut(id) else { return };
        match frame {
            Frame::Header { id: n } => {
                // The engine has consumed everything up to an analysis request: that request's
                // batch is answered even though its stream keeps going.
                if matches!(inst.waiting.get(&n), Some(Purpose::Analyze)) {
                    inst.waiting.remove(&n);
                    // The stream still wished for accepted its focus points.
                    if inst.stream == Some(n) {
                        inst.installed_from = Some(n);
                        if inst.installed_focus != inst.stream_focus {
                            inst.installed_focus = inst.stream_focus.clone();
                            events.push(RuntimeEvent::FocusConfirmed { instance: id });
                        }
                    }
                    self.answered(id, n, events);
                }
            }
            Frame::Info { id: n, line } => {
                let Some(request) = inst.request(n) else { return };
                let Some(dialect) = inst.dialect() else { return };
                events.push(RuntimeEvent::Analysis {
                    instance: id,
                    doc: request.key.doc,
                    node: request.key.node,
                    stamp: request.key.stamp,
                    komi: f64::from_bits(request.key.komi_bits),
                    draw_bias: request.key.draw_bias,
                    rules_rev: request.key.rules_rev,
                    to_play: request.to_play,
                    engine_name: inst.display_name(),
                    line: gtp::parse_info(&line, dialect, inst.category(), request.size),
                    elapsed: request.started.elapsed(),
                });
            }
            Frame::Response { id: n, ok, text } => {
                if inst.note_pda_text(&text) {
                    events.push(RuntimeEvent::CustomPda { instance: id });
                }
                let current_stream = inst.stream == Some(n);
                if current_stream && !matches!(inst.waiting.get(&n), Some(Purpose::Ponder)) {
                    inst.stream = None;
                }
                if !ok && current_stream && !matches!(inst.waiting.get(&n), Some(Purpose::Ponder)) {
                    // The header already released the Analyze fence. A rejected stream must
                    // still be recorded before pumping the same position again.
                    inst.rejected = inst.request(n).map(|request| request.key);
                    inst.requests.retain(|(request, _)| *request != n);
                    events.push(RuntimeEvent::Synced { instance: id });
                }
                // The stream that searched the installed focus points ended.
                if inst.installed_from == Some(n) {
                    inst.installed_from = None;
                    if !inst.installed_focus.is_empty() {
                        inst.installed_focus.clear();
                        events.push(RuntimeEvent::FocusConfirmed { instance: id });
                    }
                }
                for (param, value) in inst.param_writes.remove(&n).filter(|_| ok).into_iter().flatten() {
                    if inst.kata_params.set(param, value) {
                        events.push(RuntimeEvent::KataParams { instance: id });
                    }
                }
                if let Some(side) = inst.pda_side_writes.remove(&n).filter(|_| ok) {
                    if inst.pda_side.is_some() {
                        inst.pda_side = Some(side);
                    }
                }
                let read = inst.param_reads.remove(&n).filter(|_| ok);
                if let Some((param, value)) = read.zip(text.trim().parse::<f64>().ok().filter(|v| v.is_finite())) {
                    inst.kata_params.set(param, value);
                    if matches!(inst.waiting.get(&n), Some(Purpose::Setup)) {
                        inst.kata_params.reads += 1;
                    }
                    events.push(RuntimeEvent::KataParams { instance: id });
                }
                if let Some(request) = inst.thread_requests.remove(&n) {
                    let payload = text.trim();
                    let result = if !foreground {
                        Err("KataGo process or foreground selection changed".to_string())
                    } else if !ok {
                        Err(format!("KataGo rejected numSearchThreads: {payload}"))
                    } else if let Some(threads) = request.set {
                        inst.threads_overridden = true;
                        Ok(threads)
                    } else {
                        payload
                            .parse::<u32>()
                            .ok()
                            .filter(|v| (1..=1024).contains(v))
                            .ok_or_else(|| format!("Invalid KataGo numSearchThreads response: {payload}"))
                    };
                    if let Ok(threads) = result {
                        inst.threads_confirmed = Some(threads);
                    }
                    events.push(RuntimeEvent::SearchThreads { instance: id, ticket: request.ticket, result });
                }
                let mut pda_answer = false;
                match inst.waiting.remove(&n) {
                    Some(Purpose::Name) => {
                        if !ok {
                            let failure = inst.failure(format!("name: {text}"));
                            events.push(self.fail(id, failure));
                            return;
                        }
                        (inst.kind, inst.no_analyze) = classify(&text);
                        inst.gtp_name = text;
                    }
                    Some(Purpose::Version) => inst.version = text,
                    Some(Purpose::FocusProbe) => {
                        let args = inst.focus_probe.take().map(|(_, a)| a).unwrap_or_default();
                        let payload = text.trim();
                        inst.focus = if ok {
                            FocusCapability::Supported
                        } else if payload.eq_ignore_ascii_case("unknown analyze option focus")
                            || payload == format!("Could not parse analyze arguments or arguments out of range: '{args}'")
                        {
                            FocusCapability::Unsupported
                        } else {
                            FocusCapability::Failed
                        };
                    }
                    Some(Purpose::ListCommands) => {
                        inst.commands = text
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                        self.boot_setup(id);
                    }
                    Some(Purpose::Sync) if !ok => {
                        // The engine refused part of the position: its board is unknown now, the
                        // analysis requested after it in the same batch is not for the position
                        // it names, and this position is not retried until another one is wished.
                        inst.board = None;
                        inst.rejected = inst.syncing;
                        inst.requests.retain(|(m, _)| *m < n);
                        inst.raw_data = None;
                        events.push(RuntimeEvent::Synced { instance: id });
                        self.game_position_refused(id, n, &text, events);
                    }
                    Some(Purpose::SetRules) if !ok => {
                        if let Some(r) = inst.rules_request.as_mut() {
                            r.outcome = RulesOutcome::Failed("OPERATION_REJECTED");
                        }
                        events.push(RuntimeEvent::Rules { instance: id });
                    }
                    Some(Purpose::GetRules) => {
                        // An entry without a 引擎类别 takes the one its engine reports, once.
                        let detected = if ok && inst.profile.category.is_none() { CategoryChoice::detect(&text) } else { None };
                        if let Some(choice) = detected {
                            inst.profile.category = Some(choice);
                            events.push(RuntimeEvent::Category { instance: id, profile: inst.profile.id.clone(), choice });
                        }
                        // A Gomoku or Caro engine's rules are no KataGo rules.
                        let go = inst.category().is_go();
                        if ok && inst.category() == EngineCategory::Gomoku {
                            inst.reported_rule = super::dialect::reported_basic_rule(&text).or(inst.reported_rule);
                        }
                        let observed = if ok && go { KataRules::parse(&text) } else { None };
                        // Rules whose asker stopped waiting, taken after all: the engine is set
                        // back to the ones it held, and is known by those meanwhile.
                        let back = inst.rules_restore.take().filter(|back| observed.as_ref().is_some_and(|o| o != back));
                        if back.is_none() {
                            if let Some(r) = inst.rules_request.as_mut().filter(|r| r.outcome == RulesOutcome::Pending) {
                                r.outcome = match &observed {
                                    None => RulesOutcome::Failed("UNCONFIRMED"),
                                    Some(o) if *o == r.rules => RulesOutcome::Confirmed,
                                    Some(_) => RulesOutcome::Failed("TARGET_MISMATCH"),
                                };
                            }
                            if observed.is_some() {
                                inst.confirmed_rules = observed;
                            }
                            events.push(RuntimeEvent::Rules { instance: id });
                        }
                        let deferred = inst.deferred_rules.take().filter(|_| go);
                        let probe = std::mem::take(&mut inst.deferred_probe) && go;
                        if let Some(rules) = &deferred {
                            self.send(id, &format!("kata-set-rules {}", rules.to_gtp_argument()), Purpose::Setup);
                            self.send(id, "kata-get-rules", Purpose::GetRules);
                        }
                        if probe {
                            self.send_focus_probe(id);
                        }
                        if let Some(back) = &back {
                            self.send(id, &format!("kata-set-rules {}", back.to_gtp_argument()), Purpose::Setup);
                            self.send(id, "kata-get-rules", Purpose::GetRules);
                            // The seat's wish waits for the engine to have them again.
                            self.fence_last(id);
                        }
                        // The engine is ready once these are answered too.
                        let inst = self.get_mut(id).unwrap();
                        if (deferred.is_some() || probe) && inst.ready_fence.is_some() {
                            inst.ready_fence = inst.next_id.checked_sub(1);
                        }
                    }
                    Some(Purpose::RawNet) => {
                        if let Some(raw) = inst.raw_request.as_mut().filter(|r| r.id == n) {
                            raw.response = Some(ok);
                            if inst.kind == EngineKind::KataGo || !text.is_empty() || !ok {
                                raw.text = text;
                                raw.complete = true;
                            }
                        }
                        self.finish_raw(id, events);
                        return;
                    }
                    Some(purpose @ (Purpose::Game | Purpose::Genmove)) => {
                        self.game_answer(id, n, matches!(purpose, Purpose::Genmove), ok, text, events);
                    }
                    // The two queries count even when refused, so the engine still becomes
                    // ready; their bodies were read above.
                    Some(Purpose::GetPda) | Some(Purpose::GetPdaCap) => {
                        inst.pda_queries = inst.pda_queries.saturating_sub(1);
                        pda_answer = true;
                    }
                    _ => {}
                }
                if pda_answer {
                    self.custom_pda_after_startup(id, events);
                }
                let Some(inst) = self.get_mut(id) else { return };
                if inst.ready_fence == Some(n) {
                    inst.phase = Phase::Ready;
                    inst.ready_fence = None;
                    events.push(RuntimeEvent::Ready { instance: id });
                    if self.seated(id) {
                        self.pump_seat(id);
                    }
                }
                self.answered(id, n, events);
            }
        }
    }

    fn answered(&mut self, id: InstanceId, n: u64, events: &mut Vec<RuntimeEvent>) {
        let Some(inst) = self.get_mut(id) else { return };
        if inst.fence != Some(n) {
            return;
        }
        inst.fence = None;
        if inst.board.is_some() {
            if !inst.synced {
                events.push(RuntimeEvent::Synced { instance: id });
            }
            inst.synced = true;
        }
        if self.seated(id) {
            self.pump_seat(id);
        }
    }

    /// After `list_commands`: komi, board size, the profile's initial commands, start-up rules
    /// and the rules query; the answer to the last of them marks the engine ready. The `komi`
    /// channel and the start-up rules follow the entry's 引擎类别 ([`EngineCategory`]).
    fn boot_setup(&mut self, id: InstanceId) {
        let Some(inst) = self.get_mut(id) else { return };
        let boot = inst.boot.take().unwrap_or(Bootstrap {
            komi: 7.5,
            game_type: GameType::Go,
            draw_bias: 0,
            rules: None,
            pda: None,
            pda_side: None,
            wrn: None,
            leela_options: Vec::new(),
            custom_pda: CustomPdaSettings::default(),
        });
        inst.custom_pda = boot.custom_pda.clone();
        let (w, h) = (inst.profile.width.max(1), inst.profile.height.max(1));
        let category = inst.category();
        let komi = category.komi(boot.game_type, boot.komi, boot.draw_bias);
        let mut cmds = vec![format!("komi {}", komi.text())];
        cmds.push(if w == h || !inst.has("rectangular_boardsize") {
            format!("boardsize {w}")
        } else {
            format!("rectangular_boardsize {w} {h}")
        });
        cmds.extend(
            inst.profile
                .initial_command
                .split(';')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_string),
        );
        // `setLeelaSaiEnginePara`, once the engine is known not to be KataGo.
        if inst.takes_lz_options() {
            cmds.extend(boot.leela_options.iter().filter_map(|(o, v)| o.command(v)));
            inst.lz_visits = sent_visits(&boot.leela_options);
        }
        let katago = inst.kind == EngineKind::KataGo;
        // `setKataEnginePara`: the 激进度 side (this product's, for a Go or not yet identified
        // engine only: KataGomo refuses it), the auto-loaded PDA, the launch threads, then the
        // auto-loaded WRN.
        let set_param = katago && inst.has("kata-set-param");
        let pda_engine = inst.gtp_name.starts_with("KataGoPda");
        if let Some(side) = boot.pda_side.filter(|_| set_param && !pda_engine && category.is_go()) {
            cmds.push(pda_side_command(side));
            inst.pda_side = Some(None);
        }
        if let Some(pda) = boot.pda.filter(|_| set_param && !pda_engine) {
            cmds.push(format!("kata-set-param {} {pda}", KataParam::Pda.gtp_name()));
        }
        if katago {
            let threads = inst.launch_threads;
            if threads > 0 {
                cmds.push(format!("kata-set-param numSearchThreads {threads}"));
            }
        }
        if let Some(wrn) = boot.wrn.filter(|_| set_param) {
            cmds.push(format!("kata-set-param {} {wrn}", KataParam::Wrn.gtp_name()));
        }
        if let Some(configuration) = &inst.profile.gtp_configuration {
            if configuration.protocol == "zengtp-config" && !configuration.profile.is_empty() {
                if let Ok(json) = serde_json::to_string(&configuration.profile) {
                    cmds.push(format!("zengtp_config_set {json}"));
                }
            }
        }
        // An engine not identified yet that starts on a Gomoku record gets the KataGo start-up
        // rules and the focus probe only once it reports Go rules.
        let await_category = inst.profile.category.is_none() && boot.game_type != GameType::Go && inst.has("kata-get-rules");
        if katago && inst.has("kata-set-rules") {
            if let Some(r) = boot.rules.filter(|_| category.is_go()) {
                if await_category {
                    inst.deferred_rules = Some(r);
                } else {
                    cmds.push(format!("kata-set-rules {}", r.to_gtp_argument()));
                }
            }
        }
        let get_rules = katago && inst.has("kata-get-rules");
        let get_params = katago && inst.has("kata-get-param");
        for c in cmds {
            self.send(id, &c, Purpose::Setup);
        }
        if get_rules {
            self.send(id, "kata-get-rules", Purpose::GetRules);
        }
        // `readKataParameters`: the toolbar shows what the engine holds once it is ready.
        if get_params {
            for param in [KataParam::Pda, KataParam::Wrn] {
                self.send(id, &format!("kata-get-param {}", param.gtp_name()), Purpose::Setup);
            }
        }
        // `getpda` / `getdympdacap`: only a `KataGoPda` engine speaks them (`Leelaz.isCheckingPda`).
        // 自动套用 follows their answers, not the check box's literal claim.
        if pda_engine {
            self.send(id, "getpda", Purpose::GetPda);
            self.send(id, "getdympdacap", Purpose::GetPdaCap);
            self.get_mut(id).unwrap().pda_queries = 2;
        }
        // 选点重点研究's capability probe (`Leelaz.startMoveFocusProbe…`), part of every start-up
        // so neither a paused start nor an engine switch skips it.
        if katago && category.is_go() {
            if await_category {
                self.get_mut(id).unwrap().deferred_probe = true;
            } else {
                self.send_focus_probe(id);
            }
        }
        let inst = self.get_mut(id).unwrap();
        inst.ready_fence = inst.next_id.checked_sub(1);
        inst.board = None;
    }

    /// The focus probe: an empty-board analysis with a zero-probability focus, stopped at once.
    /// Its lines are attributed to no request.
    fn send_focus_probe(&mut self, id: InstanceId) {
        if !self.get(id).is_some_and(|i| !i.no_analyze && i.has("kata-analyze")) {
            return;
        }
        let interval = self.get(id).map_or(self.interval_centisec, |i| self.interval_of(i));
        let args = format!("{interval} rootInfo true focus pass 0");
        if let Some(n) = self.send(id, &format!("kata-analyze {args}"), Purpose::FocusProbe) {
            self.get_mut(id).unwrap().focus_probe = Some((n, args));
        }
        self.send(id, "stop", Purpose::Setup);
    }

    // -------------------------------------------------------------------- foreground lease

    fn leased(&self, id: InstanceId) -> bool {
        self.lease.as_ref().is_some_and(|l| l.instance == id)
    }

    /// Whether instance `id` is starting or a task holds it ([`Self::task_holds`]; Java
    /// `Leelaz.zhiziConnectionBusy`: starting, a GMA reservation, exclusive GTP work).
    pub fn occupied(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.phase == Phase::Starting) || self.task_holds(id)
    }

    /// Whether a task holds instance `id`: the foreground lease, a play mode, a match, HumanSL,
    /// ReadBoard GMA or 野狐 AI 直连, or Web 试下 driving the foreground engine.
    pub fn task_holds(&self, id: InstanceId) -> bool {
        self.leased(id) || self.in_game(id) || (self.foreground == Some(id) && self.application_exclusive)
    }

    /// Whether the foreground engine can be borrowed now (`previewForegroundAnalysisLeaseAvailability`).
    pub fn lease_availability(&self) -> LeaseAvailability {
        // Java's mode order is play, HumanSL, then ordinary foreground availability.
        if self.games.iter().any(|g| Some(g.id) != self.human_sl_restore && !g.readboard_gma()) {
            return LeaseAvailability::PlayMode;
        }
        if self.human_sl { return LeaseAvailability::HumanSlGame; }
        if self.foreground.and_then(|id| self.get(id)).is_none() {
            return LeaseAvailability::NoForegroundEngine;
        }
        if self.application_exclusive {
            return LeaseAvailability::ApplicationExclusive;
        }
        self.exclusive_gtp_availability()
    }

    /// The foreground engine's own state for a direct GTP use, whatever mode runs
    /// (`previewExclusiveGtpLeaseAvailability`, which the toolbar's 广度 follows).
    pub fn exclusive_gtp_availability(&self) -> LeaseAvailability {
        let Some(inst) = self.foreground.and_then(|id| self.get(id)) else {
            return LeaseAvailability::NoForegroundEngine;
        };
        if inst.unrestored.is_some() {
            LeaseAvailability::EngineStateUnrestored
        } else if self.readboard_gma || self.games.iter().any(|g| g.readboard_gma()) {
            LeaseAvailability::ReadBoardGma
        } else if inst.phase != Phase::Ready {
            LeaseAvailability::EngineNotReady
        } else if inst.kind != EngineKind::KataGo {
            LeaseAvailability::NotKatago
        } else if !LEASE_COMMANDS.iter().all(|c| inst.has(c)) {
            LeaseAvailability::MissingCapability
        } else if self.lease.is_some() {
            LeaseAvailability::ExistingLease
        } else {
            LeaseAvailability::Available
        }
    }

    /// How giving instance `id` back failed, while it stays unrestored.
    pub fn unrestored(&self, id: InstanceId) -> Option<LeaseFailure> {
        self.get(id)?.unrestored
    }

    pub fn analysis_progress_accepted(&mut self, id: InstanceId, total: u64) {
        if let Some(io) = self.get_mut(id).and_then(|i| i.io.as_mut()) {
            io.analysis_progress_accepted(total);
        }
    }

    /// Whether instance `id` holds the position wished for its seat now: ready, no sync in
    /// flight, its board known and nothing left to send for the wish.
    pub fn holds_wish(&self, id: InstanceId) -> bool {
        let Some(inst) = self.get(id) else { return false };
        if inst.phase != Phase::Ready || inst.fence.is_some() || inst.board.is_none() {
            return false;
        }
        self.wish_of(id).is_none_or(|(target, _)| sync_commands(inst, target).0.is_empty())
    }

    /// Whether instance `id` refused the position wished for its seat now.
    pub fn sync_refused(&self, id: InstanceId) -> bool {
        let Some(inst) = self.get(id) else { return false };
        inst.rejected.is_some() && self.wish_of(id).is_some_and(|(target, _)| inst.rejected == Some(target.key()))
    }

    /// Instance `id` refused the position it was being restored to after an automatic restart
    /// (Java's failed restore round): it is left unrestored and follows no wish until restarted.
    pub fn restore_failed(&mut self, id: InstanceId) {
        self.stop_stream(id);
        if let Some(inst) = self.get_mut(id) {
            inst.unrestored = Some(LeaseFailure::RestoreFailed);
        }
    }

    /// Takes the foreground engine over (`acquireForegroundAnalysisLease`): `stop`, then its rules
    /// are captured; it does not follow its wish until given back. Searches may start after
    /// [`RuntimeEvent::LeaseReady`].
    pub fn begin_lease(&mut self) -> Result<u64, LeaseAvailability> {
        match self.lease_availability() {
            LeaseAvailability::Available => {}
            other => return Err(other),
        }
        let id = self.foreground.expect("an available lease has a foreground engine");
        let Some(n) = self.send(id, "stop", Purpose::Lease) else {
            return Err(LeaseAvailability::EngineNotReady);
        };
        let lease = self.next_lease;
        self.next_lease += 1;
        self.lease = Some(Lease {
            id: lease,
            instance: id,
            step: LeaseStep::InitialStop(n),
            deadline: Some(Instant::now() + LEASE_ACK),
            captured_rules: None,
            rules_changed: false,
            releasing: false,
            restore_failed: false,
            search: None,
            reading: None,
            reading_permit: None,
            retire: false,
            overview: None,
        });
        Ok(lease)
    }

    /// Install the import deadline before releasing the lock taken to borrow the engine.
    /// Manual reading uses the same revocation guard but has no absolute deadline.
    pub(crate) fn limit_reading(&mut self, lease: u64, deadline: Instant) {
        if let Some(l) = self.lease.as_mut().filter(|l| l.id == lease && !l.releasing) {
            let permit = l.reading_permit.get_or_insert_with(ReadingPermit::new);
            let _ = permit.0.deadline.set(deadline);
            self.expire_reading(Instant::now());
        }
    }

    fn active_reading_deadline(&self) -> Option<Instant> {
        self.lease.as_ref().filter(|l| !l.releasing)?.reading_permit.as_ref()?.deadline()
    }

    fn expire_reading(&mut self, now: Instant) -> bool {
        let now = now.max(Instant::now());
        if self.active_reading_deadline().is_some_and(|deadline| now >= deadline) {
            self.end_lease_at(self.lease.as_ref().unwrap().id, now);
            true
        } else {
            false
        }
    }

    /// Whether lease `lease` is still out (neither given back nor lost).
    pub fn lease_alive(&self, lease: u64) -> bool {
        self.lease.as_ref().is_some_and(|l| l.id == lease)
    }

    /// The engine lease `lease` borrowed, while it is out.
    pub fn lease_instance(&self, lease: u64) -> Option<InstanceId> {
        self.lease.as_ref().filter(|l| l.id == lease).map(|l| l.instance)
    }

    /// The `kata-get-rules` answer lease `lease` captured from the engine it took (Java
    /// `sharedForegroundOriginalRules`), once captured.
    pub fn lease_captured_rules(&self, lease: u64) -> Option<String> {
        self.lease.as_ref().filter(|l| l.id == lease)?.captured_rules.clone()
    }

    /// The rule command a borrowed Gomoku engine needs for `target`'s record, noted as given; its
    /// seat's own record rule goes back with the next sync once the lease ends.
    fn lease_rule_command(&mut self, id: InstanceId, target: &Target) -> Option<String> {
        let inst = self.get_mut(id)?;
        let command = inst.category().rule_command(&target.record).filter(|c| inst.rule_command != Some(*c))?;
        inst.rule_command = Some(command);
        Some(command.to_string())
    }

    /// Whether lease `lease` is ready for a search. A failed 整盘速览 attempt is not: it reports
    /// the finished search's result before its failure, and nothing more is written until the
    /// engine is given back.
    pub fn lease_idle(&self, lease: u64) -> bool {
        self.lease.as_ref().is_some_and(|l| {
            l.id == lease
                && l.step == LeaseStep::Idle
                && !l.releasing
                && !l.overview.as_ref().is_some_and(|o| o.failed)
        })
    }

    /// A finite search of `target` on the borrowed engine: its position, `rules` (a
    /// `kata-set-rules` argument) when given, then `kata-analyze … 1 maxmoves 1 rootInfo true`
    /// stopped once the root has `visits` visits. Everything is written at once. A Gomoku or Caro
    /// engine takes its dialect's rule command instead of `rules` and no `rootInfo`.
    pub fn lease_search(&mut self, lease: u64, target: &Target, visits: u64, rules: Option<&str>) -> bool {
        let id = match self.lease.as_ref() {
            Some(l) => l.instance,
            None => return false,
        };
        let Some(category) = self.get(id).map(Instance::category) else { return false };
        let rules = rules.filter(|_| category.is_go());
        // Rules are changed only when the engine's own can be put back.
        if !self.lease_idle(lease) || self.lease.as_ref().unwrap().reading.is_some()
            || (rules.is_some() && self.lease.as_ref().is_some_and(|l| l.captured_rules.is_none()))
        {
            return false;
        }
        let Some(inst) = self.get(id) else { return false };
        let (mut commands, board) = sync_commands(inst, target);
        commands.extend(self.lease_rule_command(id, target));
        self.get_mut(id).unwrap().board = Some(board);
        for c in commands {
            self.send(id, &c, Purpose::Lease);
        }
        if let Some(r) = rules {
            self.send(id, &format!("kata-set-rules {r}"), Purpose::Lease);
        }
        let to_play = target.record.node(target.node).to_play;
        let Some(n) = self.send(id, &lease_analyze_command(to_play, category), Purpose::Lease) else {
            return false;
        };
        let l = self.lease.as_mut().unwrap();
        l.rules_changed |= rules.is_some();
        l.step = LeaseStep::Search;
        let now = Instant::now();
        l.deadline = Some(now + LEASE_ACK);
        l.search = Some(LeaseSearch {
            analyze: n,
            request: Request {
                key: target.key(),
                to_play,
                size: target.record.size,
                started: now,
            },
            target_visits: visits,
            best: None,
            failed: false,
            last_activity: now,
        });
        true
    }

    /// 整盘速览's search of `target` on a borrowed 智子 engine (Java `usesManualZhiziOverview`), the
    /// same search as [`Self::lease_search`] written another way: the lease's first position is
    /// rebuilt and later ones are played forward when they can be; replayed moves are written up
    /// to [`OVERVIEW_WINDOW`] unanswered, any other setup alone, and the search once all of it is
    /// answered (`sendNextSharedForegroundSetupCommand`). `rules` are written when the engine does
    /// not hold them from this lease already. A refused setup fails the search
    /// ([`RuntimeEvent::LeaseSearchFailed`]).
    pub fn lease_overview_search(&mut self, lease: u64, target: &Target, visits: u64, rules: Option<&str>) -> bool {
        let id = match self.lease.as_ref() {
            Some(l) => l.instance,
            None => return false,
        };
        let Some(category) = self.get(id).map(Instance::category) else { return false };
        let rules = rules.filter(|_| category.is_go());
        if !self.lease_idle(lease) || self.lease.as_ref().unwrap().reading.is_some()
            || (rules.is_some() && self.lease.as_ref().is_some_and(|l| l.captured_rules.is_none()))
        {
            return false;
        }
        let l = self.lease.as_ref().unwrap();
        let (positioned, held) = l
            .overview
            .as_ref()
            .map_or((false, None), |o| (o.positioned, o.rules.clone()));
        let Some(inst) = self.get(id) else { return false };
        let forward = inst
            .board
            .as_ref()
            .filter(|_| positioned)
            .and_then(|have| forward_plays(have, target, target.komi_for(category).value()));
        let (mut commands, board) = forward.unwrap_or_else(|| rebuild_commands(inst, target));
        commands.extend(self.lease_rule_command(id, target));
        let rules = rules.filter(|r| held.as_deref() != Some(*r));
        if let Some(r) = rules {
            commands.push(format!("kata-set-rules {r}"));
        }
        let to_play = target.record.node(target.node).to_play;
        let now = Instant::now();
        self.get_mut(id).unwrap().board = Some(board);
        let l = self.lease.as_mut().unwrap();
        l.rules_changed |= rules.is_some();
        l.step = LeaseStep::Setup;
        let ov = l.overview.get_or_insert_with(Overview::default);
        if let Some(r) = rules {
            ov.rules = Some(r.to_string());
        }
        ov.positioned = true;
        ov.pending = commands.into();
        ov.prepared = Some(Prepared {
            command: lease_analyze_command(to_play, category),
            request: Request {
                key: target.key(),
                to_play,
                size: target.record.size,
                started: now,
            },
            target_visits: visits,
        });
        ov.in_flight.clear();
        ov.failed = false;
        ov.follow = None;
        let mut events = Vec::new();
        self.lease_overview_pump(now, &mut events);
        self.pending.append(&mut events);
        true
    }

    /// The position 整盘速览's search in flight may continue with (`None`: none). Reaching its
    /// visits, the moves to it replace `stop` when it lies forward on the same board under the
    /// same rules revision (`GtpAnalysisProtocol.advanceCommand`): up to [`OVERVIEW_WINDOW`]
    /// moves are written together with its search; further ahead only the first move is, and
    /// the rest is set up as a replay once that move and the finished stream were answered. The
    /// finished search is published once its stream ended and the first move was answered, as a
    /// [`RuntimeEvent::LeaseResult`] that says it `continued`. Any other position, or none, ends
    /// the search with `stop`.
    pub fn lease_overview_follow(&mut self, lease: u64, follow: Option<Target>) {
        if let Some(ov) = self
            .lease
            .as_mut()
            .filter(|l| l.id == lease && !l.releasing && l.reading.is_none())
            .and_then(|l| l.overview.as_mut())
        {
            ov.follow = follow;
        }
    }

    /// Takes back 整盘速览's searches of lease `lease` that are not written yet: the position its
    /// search in flight follows ([`Self::lease_overview_follow`]), and the search a setup or the
    /// replay to a position further ahead waits to write. That attempt ends as failed once the
    /// answers in flight are in ([`RuntimeEvent::LeaseSearchFailed`]); a search in flight stops
    /// at its visits.
    pub fn lease_overview_withdraw(&mut self, lease: u64) {
        if let Some(ov) = self
            .lease
            .as_mut()
            .filter(|l| l.id == lease && !l.releasing && l.reading.is_none())
            .and_then(|l| l.overview.as_mut())
        {
            ov.follow = None;
            if ov.prepared.take().is_some() {
                ov.failed = true;
            }
        }
    }

    /// Writes 整盘速览's setup as far as the window allows, then its search once every setup
    /// command is answered. A refused or unwritten setup, or the engine being given back, ends
    /// the attempt once nothing is in flight.
    fn lease_overview_pump(&mut self, now: Instant, events: &mut Vec<RuntimeEvent>) {
        loop {
            if self.expire_reading(now) { return; }
            let l = self.lease.as_mut().unwrap();
            let (lease, id, releasing) = (l.id, l.instance, l.releasing);
            let ov = l.overview.as_mut().unwrap();
            if ov.failed || releasing {
                if !ov.in_flight.is_empty() {
                    return;
                }
                // A refused setup, or one given up before all of it was written, leaves what the
                // engine holds unknown: the next search, or giving the engine back, rebuilds it.
                let unknown = ov.failed || !ov.pending.is_empty();
                ov.pending.clear();
                ov.prepared = None;
                if unknown {
                    ov.positioned = false;
                    ov.rules = None;
                }
                l.step = LeaseStep::Idle;
                l.deadline = None;
                if unknown && l.reading.is_none() {
                    if let Some(inst) = self.get_mut(id) {
                        inst.board = None;
                    }
                }
                if releasing {
                    self.lease_final_stop();
                } else {
                    events.push(RuntimeEvent::LeaseSearchFailed { lease });
                }
                return;
            }
            if let Some(next) = ov.pending.front() {
                let check = if next.starts_with("play ") {
                    SetupCheck::Play
                } else if l.reading.is_some() && next == reading::CLOUD_PROBE {
                    SetupCheck::ReadingProbe
                } else if l.reading.is_some() && next == reading::GET_HISTORY {
                    SetupCheck::ReadingHistory
                } else if l.reading.is_some() && next == "kata-get-rules" {
                    SetupCheck::ReadingRules
                } else if l.reading.is_some() && next == "get_komi" {
                    SetupCheck::ReadingKomi
                } else {
                    SetupCheck::Ack
                };
                let replay = check == SetupCheck::Play;
                let window = if replay { OVERVIEW_WINDOW } else { 1 };
                // A non-move waits for everything before it and holds everything after it.
                if ov.in_flight.len() >= window
                    || ov.in_flight.front().is_some_and(|&(_, earlier)| !replay || earlier != SetupCheck::Play)
                {
                    return;
                }
                let command = ov.pending.pop_front().unwrap();
                if let Some(reading) = l.reading.as_mut() {
                    reading.restore_history |= command == reading::KEEP_HISTORY;
                    l.rules_changed |= command.starts_with("kata-set-rules ");
                    if command.starts_with("boardsize ") || command.starts_with("rectangular_boardsize ") {
                        // This temporary board must never be the base of an incremental restore.
                        self.get_mut(id).unwrap().board = None;
                    }
                }
                let sent = self.send_lease_position(id, &command);
                let l = self.lease.as_mut().unwrap();
                let ov = l.overview.as_mut().unwrap();
                match sent {
                    Some(n) => {
                        ov.in_flight.push_back((n, check));
                        l.deadline = Some(now + LEASE_ACK);
                    }
                    None => ov.failed = true,
                }
                continue;
            }
            if !ov.in_flight.is_empty() {
                return;
            }
            let Some(prepared) = ov.prepared.take() else { return };
            let sent = self.send_lease_position(id, &prepared.command);
            let l = self.lease.as_mut().unwrap();
            let Some(n) = sent else {
                l.overview.as_mut().unwrap().failed = true;
                continue;
            };
            l.step = LeaseStep::Search;
            l.deadline = Some(now + LEASE_ACK);
            l.search = Some(LeaseSearch {
                analyze: n,
                request: Request {
                    started: now,
                    ..prepared.request
                },
                target_visits: prepared.target_visits,
                best: None,
                failed: false,
                last_activity: now,
            });
            return;
        }
    }

    /// 整盘速览's search reached its visits: when it may continue with the position it follows,
    /// the first move there ends the finished search (KataGo ends an analysis before it reads the
    /// next command). Within [`OVERVIEW_WINDOW`] moves the rest and that position's search are
    /// written with it; further ahead they wait to be set up as a replay
    /// ([`Self::lease_overview_resolve`]). `false`: it is stopped instead.
    fn lease_overview_advance(&mut self, now: Instant) -> bool {
        let l = self.lease.as_mut().unwrap();
        let id = l.instance;
        let (Some(ov), Some(search)) = (l.overview.as_mut(), l.search.as_ref()) else {
            return false;
        };
        if l.releasing {
            return false;
        }
        let Some(follow) = ov.follow.take() else { return false };
        let visits = search.target_visits;
        if follow.rules_rev != search.request.key.rules_rev {
            return false;
        }
        let category = self.get(id).map_or(EngineCategory::Go, Instance::category);
        let Some((mut plays, board)) = self
            .get(id)
            .and_then(|i| i.board.as_ref())
            .and_then(|have| forward_plays(have, &follow, follow.komi_for(category).value()))
            .filter(|(plays, _)| !plays.is_empty())
        else {
            return false;
        };
        let Some(play) = self.send(id, &plays[0], Purpose::Lease) else {
            return false;
        };
        let to_play = follow.record.node(follow.node).to_play;
        let request = Request {
            key: follow.key(),
            to_play,
            size: follow.record.size,
            started: now,
        };
        let next = if plays.len() <= OVERVIEW_WINDOW {
            let mut written = true;
            for p in &plays[1..] {
                written &= self.send(id, p, Purpose::Lease).is_some();
            }
            let analyze = self.send(id, &lease_analyze_command(to_play, category), Purpose::Lease);
            Ok(LeaseSearch {
                // GTP ids start at 1: an unwritten search matches no answer.
                analyze: analyze.unwrap_or(0),
                request,
                target_visits: visits,
                best: None,
                failed: !written || analyze.is_none(),
                last_activity: now,
            })
        } else {
            plays.remove(0);
            Err(Prepared {
                command: lease_analyze_command(to_play, category),
                request,
                target_visits: visits,
            })
        };
        self.get_mut(id).unwrap().board = Some(board);
        let l = self.lease.as_mut().unwrap();
        let finished = l.search.take().unwrap();
        l.step = LeaseStep::Advance {
            finished: finished.analyze,
            play,
            ended: false,
            acked: None,
        };
        l.deadline = Some(now + LEASE_STOP_ACK);
        let ov = l.overview.as_mut().unwrap();
        ov.finished = Some(finished);
        match next {
            Ok(search) => l.search = Some(search),
            Err(prepared) => {
                ov.pending = plays.into();
                ov.prepared = Some(prepared);
            }
        }
        true
    }

    /// An advance once both of its boundaries arrived. The finished search is published — also
    /// when the move was refused, as the engine's board is still the finished position — and
    /// the next search goes on, or the rest of its replay is set up first; a refused move fails
    /// the attempt and its search is stopped unpublished. While the engine is being given back
    /// nothing is published.
    fn lease_overview_resolve(&mut self, now: Instant, events: &mut Vec<RuntimeEvent>) {
        let l = self.lease.as_mut().unwrap();
        let LeaseStep::Advance {
            ended: true,
            acked: Some(accepted),
            ..
        } = l.step
        else {
            return;
        };
        let lease = l.id;
        let finished = l.overview.as_mut().unwrap().finished.take();
        let Some(search) = l.search.as_mut() else {
            // The replay to the next position is still to be written.
            if !l.releasing {
                let published = finished.and_then(|f| lease_result(lease, f, accepted));
                if published.is_none() && accepted {
                    events.push(RuntimeEvent::LeaseSearchFailed { lease });
                }
                events.extend(published);
            }
            l.overview.as_mut().unwrap().failed |= !accepted;
            l.step = LeaseStep::Setup;
            l.deadline = None;
            return self.lease_overview_pump(now, events);
        };
        if l.releasing || !accepted {
            search.failed = true;
        }
        if l.releasing {
            return self.lease_stop_search(now);
        }
        let published = finished.and_then(|f| lease_result(lease, f, accepted));
        let found = published.is_some();
        events.extend(published);
        if !accepted {
            // The refused move left nothing to search: the attempt fails once it is stopped.
            return self.lease_stop_search(now);
        }
        if !found {
            events.push(RuntimeEvent::LeaseSearchFailed { lease });
        }
        l.step = LeaseStep::Search;
        l.deadline = Some(search.last_activity + LEASE_ACK);
        // Its reports may already have reached the visits while the boundaries were awaited.
        if search
            .best
            .as_ref()
            .is_some_and(|b| reported_visits(b) >= search.target_visits)
            && !self.lease_overview_advance(now)
        {
            self.lease_stop_search(now);
        }
    }

    /// Gives the engine back (`endForegroundAnalysisLease`): a search is stopped, then `stop`,
    /// the captured rules, the seat's position and `name`; [`RuntimeEvent::LeaseEnded`] tells
    /// how it went.
    pub fn end_lease(&mut self, lease: u64) {
        self.end_lease_at(lease, Instant::now());
    }

    fn end_lease_at(&mut self, lease: u64, now: Instant) {
        let Some(l) = self.lease.as_mut().filter(|l| l.id == lease && !l.releasing) else {
            return;
        };
        l.releasing = true;
        if let Some(permit) = &l.reading_permit { permit.revoke(); }
        match l.step {
            LeaseStep::Idle => self.lease_final_stop_at(now),
            LeaseStep::Search => self.lease_stop_search(now),
            // Skipped adapter writes produce no response. The same transport's ordered stop
            // fences whatever did leave the queue before the revocation.
            LeaseStep::Setup if l.reading.is_some() => self.lease_final_stop_at(now),
            // The step in flight continues the release when answered.
            _ => {}
        }
    }

    /// `stop` ends the search; its answer is awaited `REMOTE_GTP_STOP_ACK_TIMEOUT_MILLIS` from `now`.
    fn lease_stop_search(&mut self, now: Instant) {
        let id = self.lease.as_ref().unwrap().instance;
        let n = self.send(id, "stop", Purpose::Lease);
        let l = self.lease.as_mut().unwrap();
        match n {
            Some(n) => {
                l.step = LeaseStep::SearchStop(n);
                l.deadline = Some(now + LEASE_STOP_ACK);
            }
            None if l.reading.is_some() => {
                let mut events = Vec::new();
                self.lease_failed(LeaseFailure::FinalStopError, &mut events);
                self.pending.append(&mut events);
            }
            None => {
                l.step = LeaseStep::Idle;
                l.deadline = None;
            }
        }
    }

    fn lease_final_stop(&mut self) {
        self.lease_final_stop_at(Instant::now());
    }

    fn lease_final_stop_at(&mut self, now: Instant) {
        let id = self.lease.as_ref().unwrap().instance;
        match self.send(id, "stop", Purpose::Lease) {
            Some(n) => {
                let l = self.lease.as_mut().unwrap();
                l.step = LeaseStep::FinalStop(n);
                l.deadline = Some(now + LEASE_ACK);
            }
            None => {
                let mut events = Vec::new();
                self.lease_failed(LeaseFailure::FinalStopError, &mut events);
                self.pending.append(&mut events);
            }
        }
    }

    /// After the final `stop`: the captured rules when a search changed them, the position the
    /// seat wishes, then `name` to confirm the engine answers in order.
    fn lease_restore(&mut self) {
        let (id, rules, restore_history, reading) = {
            let l = self.lease.as_ref().unwrap();
            (l.instance, l.captured_rules.clone().filter(|_| l.rules_changed),
                l.reading.as_ref().is_some_and(|reading| reading.restore_history), l.reading.is_some())
        };
        let mut failed = restore_history && self.send(id, reading::RESTORE_HISTORY, Purpose::Lease).is_none();
        if let Some(r) = rules {
            failed |= self.send(id, &format!("kata-set-rules {r}"), Purpose::Lease).is_none();
        }
        let target = self.wish_of(id).map(|(t, _)| t.clone());
        if let (Some(target), Some(inst)) = (target, self.get(id)) {
            let (commands, board) = sync_commands(inst, &target);
            let inst = self.get_mut(id).unwrap();
            inst.board = Some(board);
            inst.syncing = Some(target.key());
            for c in commands {
                failed |= self.send(id, &c, Purpose::Lease).is_none();
            }
        }
        let n = self.send(id, "name", Purpose::Lease);
        let l = self.lease.as_mut().unwrap();
        l.restore_failed |= reading && failed;
        match n {
            Some(n) => {
                l.step = LeaseStep::Restore(n);
                l.deadline = Some(Instant::now() + LEASE_RESTORE);
            }
            None => l.restore_failed = true,
        }
        if n.is_none() {
            let mut events = Vec::new();
            self.lease_failed(LeaseFailure::RestoreFailed, &mut events);
            self.pending.append(&mut events);
        }
    }

    /// The lease is over without the engine confirmed back. A failure after the take-over leaves
    /// the engine unrestored: it follows no wish until restarted.
    fn lease_failed(&mut self, failure: LeaseFailure, events: &mut Vec<RuntimeEvent>) {
        let Some(l) = self.lease.take() else { return };
        if let Some(permit) = &l.reading_permit { permit.revoke(); }
        self.clear_lease_waiting(l.instance);
        if let Some(inst) = self.get_mut(l.instance).filter(|_| failure.unrestores()) {
            inst.unrestored = Some(failure);
            inst.stream = None;
        }
        let name = self.display_name(l.instance).unwrap_or_default();
        self.trace(&name, "--", &format!("lease {} failed: {failure:?}", l.id));
        events.push(RuntimeEvent::LeaseEnded {
            lease: l.id,
            failure: Some(failure),
        });
        if l.retire && !self.seated(l.instance) { self.terminate(l.instance); return; }
        if !failure.unrestores() {
            self.pump_seat(l.instance);
        }
    }

    fn clear_lease_waiting(&mut self, id: InstanceId) {
        if let Some(inst) = self.get_mut(id) {
            let sent = &mut inst.sent;
            inst.waiting.retain(|id, purpose| {
                if matches!(purpose, Purpose::Lease) {
                    sent.remove(id);
                    false
                } else {
                    true
                }
            });
        }
    }

    /// A search's end: its result, or a failure.
    fn lease_search_done(&mut self, events: &mut Vec<RuntimeEvent>) {
        let l = self.lease.as_mut().unwrap();
        let lease = l.id;
        l.step = LeaseStep::Idle;
        l.deadline = None;
        let releasing = l.releasing;
        let result = l.search.take().filter(|_| !releasing || l.reading.is_none()).and_then(|s| lease_result(lease, s, false));
        match result {
            Some(event) => events.push(event),
            None if releasing => {}
            None => events.push(RuntimeEvent::LeaseSearchFailed { lease }),
        }
        if releasing {
            self.lease_final_stop();
        }
    }

    /// A frame of the leased engine: `true` when it belonged to the lease.
    fn lease_frame(&mut self, frame: &Frame, now: Instant, events: &mut Vec<RuntimeEvent>) -> bool {
        let (id, step, analyze) = {
            let l = self.lease.as_ref().unwrap();
            (l.instance, l.step, l.search.as_ref().map(|s| s.analyze))
        };
        match frame {
            Frame::Header { id: n } => matches!(self.get(id).and_then(|i| i.waiting.get(n)), Some(Purpose::Lease)),
            Frame::Info { id: n, line } => {
                let category = self.get(id).map_or(EngineCategory::Go, Instance::category);
                let l = self.lease.as_mut().unwrap();
                let reading = l.reading.as_mut();
                let releasing = l.releasing;
                let lease = l.id;
                let finished = l.overview.as_ref().and_then(|o| o.finished.as_ref()).map(|s| s.analyze);
                // A search 整盘速览 ended by moving on still reports until its stream ends.
                let s = if analyze == Some(*n) {
                    l.search.as_mut().unwrap()
                } else if finished == Some(*n) {
                    l.overview.as_mut().unwrap().finished.as_mut().unwrap()
                } else {
                    return false;
                };
                let info = match reading.as_ref() {
                    Some(reading) => gtp::parse_reading_info(line, s.request.size, reading.perspective.ownership_sign(s.request.to_play)),
                    None => gtp::parse_info(line, Dialect::Kata, category, s.request.size),
                };
                let total = if reading.is_some() { info.root_visits.unwrap_or(0) } else { reported_visits(&info) };
                let accepted = !s.failed && !info.candidates.is_empty()
                    && (reading.is_none() || (!releasing && total > 0
                        && s.best.as_ref().and_then(|last| last.root_visits).is_none_or(|previous| total >= previous)));
                if accepted {
                    if reading.is_some() && step == LeaseStep::Search {
                        events.push(RuntimeEvent::LeaseReading { lease, line: info.clone() });
                    }
                    s.best = Some(info);
                }
                if let Some(reading) = reading {
                    if total > reading.progress_visits {
                        reading.progress_visits = total;
                        s.last_activity = now;
                    }
                } else {
                    s.last_activity = now;
                }
                let complete = total >= s.target_visits && step == LeaseStep::Search && analyze == Some(*n);
                if accepted {
                    self.analysis_progress_accepted(id, total);
                }
                if complete && !self.lease_overview_advance(now) {
                    self.lease_stop_search(now);
                }
                true
            }
            Frame::Response { id: n, ok, text } => {
                let Some(inst) = self.get_mut(id) else { return false };
                if !matches!(inst.waiting.get(n), Some(Purpose::Lease)) {
                    return false;
                }
                inst.waiting.remove(n);
                let (n, ok) = (*n, *ok);
                match step {
                    LeaseStep::InitialStop(s) if s == n => {
                        if !ok {
                            self.lease_failed(LeaseFailure::InitialStopError, events);
                        } else if self.lease.as_ref().unwrap().releasing {
                            self.lease_restore();
                        } else if let Some(m) = self.send(id, "kata-get-rules", Purpose::Lease) {
                            let l = self.lease.as_mut().unwrap();
                            l.step = LeaseStep::Capture(m);
                            l.deadline = Some(Instant::now() + LEASE_ACK);
                        }
                    }
                    LeaseStep::Capture(s) if s == n => {
                        // Without the engine's own rules it could not be given back as it was
                        // (`setRestoreRules`): the attempt fails before searching.
                        let captured = Some(text.trim())
                            .filter(|t| {
                                ok && serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(t).is_ok()
                            })
                            .map(str::to_string);
                        let l = self.lease.as_mut().unwrap();
                        l.step = LeaseStep::Idle;
                        l.deadline = None;
                        let ready = captured.is_some();
                        l.captured_rules = captured;
                        if l.releasing {
                            self.lease_final_stop();
                        } else if ready {
                            events.push(RuntimeEvent::LeaseReady { lease: l.id });
                        } else {
                            events.push(RuntimeEvent::LeaseSearchFailed { lease: l.id });
                        }
                    }
                    LeaseStep::Search if analyze == Some(n) && self.lease.as_ref().unwrap().reading.is_some() => {
                        let l = self.lease.as_mut().unwrap();
                        l.reading.as_mut().unwrap().stream_ended = true;
                        let search = l.search.as_mut().unwrap();
                        search.failed |= !ok || search.best.as_ref().and_then(|b| b.root_visits).unwrap_or(0) < search.target_visits;
                        // A finite cloud query can finish before the stop reaches the adapter.
                        // Close out the search with a numbered stop and its receipt either way.
                        self.lease_stop_search(now);
                    }
                    LeaseStep::Search if analyze == Some(n) => {
                        // The stream ended without a stop: the request was refused.
                        self.lease.as_mut().unwrap().search.as_mut().unwrap().failed = true;
                        self.lease_search_done(events);
                    }
                    LeaseStep::SearchStop(_) if analyze == Some(n) && self.lease.as_ref().unwrap().reading.is_some() => {
                        let l = self.lease.as_mut().unwrap();
                        l.search.as_mut().unwrap().failed |= !ok;
                        let reading = l.reading.as_mut().unwrap();
                        reading.stream_ended = true;
                        if reading.stop_acked {
                            self.lease_search_done(events);
                        }
                    }
                    LeaseStep::SearchStop(s) if s == n => {
                        // An advance that timed out before its replay was written has no search
                        // of its own: the stop only ends the finished one, and the attempt fails.
                        if !ok {
                            if let Some(search) = self.lease.as_mut().unwrap().search.as_mut() {
                                search.failed = true;
                            }
                        }
                        let l = self.lease.as_mut().unwrap();
                        if let Some(reading) = l.reading.as_mut() {
                            reading.stop_acked = true;
                            if !l.releasing && !reading.stream_ended {
                                return true;
                            }
                        }
                        self.lease_search_done(events);
                    }
                    LeaseStep::FinalStop(s) if s == n => {
                        if ok {
                            self.lease_restore();
                        } else {
                            self.lease_failed(LeaseFailure::FinalStopError, events);
                        }
                    }
                    LeaseStep::Restore(s) if s == n => {
                        if ok && !self.lease.as_ref().unwrap().restore_failed {
                            let l = self.lease.take().unwrap();
                            self.clear_lease_waiting(id);
                            if let Some(inst) = self.get_mut(id) {
                                inst.synced = inst.board.is_some();
                                inst.syncing = None;
                            }
                            events.push(RuntimeEvent::LeaseEnded {
                                lease: l.id,
                                failure: None,
                            });
                            if l.retire && !self.seated(id) { self.terminate(id); } else { self.pump_seat(id); }
                        } else {
                            self.lease_failed(LeaseFailure::RestoreFailed, events);
                        }
                    }
                    LeaseStep::Setup
                        if self
                            .lease
                            .as_ref()
                            .and_then(|l| l.overview.as_ref())
                            .is_some_and(|o| o.in_flight.iter().any(|&(m, _)| m == n)) =>
                    {
                        let l = self.lease.as_mut().unwrap();
                        let ov = l.overview.as_mut().unwrap();
                        let at = ov.in_flight.iter().position(|&(m, _)| m == n).unwrap();
                        let (_, check) = ov.in_flight.remove(at).unwrap();
                        ov.failed |= !ok;
                        if check == SetupCheck::ReadingProbe && !ok {
                            self.instances.iter_mut().find(|i| i.id == id).unwrap().reading_unsupported = true;
                        }
                        if ok {
                            match check {
                                SetupCheck::ReadingHistory => match text.trim() {
                                    "true" => {}
                                    "false" => { ov.pending.pop_front(); }
                                    _ => ov.failed = true,
                                },
                                SetupCheck::ReadingRules => {
                                    ov.failed |= KataRules::parse(text).as_ref() != l.reading.as_ref().map(|r| &r.rules);
                                }
                                SetupCheck::ReadingKomi => {
                                    let expected = f64::from_bits(ov.prepared.as_ref().unwrap().request.key.komi_bits);
                                    ov.failed |= text.trim().parse::<f64>().ok() != Some(expected);
                                }
                                SetupCheck::Ack | SetupCheck::Play | SetupCheck::ReadingProbe => {}
                            }
                        }
                        self.lease_overview_pump(now, events);
                    }
                    LeaseStep::Advance {
                        finished,
                        play,
                        ended,
                        acked,
                    } if n == finished || n == play => {
                        let (ended, acked) = if n == finished {
                            (true, acked)
                        } else {
                            (ended, Some(ok))
                        };
                        self.lease.as_mut().unwrap().step = LeaseStep::Advance {
                            finished,
                            play,
                            ended,
                            acked,
                        };
                        if !ok {
                            if let Some(inst) = self.get_mut(id) {
                                inst.board = None;
                            }
                        }
                        self.lease_overview_resolve(now, events);
                    }
                    // Position, rules and other answers within a step. A refused position leaves
                    // the engine's board unknown: giving it back rebuilds the position.
                    _ if !ok => {
                        let l = self.lease.as_mut().unwrap();
                        let searching = matches!(
                            l.step,
                            LeaseStep::Search | LeaseStep::SearchStop(_) | LeaseStep::Advance { .. }
                        );
                        match l.step {
                            LeaseStep::Search | LeaseStep::SearchStop(_) | LeaseStep::Advance { .. } => {
                                if let Some(s) = l.search.as_mut() {
                                    s.failed = true;
                                }
                            }
                            LeaseStep::Restore(_) => l.restore_failed = true,
                            _ => {}
                        }
                        if searching {
                            if let Some(inst) = self.get_mut(id) {
                                inst.board = None;
                            }
                        }
                    }
                    _ => {}
                }
                true
            }
        }
    }

    /// A lease step that was not answered in time. A search stalls after
    /// `REMOTE_GTP_ANALYZE_STALL_TIMEOUT_MILLIS` without activity (an increased root visit
    /// count for reading); before then, re-arm the deadline for the remaining idle time.
    fn lease_timeout(&mut self, now: Instant, events: &mut Vec<RuntimeEvent>) {
        let l = self.lease.as_mut().unwrap();
        l.deadline = None;
        match l.step {
            LeaseStep::InitialStop(_) => self.lease_failed(LeaseFailure::InitialStopTimeout, events),
            LeaseStep::Capture(_) => {
                l.step = LeaseStep::Idle;
                if l.releasing {
                    self.lease_final_stop();
                } else {
                    events.push(RuntimeEvent::LeaseSearchFailed { lease: l.id });
                }
            }
            LeaseStep::Search => {
                if let Some(s) = l.search.as_mut() {
                    let stalled_at = s.last_activity + LEASE_ACK;
                    if now < stalled_at {
                        l.deadline = Some(stalled_at);
                        return;
                    }
                    s.failed = true;
                }
                self.lease_stop_search(now);
            }
            LeaseStep::SearchStop(_) => {
                if let Some(s) = l.search.as_mut() {
                    s.failed = true;
                }
                self.lease_search_done(events);
            }
            // The setup was not answered: what the engine holds is unknown.
            LeaseStep::Setup => {
                if let Some(permit) = &l.reading_permit { permit.revoke(); }
                let ov = l.overview.as_mut().unwrap();
                ov.in_flight.clear();
                ov.failed = true;
                self.lease_overview_pump(now, events);
            }
            // A boundary of an advance never came: nothing is published and no search goes on
            // (`manualZhiziOverviewTimesOutMissingAdvanceBoundaryWithoutStartingAnotherSearch`).
            // Whether the moves were played is unknown: giving the engine back rebuilds it.
            LeaseStep::Advance { .. } => {
                let id = l.instance;
                let ov = l.overview.as_mut().unwrap();
                ov.finished = None;
                ov.pending.clear();
                ov.prepared = None;
                ov.positioned = false;
                if let Some(s) = l.search.as_mut() {
                    s.failed = true;
                }
                if let Some(inst) = self.get_mut(id) {
                    inst.board = None;
                }
                self.lease_stop_search(now);
            }
            LeaseStep::FinalStop(_) => self.lease_failed(LeaseFailure::FinalStopTimeout, events),
            LeaseStep::Restore(_) => self.lease_failed(LeaseFailure::RestoreFailed, events),
            LeaseStep::Idle => {}
        }
    }

    // -------------------------------------------------------------------- analysis processes
    /// HumanSL uses a separate analysis process, but owns foreground-mode admission.
    pub fn set_human_sl(&mut self, active: bool) {
        self.human_sl = active;
        if !active { self.human_sl_restore = None; }
    }

    /// Web 试下 holds the foreground engine: borrowing it and play-mode reservations are refused
    /// as application-exclusive until it ends (`isWebTrialEngineBusy`).
    pub fn set_application_exclusive(&mut self, active: bool) {
        self.application_exclusive = active;
    }

    /// Confirm foreground recovery with the same fenced handback used by play modes. No
    /// engine parameters were changed by the companion; only board synchronization remains.
    pub fn restore_human_sl(&mut self, target: &Target) -> Result<Option<u64>, LeaseAvailability> {
        let Some(id) = self.foreground else { return Ok(None) };
        if let Some(inst) = self.get_mut(id) { inst.unrestored = None; inst.board = None; }
        let seat = self.reserve_game_instance(id)?;
        self.human_sl_restore = Some(seat);
        let (commands, board) = sync_commands(self.get(id).unwrap(), target);
        let inst = self.get_mut(id).unwrap();
        inst.board = Some(board);
        inst.syncing = Some(target.key());
        self.release_game(seat, &commands);
        Ok(Some(seat))
    }

    /// Starts a KataGo analysis process for `command` (`AnalysisEngine.startEngine`); relative
    /// paths resolve like an engine's. Its stdout lines arrive as [`RuntimeEvent::WorkerLine`].
    pub fn start_worker(&mut self, command: &str, name: &str) -> Result<InstanceId, LaunchError> {
        self.start_worker_on(command, name, None)
    }

    /// [`Self::start_worker`] on the SSH host `ssh` when given (精析设置's 远程引擎,
    /// `AnalysisEngineSSHController`): the command runs there as written.
    pub fn start_worker_on(&mut self, command: &str, name: &str, ssh: Option<&SshSettings>) -> Result<InstanceId, LaunchError> {
        self.start_worker_in_dir(command, command, name, ssh, None)
    }

    /// [`Self::start_worker_on`] in the explicit working directory `working_dir` (a local
    /// analysis process); a remote command runs there as written. The trace records `shown`,
    /// the command as the caller lets it be seen (a secret already replaced).
    pub fn start_worker_in_dir(
        &mut self,
        command: &str,
        shown: &str,
        name: &str,
        ssh: Option<&SshSettings>,
        working_dir: Option<&std::path::Path>,
    ) -> Result<InstanceId, LaunchError> {
        let spec = match ssh {
            Some(_) if command.trim().is_empty() => return Err(LaunchError::failed("empty command")),
            Some(ssh) => gtp::LaunchSpec::remote(command, ssh),
            None => {
                let mut spec = gtp::prepare_launch(command, &self.roots).ok_or_else(|| LaunchError::failed("empty command"))?;
                spec.library_dirs = self.library_dirs.clone();
                if let Some(directory) = working_dir {
                    spec.working_dir = Some(directory.to_path_buf());
                }
                spec
            }
        };
        let id = self.next_instance;
        self.next_instance += 1;
        self.trace(name, "--", &format!("start {shown}"));
        let io = self.launch(id, &spec)?;
        // Java `AnalysisResourceCoordinator` `process-started` (the sanitizer removes secrets).
        self.diagnostics.debug(DiagnosticModule::Engine, || {
            format!("engine event=process-started purpose={name} pid=-1 command={shown}")
        });
        self.workers.push(Worker {
            id,
            name: name.to_string(),
            io: Some(io),
            tail: VecDeque::new(),
            queued: None,
            report_diagnostics: false,
            separate_stderr: false,
            remote: ssh.cloned(),
            answered: false,
        });
        Ok(id)
    }

    /// The SSH host analysis process `id` runs on, if any.
    pub fn worker_remote(&self, id: InstanceId) -> Option<&SshSettings> {
        self.workers.iter().find(|w| w.id == id).and_then(|w| w.remote.as_ref())
    }

    /// Forward stderr startup stages only for a consumer that explicitly requests them.
    pub fn report_worker_diagnostics(&mut self, id: InstanceId) {
        if let Some(worker) = self.workers.iter_mut().find(|w| w.id == id) { worker.report_diagnostics = true; }
    }

    /// Report `id`'s stderr as [`RuntimeEvent::WorkerErrorLine`]: a consumer that tells the two
    /// streams apart and reads every stdout line itself (跑谱贡献). Its exit output stays its
    /// stderr, so stdout it prints afterwards cannot push a stderr error out; the consumer
    /// diagnoses its stdout on its own, as Java's start-up diagnostics keep a tail per stream.
    pub fn report_worker_stderr(&mut self, id: InstanceId) {
        if let Some(worker) = self.workers.iter_mut().find(|w| w.id == id) { worker.separate_stderr = true; }
    }

    /// A consumer read an answer to one of its queries from analysis process `id`: the process
    /// started up, and a later end is no start-up failure.
    pub fn worker_answered(&mut self, id: InstanceId) {
        if let Some(worker) = self.workers.iter_mut().find(|w| w.id == id) { worker.answered = true; }
    }

    /// Adds one console line under `engine` (a process that is not a GTP engine, e.g. 跑谱贡献).
    pub fn push_console(&mut self, engine: &str, kind: ConsoleKind, text: String) {
        self.console_push(engine.to_string(), kind, text);
    }

    /// Writes `line` to worker `id` and ends it through the ordinary terminate path (quit, the
    /// grace period, then a kill); 跑谱贡献's 强制结束 sends `forcequit` this way.
    pub fn send_line_then_terminate(&mut self, id: InstanceId, line: &str) {
        let name = self.workers.iter_mut().find(|w| w.id == id).map(|worker| {
            if let Some(io) = worker.io.as_mut() {
                let _ = io.send(line);
            }
            worker.name.clone()
        });
        if let Some(name) = name {
            self.trace(&name, ">>", line);
        }
        self.terminate(id);
    }

    /// A whole-game process can defer its launch for an accepted measured-scene fingerprint
    /// check. JSON requests queue until the existing off-lock LaunchCheck returns.
    pub fn start_whole_game_worker(&mut self, command: &str, configured: &str, saved: Option<&EngineProfile>) -> Result<InstanceId, LaunchError> {
        let measured = saved.and_then(|p| p.thread_policy.as_ref()).zip(self.measured_hardware.as_ref());
        let Some((policy, hardware)) = measured else { return self.start_worker(command, "WholeGameAnalysis") };
        let mut spec = gtp::prepare_launch(command, &self.roots).ok_or_else(|| LaunchError::failed("empty command"))?;
        spec.library_dirs = self.library_dirs.clone();
        let id = self.next_instance; self.next_instance += 1;
        self.checks.push(LaunchCheck { instance: id, command: configured.into(), policy: policy.clone(),
            roots: self.roots.clone(), spec, apple: None, measured: Some(hardware.clone()),
            whole_game: saved.map(|p| p.command.clone()) });
        self.workers.push(Worker { id, name: "WholeGameAnalysis".into(), io: None, tail: VecDeque::new(), queued: Some(Vec::new()), report_diagnostics: false, separate_stderr: false, remote: None, answered: false });
        Ok(id)
    }

    /// Writes one line to analysis process `id`; `false` when it is gone or its input closed.
    pub fn worker_send(&mut self, id: InstanceId, line: &str) -> bool {
        let Some(w) = self.workers.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        let ok = if let Some(queue) = &mut w.queued { queue.push(line.into()); true }
            else { w.io.as_mut().is_some_and(|io| io.send(line).is_ok()) };
        let name = w.name.clone();
        self.trace(&name, ">>", line);
        ok
    }

    pub fn worker_alive(&self, id: InstanceId) -> bool {
        self.workers.iter().any(|w| w.id == id)
    }

    pub fn worker_launch_pending(&self, id: InstanceId) -> bool {
        self.workers.iter().any(|w| w.id == id && w.queued.is_some())
    }

    fn worker_input(&mut self, id: InstanceId, input: EngineInput, events: &mut Vec<RuntimeEvent>) {
        let w = self.workers.iter_mut().find(|w| w.id == id).unwrap();
        let name = w.name.clone();
        let during_startup = !w.answered;
        match input {
            EngineInput::Stdout(line) => {
                // Answers are JSON objects; anything else it prints there (a loader error before
                // its first answer, as `AnalysisEngine.read` records) is output like stderr,
                // unless its consumer keeps the streams apart.
                if !w.separate_stderr && !line.trim().is_empty() && !line.trim_start().starts_with('{') {
                    push_tail(&mut w.tail, &line);
                }
                self.trace(&name, "<<", &line);
                events.push(RuntimeEvent::WorkerLine { instance: id, line });
            }
            EngineInput::Stderr(line) => {
                push_tail(&mut w.tail, &line);
                let report = w.report_diagnostics;
                let separate = w.separate_stderr;
                self.trace(&name, "!!", &line);
                if separate {
                    events.push(RuntimeEvent::WorkerErrorLine { instance: id, line });
                } else if report {
                    events.push(RuntimeEvent::WorkerLine { instance: id, line });
                }
            }
            EngineInput::Exited(code) => {
                let message = match code {
                    Some(c) => format!("exit code {c}"),
                    None => "terminated".to_string(),
                };
                let output = w.tail.iter().cloned().collect();
                self.trace(&name, "--", &format!("exited: {message}"));
                self.terminate(id);
                events.push(RuntimeEvent::WorkerExited {
                    instance: id,
                    message,
                    output,
                    remote: None,
                    during_startup,
                });
            }
            EngineInput::Remote(remote) => {
                let message = remote.to_string();
                let output = w.tail.iter().cloned().collect();
                self.trace(&name, "--", &message);
                self.terminate(id);
                events.push(RuntimeEvent::WorkerExited {
                    instance: id,
                    message,
                    output,
                    remote: Some(remote),
                    during_startup,
                });
            }
            EngineInput::CloudRecovery { message } => {
                let output = w.tail.iter().cloned().collect();
                self.terminate(id);
                events.push(RuntimeEvent::WorkerExited { instance: id, message, output, remote: None, during_startup });
            }
            EngineInput::CloudStartFailed(reason) => {
                let message = reason.to_string();
                let output = w.tail.iter().cloned().collect();
                self.trace(&name, "--", &message);
                self.terminate(id);
                events.push(RuntimeEvent::WorkerExited { instance: id, message, output, remote: None, during_startup });
            }
        }
    }
}

fn push_tail(tail: &mut VecDeque<String>, line: &str) {
    tail.push_back(line.to_string());
    while tail.len() > OUTPUT_TAIL {
        tail.pop_front();
    }
}

/// Java `"komi " + (komi == 0.0 ? "0" : komi)`: Java's double text.
pub fn komi_text(komi: f64) -> String {
    if komi == 0.0 {
        "0".to_string()
    } else if komi.fract() == 0.0 {
        format!("{komi:.1}")
    } else {
        komi.to_string()
    }
}

/// `checkNameAndVersionForCurrentReader`.
fn classify(name: &str) -> (EngineKind, bool) {
    let name = name.trim();
    let lower = name.to_lowercase();
    let kind = if lower.starts_with("kata") {
        EngineKind::KataGo
    } else if name == "Sayuri" {
        EngineKind::Sayuri
    } else if lower.starts_with("sai") {
        EngineKind::Sai
    } else if name == "Leela" {
        EngineKind::Leela011
    } else if (lower.starts_with("leela") && lower.contains("zero")) || lower.starts_with("pachi") {
        EngineKind::LeelaZero
    } else {
        EngineKind::Other
    };
    (kind, lower.starts_with("katajigo"))
}

fn color_letter(c: Stone) -> &'static str {
    match c {
        Stone::Black => "B",
        Stone::White => "W",
    }
}

/// The command of a borrowed engine's finite search (Java's silent remote form): reports every
/// centisecond, within 整盘速览's cap of 10 (`GtpAnalysisProtocol.overviewCommand`). KataGomo
/// refuses `rootInfo`.
fn lease_analyze_command(to_play: Stone, category: EngineCategory) -> String {
    let root_info = if category.is_go() { " rootInfo true" } else { "" };
    format!("kata-analyze {} 1 maxmoves 1{root_info}", color_letter(to_play))
}

/// The root visits a report gives, else its candidates' visits together.
fn reported_visits(info: &InfoLine) -> u64 {
    info.root_visits
        .unwrap_or_else(|| info.candidates.iter().map(|c| c.visits).sum())
}

/// The result of a finished lease search, when it has one.
fn lease_result(lease: u64, s: LeaseSearch, continued: bool) -> Option<RuntimeEvent> {
    if s.failed {
        return None;
    }
    let line = s.best.filter(|b| !b.candidates.is_empty())?;
    Some(RuntimeEvent::LeaseResult {
        lease,
        doc: s.request.key.doc,
        node: s.request.key.node,
        stamp: s.request.key.stamp,
        komi: f64::from_bits(s.request.key.komi_bits),
        draw_bias: s.request.key.draw_bias,
        rules_rev: s.request.key.rules_rev,
        to_play: s.request.to_play,
        line,
        continued,
    })
}

/// What the engine must hold for `target`: the anchor position (the root or the last node with
/// setup stones) and the actions after it.
struct Wanted {
    anchor: NodeId,
    actions: Vec<NodeId>,
    board: EngineBoard,
}

/// What the engine must hold for `target`, with `komi` on the `komi` channel.
fn wanted(target: &Target, komi: f64) -> Wanted {
    let rec = &target.record;
    let path = rec.path_to(target.node);
    let anchor_at = path
        .iter()
        .rposition(|&n| n == ROOT || !rec.node(n).setup.is_empty())
        .unwrap_or(0);
    let anchor = path[anchor_at];
    let actions: Vec<NodeId> = path[anchor_at + 1..]
        .iter()
        .copied()
        .filter(|&n| rec.node(n).kind.is_action())
        .collect();
    let board = EngineBoard {
        doc: target.doc,
        size: rec.size,
        komi_bits: komi.to_bits(),
        anchor: rec.node(anchor).stamp,
        actions: actions.iter().map(|&n| rec.node(n).stamp).collect(),
    };
    Wanted { anchor, actions, board }
}

fn play_command(rec: &GameRecord, n: NodeId) -> String {
    match rec.node(n).kind {
        NodeKind::Move { color, point } => format!("play {} {}", color_letter(color), gtp::vertex(rec.size, point)),
        NodeKind::Pass { color } => format!("play {} pass", color_letter(color)),
        _ => unreachable!("only actions are replayed"),
    }
}

/// Commands that bring the engine from what it holds to `target`, and what it holds then.
/// Within one document and anchor, `undo` back to the common moves and `play` forward; anything
/// else rebuilds: board size, `clear_board`, komi, the anchor position, then the moves. Nodes are
/// compared by stamp, so an edited anchor or replayed moves are synced again.
fn sync_commands(inst: &Instance, target: &Target) -> (Vec<String>, EngineBoard) {
    let komi = target.komi_for(inst.category());
    let want = wanted(target, komi.value());
    let rec = &target.record;
    if let Some(have) = &inst.board {
        if have == &want.board {
            return (Vec::new(), want.board);
        }
        if have.doc == want.board.doc
            && have.size == want.board.size
            && have.anchor == want.board.anchor
            && inst.has("undo")
        {
            let common = have
                .actions
                .iter()
                .zip(&want.board.actions)
                .take_while(|(a, b)| a == b)
                .count();
            let mut cmds: Vec<String> = std::iter::repeat_n("undo".to_string(), have.actions.len() - common).collect();
            if have.komi_bits != want.board.komi_bits {
                cmds.push(format!("komi {}", komi.text()));
            }
            cmds.extend(want.actions[common..].iter().map(|&n| play_command(rec, n)));
            return (cmds, want.board);
        }
    }
    rebuild(inst, target, want)
}

/// The commands that rebuild `target` whatever the engine holds (see [`sync_commands`]).
fn rebuild_commands(inst: &Instance, target: &Target) -> (Vec<String>, EngineBoard) {
    rebuild(inst, target, wanted(target, target.komi_for(inst.category()).value()))
}

fn rebuild(inst: &Instance, target: &Target, want: Wanted) -> (Vec<String>, EngineBoard) {
    let rec = &target.record;
    let mut cmds = Vec::new();
    let (w, h) = (rec.size.width, rec.size.height);
    cmds.push(if w == h {
        format!("boardsize {w}")
    } else {
        format!("rectangular_boardsize {w} {h}")
    });
    cmds.push("clear_board".to_string());
    cmds.push(format!("komi {}", target.komi_for(inst.category()).text()));
    let pos = rec.position(want.anchor);
    let stones: Vec<String> = pos
        .stones
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let p = Point {
                x: (i % w as usize) as u16,
                y: (i / w as usize) as u16,
            };
            s.map(|c| format!("{} {}", color_letter(c), gtp::vertex(rec.size, p)))
        })
        .collect();
    if !stones.is_empty() {
        if inst.has("set_position") {
            cmds.push(format!("set_position {}", stones.join(" ")));
        } else {
            cmds.extend(stones.iter().map(|s| format!("play {s}")));
        }
    }
    cmds.extend(want.actions.iter().map(|&n| play_command(rec, n)));
    (cmds, want.board)
}

/// The moves from what the engine holds to `target` when `target` only plays on from it: same
/// document, size, komi (`komi` on the channel) and anchor, and its actions extend the held ones
/// (`collectRemoteGtpAdvanceCommands`). `None` when it would need anything else.
fn forward_plays(have: &EngineBoard, target: &Target, komi: f64) -> Option<(Vec<String>, EngineBoard)> {
    let want = wanted(target, komi);
    let b = &want.board;
    let extends = have.doc == b.doc
        && have.size == b.size
        && have.komi_bits == b.komi_bits
        && have.anchor == b.anchor
        && b.actions.starts_with(&have.actions);
    extends.then(|| {
        let plays = want.actions[have.actions.len()..]
            .iter()
            .map(|&n| play_command(&target.record, n))
            .collect();
        (plays, want.board)
    })
}

/// One value of a `KataGoPda` private answer (`Leelaz` `pda :` / `PDACap:` handling).
#[derive(Clone, Copy, Debug, PartialEq)]
enum PdaLabel {
    Pda(f64),
    Cap(f64),
}

/// `pda: <value>` or `PDACap: <value>` at the start of a line, as the response body or an
/// unsolicited private setter echo. Any other text is none.
fn parse_pda_label(text: &str) -> Option<PdaLabel> {
    let text = text.trim();
    let (rest, cap) = if let Some(rest) = text.strip_prefix("pda:") {
        (rest, false)
    } else if let Some(rest) = text.strip_prefix("PDA:") {
        // `Leelaz.parsePDALine`: the analysis line's `PDA: <value>`.
        (rest, false)
    } else if let Some(rest) = text.strip_prefix("PDACap:") {
        (rest, true)
    } else {
        return None;
    };
    let value = rest.split_whitespace().next()?.parse::<f64>().ok().filter(|v| v.is_finite())?;
    Some(if cap { PdaLabel::Cap(value) } else { PdaLabel::Pda(value) })
}

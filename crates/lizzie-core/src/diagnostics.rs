//! 帮助 › 诊断与日志: the diagnostic switches the configuration keeps (Java `LoggingSettings`,
//! `DiagnosticModule`, `TraceScope`) and the 完整日志 session (Java `LoggingRuntime`).
//!
//! One [`Diagnostics`] is shared by everything that records: the engines, the 棋盘同步 flow and
//! the network adapters. All producers submit closed, typed events to one asynchronous writer.

mod events;
pub mod journal;
use journal::{Event, Journal, Notice, Operation, ResultCode, SyncStep};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A diagnostics module (Java `DiagnosticModule`), stored by its Java wire name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum DiagnosticModule {
    #[serde(rename = "engine")]
    Engine,
    #[serde(rename = "gtp-summary")]
    GtpSummary,
    #[serde(rename = "readboard-yike")]
    ReadBoardYike,
    #[serde(rename = "network-remote")]
    NetworkRemote,
}

impl DiagnosticModule {
    pub const ALL: [DiagnosticModule; 4] = [Self::Engine, Self::GtpSummary, Self::ReadBoardYike, Self::NetworkRemote];

    /// Java `DiagnosticModule.fromWireName`.
    pub fn from_wire_name(name: &str) -> Option<DiagnosticModule> {
        Self::ALL.into_iter().find(|m| m.wire_name() == name)
    }

    pub fn wire_name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::GtpSummary => "gtp-summary",
            Self::ReadBoardYike => "readboard-yike",
            Self::NetworkRemote => "network-remote",
        }
    }
}

/// A 完整日志 scope (Java `TraceScope`), stored by its Java wire name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum TraceScope {
    #[serde(rename = "engine-gtp")]
    EngineGtp,
    #[serde(rename = "readboard-yike")]
    ReadBoardYike,
    #[serde(rename = "network-websocket")]
    NetworkWebSocket,
}

impl TraceScope {
    pub const ALL: [TraceScope; 3] = [Self::EngineGtp, Self::ReadBoardYike, Self::NetworkWebSocket];

    /// Java `TraceScope.fromWireName`.
    pub fn from_wire_name(name: &str) -> Option<TraceScope> {
        Self::ALL.into_iter().find(|s| s.wire_name() == name)
    }

    pub fn wire_name(self) -> &'static str {
        match self {
            Self::EngineGtp => "engine-gtp",
            Self::ReadBoardYike => "readboard-yike",
            Self::NetworkWebSocket => "network-websocket",
        }
    }
}

/// The configuration's `logging` section (Java `LoggingSettings`; all on by default). The
/// preferred scopes are only what the next 完整日志 session starts with: they never start one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct LoggingSettings {
    /// 诊断记录 (`diagnostics-enabled`).
    pub diagnostics_enabled: bool,
    /// The modules whose diagnostic records are written (`diagnostic-modules`).
    pub diagnostic_modules: Vec<DiagnosticModule>,
    /// 完整日志's scope choice for the next session (`preferred-full-trace-scopes`).
    pub preferred_full_trace_scopes: Vec<TraceScope>,
}

impl Default for LoggingSettings {
    fn default() -> Self {
        LoggingSettings {
            diagnostics_enabled: true,
            diagnostic_modules: DiagnosticModule::ALL.to_vec(),
            preferred_full_trace_scopes: TraceScope::ALL.to_vec(),
        }
    }
}

impl LoggingSettings {
    /// The same choices once each, in Java's enum order (an `EnumSet`).
    pub fn normalized(mut self) -> LoggingSettings {
        self.diagnostic_modules = DiagnosticModule::ALL.into_iter().filter(|m| self.diagnostic_modules.contains(m)).collect();
        self.preferred_full_trace_scopes = scopes_in_order(&self.preferred_full_trace_scopes);
        self
    }

    /// The module's diagnostic records are written (Java: its logger is at DEBUG).
    pub fn records(&self, module: DiagnosticModule) -> bool {
        self.diagnostics_enabled && self.diagnostic_modules.contains(&module)
    }
}

fn scopes_in_order(scopes: &[TraceScope]) -> Vec<TraceScope> {
    TraceScope::ALL.into_iter().filter(|s| scopes.contains(s)).collect()
}

#[derive(Default)]
struct Inner {
    settings: RwLock<LoggingSettings>,
    session: Mutex<Vec<TraceScope>>,
    journal: Option<Journal>,
    engine_flags: AtomicU8,
    engine_session: AtomicU64,
    network_session: AtomicU64,
    board_session: AtomicU64,
    next_session: AtomicU64,
}

/// Java `LoggingLimits`: the active file rolls over at 10 MiB or on a new day; a log keeps its
/// archives for 7 days and at most 100 MiB of them.
const ACTIVE_FILE_MAX_BYTES: u64 = 10 * 1024 * 1024;
const RETENTION_DAYS: u64 = 7;
const ARCHIVE_SIZE_CAP_BYTES: u64 = 100 * 1024 * 1024;

/// The diagnostics switches in effect and the running 完整日志 session; clones share both.
#[derive(Clone, Default)]
pub struct Diagnostics(Arc<Inner>);

impl Diagnostics {
    /// Full logs go to `logs_dir`; with the Java defaults until [`Diagnostics::apply`].
    pub fn new(logs_dir: PathBuf) -> Diagnostics {
        let journal = Some(Journal::new(logs_dir));
        let diagnostics = Diagnostics(Arc::new(Inner { journal, ..Inner::default() }));
        diagnostics.apply(&LoggingSettings::default());
        diagnostics
    }

    /// Use the running journal's identity without waiting for its writer or taking its locks.
    pub fn record_crash(&self, logs: &std::path::Path, kind: journal::Crash) -> std::io::Result<PathBuf> {
        match &self.0.journal {
            Some(journal) => journal.crash(logs, kind),
            None => journal::record_crash(logs, kind),
        }
    }

    /// A write failed and its gap could not yet be recorded, or the writer failed to close.
    pub fn journal_failed(&self) -> bool {
        self.0.journal.as_ref().is_some_and(Journal::failed)
    }

    /// Stop accepting engine events and ask the background writer to seal its files.
    /// The desktop exit callback must not wait for the disk.
    pub fn close(&self) {
        self.stop_full_trace();
        if let Some(journal) = &self.0.journal { journal.close(); }
    }

    /// Bounded drain for callers that need to inspect completed files, not for desktop exit.
    pub fn finish(&self) -> bool {
        self.stop_full_trace();
        self.0.journal.as_ref().is_none_or(Journal::finish)
    }

    pub(crate) fn engine_enabled(&self, module: DiagnosticModule) -> bool {
        self.0.journal.is_some() && (self.records(module) || self.0.engine_session.load(Ordering::Acquire) != 0)
    }

    /// `connection` and `frame` are assigned locally, never parsed from untrusted text.
    #[inline(always)]
    pub fn engine_event(&self, connection: u64, frame: u64, event: Event) {
        let Some(journal) = &self.0.journal else { return };
        let flags = self.0.engine_flags.load(Ordering::Acquire);
        let daily = match event {
            Event::Engine(_) => flags & 1 != 0,
            Event::Command { .. } | Event::Progress { .. } | Event::Waiting => flags & 2 != 0,
            _ => false,
        };
        if daily { journal.submit(0, connection, frame, event); }
        let session = self.0.engine_session.load(Ordering::Acquire);
        if session != 0 { journal.submit(session, connection, frame, event); }
    }

    /// Called only from a background task. Leave all runs begun since this launch alone.
    pub fn clear_previous(&self, logs: &std::path::Path, helper: journal::HelperWriter) -> std::io::Result<bool> {
        self.0.journal.as_ref().ok_or_else(|| std::io::Error::other("no journal"))?.clear_previous(logs, helper)
    }

    pub fn flush(&self) -> bool {
        self.0.journal.as_ref().is_some_and(Journal::flush)
    }
    /// The saved switches take effect at once (Java `applySettings`); a running session keeps
    /// its scopes.
    pub fn apply(&self, settings: &LoggingSettings) {
        let mut current = self.0.settings.write().unwrap();
        let flags = u8::from(settings.records(DiagnosticModule::Engine)) | (u8::from(settings.records(DiagnosticModule::GtpSummary)) << 1);
        self.0.engine_flags.store(flags, Ordering::Release);
        current.clone_from(settings);
    }

    pub(crate) fn apply_and_record(&self, settings: &LoggingSettings) {
        self.apply(settings);
        let selected = |module| settings.diagnostic_modules.contains(&module);
        self.daily(Event::Settings {
            enabled: settings.diagnostics_enabled,
            engine: selected(DiagnosticModule::Engine),
            gtp: selected(DiagnosticModule::GtpSummary),
            board: selected(DiagnosticModule::ReadBoardYike),
            network: selected(DiagnosticModule::NetworkRemote),
        });
    }

    pub fn records(&self, module: DiagnosticModule) -> bool {
        self.0.settings.read().unwrap().records(module)
    }

    pub fn application(&self, kind: Notice, warn: bool) {
        self.daily(Event::Application { kind, warn });
    }

    pub(crate) fn daily(&self, event: Event) {
        self.submit(0, event);
    }

    fn submit(&self, session: u64, event: Event) {
        if let Some(journal) = &self.0.journal {
            journal.submit(session, 0, 0, event);
        }
    }

    fn trace(&self, scope: &AtomicU64, event: Event) {
        let session = scope.load(Ordering::Acquire);
        if session != 0 { self.submit(session, event); }
    }

    pub fn network(&self, operation: Operation, result: ResultCode, latency_ms: u64) {
        let event = Event::Network { operation, result, latency_ms };
        if self.records(DiagnosticModule::NetworkRemote) {
            self.daily(event);
        } else if result != ResultCode::Ok {
            self.daily(Event::NetworkFailure(result));
        }
        self.trace(&self.0.network_session, event);
    }

    pub fn socket_frame(&self, sent: bool) {
        self.trace(&self.0.network_session, Event::SocketFrame { sent });
    }

    pub fn sync(&self, step: SyncStep) {
        self.board_event(0, 0, Event::Sync(step));
    }

    /// Only the binding belongs in the daily channel when the helper records alone.
    pub(crate) fn board_link(&self, connection: u64, run: u64, peer: u64, helper_recording: bool) {
        let event = Event::BoardLink { run, connection: peer };
        self.submit_board(connection, 0, event, helper_recording);
    }

    pub(crate) fn board_event(&self, connection: u64, frame: u64, event: Event) {
        self.submit_board(connection, frame, event, false);
    }

    fn submit_board(&self, connection: u64, frame: u64, event: Event, helper_recording: bool) {
        let Some(journal) = &self.0.journal else { return };
        if helper_recording || self.records(DiagnosticModule::ReadBoardYike) { journal.submit(0, connection, frame, event); }
        let session = self.0.board_session.load(Ordering::Acquire);
        if session != 0 { journal.submit(session, connection, frame, event); }
    }

    pub(crate) fn helper_line(&self, bytes: usize) {
        self.trace(&self.0.board_session, Event::HelperLine { bytes: bytes as u64 });
    }

    pub fn start_full_trace(&self, scopes: &[TraceScope]) -> std::io::Result<()> {
        if self.0.journal.is_none() { return Err(std::io::Error::other("no log folder")); }
        let mut current = self.0.session.lock().unwrap();
        *current = if scopes.is_empty() { TraceScope::ALL.to_vec() } else { scopes_in_order(scopes) };
        let number = self.0.next_session.fetch_add(1, Ordering::Relaxed) + 1;
        self.set_sessions(&current, number);
        Ok(())
    }

    fn set_sessions(&self, scopes: &[TraceScope], number: u64) {
        for (scope, slot) in [
            (TraceScope::EngineGtp, &self.0.engine_session),
            (TraceScope::ReadBoardYike, &self.0.board_session),
            (TraceScope::NetworkWebSocket, &self.0.network_session),
        ] {
            slot.store(if scopes.contains(&scope) { number } else { 0 }, Ordering::Release);
        }
    }

    pub fn stop_full_trace(&self) -> bool {
        let mut current = self.0.session.lock().unwrap();
        let active = !current.is_empty();
        self.set_sessions(&[], 0);
        current.clear();
        active
    }

    pub fn full_trace(&self) -> Vec<TraceScope> {
        self.0.session.lock().unwrap().clone()
    }
}

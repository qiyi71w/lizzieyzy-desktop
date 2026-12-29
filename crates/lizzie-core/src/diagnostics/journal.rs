//! Versioned event vocabulary shared by producers and readers. No text, paths, wire IDs
//! supplied by peers, or dynamically sized fields cross the writer boundary.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
#[cfg(any(not(windows), test))]
use std::time::Instant;

pub mod helper;
mod segments;
pub use segments::{read, record_crash, unreadable_run, HelperWriter, RunOrder, Segment};
pub use super::events::{Notice, Operation, ResultCode, SyncStep};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Daily,
    EngineTrace,
    BoardTrace,
    NetworkTrace,
    Crash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Name,
    Version,
    ListCommands,
    Boardsize,
    ClearBoard,
    Komi,
    Play,
    Undo,
    Genmove,
    Handicap,
    Analyze,
    Stop,
    Rules,
    GetParam,
    SetParam,
    RawNet,
    Quit,
    Other,
}

impl Command {
    pub(crate) fn classify(command: &str) -> Self {
        match command.split_ascii_whitespace().next().unwrap_or_default() {
            "name" => Self::Name,
            "version" => Self::Version,
            "list_commands" => Self::ListCommands,
            "boardsize" => Self::Boardsize,
            "clear_board" => Self::ClearBoard,
            "komi" => Self::Komi,
            "play" => Self::Play,
            "undo" => Self::Undo,
            "genmove" | "kata-genmove_analyze" | "lz-genmove_analyze" => Self::Genmove,
            "fixed_handicap" | "set_free_handicap" | "place_free_handicap" => Self::Handicap,
            "kata-analyze" | "lz-analyze" | "analyze" => Self::Analyze,
            "stop" => Self::Stop,
            "kata-set-rules" | "kata-get-rules" => Self::Rules,
            "kata-get-param" => Self::GetParam,
            "kata-set-param" | "kata-set-params" => Self::SetParam,
            "kata-raw-nn" | "heatmap" => Self::RawNet,
            "quit" => Self::Quit,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Sent,
    WriteFailed,
    Ok,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Start,
    WorkerStart,
    Ready,
    Foreground,
    Secondary,
    LaunchFailed,
    Failed,
    Exited,
    TransportFailed,
    LeaseFailed,
    Terminate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Crash {
    Startup,
    ConfigUnavailable,
    MissingRuntime,
    Panic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameOutcome {
    Applied, Unchanged, HistoryMatch, SingleMove, Confirmed, MoveFailed, Hold, ConflictRebuild,
    RemoteRebuild, ContextRebuild, MetadataRebuild, RebuildFailed, Invalid, Yike, ReadOnly, Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    Crash(Crash),
    Settings { enabled: bool, engine: bool, gtp: bool, board: bool, network: bool },
    Application { kind: Notice, warn: bool },
    Import { imported: u64, incompatible: u64, skipped: u64, engines: u32, games: u32 },
    Network { operation: Operation, result: ResultCode, latency_ms: u64 },
    NetworkFailure(ResultCode),
    SocketFrame { sent: bool },
    Sync(SyncStep),
    BoardLink { run: u64, connection: u64 },
    BoardInterrupted { helper_frame: u64 },
    BoardReceived { helper_frame: u64, wait_us: u64 },
    BoardConsumed { outcome: FrameOutcome, duration_us: u64, changes: Option<u32>, source: crate::readboard::protocol::LastMoveSource },
    HelperLine { bytes: u64 },
    Engine(Stage),
    Command {
        kind: Command,
        outcome: Outcome,
        latency_us: u64,
    },
    Progress {
        lines: u64,
        bytes: u64,
        updates: u64,
        visits: u64,
    },
    Stdout {
        bytes: u64,
    },
    Stderr {
        bytes: u64,
    },
    Waiting,
    WorkerInput {
        bytes: u64,
    },
    Gap {
        count: u64,
        first_us: u64,
        last_us: u64,
        reason: Loss,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loss {
    Overload,
    Storage,
    BoardOverload,
    BoardStorage,
    NetworkOverload,
    NetworkStorage,
}

/// Sequence and monotonic elapsed time are local to one run, across both channels.
/// Connection is a fresh instance number; frame is a local command or search number.
/// Zero denotes no association. A nonzero session identifies a manual trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// Local Unix milliseconds at publication. A coalesced loss keeps both extrema,
    /// including across a clock correction. Earlier journals have only run + us.
    #[serde(default, deserialize_with = "wall_stamp", skip_serializing_if = "Option::is_none")]
    pub wall: Option<[u64; 2]>,
    pub seq: u64,
    pub us: u64,
    pub session: u64,
    pub connection: u64,
    pub frame: u64,
    pub event: Event,
}

// Only an absent field denotes the old format; an explicit null is corrupt.
fn wall_stamp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[u64; 2]>, D::Error> {
    <[u64; 2]>::deserialize(d).map(Some)
}

impl Record {
    fn channel(self) -> Channel {
        match self.event {
            Event::Crash(_) => Channel::Crash,
            _ if self.session == 0 => Channel::Daily,
            Event::Network { .. } | Event::SocketFrame { .. }
            | Event::Gap { reason: Loss::NetworkOverload | Loss::NetworkStorage, .. } => Channel::NetworkTrace,
            Event::Sync(_) | Event::HelperLine { .. }
            | Event::BoardLink { .. } | Event::BoardReceived { .. } | Event::BoardConsumed { .. } | Event::BoardInterrupted { .. }
            | Event::Gap { reason: Loss::BoardOverload | Loss::BoardStorage, .. } => Channel::BoardTrace,
            _ => Channel::EngineTrace,
        }
    }
}

// Two fixed-size batches (one being written, one accepting new records). Reserve space
// for lifecycle and command outcomes even when a noisy trace fills its allowance.
const LIMIT: usize = 4096;
// Beyond this many different manual sessions during a single stall, keep the
// remaining loss unassigned instead of attributing it to another session.
const GAP_LIMIT: usize = 64;
pub const UNASSIGNED_SESSION: u64 = u64::MAX;
const _: () = assert!(size_of::<Event>() <= 40);
const _: () = assert!(2 * (LIMIT + GAP_LIMIT) * size_of::<Record>() <= 1024 * 1024);

fn buffer() -> Vec<Record> {
    // Fault in the producer's pages at initialization, not on the first burst.
    let mut rows = vec![Record { wall: None, seq: 0, us: 0, session: 0, connection: 0, frame: 0, event: Event::Engine(Stage::Start) }; LIMIT + GAP_LIMIT];
    rows.clear();
    rows
}

#[derive(Default)]
struct Queue {
    batch: Vec<Record>,
    losses: Losses,
    closing: bool,
    finished: Option<bool>,
    flush: u64,
    flushed: u64,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    stopped: Condvar,
    failed: AtomicBool,
    run: u64,
    previous: std::sync::OnceLock<segments::Previous>,
    seq: AtomicU64,
}

// Keep the same monotonic source as Instant on Windows. Subtract the run anchor
// before converting to microseconds, without an intermediate absolute Duration.
#[cfg(windows)]
mod clock {
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

    fn ticks() -> u64 {
        let mut value = 0;
        // SAFETY: Windows provides QPC on all supported versions; the pointer is a
        // writable, aligned LARGE_INTEGER for the duration of the call.
        unsafe { QueryPerformanceCounter(&mut value); }
        value as u64
    }

    pub(super) struct Epoch {
        start: u64,
        frequency: u64,
    }

    impl Epoch {
        pub(super) fn now() -> Self {
            let mut frequency = 0;
            // SAFETY: same writable LARGE_INTEGER contract as QPC. Its positive
            // frequency is fixed at system boot and shared across processors.
            unsafe { QueryPerformanceFrequency(&mut frequency); }
            Self { start: ticks(), frequency: frequency as u64 }
        }

        #[inline]
        pub(super) fn micros(&self) -> u64 {
            let delta = ticks().saturating_sub(self.start);
            if self.frequency % 1_000_000 == 0 {
                delta / (self.frequency / 1_000_000)
            } else {
                (u128::from(delta) * 1_000_000 / u128::from(self.frequency)) as u64
            }
        }
    }
}

#[cfg(windows)]
use clock::Epoch;
#[cfg(not(windows))]
type Epoch = Instant;

pub(super) struct Journal {
    epoch: Epoch,
    shared: Arc<Shared>,
}

fn run_id() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64
}

impl Journal {
    pub fn new(dir: PathBuf) -> Self {
        let epoch = Epoch::now();
        let run = run_id();
        let shared = Arc::new(Shared {
            run,
            queue: Mutex::new(Queue {
                batch: buffer(),
                ..Queue::default()
            }),
            ..Shared::default()
        });
        let writer = shared.clone();
        if std::thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || {
                let guard = segments::Previous::register(&dir, run).ok().map(|(previous, guard)| {
                    let _ = writer.previous.set(previous);
                    guard
                });
                let mut output = segments::Writer::new(dir, run);
                let mut batch = buffer();
                loop {
                    let mut q = writer.queue.lock().unwrap();
                    while q.batch.is_empty() && !q.closing && q.flush == q.flushed {
                        q = writer.wake.wait(q).unwrap();
                    }
                    std::mem::swap(&mut batch, &mut q.batch);
                    let losses = std::mem::take(&mut q.losses.0);
                    let closing = q.closing;
                    let flush = (q.flush != q.flushed).then_some(q.flush);
                    drop(q);
                    if !losses.is_empty() {
                        batch.extend(losses);
                        batch.sort_unstable_by_key(|r| r.seq);
                    }
                    output.write(batch.drain(..));
                    if closing {
                        let ok = output.finish();
                        drop(guard);
                        writer.failed.store(!ok, Ordering::Release);
                        writer.queue.lock().unwrap().finished = Some(ok);
                        writer.stopped.notify_all();
                        return;
                    }
                    writer.failed.store(output.failed(), Ordering::Release);
                    if let Some(flush) = flush {
                        writer.queue.lock().unwrap().flushed = flush;
                        writer.stopped.notify_all();
                    }
                }
            })
            .is_err()
        {
            let mut q = shared.queue.lock().unwrap();
            q.closing = true;
            q.finished = Some(false);
            shared.failed.store(true, Ordering::Release);
        }
        Self { epoch, shared }
    }

    // A panic may interrupt a publisher holding the queue lock.
    #[inline(always)]
    fn stamp(&self, session: u64, connection: u64, frame: u64, event: Event) -> Record {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        Record {
            wall: Some([ms; 2]),
            seq: self.shared.seq.fetch_add(1, Ordering::Relaxed) + 1,
            #[cfg(windows)]
            us: self.epoch.micros(),
            #[cfg(not(windows))]
            us: self.epoch.elapsed().as_micros() as u64,
            session,
            connection,
            frame,
            event,
        }
    }

    pub(super) fn clear_previous(&self, logs: &std::path::Path, helper: HelperWriter) -> std::io::Result<bool> {
        if self.shared.previous.get().is_none() { self.flush(); }
        let Some(previous) = self.shared.previous.get() else { return Ok(false) };
        segments::clear_before(logs, self.shared.run, previous, helper)
    }

    pub(super) fn crash(&self, logs: &std::path::Path, kind: Crash) -> std::io::Result<PathBuf> {
        segments::write_crash(logs, self.shared.run, self.stamp(0, 0, 0, Event::Crash(kind)))
    }

    #[inline(always)]
    pub fn submit(&self, session: u64, connection: u64, frame: u64, event: Event) {
        let mut q = self.shared.queue.lock().unwrap();
        if q.closing {
            return;
        }
        let record = self.stamp(session, connection, frame, event);
        let limit = match event {
            Event::HelperLine { .. } | Event::SocketFrame { .. }
            | Event::Stdout { .. } | Event::Stderr { .. } | Event::WorkerInput { .. } => LIMIT / 2,
            Event::Progress { .. } => LIMIT * 3 / 4,
            _ if session != 0 => LIMIT * 3 / 4,
            _ => LIMIT,
        };
        if q.batch.len() >= limit {
            q.losses.add(record, Loss::Overload);
            return;
        }
        let notify = q.batch.is_empty();
        q.batch.push(record);
        drop(q);
        if notify {
            self.shared.wake.notify_one();
        }
    }

    // Only export workers wait. The UI, publishers and shutdown never wait on storage.
    pub(super) fn flush(&self) -> bool {
        let mut q = self.shared.queue.lock().unwrap();
        q.flush += 1;
        let target = q.flush;
        self.shared.wake.notify_one();
        let (q, _) = self.shared.stopped.wait_timeout_while(q, Duration::from_secs(2), |q| {
            q.flushed < target && q.finished.is_none()
        }).unwrap();
        (q.flushed >= target || q.finished == Some(true)) && !self.failed()
    }

    pub(super) fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Acquire)
    }
    pub(super) fn close(&self) {
        self.shared.queue.lock().unwrap().closing = true;
        self.shared.wake.notify_one();
    }

    pub fn finish(&self) -> bool {
        self.close();
        let q = self.shared.queue.lock().unwrap();
        let (q, _) = self
            .shared
            .stopped
            .wait_timeout_while(q, Duration::from_millis(100), |q| q.finished.is_none())
            .unwrap();
        q.finished == Some(true)
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Default)]
struct Losses(Vec<Record>);

impl Losses {
    #[cold]
    fn add(&mut self, mut row: Record, reason: Loss) {
        let (n, start, end) = match row.event {
            Event::Gap { count, first_us, last_us, .. } => (count, first_us, last_us),
            _ => (1, row.us, row.us),
        };
        let channel = row.channel();
        let reason = match (channel, reason) {
            (Channel::NetworkTrace, Loss::Storage) => Loss::NetworkStorage,
            (Channel::NetworkTrace, _) => Loss::NetworkOverload,
            (Channel::BoardTrace, Loss::Storage) => Loss::BoardStorage,
            (Channel::BoardTrace, _) => Loss::BoardOverload,
            _ => reason,
        };
        // Reserve daily and one unassigned slot per trace scope.
        if row.session != 0 && self.0.len() >= GAP_LIMIT - 4
            && !self.0.iter().any(|r| r.session == row.session && r.channel() == channel) {
            row.session = UNASSIGNED_SESSION;
        }
        if let Some(gap) = self.0.iter_mut().find(|r| r.session == row.session && r.channel() == channel) {
            if let Event::Gap { count, first_us, last_us, .. } = &mut gap.event {
                *count += n;
                *first_us = (*first_us).min(start);
                *last_us = (*last_us).max(end);
                if let (Some(span), Some([lo, hi])) = (&mut gap.wall, row.wall) {
                    span[0] = span[0].min(lo);
                    span[1] = span[1].max(hi);
                }
            }
        } else {
            self.0.push(Record {
                connection: 0,
                frame: 0,
                event: Event::Gap { count: n, first_us: start, last_us: end, reason },
                ..row
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_exit_signals_a_stalled_writer_without_waiting_for_drain() {
        let shared = Arc::new(Shared::default());
        let diagnostics = super::super::Diagnostics(Arc::new(super::super::Inner {
            journal: Some(Journal { epoch: Epoch::now(), shared: shared.clone() }),
            ..Default::default()
        }));
        let start = Instant::now();
        diagnostics.close();
        assert!(start.elapsed() < Duration::from_millis(50));
        let q = shared.queue.lock().unwrap();
        assert!(q.closing && q.finished.is_none());
    }

    #[test]
    fn manual_traffic_cannot_displace_daily_failures() {
        let journal = Journal { epoch: Epoch::now(), shared: Arc::default() };
        let events = [
            Event::Network { operation: Operation::Online, result: ResultCode::Ok, latency_ms: 1 },
            Event::Command { kind: Command::Play, outcome: Outcome::Ok, latency_us: 1 },
            Event::Sync(SyncStep::Confirmed),
        ];
        for i in 0..LIMIT {
            journal.submit(1, 0, 0, events[i % events.len()]);
        }
        let failure = Event::NetworkFailure(ResultCode::Denied);
        journal.submit(0, 0, 0, failure);
        let q = journal.shared.queue.lock().unwrap();
        assert_eq!(q.batch.last().unwrap().event, failure);
        let gaps = &q.losses.0;
        assert_eq!(gaps.len(), 3);
        for channel in [Channel::EngineTrace, Channel::NetworkTrace, Channel::BoardTrace] {
            assert!(gaps.iter().any(|row| row.channel() == channel && row.session == 1));
        }
    }

    #[test]
    fn stalled_writer_preserves_critical_events_and_reports_bounded_loss() {
        // Withhold the worker entirely: not one slot can be returned during the burst.
        let journal = Journal {
            epoch: Epoch::now(),
            shared: Arc::default(),
        };
        for _ in 0..LIMIT * 3 {
            journal.submit(1, 1, 0, Event::Stdout { bytes: 80_000 });
        }
        journal.submit(0, 1, 0, Event::Engine(Stage::Failed));
        let q = journal.shared.queue.lock().unwrap();
        assert!(q.batch.len() <= LIMIT);
        assert_eq!(q.batch.last().unwrap().event, Event::Engine(Stage::Failed));
        let gap = q.losses.0[0];
        assert_eq!(gap.session, 1);
        let Event::Gap {
            count,
            first_us,
            last_us,
            reason: Loss::Overload,
        } = gap.event
        else {
            panic!("missing gap")
        };
        assert!(first_us <= last_us);
        assert_eq!(count as usize + q.batch.len() - 1, LIMIT * 3);
        drop(q);
        for session in 2..=128 {
            journal.submit(session, 1, 0, Event::Stdout { bytes: 99 });
        }
        let q = journal.shared.queue.lock().unwrap();
        assert!(q.losses.0.len() <= GAP_LIMIT);
        assert_eq!(q.losses.0[0], gap);
        assert_eq!(q.losses.0[1].session, 2);
        assert!(matches!(q.losses.0[1].event, Event::Gap { count: 1, .. }));
        assert_eq!(q.losses.0.last().unwrap().session, UNASSIGNED_SESSION);
    }
}

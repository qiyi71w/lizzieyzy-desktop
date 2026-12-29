//! Versioned event vocabulary shared by producers and readers. No text, paths, wire IDs
//! supplied by peers, or dynamically sized fields cross the writer boundary.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod segments;
pub use segments::{read, Segment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Daily,
    EngineTrace,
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
pub enum Event {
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
}

/// Sequence and monotonic elapsed time are local to one run, across both channels.
/// Connection is a fresh instance number; frame is a local command or search number.
/// Zero denotes no association. A nonzero session identifies a manual trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub seq: u64,
    pub us: u64,
    pub session: u64,
    pub connection: u64,
    pub frame: u64,
    pub event: Event,
}

impl Record {
    fn channel(self) -> Channel {
        if self.session == 0 {
            Channel::Daily
        } else {
            Channel::EngineTrace
        }
    }
}

// Two fixed-size batches (one being written, one accepting new records). Reserve space
// for lifecycle and command outcomes even when a noisy trace fills its allowance.
const LIMIT: usize = 4096;
const _: () = assert!(2 * LIMIT * size_of::<Record>() <= 1024 * 1024);

#[derive(Default)]
struct Queue {
    batch: Vec<Record>,
    seq: u64,
    losses: [Option<Record>; 2],
    closing: bool,
    finished: Option<bool>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    stopped: Condvar,
}

pub(super) struct Journal {
    epoch: Instant,
    shared: Arc<Shared>,
}

impl Journal {
    pub fn new(dir: PathBuf) -> Self {
        let epoch = Instant::now();
        let run = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                batch: Vec::with_capacity(LIMIT + 2),
                ..Queue::default()
            }),
            ..Shared::default()
        });
        let writer = shared.clone();
        if std::thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || {
                let mut output = segments::Writer::new(dir, run);
                let mut batch = Vec::with_capacity(LIMIT + 2);
                loop {
                    let mut q = writer.queue.lock().unwrap();
                    while q.batch.is_empty() && !q.closing {
                        q = writer.wake.wait(q).unwrap();
                    }
                    std::mem::swap(&mut batch, &mut q.batch);
                    let losses = std::mem::take(&mut q.losses);
                    let closing = q.closing;
                    drop(q);
                    if losses.iter().any(Option::is_some) {
                        batch.extend(losses.into_iter().flatten());
                        batch.sort_unstable_by_key(|r| r.seq);
                    }
                    output.write(batch.drain(..));
                    if closing {
                        let ok = output.finish();
                        writer.queue.lock().unwrap().finished = Some(ok);
                        writer.stopped.notify_all();
                        return;
                    }
                }
            })
            .is_err()
        {
            let mut q = shared.queue.lock().unwrap();
            q.closing = true;
            q.finished = Some(false);
        }
        Self { epoch, shared }
    }

    pub fn submit(&self, session: u64, connection: u64, frame: u64, event: Event) {
        let mut q = self.shared.queue.lock().unwrap();
        if q.closing {
            return;
        }
        q.seq += 1;
        let record = Record {
            seq: q.seq,
            us: self.epoch.elapsed().as_micros() as u64,
            session,
            connection,
            frame,
            event,
        };
        let limit = match event {
            Event::Stdout { .. } | Event::Stderr { .. } | Event::WorkerInput { .. } => LIMIT / 2,
            Event::Progress { .. } => LIMIT * 3 / 4,
            _ => LIMIT,
        };
        if q.batch.len() >= limit {
            lose(&mut q.losses[record.channel() as usize], record, Loss::Overload);
            return;
        }
        let notify = q.batch.is_empty();
        q.batch.push(record);
        drop(q);
        if notify {
            self.shared.wake.notify_one();
        }
    }

    fn close(&self) {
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

fn lose(slot: &mut Option<Record>, row: Record, reason: Loss) {
    let (n, start, end) = match row.event {
        Event::Gap {
            count,
            first_us,
            last_us,
            ..
        } => (count, first_us, last_us),
        _ => (1, row.us, row.us),
    };
    if let Some(Record {
        event: Event::Gap { count, last_us, .. },
        ..
    }) = slot
    {
        *count += n;
        *last_us = (*last_us).max(end);
    } else {
        *slot = Some(Record {
            connection: 0,
            frame: 0,
            event: Event::Gap {
                count: n,
                first_us: start,
                last_us: end,
                reason,
            },
            ..row
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_writer_preserves_critical_events_and_reports_bounded_loss() {
        // Withhold the worker entirely: not one slot can be returned during the burst.
        let journal = Journal {
            epoch: Instant::now(),
            shared: Arc::default(),
        };
        for _ in 0..LIMIT * 3 {
            journal.submit(1, 1, 0, Event::Stdout { bytes: 80_000 });
        }
        journal.submit(0, 1, 0, Event::Engine(Stage::Failed));
        let q = journal.shared.queue.lock().unwrap();
        assert!(q.batch.len() <= LIMIT);
        assert_eq!(q.batch.last().unwrap().event, Event::Engine(Stage::Failed));
        let gap = q.losses[Channel::EngineTrace as usize].unwrap();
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
    }
}

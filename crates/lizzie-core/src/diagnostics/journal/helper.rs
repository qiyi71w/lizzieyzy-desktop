//! Closed projection of the helper journal. Neither V1 text nor legacy directories
//! are input. Times and sequence numbers belong to the helper, not the workbench.
use super::{segments, Segment};
use crate::readboard::{logging::readboard_log_directory, protocol::LastMoveSource};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Connection, Capture, Recognition, Dispatch, Pending, Attempt, Confirmation, Result,
    Authorization, Control, Inbound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ready, Closed, Ok, Failed, Invalid, Retry, Unchanged, Prime, Retired, Sent, StableSent,
    Disconnected, Queued, Rejected, Waiting, Visible, Absent, Cancelled, Skipped, Exception,
    Enabled, Disabled, Unknown, Received, Timeout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loss { Overload, Storage }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    Sync {
        stage: Stage,
        outcome: Outcome,
        duration_us: u64,
        r#move: u64,
        changes: i32,
        source: LastMoveSource,
        path: u32,
        failure: u32,
        cached: bool,
        rebuild: bool,
        black: u32,
        white: u32,
        rows: u32,
        verify: bool,
    },
    Gap { count: u64, first_us: u64, last_us: u64, reason: Loss },
}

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

pub fn read(logs: &Path, trace: bool) -> io::Result<impl Iterator<Item = io::Result<Segment<Record>>>> {
    let dir = readboard_log_directory(logs);
    if logs.is_symlink() || dir.is_symlink() { return Err(io::Error::other("unexpected helper link")); }
    segments::read_stream(&dir, if trace { "trace" } else { "daily" }, &Default::default(), move |row: &Record| {
        row.seq != 0 && (row.session != 0) == trace
            && (trace || !matches!(row.event, Event::Sync { stage: Stage::Inbound, .. }))
    })
}

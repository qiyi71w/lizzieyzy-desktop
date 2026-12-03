//! Contract types of engine performance (see `../contract.rs`).

use lizzie_core::api::*;
use lizzie_core::engine::command_line::{CommandFile, CommandReading, KataGoFiles, NamedFile};
use lizzie_core::engine::tuning::{GtpConfiguration, ThreadPolicy, ThreadSource};
use ts_rs::Config;

pub fn decls(cfg: &Config) -> Vec<String> {
    crate::decls![cfg; ThreadSource, ThreadPolicy, GtpConfiguration, CommandFile, NamedFile, KataGoFiles, CommandReading, TuningCommand, ScanChooserText, TuningResult, TuningProfileView, BenchmarkTaskView, BenchmarkOutput, TuningOutcome, TuningView]
}

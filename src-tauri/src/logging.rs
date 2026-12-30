//! The host, workbench and adapters share one typed journal. No formatted log messages.
use lizzie_core::diagnostics::journal::{self, Crash, Notice, Operation, ResultCode};
use lizzie_core::diagnostics::Diagnostics;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

pub struct Log(pub Diagnostics);

impl Log {
    pub fn info(&self, kind: Notice) {
        self.0.application(kind, false);
    }

    pub fn warn(&self, kind: Notice) {
        self.0.application(kind, true);
    }
}

static DIAGNOSTICS: OnceLock<Diagnostics> = OnceLock::new();

pub fn install_diagnostics(diagnostics: Diagnostics) {
    let _ = DIAGNOSTICS.set(diagnostics);
}

pub fn network(operation: Operation, result: ResultCode, started: Instant) {
    if let Some(diagnostics) = DIAGNOSTICS.get() {
        diagnostics.network(operation, result, started.elapsed().as_millis() as u64);
    }
}

pub fn socket_frame(sent: bool) {
    if let Some(diagnostics) = DIAGNOSTICS.get() {
        diagnostics.socket_frame(sent);
    }
}

pub fn record_crash(logs: &std::path::Path, kind: Crash) -> std::io::Result<PathBuf> {
    match DIAGNOSTICS.get() {
        Some(diagnostics) => diagnostics.record_crash(logs, kind),
        None => journal::record_crash(logs, kind),
    }
}

pub fn install_panic_hook(logs: Option<PathBuf>) {
    std::panic::set_hook(Box::new(move |_| {
        if let Some(dir) = &logs {
            let _ = record_crash(dir, Crash::Panic);
        }
        // The default hook prints the panic payload and source path.
        eprintln!("LizzieYzy Next: panic");
    }));
}

//! Application log (`logs/app.log`) and crash log (`logs/crash.log`) in the product's data
//! directory, the files Java's "诊断与日志" dialog points at. Record contents and full paths are
//! not logged; file names only. Every line passes the credential sanitizer before it is written
//! (`SanitizingEncoder`).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotate `app.log` to `app.log.1` at start once it exceeds this size.
const ROTATE_BYTES: u64 = 1024 * 1024;

pub struct Log {
    file: Mutex<Option<File>>,
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// File name of a path, for log lines.
pub fn file_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A read failure for log lines: the I/O error text (no path or contents), or only the fact
/// that the text is not a valid record, because parser messages quote the record.
pub fn read_error(e: &lizzie_core::formats::ReadError) -> String {
    match e {
        lizzie_core::formats::ReadError::Io(m) | lizzie_core::formats::ReadError::NotFound(m) => {
            format!("read failed: {m}")
        }
        lizzie_core::formats::ReadError::Invalid(_) => "not a valid record".to_string(),
    }
}

impl Log {
    pub fn start(dir: &Path) -> Log {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("app.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > ROTATE_BYTES) {
            let _ = std::fs::rename(&path, dir.join("app.log.1"));
        }
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        Log { file: Mutex::new(file) }
    }

    fn write(&self, level: &str, message: &str) {
        let message = lizzie_core::sanitize::sanitize(message);
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{} {level} {message}", timestamp());
        }
    }

    pub fn info(&self, message: &str) {
        self.write("INFO", message);
    }

    pub fn warn(&self, message: &str) {
        self.write("WARN", message);
    }

    /// A diagnostic record (诊断与日志's modules).
    pub fn debug(&self, message: &str) {
        self.write("DEBUG", message);
    }
}

/// The application's diagnostics recorder, for the network adapters that run outside the
/// workbench (Java's static `NetworkObservation`). Set once at start with the log folder.
static DIAGNOSTICS: OnceLock<lizzie_core::diagnostics::Diagnostics> = OnceLock::new();

pub fn install_diagnostics(diagnostics: lizzie_core::diagnostics::Diagnostics) {
    let _ = DIAGNOSTICS.set(diagnostics);
}

/// One network exchange of an adapter (Java `NetworkObservation.recordNetwork` /
/// `recordRemote`).
pub fn network(exchange: &lizzie_core::diagnostics::NetworkExchange) {
    if let Some(diagnostics) = DIAGNOSTICS.get() {
        diagnostics.network(exchange);
    }
}

/// Appends one timestamped entry to `crash.log` in `logs_dir`; returns the file on success.
pub fn append_crash(logs_dir: &Path, entry: &str) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(logs_dir);
    let path = logs_dir.join("crash.log");
    let mut f = OpenOptions::new().create(true).append(true).open(&path).ok()?;
    writeln!(f, "{} {entry}", timestamp()).ok()?;
    Some(path)
}

/// Records panics in `crash.log`. Installed before the application is built so that failures
/// while creating the window are recorded too.
pub fn install_panic_hook(logs_dir: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        append_crash(&logs_dir, &format!("PANIC {info}"));
        default(info);
    }));
}

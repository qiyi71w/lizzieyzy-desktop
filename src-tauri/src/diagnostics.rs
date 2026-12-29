//! Build the default ZIP from the closed host schema, never from files or settings snapshots.
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use lizzie_core::diagnostics::journal::{self, Channel, Event, Loss, Record};
use lizzie_core::diagnostics::Diagnostics;
use lizzie_core::workbench::Workbench;

pub fn default_file_name() -> &'static str {
    "lizzieyzy-next-diagnostics.zip"
}

/// The Windows version with its update level (`10.0.19045.2965`), as `winver` shows it. The
/// update level is only in the registry; the version APIs stop at the build number.
#[cfg(windows)]
fn windows_version() -> Option<String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

    fn read<const N: usize>(name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<[u16; N]> {
        let mut value = [0u16; N];
        let mut size = std::mem::size_of_val(&value) as u32;
        let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        // SAFETY: `value` is writable for the `size` bytes given.
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, kind, None, Some(value.as_mut_ptr().cast()), Some(&mut size)) }
            .is_ok()
            .then_some(value)
    }
    let number = |name| read::<2>(name, RRF_RT_REG_DWORD).map(|[low, high]| u32::from(low) | u32::from(high) << 16);
    let build = read::<16>(w!("CurrentBuildNumber"), RRF_RT_REG_SZ)?;
    let build = String::from_utf16_lossy(build.split(|c| *c == 0).next()?).parse::<u32>().ok()?;
    let major = number(w!("CurrentMajorVersionNumber"))?;
    let minor = number(w!("CurrentMinorVersionNumber"))?;
    Some(format!("{major}.{minor}.{build}.{}", number(w!("UBR"))?))
}

#[cfg(not(windows))]
fn windows_version() -> Option<String> {
    None
}

pub struct Package {
    logs: PathBuf,
    recorder: Diagnostics,
    version: String,
}

/// Deliberately exhaustive. A new local event needs a sharing decision here.
fn shareable(row: &Record) -> bool {
    row.session == 0 && match row.event {
        Event::Crash(_) | Event::Settings { .. } | Event::Application { .. } | Event::Import { .. }
        | Event::Network { .. } | Event::NetworkFailure(_) | Event::Sync(_) | Event::Engine(_)
        | Event::Command { .. } | Event::Progress { .. } | Event::Waiting => true,
        Event::Gap { reason, .. } => matches!(reason, Loss::Overload | Loss::Storage),
        Event::SocketFrame { .. } | Event::HelperLine { .. } | Event::Stdout { .. }
        | Event::Stderr { .. } | Event::WorkerInput { .. } => false,
    }
}

impl Package {
    pub fn collect(wb: &Workbench, version: &str) -> Self {
        Self {
            logs: wb.storage().logs_dir.clone(),
            recorder: wb.diagnostics().clone(),
            version: version.to_owned(),
        }
    }

    /// Drain, read and compress outside the workbench lock. Atomic replacement also keeps
    /// an existing export intact on failure. File names and ZIP dates are constant.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let flushed = self.recorder.flush();
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        let mut zip = zip::ZipWriter::new(&mut tmp);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        zip.start_file("events.jsonl", options)?;
        let mut runs = std::collections::HashMap::new();
        let mut unreadable = 0u64;
        let mut incomplete = 0u64;
        let mut omitted = 0u64;
        for channel in [Channel::Daily, Channel::Crash] {
            let Ok(segments) = journal::read(&self.logs, channel) else {
                unreadable += 1;
                continue;
            };
            for segment in segments {
                let Ok(segment) = segment else {
                    unreadable += 1;
                    continue;
                };
                let next = runs.len() as u64 + 1;
                let run = *runs.entry(segment.run).or_insert(next);
                incomplete += u64::from(segment.incomplete);
                for row in segment.records {
                    if !shareable(&row) {
                        omitted += 1;
                        continue;
                    }
                    // Never expose the local wall-clock anchor, even in a member name.
                    serde_json::to_writer(&mut zip, &(run, row))?;
                    zip.write_all(b"\n")?;
                }
            }
        }
        let other_history = match std::fs::read_dir(&self.logs) {
            Ok(mut entries) => entries.any(|e| e.map_or(true, |entry| entry.file_name() != "journal-v1")),
            Err(_) => true,
        };
        let manifest = serde_json::json!({
            "app": self.version, "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "osVersion": windows_version(), "files": ["events.jsonl"],
            "gaps": {
                "pendingOrFailedWrites": !flushed || self.recorder.journal_failed(),
                "unreadable": unreadable, "unsealedOrDamaged": incomplete,
                "omitted": omitted, "excludedOtherHistory": other_history,
            },
        });
        zip.start_file("manifest.json", options)?;
        serde_json::to_writer_pretty(&mut zip, &manifest)?;
        zip.finish()?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lizzie_core::diagnostics::journal::{Crash, Notice};
    use std::io::Read;

    #[test]
    fn crash_and_daily_events_keep_their_order_across_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let first = Diagnostics::new(logs.clone());
        first.application(Notice::Startup, false);
        first.record_crash(&logs, Crash::Panic).unwrap();
        first.record_crash(&logs, Crash::Panic).unwrap();
        assert!(first.finish());
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs, version: "1.2.3".into() };
        package.recorder.application(Notice::Startup, false);
        let path = temp.path().join("restart.zip");
        package.write(&path).unwrap();
        assert!(package.recorder.finish());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut events = String::new();
        archive.by_name("events.jsonl").unwrap().read_to_string(&mut events).unwrap();
        let mut rows: Vec<(u64, Record)> = events.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        rows.sort_by_key(|(run, row)| (*run, row.seq));
        assert_eq!(rows.iter().map(|(run, row)| (*run, row.seq)).collect::<Vec<_>>(), [(1, 1), (1, 2), (1, 3), (2, 1)]);
        assert!(rows[1..3].iter().all(|(_, row)| row.event == Event::Crash(Crash::Panic) && row.us >= rows[0].1.us));
    }

    #[test]
    fn only_shareable_neighbors_survive_untrusted_history_and_a_damaged_segment() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("private-folder");
        let journal = logs.join("journal-v1");
        std::fs::create_dir_all(logs.join("readboard")).unwrap();
        std::fs::create_dir(&journal).unwrap();
        for name in ["app.log", "crash.log", "readboard/app.log", "readboard/frame.png"] {
            std::fs::write(logs.join(name), "Cookie: private-session").unwrap();
        }
        let make = |seq, event| Record { seq, us: seq, session: 0, frame: 0, connection: 0, event };
        let mut source = std::fs::File::create(journal.join("daily.2026-12-27.1799900000000000000.1.jsonl")).unwrap();
        for row in [
            make(1, Event::Application { kind: Notice::Startup, warn: false }),
            make(2, Event::Stdout { bytes: 500 }),
            make(3, Event::Application { kind: Notice::ImportFailed, warn: true }),
        ] {
            writeln!(source, "{}", serde_json::to_string(&row).unwrap()).unwrap();
            if row.seq == 1 {
                let mut extra = serde_json::to_value(row).unwrap();
                extra["detail"] = "private-echo".into();
                writeln!(source, "{extra}").unwrap();
            }
        }
        drop(source);
        journal::record_crash(&logs, Crash::Startup).unwrap();
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs, version: "1.2.3".into() };
        let path = temp.path().join("private-name.zip");
        std::fs::write(&path, "old").unwrap();
        package.write(&path).unwrap();
        assert!(package.recorder.finish());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        assert_eq!(archive.len(), 2);
        let mut events = String::new();
        let mut manifest = String::new();
        archive.by_name("events.jsonl").unwrap().read_to_string(&mut events).unwrap();
        archive.by_name("manifest.json").unwrap().read_to_string(&mut manifest).unwrap();
        for text in [&events, &manifest] {
            assert!(!text.contains("private-") && !text.contains("1799900000000000000"));
        }
        let rows: Vec<(u64, Record)> = events.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(rows.iter().map(|(run, row)| (*run, row.seq)).collect::<Vec<_>>(), [(1, 1), (1, 3), (2, 1)]);
        assert_eq!(rows[1].1.event, Event::Application { kind: Notice::ImportFailed, warn: true });
        assert_eq!(rows[2].1.event, Event::Crash(Crash::Startup));
        let info: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(info["gaps"]["excludedOtherHistory"], true);
        assert_eq!(info["gaps"]["unsealedOrDamaged"], 1);
        assert_eq!(info["gaps"]["omitted"], 1);
    }
}

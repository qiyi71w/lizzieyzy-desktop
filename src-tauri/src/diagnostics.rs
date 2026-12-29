//! Build the default ZIP from closed, separately clocked host and helper records.
use std::collections::{HashMap, HashSet};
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
        | Event::Command { .. } | Event::Progress { .. } | Event::Waiting
        | Event::BoardReceived { .. } | Event::BoardConsumed { .. } | Event::BoardInterrupted { .. } => true,
        Event::Gap { reason, .. } => matches!(reason, Loss::Overload | Loss::Storage),
        Event::BoardLink { .. } | Event::SocketFrame { .. } | Event::HelperLine { .. } | Event::Stdout { .. }
        | Event::Stderr { .. } | Event::WorkerInput { .. } => false,
    }
}

// Both sides can restart, reusing connection and frame numbers. Keep only one-to-one
// bindings. The helper run anchor and its original connection never leave this map.
type Endpoint = (u64, u64);

#[derive(Default)]
struct Links {
    peers: HashMap<Endpoint, Option<Endpoint>>,
    hosts: HashMap<Endpoint, Option<Endpoint>>,
}

impl Links {
    fn insert(&mut self, host: Endpoint, peer: Endpoint) {
        for (map, key, value) in [(&mut self.peers, peer, host), (&mut self.hosts, host, peer)] {
            let slot = map.entry(key).or_insert(Some(value));
            if *slot != Some(value) { *slot = None; }
        }
    }

    fn host(&self, peer: Endpoint) -> Option<Endpoint> {
        let host = (*self.peers.get(&peer)?)?;
        (*self.hosts.get(&host)? == Some(peer)).then_some(host)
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
        let mut runs = HashMap::new();
        let mut links = Links::default();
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
                    if let Event::BoardLink { run: peer, connection } = row.event {
                        if row.connection != 0 && row.frame == 0 && peer != 0 && connection != 0 {
                            links.insert((run, row.connection), (peer, connection));
                        } else {
                            omitted += 1;
                        }
                        continue;
                    }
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
        let mut files = vec!["events.jsonl"];
        let mut found = HashSet::new();
        // A trace may copy the same frame under a different sequence number. Only
        // the daily channel belongs in a default export, even for damaged history.
        match journal::helper::read(&self.logs, false) {
            Err(_) => unreadable += 1,
            Ok(segments) => {
                let mut previous = (0, 0);
                for segment in segments {
                    let Ok(segment) = segment else {
                        unreadable += 1;
                        continue;
                    };
                    incomplete += u64::from(segment.incomplete);
                    for mut row in segment.records {
                        let Some((run, connection)) = links.host((segment.run, row.connection)) else {
                            omitted += 1;
                            continue;
                        };
                        if (segment.run, row.seq) <= previous {
                            omitted += 1;
                            continue;
                        }
                        previous = (segment.run, row.seq);
                        if found.is_empty() {
                            zip.start_file("helper.jsonl", options)?;
                            files.push("helper.jsonl");
                        }
                        found.insert((run, connection));
                        row.connection = connection;
                        serde_json::to_writer(&mut zip, &(run, row))?;
                        zip.write_all(b"\n")?;
                    }
                }
            }
        }
        let other_history = match std::fs::read_dir(&self.logs) {
            Ok(mut entries) => entries.any(|e| e.map_or(true, |entry| entry.file_name() != "journal-v1")),
            Err(_) => true,
        };
        let manifest = serde_json::json!({
            "app": self.version, "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "osVersion": windows_version(), "files": files,
            "gaps": {
                "pendingOrFailedWrites": !flushed || self.recorder.journal_failed(),
                "unreadable": unreadable, "unsealedOrDamaged": incomplete,
                "omitted": omitted, "excludedOtherHistory": other_history,
                "connectionsWithoutHelperHistory": links.hosts.len() - found.len(),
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
    fn helper_history_needs_an_unambiguous_link_and_a_closed_daily_event() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let helper = logs.join("readboard-v1/journal-v1");
        let host = logs.join("journal-v1");
        std::fs::create_dir_all(&helper).unwrap();
        std::fs::create_dir(&host).unwrap();
        let peer = 1798537673050608291;
        for (run, local, remote) in [(1, 7, 4), (2, 7, 5), (3, 8, 6), (4, 9, 6)] {
            let mut file = std::fs::File::create(host.join(format!("daily.2026-12-27.{run}.1.jsonl"))).unwrap();
            for (seq, event) in [Event::BoardLink { run: peer, connection: remote },
                Event::BoardReceived { helper_frame: 1, wait_us: 20 }].into_iter().enumerate() {
                let row = Record { seq: seq as u64 + 1, us: 30, session: 0, connection: local, frame: seq as u64, event };
                writeln!(file, "{}", serde_json::to_string(&row).unwrap()).unwrap();
            }
            writeln!(file, "null").unwrap();
        }
        let mut file = std::fs::File::create(helper.join(format!("daily.2026-12-27.{peer}.1.jsonl"))).unwrap();
        let mut row = serde_json::json!({"seq":1, "us":100, "session":0, "connection":4, "frame":1,
            "event":{"sync":{"stage":"dispatch", "outcome":"sent", "duration_us":4, "move":0,
                "changes":-1, "source":"red_blue_marker", "path":0, "failure":0, "cached":false,
                "rebuild":false, "black":0, "white":0, "rows":19, "verify":false}}});
        writeln!(file, "{row}\n{row}").unwrap();
        row["seq"] = 2.into();
        row["event"]["sync"]["token"] = "PRIVATE_MARKER".into();
        writeln!(file, "{row}").unwrap();
        row["event"] = serde_json::json!({"gap":{"count":3,"first_us":22,"last_us":29,"reason":"storage"}});
        for (seq, id, session) in [(3, 5, 0), (4, 6, 0), (5, 7, 0), (6, 4, 2)] {
            row["seq"] = seq.into();
            row["connection"] = id.into();
            row["session"] = session.into();
            writeln!(file, "{row}").unwrap();
        }
        write!(file, "PRIVATE_MARKER").unwrap();
        drop(file);
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs, version: "1.2.3".into() };
        let path = temp.path().join("linked.zip");
        package.write(&path).unwrap();
        assert!(package.recorder.finish());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut member = |name| {
            let mut text = String::new();
            archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
            assert!(!text.contains("PRIVATE_MARKER") && !text.contains(&peer.to_string()));
            text
        };
        let events = member("events.jsonl");
        assert_eq!(events.matches("board_received").count(), 4);
        let rows: Vec<serde_json::Value> = member("helper.jsonl").lines().map(|s| serde_json::from_str(s).unwrap()).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], 1);
        assert_eq!(rows[0][1]["connection"], 7);
        assert_eq!(rows[0][1]["event"]["sync"]["outcome"], "sent");
        assert_eq!(rows[1][0], 2);
        assert_eq!(rows[1][1]["connection"], 7);
        assert_eq!(rows[1][1]["event"]["gap"]["count"], 3);
        let info: serde_json::Value = serde_json::from_str(&member("manifest.json")).unwrap();
        assert_eq!(info["gaps"]["connectionsWithoutHelperHistory"], 2);
        assert_eq!(info["gaps"]["unsealedOrDamaged"], 1);
        assert_eq!(info["gaps"]["omitted"], 3);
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

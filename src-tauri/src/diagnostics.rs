//! The dialog and ZIP use the same closed projection of separately clocked journals.
pub mod images;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lizzie_core::api::{DiagnosticHistory, DiagnosticSelection};
use lizzie_core::diagnostics::journal::{self, helper, Channel, Event, Loss, Record, Segment};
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
}

/// Deliberately exhaustive. A new local event needs a sharing decision here.
fn shareable(row: &Record) -> bool {
    match row.event {
        Event::Crash(_) | Event::Settings { .. } | Event::Application { .. } | Event::Import { .. }
        | Event::Network { .. } | Event::NetworkFailure(_) | Event::Sync(_) | Event::Engine(_)
        | Event::Command { .. } | Event::Progress { .. } | Event::Waiting
        | Event::BoardReceived { .. } | Event::BoardConsumed { .. } | Event::BoardInterrupted { .. } => true,
        Event::Gap { reason, .. } => row.session != 0 || matches!(reason, Loss::Overload | Loss::Storage),
        Event::SocketFrame { .. } | Event::HelperLine { .. } | Event::Stdout { .. }
        | Event::Stderr { .. } | Event::WorkerInput { .. } => row.session != 0,
        Event::BoardLink { .. } => false,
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

// Serialize user-initiated disk operations only. Neither producer nor writer takes this lock.
static HISTORY: Mutex<()> = Mutex::new(());

// Keep the run from a validated filename even when no row could be decoded.
// Unsealed legacy streams can extend past their readable prefix. File inventory
// is local; once a period is chosen report only affected or indeterminate files.
#[derive(Default)]
struct Damage {
    inventory_incomplete: u64,
    inventory_unreadable: u64,
    incomplete: u64,
    unreadable: u64,
    uncertain: u64,
    runs: HashMap<u64, RunDamage>,
}

// A missing registration does not date a run. Wait for all channels before
// applying bounds that assume the host used only its elapsed clock.
#[derive(Default)]
struct RunDamage {
    elapsed: bool,
    wall: bool,
    outside_incomplete: u64,
    outside_unreadable: u64,
}

impl Damage {
    fn finish(mut self, host: Option<&journal::RunOrder>, info: &mut DiagnosticHistory) {
        if let Some(order) = host {
            for (run, evidence) in self.runs {
                if evidence.elapsed && !evidence.wall && !order.registered(run) { continue; }
                self.incomplete += evidence.outside_incomplete;
                self.unreadable += evidence.outside_unreadable;
                self.uncertain += evidence.outside_incomplete + evidence.outside_unreadable;
            }
        }
        info.inventory_incomplete += self.inventory_incomplete;
        info.inventory_unreadable += self.inventory_unreadable;
        info.unreadable += self.unreadable;
        info.incomplete += self.incomplete;
        info.uncertain_files += self.uncertain;
    }
    fn unreadable(&mut self, error: io::Error, window: &Window, report: bool) {
        self.inventory_unreadable += 1;
        if !report { return; }
        let run = journal::unreadable_run(&error);
        if let Some(run) = run.filter(|run| window.after(run / 1_000_000)) {
            self.runs.entry(run).or_default().outside_unreadable += 1;
            return;
        }
        self.unreadable += 1;
        self.uncertain += 1;
    }

    fn damaged<T>(&mut self, part: &Segment<T>, stamp: impl Fn(&T) -> Stamp, window: &Window, report: bool, host: bool) {
        if host && window.selection.is_some() {
            let evidence = self.runs.entry(part.run).or_default();
            evidence.wall |= part.rejected_wall;
            for row in &part.records {
                let time = stamp(row);
                if time.wall.is_some() { evidence.wall = true; break; }
                if time.seq != 0 && time.range(part.run).is_some() { evidence.elapsed = true; }
            }
        }
        if !part.incomplete { return; }
        self.inventory_incomplete += 1;
        if !report { return; }
        let known = part.records.iter().any(|r| {
            let time = stamp(r);
            window.reports(part.run, time) && time.range(part.run).is_some()
        });
        if !known {
            // A broken prefix cannot tighten the lower bound, nor can a bad
            // tail or missing seal establish an upper bound.
            let first = if part.missing_prefix { None } else { part.records.first() };
            let lower = first.and_then(|r| stamp(r).range(part.run)).map_or(part.run / 1_000_000, |[a, _]| a);
            if window.after(lower) || (!part.missing_suffix && !part.records.is_empty() && window.selection.is_some_and(|s|
                part.records.iter().all(|r| stamp(r).range(part.run).is_some_and(|[_, b]| b < s.start_ms)))) {
                self.runs.entry(part.run).or_default().outside_incomplete += 1;
                return;
            }
            self.uncertain += 1;
        }
        self.incomplete += 1;
    }
}

// Merge the bounded segment readers, not the entire decompressed history. Sequence is
// shared by channels within one process; gaps can be flushed after a later event.
fn merge<T, I>(
    streams: impl Iterator<Item = (bool, io::Result<I>)>,
    stamp: impl Fn(&T) -> Stamp + Copy,
    host: Option<&journal::RunOrder>,
    window: &Window,
    info: &mut DiagnosticHistory,
    mut visit: impl FnMut(u64, T, bool, &mut DiagnosticHistory) -> io::Result<()>,
) -> io::Result<()>
where I: Iterator<Item = io::Result<Segment<T>>> {
    let damage = std::cell::RefCell::new(Damage::default());
    let mut channels: Vec<_> = streams.filter_map(|(trace, stream)| {
        let report = window.channel(trace);
        let damage = &damage;
        let parts = match stream {
            Ok(parts) => parts,
            Err(e) => {
                damage.borrow_mut().unreadable(e, window, report);
                return None;
            }
        };
        Some(parts.filter_map(move |part| {
            let mut part = match part {
                Ok(part) => part,
                Err(e) => {
                    damage.borrow_mut().unreadable(e, window, report);
                    return None;
                }
            };
            damage.borrow_mut().damaged(&part, stamp, window, report, host.is_some());
            part.records.sort_unstable_by_key(|r| stamp(r).seq);
            let run = part.run;
            let rank = host.map_or(0, |order| order.rank(run));
            Some(part.records.into_iter().map(move |row| (rank, run, row)))
        }).flatten().peekable())
    }).collect();
    let mut previous = None;
    while let Some((key, i)) = channels.iter_mut().enumerate().filter_map(|(i, stream)| {
        stream.peek().map(|(rank, run, row)| ((*rank, *run, stamp(row).seq), i))
    }).min() {
        let (_, run, row) = channels[i].next().unwrap();
        let ordered = key.2 != 0 && previous.is_none_or(|p| key > p);
        if ordered { previous = Some(key); }
        else if window.reports(run, stamp(&row)) { info.omitted += 1; }
        // Even a duplicate sequence can contradict another row's connection binding.
        visit(run, row, ordered, info)?;
    }
    drop(channels);
    damage.into_inner().finish(host, info);
    Ok(())
}

#[derive(Clone, Copy)]
struct Stamp {
    seq: u64,
    us: u64,
    trace: bool,
    gap: Option<[u64; 2]>,
    wall: Option<[u64; 2]>,
}

impl Stamp {
    fn host(r: &Record) -> Self {
        let gap = match r.event { Event::Gap { first_us, last_us, .. } => Some([first_us, last_us]), _ => None };
        Self { seq: r.seq, us: r.us, trace: r.session != 0, gap, wall: r.wall }
    }

    fn helper(r: &helper::Record) -> Self {
        let gap = match r.event { helper::Event::Gap { first_us, last_us, .. } => Some([first_us, last_us]), _ => None };
        Self { seq: r.seq, us: r.us, trace: r.session != 0, gap, wall: None }
    }

    fn relative(run: u64, us: u64) -> Option<u64> {
        us.checked_mul(1000)?.checked_add(run).map(|ns| ns / 1_000_000)
    }

    fn range(self, run: u64) -> Option<[u64; 2]> {
        let [first, last] = self.gap.unwrap_or([self.us; 2]);
        if first > last { return None; }
        match self.wall {
            Some([lo, hi]) => (lo <= hi && hi <= u64::MAX / 1_000_000 && (lo == hi || self.gap.is_some())).then_some([lo, hi]),
            None => Some([Self::relative(run, first)?, Self::relative(run, last)?]),
        }
    }
}

// A helper has its own monotonic clock. Do not correct it from the host clock.
// Instead, withhold rows whose membership depends on an observed wall-clock step.
#[derive(Default)]
struct Drift { min: i64, max: i64 }

impl Drift {
    fn observe(&mut self, run: u64, stamp: Stamp) {
        if let (Some([ms, _]), None, Some(estimate)) = (stamp.wall, stamp.gap, Stamp::relative(run, stamp.us)) {
            if ms <= u64::MAX / 1_000_000 {
                let delta = ms as i64 - estimate as i64;
                self.min = self.min.min(delta);
                self.max = self.max.max(delta);
            }
        }
    }
}

#[derive(Default)]
struct Projection {
    info: DiagnosticHistory,
    links: Links,
    // Assign archive IDs at first emission, even for helper-only selections.
    runs: HashMap<u64, usize>,
    order: journal::RunOrder,
    helpers: BTreeMap<u64, std::collections::BTreeSet<(usize, u64)>>,
    bounds: BTreeMap<(u64, bool, bool), [u64; 2]>,
}

struct Window {
    selection: Option<DiagnosticSelection>,
    preview: bool,
}

impl Window {
    fn details(&self) -> bool { self.selection.is_some_and(|s| s.details) }
    fn channel(&self, trace: bool) -> bool { !trace || self.details() || (self.preview && self.selection.is_none()) }
    fn after(&self, start: u64) -> bool { self.selection.is_some_and(|s| start >= s.end_ms) }

    fn reports(&self, run: u64, stamp: Stamp) -> bool {
        self.channel(stamp.trace) && self.selection.is_none_or(|s| {
            stamp.range(run).is_none_or(|[a, b]| b >= s.start_ms && a < s.end_ms)
        })
    }

    fn includes(&self, run: u64, stamp: Stamp, helper: Option<&Drift>,
        bounds: &mut BTreeMap<(u64, bool, bool), [u64; 2]>, info: &mut DiagnosticHistory) -> bool {
        let Some([start, end]) = stamp.range(run) else {
            if self.channel(stamp.trace) { info.omitted += 1; }
            return false;
        };
        if self.preview {
            let span = bounds.entry((run, helper.is_some(), stamp.trace)).or_insert([start, end]);
            span[0] = span[0].min(start);
            span[1] = span[1].max(end);
            if stamp.gap.is_some() && self.reports(run, stamp) { info.losses.push([start, end]); }
        }
        if stamp.trace && !self.details() { return false; }
        if let Some(s) = self.selection {
            let (lo, hi) = helper.map_or((start, end), |d| (start.saturating_add_signed(d.min), end.saturating_add_signed(d.max)));
            if hi < s.start_ms || lo >= s.end_ms { return false; }
            // A coalesced loss cannot be split. Older gap records also have a
            // separate flush stamp; it must not disclose an out-of-window time.
            if lo < s.start_ms || hi >= s.end_ms || (stamp.wall.is_none() && stamp.gap.is_some()
                && !Stamp::relative(run, stamp.us).is_some_and(|at| (s.start_ms..s.end_ms).contains(&at))) {
                info.omitted += 1;
                return false;
            }
        }
        info.selected += 1;
        true
    }
}

// An allowlist, not the local record: no wall time or future local fields in a ZIP.
#[derive(serde::Serialize)]
struct SharedHost {
    seq: u64,
    us: u64,
    session: u64,
    connection: u64,
    frame: u64,
    event: Event,
}

enum Entry {
    Host(SharedHost),
    Helper(helper::Record),
}

impl Package {
    pub fn collect(wb: &Workbench) -> Self {
        Self { logs: wb.storage().logs_dir.clone(), recorder: wb.diagnostics().clone() }
    }

    pub fn clear_previous(&self, helper: journal::HelperWriter) -> io::Result<bool> {
        let _guard = HISTORY.lock().unwrap();
        self.recorder.clear_previous(&self.logs, helper)
    }

    pub fn history(&self, selection: Option<DiagnosticSelection>) -> DiagnosticHistory {
        let _guard = HISTORY.lock().unwrap();
        let flushed = self.recorder.flush();
        let mut scan = self.project(Window { selection, preview: true }, |_, _| Ok(())).unwrap();
        scan.info.pending_or_failed_writes = !flushed || self.recorder.journal_failed();
        for ((_, _, trace), span) in scan.bounds {
            if trace { scan.info.details.push(span); } else { scan.info.daily.push(span); }
        }
        scan.info
    }

    fn project(&self, window: Window, mut emit: impl FnMut(usize, Entry) -> io::Result<()>) -> io::Result<Projection> {
        let mut projection = Projection::default();
        let mut drift = HashMap::<u64, Drift>::new();
        let mut linked = HashMap::new();
        let mut missing = HashSet::new();
        let Projection { info, runs, helpers, bounds, links, order } = &mut projection;
        *order = journal::RunOrder::load(&self.logs).unwrap_or_default();
        let all = window.preview || window.details();
        // Board trace can also contain a binding. Never serialize the binding itself.
        let channels = [Channel::Daily, Channel::Crash, Channel::BoardTrace, Channel::EngineTrace, Channel::NetworkTrace];
        // Selected archives also inspect out-of-scope clock samples, exactly as
        // the preview does. No manual payload is shared without this selection.
        let host = channels.into_iter().take(if window.preview || window.selection.is_some() { 5 } else { 3 }).map(|c|
            (!matches!(c, Channel::Daily | Channel::Crash), order.read(&self.logs, c)));
        merge(host, Stamp::host, Some(order), &window, info, |run, row, ordered, info| {
            let stamp = Stamp::host(&row);
            if ordered && row.wall.is_some() && window.selection.is_some() {
                drift.entry(run).or_default().observe(run, stamp);
            }
            if let Event::BoardLink { run: peer, connection } = row.event {
                if row.seq != 0 && row.connection != 0 && row.frame == 0 && peer != 0 && connection != 0 {
                    links.insert((run, row.connection), (peer, connection));
                } else if ordered && window.reports(run, stamp) { info.omitted += 1; }
                return Ok(());
            }
            if !ordered { return Ok(()); }
            if !shareable(&row) {
                if window.reports(run, stamp) { info.omitted += 1; }
                return Ok(());
            }
            if window.includes(run, stamp, None, bounds, info) {
                let endpoint = (run, row.connection);
                match row.event {
                    Event::BoardReceived { helper_frame, .. } | Event::BoardInterrupted { helper_frame }
                        if helper_frame != 0 => {
                            linked.insert(endpoint, true);
                            missing.insert((endpoint, helper_frame));
                        }
                    Event::BoardConsumed { .. } | Event::BoardReceived { .. } | Event::BoardInterrupted { .. } => {
                        linked.entry(endpoint).or_insert(false);
                    }
                    _ => {}
                }
                let next = runs.len() + 1;
                let Record { seq, us, session, connection, frame, event, .. } = row;
                emit(*runs.entry(run).or_insert(next), Entry::Host(SharedHost { seq, us, session, connection, frame, event }))?;
            }
            Ok(())
        })?;
        let streams = [false, true].into_iter().take(if all { 2 } else { 1 }).map(|trace| (trace, helper::read(&self.logs, trace)));
        merge(streams, Stamp::helper, None, &window, info, |peer, mut row, ordered, info| {
            if !ordered { return Ok(()); }
            let stamp = Stamp::helper(&row);
            let Some(endpoint @ (run, connection)) = links.host((peer, row.connection)) else {
                if window.reports(peer, stamp) { info.omitted += 1; }
                return Ok(());
            };
            let drift = drift.get(&run).unwrap_or(&Drift { min: 0, max: 0 });
            if window.includes(peer, stamp, Some(drift), bounds, info) {
                linked.remove(&endpoint);
                if matches!(row.event, helper::Event::Sync { stage: helper::Stage::Dispatch,
                    outcome: helper::Outcome::Sent | helper::Outcome::StableSent, .. }) {
                    missing.remove(&(endpoint, row.frame));
                }
                row.connection = connection;
                let next = runs.len() + 1;
                let id = *runs.entry(run).or_insert(next);
                if !window.preview { helpers.entry(peer).or_default().insert((id, connection)); }
                emit(id, Entry::Helper(row))?;
            }
            Ok(())
        })?;
        info.missing_frames = missing.len() as u64;
        info.missing_connections = linked.into_iter().filter(|(endpoint, referenced)|
            *referenced || links.hosts.contains_key(endpoint)).count() as u64;
        Ok(projection)
    }

    /// Drain, read and compress outside the workbench lock. Atomic replacement also keeps
    /// an existing export intact on failure. File names and ZIP dates are constant.
    pub fn write(&self, path: &Path, selection: Option<DiagnosticSelection>, version: &str, images: &[images::Frame]) -> io::Result<()> {
        let _guard = HISTORY.lock().unwrap();
        let flushed = self.recorder.flush();
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        let mut zip = zip::ZipWriter::new(&mut tmp);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        zip.start_file("events.jsonl", options)?;
        let mut files = vec![String::from("events.jsonl")];
        let scan = self.project(Window { selection, preview: false }, |run, entry| {
            match entry {
                Entry::Host(row) => serde_json::to_writer(&mut zip, &(run, row))?,
                Entry::Helper(row) => {
                    if files.len() == 1 {
                        zip.start_file("helper.jsonl", options)?;
                        files.push("helper.jsonl".into());
                    }
                    serde_json::to_writer(&mut zip, &(run, row))?;
                }
            }
            zip.write_all(b"\n")
        })?;
        if selection.is_some() && scan.info.selected == 0 && images.is_empty() { return Err(io::Error::other("no selected records")); }
        let mut pictures = Vec::new();
        let mut sources = HashMap::new();
        for frame in images {
            let data = frame.png(&self.logs).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "image unavailable"))?;
            let name = format!("screenshots/{}.png", pictures.len()+1);
            zip.start_file(&name, options.compression_method(zip::CompressionMethod::Stored))?;
            zip.write_all(&data)?;
            // A screenshot can outlive text logging. Number its source locally;
            // only relate it to text if a unique historical binding survived.
            let next = sources.len()+1;
            let source = *sources.entry(frame.peer()).or_insert(next);
            let host = scan.links.host(frame.peer()).and_then(|(run,connection)|
                scan.runs.get(&run).map(|id| (*id,connection)));
            pictures.push(serde_json::json!({"file":name, "source":source, "host":host,
                "frame":frame.number, "elapsedUs":frame.ticks/10}));
            files.push(name);
        }
        let other_history = match std::fs::read_dir(&self.logs) {
            Ok(mut entries) => entries.any(|e| e.map_or(true, |entry| entry.file_name() != "journal-v1")),
            Err(_) => true,
        };
        // Only archive IDs leave the machine. Missing or tied registrations
        // use the recorded clock, with no claim about overlapping processes.
        let mut ordered: Vec<_> = scan.runs.iter().map(|(&run, &id)| (scan.order.rank(run), run, id)).collect();
        ordered.sort_unstable();
        let mut clock_only = Vec::new();
        for group in ordered.chunk_by(|a, b| a.0 == b.0) {
            if group[0].0 == 0 || group.len() > 1 { clock_only.extend(group.iter().map(|r| r.2)); }
        }
        let mut manifest = serde_json::json!({
            "exporter": { "app": version, "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
                "osVersion": windows_version() }, "files": files,
            "runOrder": ordered.iter().map(|r| r.2).collect::<Vec<_>>(),
            "runOrderBasis": "journalRegistration",
            "clockOrderedRuns": clock_only,
            "helperOrderBasis": "startupClock",
            "helperRuns": scan.helpers.values().collect::<Vec<_>>(),
            "gaps": {
                "pendingOrFailedWrites": !flushed || self.recorder.journal_failed(),
                "unreadable": scan.info.unreadable, "unsealedOrDamaged": scan.info.incomplete,
                "omitted": scan.info.omitted, "excludedOtherHistory": other_history,
                "uncertainFiles": scan.info.uncertain_files,
                "connectionsWithoutHelperHistory": scan.info.missing_connections,
                "missingHelperFrames": scan.info.missing_frames,
            },
        });
        if !pictures.is_empty() { manifest["screenshots"] = serde_json::Value::Array(pictures); }
        zip.start_file("manifest.json", options)?;
        serde_json::to_writer_pretty(&mut zip, &manifest)?;
        zip.finish()?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
fn seal(recorder: &Diagnostics) {
    recorder.close();
    assert!(recorder.flush());
}

#[cfg(test)]
mod tests {
    use super::*;
    use lizzie_core::diagnostics::journal::{Crash, Notice};
    use std::io::Read;

    #[test]
    fn wall_clock_steps_select_by_occurrence_but_never_leave_the_machine() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let dir = logs.join("journal-v1");
        std::fs::create_dir_all(&dir).unwrap();
        let day = chrono::Local::now().date_naive();
        let run = 1_800_000_000_000_000_000u64;
        let base = run / 1_000_000;
        for (seq, wall) in [(1, base), (2, base + 3_600_000), (3, base - 10_000)] {
            let row = Record { seq, wall: Some([wall; 2]), us: seq * 1_000_000, session: 0,
                connection: 0, frame: 0, event: Event::NetworkFailure(journal::ResultCode::Denied) };
            let file = dir.join(format!("daily.{day}.{run}.{seq}.jsonl"));
            std::fs::write(file, format!("{}\nnull\n", serde_json::to_string(&row).unwrap())).unwrap();
        }
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let period = |start_ms| Some(DiagnosticSelection { start_ms, end_ms: start_ms + 1000, details: false });
        assert_eq!(package.history(period(base + 2000)).selected, 0);
        for (expected, at) in [(1, base), (2, base + 3_600_000), (3, base - 10_000)] {
            let file = temp.path().join("selected.zip");
            assert_eq!(package.history(period(at)).selected, 1);
            package.write(&file, period(at), "1", &[]).unwrap();
            let mut archive = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
            let mut text = String::new();
            archive.by_name("events.jsonl").unwrap().read_to_string(&mut text).unwrap();
            let (_, row): (u64, Record) = serde_json::from_str(&text).unwrap();
            assert_eq!((row.seq, row.us, row.wall), (expected, expected * 1_000_000, None));
            assert!(!text.contains(&at.to_string()));
        }
        seal(&package.recorder);
    }

    #[test]
    fn a_rollback_in_an_unselected_trace_invalidates_the_daily_anchor() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let dir = logs.join("journal-v1");
        std::fs::create_dir_all(&dir).unwrap();
        let day = chrono::Local::now().date_naive();
        let run = 3_601_000_000_000u64;
        let trace = Record { seq: 2, wall: Some([1000; 2]), us: 10, session: 1, connection: 0, frame: 0,
            event: Event::Stdout { bytes: 8 } };
        std::fs::write(dir.join(format!("daily.{day}.{run}.1.jsonl")), b"partial").unwrap();
        std::fs::write(dir.join(format!("engine.{day}.{run}.1.jsonl")),
            format!("{}\nnull\n", serde_json::to_string(&trace).unwrap())).unwrap();
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let chosen = Some(DiagnosticSelection { start_ms: 1000, end_ms: 2000, details: false });
        let h = package.history(chosen);
        assert_eq!((h.selected, h.incomplete, h.uncertain_files), (0, 1, 1));
        seal(&package.recorder);
    }

    #[test]
    fn only_positive_elapsed_time_evidence_can_exclude_a_damaged_host_run() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let dir = logs.join("journal-v1");
        std::fs::create_dir_all(&dir).unwrap();
        let day = chrono::Local::now().date_naive();
        let run = 3_601_000_000_000u64;
        let row = |seq, wall| Record { seq, wall, us: 0, session: 0, connection: 0, frame: 0,
            event: Event::Application { kind: Notice::Startup, warn: false } };
        let sealed = |r: Record| format!("{}\nnull\n", serde_json::to_string(&r).unwrap());
        std::fs::write(dir.join(format!("daily.{day}.1000000000.1.jsonl")), sealed(row(1, None))).unwrap();
        std::fs::write(dir.join(format!("daily.{day}.{run}.1.jsonl")), b"partial").unwrap();
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let chosen = Some(DiagnosticSelection { start_ms: 1000, end_ms: 2000, details: false });
        let check = |count| {
            let h = package.history(chosen);
            assert_eq!((h.selected, h.incomplete, h.uncertain_files), (1, count, count));
            let file = temp.path().join("selected.zip");
            package.write(&file, chosen, "1", &[]).unwrap();
            let mut archive = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
            let manifest: serde_json::Value = serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
            assert_eq!(manifest["gaps"]["uncertainFiles"], count);
            assert_eq!(manifest["gaps"]["unsealedOrDamaged"], count);
        };
        check(1); // No marker and no readable record from this run.
        std::fs::write(dir.join(format!("daily.{day}.{run}.2.jsonl")), sealed(row(2, None))).unwrap();
        check(0);
        let trace = dir.join(format!("engine.{day}.{run}.1.jsonl"));
        let modern = sealed(Record { session: 1, event: Event::Stdout { bytes: 8 }, ..row(3, Some([1000; 2])) });
        std::fs::write(&trace, &modern).unwrap();
        check(1); // Conflicting evidence, even in an unselected channel.
        std::fs::write(&trace, modern.replace("[1000,1000]", "null")).unwrap();
        check(1);
        seal(&package.recorder);
    }

    #[test]
    fn a_partial_tail_can_cross_into_the_window_but_a_later_legacy_run_cannot() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let dir = logs.join("journal-v1");
        std::fs::create_dir_all(&dir).unwrap();
        let day = chrono::Local::now().date_naive();
        for run in [1_000_000_000, 3_000_000_000u64] {
            let row = Record { seq: 1, wall: None, us: 50, session: 0, connection: 0, frame: 0,
                event: Event::NetworkFailure(journal::ResultCode::Denied) };
            let file = dir.join(format!("daily.{day}.{run}.1.jsonl"));
            std::fs::write(file, format!("{}\npartial", serde_json::to_string(&row).unwrap())).unwrap();
        }
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let chosen = Some(DiagnosticSelection { start_ms: 2000, end_ms: 3000, details: false });
        let h = package.history(chosen);
        assert_eq!((h.selected, h.inventory_incomplete, h.incomplete, h.uncertain_files), (0, 2, 1, 1));
        let mut file = std::fs::OpenOptions::new().append(true)
            .open(dir.join(format!("daily.{day}.1000000000.1.jsonl"))).unwrap();
        let closing = Record { seq: 3, wall: None, us: 500, session: 0, connection: 0, frame: 0,
            event: Event::Application { kind: Notice::Exit, warn: false } };
        writeln!(file, "\n{}\nnull", serde_json::to_string(&closing).unwrap()).unwrap();
        let h = package.history(chosen);
        assert_eq!((h.inventory_incomplete, h.incomplete, h.uncertain_files), (2, 0, 0));
        seal(&package.recorder);
    }

    #[test]
    fn crash_and_daily_events_keep_their_order_across_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let first = Diagnostics::new(logs.clone());
        first.application(Notice::Startup, false);
        first.record_crash(&logs, Crash::Panic).unwrap();
        first.record_crash(&logs, Crash::Panic).unwrap();
        seal(&first);
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        package.recorder.application(Notice::Startup, false);
        let path = temp.path().join("restart.zip");
        package.write(&path, None, "1.2.3", &[]).unwrap();
        seal(&package.recorder);
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let manifest: serde_json::Value = serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["runOrder"], serde_json::json!([1, 2]));
        assert_eq!(manifest["clockOrderedRuns"], serde_json::json!([]));
        let mut events = String::new();
        archive.by_name("events.jsonl").unwrap().read_to_string(&mut events).unwrap();
        let rows: Vec<(u64, Record)> = events.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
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
        let day = chrono::Local::now().date_naive();
        let peer = 1798537673050608291;
        for (run, local, remote) in [(1, 7, 4), (2, 7, 5), (3, 8, 6), (4, 9, 6)] {
            let mut file = std::fs::File::create(host.join(format!("daily.{day}.{run}.1.jsonl"))).unwrap();
            for (seq, event) in [Event::BoardLink { run: peer, connection: remote },
                Event::BoardReceived { helper_frame: 1, wait_us: 20 }].into_iter().enumerate() {
                let row = Record { wall: None, seq: seq as u64 + 1, us: 30, session: 0, connection: local, frame: seq as u64, event };
                writeln!(file, "{}", serde_json::to_string(&row).unwrap()).unwrap();
            }
            writeln!(file, "null").unwrap();
        }
        let mut file = std::fs::File::create(helper.join(format!("daily.{day}.{peer}.1.jsonl"))).unwrap();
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
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let path = temp.path().join("linked.zip");
        package.write(&path, None, "1.2.3", &[]).unwrap();
        seal(&package.recorder);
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
        assert_eq!(info["gaps"]["missingHelperFrames"], 3);
        assert_eq!(info["helperRuns"], serde_json::json!([[[1, 7], [2, 7]]]));
        assert_eq!(info["helperOrderBasis"], "startupClock");
        assert_eq!(info["clockOrderedRuns"], serde_json::json!([1, 2, 3, 4]));
        assert_eq!(info["gaps"]["unsealedOrDamaged"], 1);
        assert_eq!(info["gaps"]["omitted"], 3);
    }
    #[test]
    fn helper_only_trace_uses_a_binding_before_the_window_without_exporting_it() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let helper = logs.join("readboard-v1/journal-v1");
        let host = logs.join("journal-v1");
        std::fs::create_dir_all(&helper).unwrap();
        std::fs::create_dir(&host).unwrap();
        let peer = 1_798_537_673_050_999_900;
        let day = chrono::Local::now().date_naive();
        let earlier = day - chrono::Days::new(2);
        let mut file = std::fs::File::create(host.join(format!("daily.{earlier}.1200000000.1.jsonl"))).unwrap();
        let link = Record { wall: None, seq: 1, us: 1, session: 0, connection: 5, frame: 0,
            event: Event::BoardLink { run: peer, connection: 719 } };
        writeln!(file, "{}\nnull", serde_json::to_string(&link).unwrap()).unwrap();
        drop(file);
        let mut file = std::fs::File::create(helper.join(format!("trace.{day}.{peer}.1.jsonl"))).unwrap();
        for (seq, us) in [(1, 0), (2, 1), (3, 1000), (4, 1001)] {
            let row = helper::Record { seq, us, session: 4, connection: 719, frame: 2,
                event: helper::Event::Gap { count: 1, first_us: us, last_us: us, reason: helper::Loss::Overload } };
            writeln!(file, "{}", serde_json::to_string(&row).unwrap()).unwrap();
        }
        writeln!(file, "{{\"token\":\"PRIVATE_MARKER\"}}").unwrap();
        drop(file);
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let path = temp.path().join("saved.zip");
        let selection = DiagnosticSelection { start_ms: 1798537673051, end_ms: 1798537673052, details: true };
        let history = package.history(Some(selection));
        assert_eq!((history.selected, history.incomplete), (2, 1));
        assert_eq!(history.details, [[1798537673050, 1798537673052]]);
        package.write(&path, Some(selection), "1.2.3", &[]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut archive = zip::ZipArchive::new(io::Cursor::new(&bytes)).unwrap();
        assert_eq!(archive.by_name("events.jsonl").unwrap().size(), 0);
        let mut events = String::new();
        archive.by_name("helper.jsonl").unwrap().read_to_string(&mut events).unwrap();
        let rows: Vec<(u64, helper::Record)> = events.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(rows.iter().map(|(run, r)| (*run, r.connection, r.seq)).collect::<Vec<_>>(), [(1, 5, 2), (1, 5, 3)]);
        assert!(!events.contains("PRIVATE_MARKER") && !events.contains(&peer.to_string()));
        assert!(package.write(&path, Some(DiagnosticSelection { details: false, ..selection }), "1.2.3", &[]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        seal(&package.recorder);
    }

    #[test]
    fn cleanup_and_export_cannot_publish_half_a_history() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        let host = logs.join("journal-v1");
        std::fs::create_dir_all(&host).unwrap();
        let day = chrono::Local::now().date_naive();
        for index in 1..=3 {
            let row = Record { wall: None, seq: index, us: 1, session: 0, connection: 0, frame: 0,
                event: Event::NetworkFailure(journal::ResultCode::Denied) };
            let path = host.join(format!("daily.{day}.1000000000.{index}.jsonl"));
            std::fs::write(path, format!("{}\nnull\n", serde_json::to_string(&row).unwrap())).unwrap();
        }
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let path = temp.path().join("output.zip");
        std::fs::write(&path, "prior").unwrap();
        let selection = DiagnosticSelection { start_ms: 1000, end_ms: 1001, details: false };
        assert_eq!(package.history(Some(selection)).selected, 3);
        std::thread::scope(|s| {
            let clearing = s.spawn(|| package.clear_previous(journal::HelperWriter::Idle));
            let result = package.write(&path, Some(selection), "1.2.3", &[]);
            clearing.join().unwrap().unwrap();
            if result.is_ok() {
                let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
                let mut events = String::new();
                archive.by_name("events.jsonl").unwrap().read_to_string(&mut events).unwrap();
                assert_eq!(events.matches("denied").count(), 3);
            } else {
                assert_eq!(std::fs::read(&path).unwrap(), b"prior");
            }
        });
        assert_eq!(package.history(Some(selection)).selected, 0);
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
        seal(&package.recorder);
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
        let make = |seq, event| Record { wall: None, seq, us: seq, session: 0, frame: 0, connection: 0, event };
        let day = chrono::Local::now().date_naive();
        let mut source = std::fs::File::create(journal.join(format!("daily.{day}.1799900000000000000.1.jsonl"))).unwrap();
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
        let package = Package { recorder: Diagnostics::new(logs.clone()), logs };
        let path = temp.path().join("private-name.zip");
        std::fs::write(&path, "old").unwrap();
        package.write(&path, None, "1.2.3", &[]).unwrap();
        seal(&package.recorder);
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
        let app: Vec<_> = rows.iter().filter(|(_, row)| matches!(row.event, Event::Application { .. })).collect();
        assert_eq!(app.iter().map(|(_, row)| row.seq).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(app[1].1.event, Event::Application { kind: Notice::ImportFailed, warn: true });
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|(run, row)| *run != app[0].0 && row.event == Event::Crash(Crash::Startup)));
        let info: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(info["gaps"]["excludedOtherHistory"], true);
        assert_eq!(info["gaps"]["unsealedOrDamaged"], 1);
        assert_eq!(info["gaps"]["omitted"], 1);
    }
}

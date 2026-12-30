use super::{Channel, Loss, Losses, Record};
use crate::diagnostics::{ACTIVE_FILE_MAX_BYTES, ARCHIVE_SIZE_CAP_BYTES, RETENTION_DAYS};
use chrono::{Days, Local, NaiveDate};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FOLDER: &str = "journal-v1";
const END: &[u8] = b"null\n";

impl Channel {
    fn prefix(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::EngineTrace => "engine",
            Self::BoardTrace => "board",
            Self::NetworkTrace => "network",
            Self::Crash => "crash",
        }
    }
}

#[derive(PartialOrd, Ord, PartialEq, Eq)]
struct Part {
    run: u64,
    index: u64,
    day: NaiveDate,
    path: PathBuf,
}

fn part(entry: &fs::DirEntry, prefixes: &[&str]) -> Option<Part> {
    let name = entry.file_name();
    let name = name.to_str()?;
    let stem = name.strip_suffix(".jsonl").or_else(|| name.strip_suffix(".jsonl.gz"))?;
    let mut fields = stem.split('.');
    let prefix = fields.next()?;
    if !prefixes.contains(&prefix) { return None; }
    let day = NaiveDate::parse_from_str(fields.next()?, "%Y-%m-%d").ok()?;
    let run = fields.next()?.parse().ok()?;
    let index = fields.next()?.parse().ok()?;
    (stem == format!("{prefix}.{day}.{run}.{index}")).then(|| Part { run, index, day, path: entry.path() })
}

fn parts(dir: &Path, prefixes: &[&str]) -> io::Result<Vec<Part>> {
    let mut parts = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            if let Some(part) = part(&entry, prefixes) { parts.push(part); }
        }
    }
    parts.sort_unstable();
    Ok(parts)
}

// The writer publishes an empty locked marker before opening its first stream.
// Its ordinal survives exit, including a crash. Concurrent registrations can
// observe the same maximum; ties are not evidence of startup order.
fn marker(name: &str) -> Option<(u64, u64)> {
    let (run, ordinal) = name.strip_prefix("start.")?.split_once('.')?;
    let (run, ordinal) = (run.parse().ok()?, ordinal.parse().ok()?);
    (ordinal != 0 && name == format!("start.{run}.{ordinal}")).then_some((run, ordinal))
}

#[derive(Default)]
pub struct RunOrder(HashMap<u64, u64>);

impl RunOrder {
    pub fn load(logs: &Path) -> io::Result<Self> {
        let dir = logs.join(FOLDER);
        if logs.is_symlink() || dir.is_symlink() { return Err(io::Error::other("unexpected journal link")); }
        let mut order = Self::default();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if let Some((run, ordinal)) = entry.file_name().to_str().and_then(marker) {
                if entry.file_type()?.is_file() && entry.metadata()?.len() == 0 {
                    order.0.entry(run).and_modify(|rank| *rank = 0).or_insert(ordinal);
                }
            }
        }
        Ok(order)
    }

    pub fn rank(&self, run: u64) -> u64 { self.0.get(&run).copied().unwrap_or(0) }

    // Conflicting ordinals lose their rank but still identify a modern writer.
    pub fn registered(&self, run: u64) -> bool { self.0.contains_key(&run) }

    pub fn read(&self, logs: &Path, channel: Channel) -> io::Result<impl Iterator<Item = io::Result<Segment>>> {
        read_stream(logs, channel.prefix(), self, move |row: &Record| row.channel() == channel)
    }
}

#[derive(Default)]
pub(super) struct Previous {
    rank: u64,
    host: HashSet<u64>,
    helper: HashSet<u64>,
}

const HELPER: &[&str] = &["daily", "trace"];

impl Previous {
    // Capture membership once on the writer thread. A later clear cannot adopt
    // another instance's newer files just because its wall clock went back.
    pub(super) fn register(logs: &Path, run: u64) -> io::Result<(Self, File)> {
        let dir = logs.join(FOLDER);
        if logs.is_symlink() || dir.is_symlink() { return Err(io::Error::other("unexpected journal link")); }
        fs::create_dir_all(&dir)?;
        let order = RunOrder::load(logs)?;
        let mut previous = Self::default();
        let mut retired = Vec::new();
        for (id, rank) in order.0 {
            if rank == 0 { continue; }
            let path = dir.join(format!("start.{id}.{rank}"));
            previous.rank = previous.rank.max(rank);
            // Check retirement before the directory snapshot: an active writer
            // may still be about to publish its first segment.
            if matches!(idle_guard(&path), Ok(Some(_))) { retired.push((id, path)); }
        }
        previous.host.extend(parts(&dir, &CHANNELS.map(Channel::prefix))?.into_iter().map(|p| p.run));
        let helper = crate::readboard::logging::readboard_log_directory(logs);
        let peer = helper.join(FOLDER);
        if !helper.is_symlink() && !peer.is_symlink() {
            if let Ok(list) = parts(&peer, HELPER) { previous.helper.extend(list.into_iter().map(|p| p.run)); }
        }
        for (id, path) in retired {
            if !previous.host.contains(&id) { let _ = remove_idle(&path); }
        }
        previous.rank = previous.rank.checked_add(1).ok_or_else(|| io::Error::other("journal order exhausted"))?;
        let guard = create_active(&dir.join(format!("start.{run}.{}", previous.rank)))?;
        Ok((previous, guard))
    }
}

#[derive(Clone, Copy)]
pub enum HelperWriter { Idle, Unconfirmed, Active(u64) }

pub(super) fn clear_before(logs: &Path, run: u64, previous: &Previous, writer: HelperWriter) -> io::Result<bool> {
    let helper = crate::readboard::logging::readboard_log_directory(logs);
    let mut complete = true;
    let mut active = std::collections::HashSet::new();
    for root in [logs, &helper] {
        let dir = root.join(FOLDER);
        if root.is_symlink() || dir.is_symlink() {
            return Err(io::Error::other("unexpected journal link"));
        }
        let host = root == logs;
        let channels = CHANNELS.map(Channel::prefix);
        let (prefixes, earlier) = if host {
            (&channels[..], &previous.host)
        } else { (HELPER, &previous.helper) };
        let list = match parts(&dir, prefixes) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        let mut markers = Vec::new();
        if host {
            for (id, rank) in RunOrder::load(logs)?.0 {
                if id == run { continue; }
                if rank == 0 || rank >= previous.rank {
                    active.insert(id);
                    continue;
                }
                let path = dir.join(format!("start.{id}.{rank}"));
                if idle_guard(&path)?.is_none() { active.insert(id); }
                if earlier.contains(&id) { markers.push((id, path)); }
            }
            for part in &list {
                if part.run != run && part.path.extension().is_some_and(|ext| ext == "jsonl")
                    && idle_guard(&part.path)?.is_none() { active.insert(part.run); }
            }
        }
        for part in list {
            if host && part.run == run { continue; }
            let plain = part.path.extension().is_some_and(|ext| ext == "jsonl");
            // ReadBoard appends by path, closing after each batch. An idle
            // handle alone is not evidence that its plain segment is retired.
            let busy = if host { active.contains(&part.run) } else {
                matches!(writer, HelperWriter::Active(id) if id == part.run)
                    || (plain && (!active.is_empty() || matches!(writer, HelperWriter::Unconfirmed)))
            };
            if !earlier.contains(&part.run) || busy || !remove_idle(&part.path)? { complete = false; }
        }
        for (id, path) in markers {
            if !active.contains(&id) && !remove_idle(&path)? { complete = false; }
        }
    }
    Ok(complete)
}

// On Unix, lock before publishing the name, and keep the descriptor through
// rotation. The kernel releases the lock even when a process dies without sealing.
// Windows enforces share modes on deletion, without locking out history readers.
#[cfg(not(windows))]
fn create_active(path: &Path) -> io::Result<File> {
    let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.as_file().try_lock()?;
    Ok(tmp.persist_noclobber(path)?)
}

#[cfg(windows)]
fn create_active(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    File::options().write(true).create_new(true).share_mode(1 | 2).open(path)
}

fn idle_guard(path: &Path) -> io::Result<Option<File>> {
    #[cfg(not(windows))]
    let _guard = {
        let file = File::open(path)?;
        match file.try_lock() {
            Ok(()) => file,
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    };
    #[cfg(windows)]
    let _guard = {
        use std::os::windows::fs::OpenOptionsExt;
        // Share read and delete, but do not acquire this handle alongside a writer.
        match File::options().read(true).share_mode(1 | 4).open(path) {
            Err(e) if e.raw_os_error() == Some(32) => return Ok(None), // ERROR_SHARING_VIOLATION
            result => result?,
        }
    };
    Ok(Some(_guard))
}

fn remove_idle(path: &Path) -> io::Result<bool> {
    let Some(_guard) = idle_guard(path)? else { return Ok(false) };
    fs::remove_file(path)?;
    Ok(true)
}

#[derive(Debug)]
struct ReadFailure(u64, io::Error);

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.1.fmt(f) }
}
impl std::error::Error for ReadFailure {}

/// An inaccessible directory has no known run. Individual files retain their
/// validated name even when open or decompression fails before the first byte.
pub fn unreadable_run(error: &io::Error) -> Option<u64> {
    error.get_ref()?.downcast_ref::<ReadFailure>().map(|e| e.0)
}

/// The local run anchor is Unix nanoseconds. Files are read a segment at a time;
/// failures are per segment so a damaged archive cannot hide subsequent history.
pub struct Segment<T = Record> {
    pub run: u64,
    pub index: u64,
    pub incomplete: bool,
    pub missing_prefix: bool,
    pub missing_suffix: bool,
    pub rejected_wall: bool,
    pub records: Vec<T>,
}

pub fn read(logs: &Path, channel: Channel) -> io::Result<impl Iterator<Item = io::Result<Segment>>> {
    RunOrder::load(logs).unwrap_or_default().read(logs, channel)
}

pub(super) fn read_stream<T: serde::de::DeserializeOwned>(
    logs: &Path,
    prefix: &str,
    order: &RunOrder,
    keep: impl Fn(&T) -> bool,
) -> io::Result<impl Iterator<Item = io::Result<Segment<T>>>> {
    let dir = logs.join(FOLDER);
    if logs.is_symlink() || dir.is_symlink() { return Err(io::Error::other("unexpected journal link")); }
    let mut list = match parts(&dir, &[prefix]) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        result => result?,
    };
    // An interruption after publishing a gzip but before removing its source can leave both.
    // In reverse path order the sealed .gz wins over its plain original.
    list.reverse();
    list.dedup_by_key(|part| (part.run, part.index));
    list.reverse();
    if !order.0.is_empty() { list.sort_unstable_by_key(|p| (order.rank(p.run), p.run, p.index)); }
    Ok(list.into_iter().map(move |part| {
        let failed = |e: io::Error| io::Error::new(e.kind(), ReadFailure(part.run, e));
        let file = File::open(&part.path).map_err(failed)?;
        let source: Box<dyn Read> = if part.path.extension().is_some_and(|s| s == "gz") {
            Box::new(GzDecoder::new(file))
        } else {
            Box::new(file)
        };
        let mut data = Vec::new();
        let damaged = match source.take(ACTIVE_FILE_MAX_BYTES + 1).read_to_end(&mut data) {
            Err(e) if data.is_empty() => return Err(failed(e)),
            result => result.is_err(),
        };
        let mut incomplete = damaged || !data.ends_with(END) || data.len() as u64 > ACTIVE_FILE_MAX_BYTES;
        let mut records = Vec::new();
        let mut missing_prefix = false;
        let mut bad_tail = false;
        let mut rejected_wall = false;
        for line in data.strip_suffix(END).unwrap_or(&data).split_inclusive(|b| *b == b'\n') {
            if line.ends_with(b"\n") && line.len() < 1024 {
                if let Ok(row) = serde_json::from_slice::<T>(line) {
                    if keep(&row) {
                        records.push(row);
                        bad_tail = false;
                        continue;
                    }
                }
            }
            incomplete = true;
            // Even a truncated wall field contradicts an elapsed-only run.
            // This hint can only prevent exclusion, never admit a record.
            rejected_wall |= line.windows(6).any(|key| key == b"\"wall\"");
            missing_prefix |= records.is_empty();
            bad_tail = true;
        }
        Ok(Segment {
            run: part.run,
            index: part.index,
            incomplete,
            missing_prefix,
            rejected_wall,
            missing_suffix: bad_tail || damaged || !data.ends_with(END) || data.len() as u64 > ACTIVE_FILE_MAX_BYTES,
            records,
        })
    }))
}

fn prune(dir: &Path, channel: Channel, today: NaiveDate) -> io::Result<()> {
    let oldest = today - Days::new(RETENTION_DAYS);
    let mut total = 0;
    for part in parts(dir, &[channel.prefix()])?.into_iter().rev() {
        let size = part.path.metadata()?.len();
        if part.day < oldest || total + size > ARCHIVE_SIZE_CAP_BYTES {
            remove_idle(&part.path)?;
        } else {
            total += size;
        }
    }
    Ok(())
}

struct FilePart {
    file: File,
    path: PathBuf,
    day: NaiveDate,
    size: u64,
}

impl FilePart {
    fn close(mut self, compress: bool) -> io::Result<()> {
        self.file.write_all(END)?;
        if compress {
            let mut tmp = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
            let mut gz = GzEncoder::new(&mut tmp, Compression::fast());
            io::copy(&mut File::open(&self.path)?, &mut gz)?;
            gz.finish()?;
            tmp.persist_noclobber(self.path.with_extension("jsonl.gz"))?;
            drop(self.file);
            fs::remove_file(self.path)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Stream {
    index: u64,
    active: Option<FilePart>,
    bytes: Vec<u8>,
    losses: Losses,
    retry: Option<Instant>,
}

impl Stream {
    fn fail(&mut self, row: Record) {
        self.active = None;
        self.retry = Some(Instant::now() + Duration::from_secs(1));
        self.losses.add(row, Loss::Storage);
    }

    fn flush(&mut self) {
        if self.bytes.is_empty() { return; }
        let file = self.active.as_mut().unwrap();
        let mut written = 0;
        while written < self.bytes.len() {
            match file.file.write(&self.bytes[written..]) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Ok(0) | Err(_) => {
                    // Only complete newline-terminated rows are readable. Recover the
                    // unwritten suffix from our own encoded batch on this rare path.
                    let start = self.bytes[..written].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
                    for line in self.bytes[start..].split_inclusive(|&b| b == b'\n') {
                        self.losses.add(serde_json::from_slice(line).unwrap(), Loss::Storage);
                    }
                    self.active = None;
                    self.retry = Some(Instant::now() + Duration::from_secs(1));
                    self.bytes.clear();
                    return;
                }
                Ok(n) => written += n,
            }
        }
        file.size += written as u64;
        self.bytes.clear();
    }

    fn append(&mut self, row: Record) {
        serde_json::to_writer(&mut self.bytes, &row).unwrap();
        self.bytes.push(b'\n');
    }

    fn open(&mut self, dir: &Path, run: u64, channel: Channel, day: NaiveDate) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        prune(dir, channel, day)?;
        self.index += 1;
        let path = dir.join(format!("{}.{day}.{run}.{}.jsonl", channel.prefix(), self.index));
        let file = create_active(&path)?;
        self.active = Some(FilePart {
            file,
            path,
            day,
            size: 0,
        });
        Ok(())
    }

    fn push(&mut self, dir: &Path, run: u64, day: NaiveDate, row: Record) {
        if self.retry.is_some_and(|t| Instant::now() < t) {
            self.losses.add(row, Loss::Storage);
            return;
        }
        self.retry = None;
        // A failed write retires its segment, so pending losses start in a fresh file.
        if self
            .active
            .as_ref()
            .is_some_and(|f| f.day != day || f.size + self.bytes.len() as u64 + 2048 > ACTIVE_FILE_MAX_BYTES)
        {
            self.flush();
            if let Some(file) = self.active.take() {
                // A failed seal is a readable incomplete segment; failed compression
                // leaves the original. Neither prevents opening the next segment.
                let _ = file.close(true);
            } else {
                self.losses.add(row, Loss::Storage);
                return;
            }
        }
        if self.active.is_none() && self.open(dir, run, row.channel(), day).is_err() {
            self.fail(row);
            return;
        }
        for gap in std::mem::take(&mut self.losses.0) {
            self.append(gap);
        }
        self.append(row);
    }
}

/// A startup failure or panic can predate the worker, or occur under its lock.
/// Use a separate file, no shared locks, and only the caller's closed category.
pub fn record_crash(logs: &Path, kind: super::Crash) -> io::Result<PathBuf> {
    let run = super::run_id();
    let row = Record { wall: Some([run / 1_000_000; 2]), seq: 1, us: 0, session: 0, connection: 0, frame: 0, event: super::Event::Crash(kind) };
    write_crash(logs, run, row)
}

pub(super) fn write_crash(logs: &Path, run: u64, row: Record) -> io::Result<PathBuf> {
    let dir = logs.join(FOLDER);
    // Each crash owns its file, including concurrent panics in the same run.
    let mut stream = Stream { index: row.seq - 1, ..Stream::default() };
    stream.open(&dir, run, Channel::Crash, Local::now().date_naive())?;
    let mut file = stream.active.take().ok_or_else(|| io::Error::other("crash record unavailable"))?;
    serde_json::to_writer(&mut file.file, &row)?;
    file.file.write_all(b"\n")?;
    file.close(false)?;
    Ok(dir)
}

const CHANNELS: [Channel; 5] = [Channel::Daily, Channel::EngineTrace, Channel::BoardTrace, Channel::NetworkTrace, Channel::Crash];

pub(super) struct Writer {
    dir: PathBuf,
    run: u64,
    streams: [Stream; CHANNELS.len()],
    last_sweep: Option<NaiveDate>,
}

impl Writer {
    pub fn new(logs: PathBuf, run: u64) -> Self {
        Self {
            dir: logs.join(FOLDER),
            run,
            last_sweep: None,
            streams: Default::default(),
        }
    }

    pub fn write(&mut self, rows: impl Iterator<Item = Record>) {
        let today = Local::now().date_naive();
        for row in rows {
            self.streams[row.channel() as usize].push(&self.dir, self.run, today, row);
        }
        for stream in &mut self.streams {
            stream.flush();
        }
        if self.last_sweep != Some(today) {
            self.last_sweep = Some(today);
            // Reopening a stream prunes it. Also retire idle traces, even if the user
            // never turns on Full Logs again. This runs only on the writer thread.
            for (stream, channel) in self.streams.iter_mut().zip(CHANNELS) {
                if stream.active.as_ref().is_some_and(|file| file.day == today) {
                    continue;
                }
                if let Some(file) = stream.active.take() {
                    let _ = file.close(true);
                }
                let _ = prune(&self.dir, channel, today);
            }
        }
    }

    pub fn failed(&self) -> bool {
        self.streams.iter().any(|s| !s.losses.0.is_empty())
    }

    pub fn finish(self) -> bool {
        let mut ok = true;
        for (mut stream, channel) in self.streams.into_iter().zip(CHANNELS) {
            if !stream.losses.0.is_empty() && stream.open(&self.dir, self.run, channel, Local::now().date_naive()).is_ok() {
                for gap in std::mem::take(&mut stream.losses.0) { stream.append(gap); }
                stream.flush();
            }
            ok &= stream.losses.0.is_empty();
            if let Some(file) = stream.active {
                ok &= file.close(false).is_ok();
            }
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::journal::{Event, Stage};

    #[test]
    fn denied_writes_coalesce_until_the_next_successful_batch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FOLDER);
        fs::write(&path, b"obstruction").unwrap();
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record {
            wall: Some([seq; 2]),
            seq,
            us: seq * 10,
            session: 0,
            connection: 1,
            frame: 0,
            event: Event::Engine(Stage::Start),
        };
        writer.write((1..=100).map(row));
        assert!(writer.failed());
        fs::remove_file(path).unwrap();
        writer.streams[Channel::Daily as usize].retry = Some(Instant::now());
        writer.write(std::iter::once(row(101)));
        assert!(!writer.failed());
        assert!(writer.finish());
        let segment = read(dir.path(), Channel::Daily).unwrap().next().unwrap().unwrap();
        assert!(!segment.incomplete);
        assert_eq!(segment.records.len(), 2);
        assert_eq!(
            segment.records[0].event,
            Event::Gap {
                reason: Loss::Storage,
                count: 100,
                first_us: 10,
                last_us: 1000
            }
        );
        assert_eq!(segment.records[0].wall, Some([1, 100]));
        assert_eq!(segment.records[1], row(101));
    }

    #[test]
    fn recovery_preserves_manual_sessions_and_a_blocked_gzip_does_not_drop_the_next_batch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FOLDER);
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record {
            wall: Some([seq; 2]),
            seq, us: seq * 10, session: seq.min(2), connection: 1, frame: 0, event: Event::Engine(Stage::Start),
        };
        fs::write(&path, b"blocked").unwrap();
        writer.write((1..=2).map(row));
        fs::remove_file(&path).unwrap();
        writer.streams[1].retry = None;
        writer.write(std::iter::once(row(3)));
        let file = writer.streams[1].active.as_mut().unwrap();
        file.size = ACTIVE_FILE_MAX_BYTES;
        fs::create_dir(file.path.with_extension("jsonl.gz")).unwrap();
        writer.write((4..=6).map(row));
        assert!(writer.finish());
        let rows: Vec<_> = read(dir.path(), Channel::EngineTrace).unwrap().flat_map(|s| s.unwrap().records).collect();
        for (n, gap) in rows[..2].iter().enumerate() {
            let session = n as u64 + 1;
            assert_eq!(gap.session, session);
            assert_eq!(gap.event, Event::Gap {
                reason: Loss::Storage, count: 1, first_us: session * 10, last_us: session * 10,
            });
        }
        assert_eq!(rows[2..], [row(3), row(4), row(5), row(6)]);
    }

    #[test]
    fn daily_only_restart_expires_idle_traces_and_crashes_but_leaves_older_formats_alone() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join(FOLDER);
        fs::create_dir(&journal).unwrap();
        let old = Local::now().date_naive() - Days::new(RETENTION_DAYS + 1);
        let legacy = dir.path().join("engine-trace.log");
        fs::write(&legacy, "old").unwrap();
        let channels = [Channel::EngineTrace, Channel::BoardTrace, Channel::NetworkTrace, Channel::Crash];
        for channel in channels {
            for day in [old, Local::now().date_naive()] {
                fs::write(journal.join(format!("{}.{day}.1.1.jsonl", channel.prefix())), END).unwrap();
            }
        }
        let mut writer = Writer::new(dir.path().into(), 42);
        writer.write(std::iter::once(Record {
            wall: None,
            seq: 1, us: 0, session: 0, connection: 1, frame: 0, event: Event::Engine(Stage::Start),
        }));
        assert!(writer.finish());
        for channel in channels {
            let remaining = parts(&journal, &[channel.prefix()]).unwrap();
            assert_eq!(remaining.len(), 1);
            assert_ne!(remaining[0].day, old);
        }
        assert_eq!(fs::read(&legacy).unwrap(), b"old");
    }

    #[test]
    fn clearing_skips_active_runs_and_unsealed_helper_files_until_the_writer_exits() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record { wall: None, seq, us: seq, session: 0, connection: 0, frame: 0, event: Event::Engine(Stage::Start) };
        writer.write(std::iter::once(row(1)));
        let peer = crate::readboard::logging::readboard_log_directory(dir.path()).join(FOLDER);
        fs::create_dir_all(&peer).unwrap();
        let path = peer.join(format!("daily.{}.9.1.jsonl", Local::now().date_naive()));
        fs::write(&path, b"partial").unwrap();
        let (previous, _guard) = Previous::register(dir.path(), 43).unwrap();
        assert!(!clear_before(dir.path(), 43, &previous, HelperWriter::Idle).unwrap());
        writer.write(std::iter::once(row(2)));
        assert!(writer.finish());
        assert_eq!(read(dir.path(), Channel::Daily).unwrap().next().unwrap().unwrap().records, [row(1), row(2)]);
        assert!(!clear_before(dir.path(), 43, &previous, HelperWriter::Active(9)).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"partial");
        assert!(clear_before(dir.path(), 43, &previous, HelperWriter::Idle).unwrap());
        assert!(!path.exists() && read(dir.path(), Channel::Daily).unwrap().next().is_none());
    }

    #[test]
    fn clearing_after_a_clock_step_keeps_later_runs_even_after_their_writers_exit() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path();
        let start = |run| {
            let registration = Previous::register(logs, run).unwrap();
            let mut writer = Writer::new(logs.into(), run);
            writer.write(std::iter::once(Record { wall: Some([run / 1_000_000; 2]), seq: 1, us: 10,
                session: 0, connection: 0, frame: 0, event: Event::Engine(Stage::Start) }));
            (registration, writer)
        };
        let (old, writer) = start(9_000_000);
        assert!(writer.finish());
        drop(old);
        let ((previous, _guard), current) = start(5_000_000);
        let (new, writer) = start(1_000_000);
        assert!(writer.finish());
        drop(new);
        let runs = || read(logs, Channel::Daily).unwrap().map(|s| s.unwrap().run).collect::<Vec<_>>();
        assert_eq!(runs(), [9_000_000, 5_000_000, 1_000_000]);
        assert!(!clear_before(logs, 5_000_000, &previous, HelperWriter::Idle).unwrap());
        assert_eq!(runs(), [5_000_000, 1_000_000]);
        assert!(current.finish());
    }

    #[test]
    fn rotation_preserves_the_closed_prefix_and_reads_a_later_independent_segment() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record {
            wall: Some([seq; 2]),
            seq,
            us: seq * 10,
            session: 1,
            connection: 7,
            frame: 0,
            event: Event::Stdout { bytes: 901 },
        };
        writer.write(std::iter::once(row(1)));
        writer.streams[Channel::EngineTrace as usize]
            .active
            .as_mut()
            .unwrap()
            .size = ACTIVE_FILE_MAX_BYTES;
        writer.write(std::iter::once(row(2)));
        assert!(writer.finish());
        let segments = read(dir.path(), Channel::EngineTrace)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(segments.len(), 2);
        for (n, segment) in segments.iter().enumerate() {
            assert_eq!(segment.records, [row(n as u64 + 1)]);
            assert!(!segment.incomplete);
        }
        assert_eq!(read(dir.path(), Channel::Daily).unwrap().count(), 0);
    }
}

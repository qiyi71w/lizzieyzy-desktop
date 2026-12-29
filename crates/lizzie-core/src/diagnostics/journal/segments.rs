use super::{Channel, Loss, Losses, Record};
use crate::diagnostics::{ACTIVE_FILE_MAX_BYTES, ARCHIVE_SIZE_CAP_BYTES, RETENTION_DAYS};
use chrono::{Days, Local, NaiveDate};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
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

fn parts(dir: &Path, prefix: &str) -> io::Result<Vec<Part>> {
    let mut parts = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(stem) = name.strip_suffix(".jsonl").or_else(|| name.strip_suffix(".jsonl.gz")) else {
            continue;
        };
        let mut fields = stem.split('.');
        if fields.next() != Some(prefix) {
            continue;
        }
        let (Some(day), Some(run), Some(index), None) = (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Ok(day), Ok(run), Ok(index)) = (NaiveDate::parse_from_str(day, "%Y-%m-%d"), run.parse(), index.parse())
        else {
            continue;
        };
        if stem == format!("{prefix}.{day}.{run}.{index}") {
            parts.push(Part {
                run,
                index,
                day,
                path: entry.path(),
            });
        }
    }
    parts.sort_unstable();
    Ok(parts)
}

pub(super) fn clear_before(logs: &Path, run: u64) -> io::Result<()> {
    let helper = crate::readboard::logging::readboard_log_directory(logs);
    for root in [logs, &helper] {
        let dir = root.join(FOLDER);
        if root.is_symlink() || dir.is_symlink() {
            return Err(io::Error::other("unexpected journal link"));
        }
        let prefixes: &[&str] = if root == logs { &CHANNELS.map(Channel::prefix) } else { &["daily", "trace"] };
        for prefix in prefixes {
            let list = match parts(&dir, prefix) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                result => result?,
            };
            for part in list.into_iter().take_while(|p| p.run < run) {
                fs::remove_file(part.path)?;
            }
        }
    }
    Ok(())
}

/// The local run anchor is Unix nanoseconds. Files are read a segment at a time;
/// failures are per segment so a damaged archive cannot hide subsequent history.
pub struct Segment<T = Record> {
    pub run: u64,
    pub index: u64,
    pub incomplete: bool,
    pub records: Vec<T>,
}

pub fn read(logs: &Path, channel: Channel) -> io::Result<impl Iterator<Item = io::Result<Segment>>> {
    read_stream(logs, channel.prefix(), move |row: &Record| row.channel() == channel)
}

pub(super) fn read_stream<T: serde::de::DeserializeOwned>(
    logs: &Path,
    prefix: &str,
    keep: impl Fn(&T) -> bool,
) -> io::Result<impl Iterator<Item = io::Result<Segment<T>>>> {
    let dir = logs.join(FOLDER);
    if logs.is_symlink() || dir.is_symlink() { return Err(io::Error::other("unexpected journal link")); }
    let mut list = match parts(&dir, prefix) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        result => result?,
    };
    // An interruption after publishing a gzip but before removing its source can leave both.
    // In reverse path order the sealed .gz wins over its plain original.
    list.reverse();
    list.dedup_by_key(|part| (part.run, part.index));
    list.reverse();
    Ok(list.into_iter().map(move |part| {
        let file = File::open(&part.path)?;
        let source: Box<dyn Read> = if part.path.extension().is_some_and(|s| s == "gz") {
            Box::new(GzDecoder::new(file))
        } else {
            Box::new(file)
        };
        let mut data = Vec::new();
        let damaged = match source.take(ACTIVE_FILE_MAX_BYTES + 1).read_to_end(&mut data) {
            Err(e) if data.is_empty() => return Err(e),
            result => result.is_err(),
        };
        let mut incomplete = damaged || !data.ends_with(END) || data.len() as u64 > ACTIVE_FILE_MAX_BYTES;
        let mut records = Vec::new();
        for line in data.strip_suffix(END).unwrap_or(&data).split_inclusive(|b| *b == b'\n') {
            if line.ends_with(b"\n") && line.len() < 1024 {
                if let Ok(row) = serde_json::from_slice::<T>(line) {
                    if keep(&row) {
                        records.push(row);
                        continue;
                    }
                }
            }
            incomplete = true;
        }
        Ok(Segment {
            run: part.run,
            index: part.index,
            incomplete,
            records,
        })
    }))
}

fn prune(dir: &Path, channel: Channel, today: NaiveDate) -> io::Result<()> {
    let oldest = today - Days::new(RETENTION_DAYS);
    let mut total = 0;
    for part in parts(dir, channel.prefix())?.into_iter().rev() {
        let size = part.path.metadata()?.len();
        if part.day < oldest || total + size > ARCHIVE_SIZE_CAP_BYTES {
            fs::remove_file(part.path)?;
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
        drop(self.file);
        if compress {
            let mut tmp = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
            let mut gz = GzEncoder::new(&mut tmp, Compression::fast());
            io::copy(&mut File::open(&self.path)?, &mut gz)?;
            gz.finish()?;
            tmp.persist_noclobber(self.path.with_extension("jsonl.gz"))?;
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
        let file = File::create_new(&path)?;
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
    let row = Record { seq: 1, us: 0, session: 0, connection: 0, frame: 0, event: super::Event::Crash(kind) };
    write_crash(logs, super::run_id(), row)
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
        assert_eq!(segment.records[1], row(101));
    }

    #[test]
    fn recovery_preserves_manual_sessions_and_a_blocked_gzip_does_not_drop_the_next_batch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FOLDER);
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record {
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
            seq: 1, us: 0, session: 0, connection: 1, frame: 0, event: Event::Engine(Stage::Start),
        }));
        assert!(writer.finish());
        for channel in channels {
            let remaining = parts(&journal, channel.prefix()).unwrap();
            assert_eq!(remaining.len(), 1);
            assert_ne!(remaining[0].day, old);
        }
        assert_eq!(fs::read(&legacy).unwrap(), b"old");
    }

    #[test]
    fn rotation_preserves_the_closed_prefix_and_reads_a_later_independent_segment() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = Writer::new(dir.path().into(), 42);
        let row = |seq| Record {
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

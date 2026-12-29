use super::{lose, Channel, Loss, Record};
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

fn parts(dir: &Path, channel: Channel) -> io::Result<Vec<Part>> {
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
        if fields.next() != Some(channel.prefix()) {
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
        if stem == format!("{}.{day}.{run}.{index}", channel.prefix()) {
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

/// The local run anchor is Unix nanoseconds. Files are read a segment at a time;
/// failures are per segment so a damaged archive cannot hide subsequent history.
pub struct Segment {
    pub run: u64,
    pub index: u64,
    pub incomplete: bool,
    pub records: Vec<Record>,
}

pub fn read(logs: &Path, channel: Channel) -> io::Result<impl Iterator<Item = io::Result<Segment>>> {
    let mut list = match parts(&logs.join(FOLDER), channel) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        result => result?,
    };
    // An interruption after publishing a gzip but before removing its source can leave both.
    list.dedup_by_key(|part| (part.run, part.index));
    Ok(list.into_iter().map(move |part| {
        let file = File::open(&part.path)?;
        let source: Box<dyn Read> = if part.path.extension().is_some_and(|s| s == "gz") {
            Box::new(GzDecoder::new(file))
        } else {
            Box::new(file)
        };
        let mut data = Vec::new();
        source.take(ACTIVE_FILE_MAX_BYTES + 1).read_to_end(&mut data)?;
        let mut incomplete = !data.ends_with(END) || data.len() as u64 > ACTIVE_FILE_MAX_BYTES;
        let mut records = Vec::new();
        for line in data.strip_suffix(END).unwrap_or(&data).split_inclusive(|b| *b == b'\n') {
            if line.ends_with(b"\n") && line.len() < 1024 {
                if let Ok(row) = serde_json::from_slice::<Record>(line) {
                    if row.channel() == channel {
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
    for part in parts(dir, channel)?.into_iter().rev() {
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
    first: Option<Record>,
    count: u64,
    last_us: u64,
    loss: Option<Record>,
    retry: Option<Instant>,
}

impl Stream {
    fn fail(&mut self, row: Record) {
        self.active = None;
        self.retry = Some(Instant::now() + Duration::from_secs(1));
        lose(&mut self.loss, row, Loss::Storage);
    }

    fn flush(&mut self) {
        if let Some(mut first) = self.first.take() {
            let file = self.active.as_mut().unwrap();
            if file.file.write_all(&self.bytes).is_ok() {
                file.size += self.bytes.len() as u64;
            } else {
                first.event = super::Event::Gap {
                    count: self.count,
                    first_us: first.us,
                    last_us: self.last_us,
                    reason: Loss::Storage,
                };
                self.fail(first);
            }
            self.count = 0;
            self.bytes.clear();
        }
    }

    fn append(&mut self, row: Record) {
        self.first.get_or_insert(row);
        let (count, end) = match row.event {
            super::Event::Gap { count, last_us, .. } => (count, last_us),
            _ => (1, row.us),
        };
        self.last_us = self.last_us.max(end);
        self.count += count;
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
            lose(&mut self.loss, row, Loss::Storage);
            return;
        }
        self.retry = None;
        // Reserve space for an optional gap and this record before the end marker.
        if self
            .active
            .as_ref()
            .is_some_and(|f| f.day != day || f.size + self.bytes.len() as u64 + 2048 > ACTIVE_FILE_MAX_BYTES)
        {
            self.flush();
            if let Some(file) = self.active.take() {
                if file.close(true).is_err() {
                    self.fail(row);
                    return;
                }
            }
        }
        if self.active.is_none() && self.open(dir, run, row.channel(), day).is_err() {
            self.fail(row);
            return;
        }
        if let Some(gap) = self.loss.take() {
            self.append(gap);
        }
        self.append(row);
    }
}

pub(super) struct Writer {
    dir: PathBuf,
    run: u64,
    streams: [Stream; 2],
}

impl Writer {
    pub fn new(logs: PathBuf, run: u64) -> Self {
        Self {
            dir: logs.join(FOLDER),
            run,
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
    }

    pub fn finish(self) -> bool {
        let mut ok = true;
        for stream in self.streams {
            ok &= stream.loss.is_none();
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
        fs::remove_file(path).unwrap();
        writer.streams[Channel::Daily as usize].retry = Some(Instant::now());
        writer.write(std::iter::once(row(101)));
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

//! One local review at a time. IPC takes a review nonce and positions only,
//! never paths, group keys, clocks or image bytes from the frontend.
mod group;

use group::Group;
use lizzie_core::api::DiagnosticSelection;
use lizzie_core::readboard::logging::readboard_log_directory;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn invalid() -> io::Error {
    io::Error::other("unavailable board image")
}

// Pin each directory on Windows without delete sharing, including the root
// checked by the helper. Don't traverse junctions or open files via aliases.
struct Root {
    path: PathBuf,
    #[cfg(windows)]
    _pins: [File; 3],
}

#[cfg(windows)]
fn opened(path: &Path, directory: bool) -> io::Result<File> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let file = File::options()
        .read(true)
        .share_mode(if directory { 3 } else { 5 }) // read + write for dirs; read + delete for groups
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns the live handle and info is writable for this call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.map_err(|_| invalid())?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0) != directory
        || (!directory && info.nNumberOfLinks != 1)
    {
        return Err(invalid());
    }
    Ok(file)
}

impl Root {
    fn open(logs: &Path) -> io::Result<Self> {
        let helper = readboard_log_directory(logs);
        let path = helper.join("boards-v1");
        #[cfg(windows)]
        let _pins = [opened(logs, true)?, opened(&helper, true)?, opened(&path, true)?];
        #[cfg(not(windows))]
        for dir in [logs, &helper, &path] {
            if !fs::symlink_metadata(dir)?.is_dir() {
                return Err(invalid());
            }
        }
        Ok(Self {
            path,
            #[cfg(windows)]
            _pins,
        })
    }

    fn file(&self, name: &str) -> io::Result<File> {
        let path = self.path.join(name);
        #[cfg(windows)]
        let file = opened(&path, false)?;
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            let file = File::options()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)?;
            let meta = file.metadata()?;
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(invalid());
            }
            file
        };
        Ok(file)
    }

    fn read(&self, key: &Group) -> io::Result<group::Sealed> {
        key.read(self.file(&key.name)?)
    }

    // Cumulative failure, drop, eviction and damage spans can overlap this
    // interval. They are a local warning only, never evidence of a frame.
    fn possible_gap(&self, period: DiagnosticSelection) -> io::Result<bool> {
        use std::io::Read;
        let mut file = self.file("history-v1.bin")?;
        if file.metadata()?.len() != 96 {
            return Err(invalid());
        }
        let mut data = [0; 96];
        file.read_exact(&mut data)?;
        let ticks = |v: &[u8]| (u64::from_le_bytes(v.try_into().unwrap()).saturating_sub(621355968000000000)) / 10000;
        // Damage records date discovery, not the lost frames. Only failures,
        // drops and normal eviction have a known original time span.
        let (dated, damage) = data.split_at(3 * 24);
        Ok(damage[..8] != [0; 8]
            || dated
                .chunks_exact(24)
                .any(|g| g[..8] != [0; 8] && ticks(&g[8..16]) < period.end_ms && ticks(&g[16..]) >= period.start_ms))
    }
}

#[derive(Clone)]
pub struct Frame {
    group: Arc<Group>,
    digest: [u8; 32],
    pub number: u64,
    pub ticks: u64,
    ms: u64,
    previewed: bool,
}

impl Frame {
    pub fn peer(&self) -> (u64, u64) {
        self.group.peer
    }

    pub fn png(&self, logs: &Path) -> io::Result<Vec<u8>> {
        let sealed = Root::open(logs)?.read(&self.group)?;
        if sealed.digest != self.digest {
            return Err(invalid());
        }
        sealed.png(self.number)
    }
}

// Limit working memory, not the time interval. Navigation beyond this window
// streams the directory again; only checked frames survive a window change.
const WINDOW: usize = 4096;
const MAX_SELECTION: usize = 65536;

impl Frame {
    fn order(&self) -> ((u64, u64), u64, u64, &str) {
        (self.peer(), self.ticks, self.number, &self.group.name)
    }
}

#[derive(Default)]
struct Page {
    frames: Vec<Frame>,
    offset: usize,
    total: usize,
    gaps: bool,
}

impl Page {
    fn scan(
        logs: &Path,
        period: DiagnosticSelection,
        anchor: Option<&Frame>,
        reverse: bool,
        kept: &[(usize, Frame)],
    ) -> io::Result<Self> {
        let mut page = Self::default();
        let root = match Root::open(logs) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(page),
            other => other?,
        };
        // Count the intervals before each checked frame, in the same order
        // as the UI. Directory iteration order and unrelated files don't matter.
        let mut ranks = vec![(0usize, false); kept.len()];
        let compare = |a: &Frame, b: &Frame| {
            if reverse {
                b.order().cmp(&a.order())
            } else {
                a.order().cmp(&b.order())
            }
        };
        for entry in fs::read_dir(&root.path)? {
            let name = entry?.file_name();
            if name == "history-v1.bin" {
                page.gaps |= root.possible_gap(period).unwrap_or(true);
                continue;
            }
            let Some(key) = name.into_string().ok().and_then(Group::parse) else {
                continue;
            };
            let Ok(group) = root.read(&key) else {
                page.gaps = true;
                continue;
            };
            let group_key = Arc::new(key);
            for record in group.records {
                let Some(ms) = record.ms() else { continue };
                if !(period.start_ms..period.end_ms).contains(&ms) {
                    continue;
                }
                if record.missing() {
                    page.gaps = true;
                    continue;
                }
                let mut frame = Frame {
                    group: group_key.clone(),
                    digest: group.digest,
                    number: record.n,
                    ticks: record.ticks,
                    ms,
                    previewed: false,
                };
                let slot = kept.partition_point(|(_, old)| old.order() < frame.order());
                if let Some((_, old)) = kept.get(slot) {
                    if old.order() == frame.order() {
                        if old.digest != frame.digest {
                            return Err(invalid());
                        }
                        ranks[slot].1 = true;
                        frame.previewed = true;
                    } else {
                        ranks[slot].0 += 1;
                    }
                }
                page.total += 1;
                if anchor.is_some_and(|a| !compare(&frame, a).is_gt()) {
                    page.offset += 1;
                    continue;
                }
                page.frames.push(frame);
                if page.frames.len() == 2 * WINDOW {
                    page.frames.select_nth_unstable_by(WINDOW, compare);
                    page.frames.truncate(WINDOW);
                }
            }
        }
        let mut position = 0;
        for ((index, _), (before, matched)) in kept.iter().zip(ranks) {
            position += before;
            if !matched || position != *index {
                return Err(invalid());
            }
            position += 1;
        }
        page.frames.sort_unstable_by(compare);
        page.frames.truncate(WINDOW);
        if reverse {
            page.frames.reverse();
            page.offset = page.total - page.offset - page.frames.len();
        }
        Ok(page)
    }

    fn range(&self) -> std::ops::Range<usize> {
        self.offset..self.offset + self.frames.len()
    }
}

struct Review {
    id: String,
    period: DiagnosticSelection,
    page: Page,
    kept: Vec<(usize, Frame)>,
}

impl Review {
    fn scan(logs: &Path, period: DiagnosticSelection) -> io::Result<Self> {
        if period.start_ms >= period.end_ms {
            return Err(invalid());
        }
        use ring::rand::{SecureRandom, SystemRandom};
        let mut nonce = [0u8; 16];
        SystemRandom::new().fill(&mut nonce).map_err(|_| invalid())?;
        Ok(Self {
            id: format!("{:032x}", u128::from_le_bytes(nonce)),
            period,
            page: Page::scan(logs, period, None, false, &[])?,
            kept: Vec::new(),
        })
    }

    fn inventory(&self) -> Inventory {
        Inventory {
            id: self.id.clone(),
            times: self.page.frames.iter().map(|f| f.ms).collect(),
            offset: self.page.offset,
            total: self.page.total,
            limit: MAX_SELECTION,
            gaps: self.page.gaps,
        }
    }

    fn turn(&mut self, logs: &Path, s: DiagnosticSelection, target: usize, indices: &[u32]) -> io::Result<()> {
        let range = self.page.range();
        let (anchor, reverse) = if target == 0 {
            (None, false)
        } else if target.checked_add(1) == Some(self.page.total) {
            (None, true)
        } else if target == range.end {
            (self.page.frames.last(), false)
        } else if target.checked_add(1) == Some(range.start) {
            (self.page.frames.first(), true)
        } else {
            return Err(invalid());
        };
        let mut kept: Vec<_> = indices
            .iter()
            .map(|i| *i as usize)
            .zip(self.selected(s, indices)?)
            .collect();
        let page = Page::scan(logs, s, anchor, reverse, &kept)?;
        if page.total != self.page.total || !page.range().contains(&target) {
            return Err(invalid());
        }
        kept.retain(|(i, _)| !page.range().contains(i));
        self.kept = kept;
        self.page = page;
        Ok(())
    }

    fn preview(&mut self, logs: &Path, index: usize) -> io::Result<Vec<u8>> {
        let at = index.checked_sub(self.page.offset).ok_or_else(invalid)?;
        let frame = self.page.frames.get_mut(at).ok_or_else(invalid)?;
        frame.previewed = false;
        let png = frame.png(logs)?;
        frame.previewed = true;
        Ok(png)
    }

    fn selected(&self, s: DiagnosticSelection, indices: &[u32]) -> io::Result<Vec<Frame>> {
        if s.start_ms != self.period.start_ms
            || s.end_ms != self.period.end_ms
            || indices.len() > MAX_SELECTION
            || indices.windows(2).any(|a| a[0] >= a[1])
        {
            return Err(invalid());
        }
        indices
            .iter()
            .map(|&index| {
                let i = index as usize;
                let frame = if self.page.range().contains(&i) {
                    &self.page.frames[i - self.page.offset]
                } else {
                    let at = self.kept.binary_search_by_key(&i, |(k, _)| *k).map_err(|_| invalid())?;
                    &self.kept[at].1
                };
                frame.previewed.then(|| frame.clone()).ok_or_else(invalid)
            })
            .collect()
    }
}

static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
// Backpressure even if the dialog closes while an IPC call is in flight.
static DECODER: Mutex<()> = Mutex::new(());

#[derive(serde::Serialize)]
pub struct Inventory {
    id: String,
    times: Vec<u64>,
    offset: usize,
    total: usize,
    limit: usize,
    gaps: bool,
}

pub fn scan(logs: &Path, s: DiagnosticSelection) -> io::Result<Inventory> {
    let _worker = DECODER.try_lock().map_err(|_| invalid())?;
    let review = Review::scan(logs, s)?;
    let info = review.inventory();
    *REVIEW.lock().unwrap() = Some(review);
    Ok(info)
}

pub fn turn(logs: &Path, s: DiagnosticSelection, id: &str, target: usize, checked: &[u32]) -> io::Result<Inventory> {
    let _worker = DECODER.try_lock().map_err(|_| invalid())?;
    let mut slot = REVIEW.lock().unwrap();
    let review = slot.as_mut().filter(|r| r.id == id).ok_or_else(invalid)?;
    review.turn(logs, s, target, checked)?;
    Ok(review.inventory())
}

pub fn preview(logs: &Path, id: &str, index: usize) -> io::Result<Vec<u8>> {
    let _worker = DECODER.try_lock().map_err(|_| invalid())?;
    REVIEW
        .lock()
        .unwrap()
        .as_mut()
        .filter(|r| r.id == id)
        .ok_or_else(invalid)?
        .preview(logs, index)
}

pub fn take(id: &str, selection: Option<DiagnosticSelection>, indices: &[u32]) -> io::Result<Vec<Frame>> {
    let mut current = REVIEW.lock().unwrap();
    let review = current.take_if(|r| r.id == id).ok_or_else(invalid)?;
    match selection {
        Some(s) if !indices.is_empty() => review.selected(s, indices),
        None if indices.is_empty() => Ok(vec![]),
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn group() -> Vec<u8> {
        let mut data = b"RBG\x02".to_vec();
        data.extend([0u8; 16]);
        data.extend(17u32.to_le_bytes());
        data.extend(1u32.to_le_bytes());
        let mut key = Vec::new();
        let mut png = png::Encoder::new(&mut key, 17, 1);
        png.set_color(png::ColorType::Rgb);
        png.write_header().unwrap().write_image_data(&[7; 51]).unwrap();
        let mut delta = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        delta.write_all(&[48, 0, 0, 0, 90, 91, 92]).unwrap();
        for (n, kind, payload) in [(2i64, 1, key), (4, 2, delta.finish().unwrap()), (5, 3, vec![])] {
            data.extend(n.to_le_bytes());
            data.extend((621355968000000000i64 + n * 10000).to_le_bytes());
            data.extend(n.to_le_bytes());
            data.push(kind);
            data.extend((payload.len() as i32).to_le_bytes());
            data.extend(payload);
        }
        data.extend(Sha256::digest(&data));
        data
    }

    #[test]
    fn discovery_time_does_not_date_a_lost_image() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path();
        let root = readboard_log_directory(logs).join("boards-v1");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("rb-42-1-1-00000000000000000000000000000000-2.rbg"), group()).unwrap();
        let old = DiagnosticSelection {
            start_ms: 4,
            end_ms: 5,
            details: false,
        };
        let mut data = [0u8; 96];
        let summary = root.join("history-v1.bin");
        for field in [2, 3] {
            let slot = &mut data[field * 24..][..24];
            slot[..8].copy_from_slice(&1u64.to_le_bytes());
            for stamp in slot[8..].chunks_exact_mut(8) {
                stamp.copy_from_slice(&621356832000000000u64.to_le_bytes());
            }
            fs::write(&summary, data).unwrap();
            let mut review = Review::scan(logs, old).unwrap();
            assert_eq!(review.page.gaps, field == 3);
            review.preview(logs, 0).unwrap();
            assert_eq!(review.selected(old, &[0]).unwrap()[0].number, 4);
        }
    }

    #[test]
    fn changing_windows_keeps_checked_identities_not_directory_positions() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path();
        let root = readboard_log_directory(logs).join("boards-v1");
        fs::create_dir_all(&root).unwrap();
        let file = |run| root.join(format!("rb-{run}-1-1-00000000000000000000000000000000-2.rbg"));
        let data = group();
        for n in 2..=WINDOW / 3 + 2 {
            fs::write(file(n), &data).unwrap();
        }
        let s = DiagnosticSelection {
            start_ms: 2,
            end_ms: 6,
            details: false,
        };
        let mut review = Review::scan(logs, s).unwrap();
        let last = review.page.total - 1;
        assert!(last >= WINDOW);
        review.preview(logs, 0).unwrap();
        review.turn(logs, s, last, &[0]).unwrap();
        assert!(review.selected(s, &[0, last as u32]).is_err());
        review.preview(logs, last).unwrap();
        let checked = [0, last as u32];
        let selected = review.selected(s, &checked).unwrap();
        assert_eq!(selected[0].peer(), (2, 1));
        assert_eq!(selected[1].number, 5);
        fs::write(root.join("unrelated"), &data).unwrap();
        review.turn(logs, s, 0, &checked).unwrap();
        assert_eq!(review.selected(s, &checked).unwrap()[0].peer(), (2, 1));
        // Keep the same number of frames but shift the checked one to a new rank.
        fs::rename(file(3), file(1)).unwrap();
        assert!(review.turn(logs, s, last, &checked).is_err());
    }

    #[test]
    fn only_previewed_frames_survive_a_sparse_mid_group_selection() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path();
        let root = readboard_log_directory(logs).join("boards-v1");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("rb-42-1-1-00000000000000000000000000000000-2.rbg");
        std::fs::write(&path, group()).unwrap();
        let selection = DiagnosticSelection {
            start_ms: 4,
            end_ms: 5,
            details: false,
        };
        let mut review = Review::scan(logs, selection).unwrap();
        assert_eq!(review.page.total, 1);
        assert!(review.selected(selection, &[0]).is_err());
        let png = review.preview(logs, 0).unwrap();
        let rgb = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!(rgb.get_pixel(16, 0).0, [90, 91, 92]);
        assert_eq!(rgb.get_pixel(15, 0).0, [7, 7, 7]);
        assert!(review
            .selected(DiagnosticSelection { end_ms: 6, ..selection }, &[0])
            .is_err());
        let chosen = review.selected(selection, &[0]).unwrap();
        let out = logs.join("export.zip");
        let package = crate::diagnostics::Package {
            logs: logs.to_owned(),
            recorder: lizzie_core::diagnostics::Diagnostics::new(logs.to_owned()),
        };
        package.write(&out, Some(selection), "1", &chosen).unwrap();
        let original = fs::read(&out).unwrap();
        let mut zip = zip::ZipArchive::new(io::Cursor::new(&original)).unwrap();
        assert_eq!(zip.len(), 3);
        let mut exported = vec![];
        use std::io::Read;
        zip.by_name("screenshots/1.png")
            .unwrap()
            .read_to_end(&mut exported)
            .unwrap();
        assert_eq!(exported, png);
        let manifest: serde_json::Value = serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["screenshots"][0]["frame"], 4);
        let mut changed = group();
        changed.truncate(changed.len() - 32);
        changed[28 + 16] = 1;
        changed.extend(Sha256::digest(&changed));
        std::fs::write(&path, changed).unwrap();
        assert!(package.write(&out, Some(selection), "1", &chosen).is_err());
        assert_eq!(fs::read(&out).unwrap(), original);
        crate::diagnostics::seal(&package.recorder);
    }
}

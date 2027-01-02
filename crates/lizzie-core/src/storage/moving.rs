//! 移动: taking the whole 引擎与棋谱文件夹 to another place, so that at every moment one whole folder
//! exists and [`super::location::locate`] finds it.
//!
//! On one volume the folder is renamed; to another one it is copied with everything in it, each
//! file compared with its source and on disk, before the location record names the copy. That one
//! write is the switch. Only then the files that were copied are removed where they were. Nothing
//! is done in either place before the record says so ([`Move`]), so a start after an interruption
//! knows what it finds ([`resume`]):
//!
//! | The move was cut off | The record says | The next start |
//! | --- | --- | --- |
//! | before the rename | `renaming` | uses the old folder, forgets the move |
//! | after the rename, before the switch | `renaming` | uses the new folder and records it |
//! | while copying, comparing or making durable, or before the switch | `copying` | uses the old folder, removes the copy |
//! | after the switch, while the old folder is removed | `removing` | uses the new folder, goes on removing |
//! | the same, and the new place holds another folder now | `removing` | uses what is there, removes nothing, asks again at each start |
//! | after the old folder is removed | - | uses the new folder, removes the move's number and list |
//!
//! What is removed, in either place, is what this move put there or took from there and nothing
//! else. The list ([`LIST`], in the local data root, written before the first copy) names it, with
//! each file's size and time; both folders carry the move's number ([`MOVE_MARK`]), so another
//! folder that came to the same path is not taken for one of them. No original goes before the
//! folder in use shows the number, which it keeps until the record says that the move is over: a
//! disk that took the other one's drive letter has a marker too, but not the copy.
//!
//! An original goes only while it is as it was when it was copied, and a copy only while it is as
//! this move wrote it; anything else stays and is named to the user, apart from what could not be
//! removed. So that a copy can be told from what the user saved over it, it is written in a file
//! of the move's own ([`MOVE_PART`]) and gets its name, where nothing may be, once it is whole and
//! has its time. Links are never followed: a folder with one in it does not move.
//!
//! The copy gets its marker last, and the old folder loses its own first: neither a part of a copy
//! nor a part of what is being removed is taken for an engines-and-games folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::arrangement::inside;
use super::disk;
use super::folder::{CONFIGS, JAVA_IMPORT, MARKER, MOVE_MARK, MOVE_PART, WEIGHTS};
use super::location::{self, marked, Location, Move};
use super::migration::{Files, Kind};
use super::place;
use crate::engine::tuning::display_path;
use crate::java_import::engine_files::receipts_after_copy;
use crate::settings::resource_paths::PathForm;
use crate::settings::{self, Config};

/// The list of an unfinished copy, in the local data root.
pub const LIST: &str = "folder-move.json";

// ------------------------------------------------------------------------ what the folder holds

/// A path in the folder, kept as it is also when it is no text.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
enum Name {
    Text(String),
    Raw(OsString),
}

impl Name {
    fn new(path: &Path) -> Name {
        match path.to_str() {
            Some(text) => Name::Text(text.into()),
            None => Name::Raw(path.into()),
        }
    }

    fn path(&self) -> &Path {
        match self {
            Name::Text(text) => Path::new(text),
            Name::Raw(raw) => Path::new(raw),
        }
    }
}

/// A file as the move found it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Listed {
    path: Name,
    size: u64,
    /// Its modified time in nanoseconds.
    modified: u64,
    /// The earlier file of the list it is another name of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    same_as: Option<usize>,
}

/// Everything in a folder.
#[derive(Debug, Default)]
pub struct Survey {
    /// Each after the folder it is in.
    dirs: Vec<Name>,
    files: Vec<Listed>,
    /// The links, and whatever else is neither a file nor a folder.
    pub links: Vec<PathBuf>,
}

/// The size and modified time of the file `path`; `None` when it is no regular file.
pub(super) fn state(path: &Path) -> io::Result<Option<(u64, u64)>> {
    let meta = path.symlink_metadata()?;
    let modified = meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    Ok(meta.is_file().then(|| (meta.len(), modified.map_or(0, |time| time.as_nanos() as u64))))
}

/// Looks through the folder `root`, following no link.
pub fn survey(root: &Path, files: &dyn Files) -> io::Result<Survey> {
    let mut found = Survey::default();
    let mut names = HashMap::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(dir) = dirs.pop() {
        let mut entries = files.list(&root.join(&dir))?;
        entries.sort();
        for (name, kind) in entries {
            let path = dir.join(name);
            let at = root.join(&path);
            match (kind, if kind == Kind::File { state(&at)? } else { None }) {
                // Left by an earlier move.
                (Kind::File, _) if path == Path::new(MOVE_MARK) => {}
                (Kind::File, Some((size, modified))) => {
                    let (volume, number, count) = disk::identity(&at)?;
                    let index = found.files.len();
                    let first = if count > 1 { *names.entry((volume, number)).or_insert(index) } else { index };
                    let same_as = (first != index).then_some(first);
                    found.files.push(Listed { path: Name::new(&path), size, modified, same_as });
                }
                (Kind::Dir, _) => {
                    found.dirs.push(Name::new(&path));
                    dirs.push(path);
                }
                _ => found.links.push(at),
            }
        }
    }
    found.links.sort();
    Ok(found)
}

impl Survey {
    /// The space a copy takes on a disk that gives a file two names (`hard_links`) or does not.
    fn bytes(&self, hard_links: bool) -> u64 {
        self.files.iter().filter(|file| file.same_as.is_none() || !hard_links).map(|file| file.size).sum()
    }

    /// Whether engines copied from LizzieYzy Next (Java) share a configuration: one file with
    /// several names, which a copy has to keep one.
    fn shares(&self) -> bool {
        let imported = |file: &Listed| file.path.path().starts_with(JAVA_IMPORT);
        self.files.iter().any(|file| file.same_as.is_some_and(|first| imported(file) || imported(&self.files[first])))
    }

    /// The engine configurations of the folder `root`, and those of `named`, which name a place in
    /// it by its whole path: after a move the engines look there.
    pub fn old_paths(&self, root: &Path, named: &[PathBuf]) -> Vec<PathBuf> {
        /// A larger file is no configuration.
        const LARGEST: u64 = 4 << 20;
        let configs = self.files.iter().filter(|file| file.size <= LARGEST && is_config(file.path.path()));
        let mut paths: Vec<PathBuf> = configs.map(|file| root.join(file.path.path())).collect();
        paths.extend(named.iter().filter(|path| path.metadata().is_ok_and(|meta| meta.len() <= LARGEST)).cloned());
        paths.sort();
        paths.dedup();
        let root = plain(&root.to_string_lossy());
        paths.retain(|path| std::fs::read(path).is_ok_and(|bytes| names_place(&plain(&String::from_utf8_lossy(&bytes)), &root)));
        paths
    }
}

fn is_config(path: &Path) -> bool {
    const ENDINGS: [&str; 8] = ["cfg", "conf", "config", "ini", "toml", "yml", "yaml", "properties"];
    path.starts_with(CONFIGS)
        || path.starts_with(Path::new(JAVA_IMPORT).join(CONFIGS))
        || path.extension().is_some_and(|ending| ENDINGS.iter().any(|known| ending.eq_ignore_ascii_case(known)))
}

/// `text` with the ways a path is written in configurations made one.
fn plain(text: &str) -> String {
    if cfg!(windows) {
        text.replace("\\\\", "\\").replace('\\', "/").to_lowercase()
    } else {
        text.to_owned()
    }
}

/// Whether `text` names `dir` or a place in it.
fn names_place(text: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    text.match_indices(dir).any(|(at, _)| {
        let rest = text[at + dir.len()..].chars().next();
        rest.is_none_or(|next| !(next.is_alphanumeric() || matches!(next, '-' | '_' | '.')))
    })
}

// ------------------------------------------------------------------------ before it begins

/// What keeps a folder from being copied to a disk.
#[derive(Debug, PartialEq, Eq)]
pub enum Obstacle {
    Space { needed: u64, free: u64 },
    /// Engines share a configuration, and a file there has one name only.
    HardLinks,
}

/// What a move to `to` takes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Costs {
    /// The space on the disk of `to`; none on one volume.
    pub needed: u64,
    pub free: Option<u64>,
}

/// Whether the folder `from` can be renamed to `to`. Where a volume cannot be told, they are two.
fn on_one_volume(from: &Path, to: &Path, files: &dyn Files) -> bool {
    let Ok(at) = place::nearest(to) else { return false };
    matches!((files.volume(from), files.volume(at)), (Ok(a), Ok(b)) if a == b)
}

/// What moving the folder `from`, which holds `survey`, to `to` takes, unless it cannot be there.
pub fn costs(from: &Path, to: &Path, survey: &Survey, files: &dyn Files) -> io::Result<Result<Costs, Obstacle>> {
    let at = place::nearest(to)?;
    if on_one_volume(from, to, files) {
        return Ok(Ok(Costs { needed: 0, free: files.free_space(at).ok() }));
    }
    Ok(copy_costs(at, survey, files)?.map(|(costs, _)| costs))
}

/// The same for a copy, with whether a file there can have two names.
fn copy_costs(at: &Path, survey: &Survey, files: &dyn Files) -> io::Result<Result<(Costs, bool), Obstacle>> {
    let hard_links = survey.files.iter().any(|file| file.same_as.is_some()) && files.takes_hard_links(at)?;
    if survey.shares() && !hard_links {
        return Ok(Err(Obstacle::HardLinks));
    }
    let (needed, free) = (survey.bytes(hard_links), files.free_space(at).ok());
    if let Some(free) = free.filter(|free| *free < needed) {
        return Ok(Err(Obstacle::Space { needed, free }));
    }
    Ok(Ok((Costs { needed, free }, hard_links)))
}

// ------------------------------------------------------------------------ the move

/// The list of a copy ([`LIST`]).
#[derive(Debug, Serialize, Deserialize)]
struct List {
    id: String,
    dirs: Vec<Name>,
    files: Vec<Listed>,
    /// The files of the copy this move wrote itself, with the SHA-256 of what it wrote.
    written: Vec<(Name, [u8; 32])>,
    /// Given once the copy is whole.
    follow: Follow,
}

/// What the settings have to say about files that are the same and yet tell another time or
/// identity in the new place.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Follow {
    /// The files whose modified time the new disk keeps less exactly: size, before, now.
    times: Vec<(Name, u64, u64, u64)>,
    /// The Java import's receipts written again, by their former names.
    receipts: BTreeMap<String, String>,
}

/// The location record of a move: what it says besides the move itself.
#[derive(Clone, Debug)]
pub struct Record {
    pub local_data: PathBuf,
    /// The folder as the record names it; none is the default one.
    pub named: Option<PathBuf>,
    pub left: Vec<PathBuf>,
}

impl Record {
    /// Writes it with `moving`; an error also when it is not certain to be on disk.
    fn say(&self, moving: Option<&Move>, files: &dyn Files) -> io::Result<()> {
        location::write_during(&self.local_data, self.named.as_deref(), &self.left, moving, files)?;
        files.sync(&self.local_data)
    }

    fn list(&self) -> PathBuf {
        self.local_data.join(LIST)
    }

    fn read_list(&self, id: &str, files: &dyn Files) -> io::Result<List> {
        let bytes = files.read(&self.list())?.ok_or(ErrorKind::NotFound)?;
        let list: List = serde_json::from_slice(&bytes)?;
        if list.id != id {
            return Err(io::Error::new(ErrorKind::InvalidData, "the list of another move"));
        }
        Ok(list)
    }

    /// The move is over, with the folder `used` in use.
    fn forget(&self, used: &Path, files: &dyn Files) -> io::Result<()> {
        self.say(None, files)?;
        tidy(&self.local_data, used, files);
        Ok(())
    }
}

/// Removes what a move that is over leaves: its number in the folder `used`, then its list. What
/// stays goes at the next start.
fn tidy(local_data: &Path, used: &Path, files: &dyn Files) {
    let (list, mark) = (local_data.join(LIST), used.join(MOVE_MARK));
    let Ok(Some(bytes)) = files.read(&list) else { return };
    let id = serde_json::from_slice::<List>(&bytes).ok().map(|list| list.id.into_bytes());
    let Ok(number) = files.read(&mark) else { return };
    if id.is_none() || number != id || files.remove_file(&mark).is_ok() {
        let _ = files.remove_file(&list);
    }
}

/// The folder at its new place, which nothing names yet: [`Moved::switch`] or [`Moved::undo`].
#[derive(Debug)]
pub struct Moved {
    from: PathBuf,
    to: PathBuf,
    /// [`Move::Renaming`] or [`Move::Copying`].
    moving: Move,
    record: Record,
    pub follow: Follow,
    /// The copies that have their names, each with its size and time there.
    placed: HashMap<PathBuf, (u64, u64)>,
}

/// Why a move ended before the switch.
#[derive(Debug)]
pub enum End {
    Cancelled,
    Refused(Obstacle),
    /// At the file or folder `path`.
    Failed { path: PathBuf, error: io::Error },
}

/// What a change that was finished or taken back leaves.
#[derive(Debug, Default)]
pub struct Ended {
    /// What it made or took over and could not remove.
    pub remaining: Vec<PathBuf>,
    /// What is not known to be its own, or was changed since: nobody tried to remove it.
    pub kept: Vec<PathBuf>,
    /// The record still says so; the next start goes on.
    pub pending: Option<Move>,
    /// The folder in use is not the one this move brought there: another disk may be in its
    /// place. Nothing was removed.
    pub unconfirmed: bool,
}

impl Ended {
    /// Nothing is left.
    pub fn is_clean(&self) -> bool {
        self.remaining.is_empty() && self.kept.is_empty() && self.pending.is_none()
    }

    /// With what `other` leaves too.
    pub(crate) fn and(mut self, other: Ended) -> Ended {
        self.remaining.extend(other.remaining);
        self.kept.extend(other.kept);
        self
    }
}

fn failed(path: &Path) -> impl FnOnce(io::Error) -> End + '_ {
    move |error| match error.kind() {
        ErrorKind::Interrupted => End::Cancelled,
        _ => End::Failed { path: path.to_path_buf(), error },
    }
}

/// Brings the folder `from`, which holds `survey`, to `to`, where nothing or an empty folder is.
/// `go_on` is told the bytes done and all of them, and is asked whether to. However it ends before
/// the switch, `from` is whole and what was made in `to` is gone, except what [`Ended`] says.
pub fn begin(
    from: &Path,
    to: &Path,
    survey: &Survey,
    record: Record,
    files: &dyn Files,
    go_on: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<Moved, (End, Ended)> {
    let mut moved = Moved {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        moving: Move::Renaming { to: to.to_path_buf() },
        record,
        follow: Follow::default(),
        placed: HashMap::new(),
    };
    if !go_on(0, survey.bytes(true)) {
        return Err((End::Cancelled, Ended::default()));
    }
    if on_one_volume(from, to, files) {
        match moved.rename(files) {
            Ok(()) => return Ok(moved),
            Err(e) => {
                let crosses = e.kind() == ErrorKind::CrossesDevices;
                let ended = moved.undo(files);
                if !crosses || ended.pending.is_some() {
                    return Err((failed(from)(e), ended));
                }
            }
        }
    }
    let ends = |end| (end, Ended::default());
    let (_, hard_links) = place::nearest(to)
        .and_then(|at| copy_costs(at, survey, files))
        .map_err(|e| ends(failed(to)(e)))?
        .map_err(|obstacle| ends(End::Refused(obstacle)))?;
    let id = format!("{:x}-{}", std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_nanos()), std::process::id());
    let made = files.kind(to).map_err(|e| ends(failed(to)(e)))?.is_none();
    moved.moving = Move::Copying { to: to.to_path_buf(), id: id.clone(), made };
    let list = List {
        id,
        dirs: survey.dirs.clone(),
        files: survey.files.clone(),
        written: Vec::new(),
        follow: Follow::default(),
    };
    match moved.copy(list, made, hard_links, files, go_on) {
        Ok(()) => Ok(moved),
        Err(end) => {
            let ended = moved.undo(files);
            Err((end, ended))
        }
    }
}

impl Moved {
    fn rename(&self, files: &dyn Files) -> io::Result<()> {
        self.record.say(Some(&self.moving), files)?;
        if files.kind(&self.to)?.is_some() {
            place::clear_vacant(&self.to, true, files)?;
        }
        files.rename(&self.from, &self.to)?;
        sync_parent(&self.to, files)?;
        sync_parent(&self.from, files)
    }

    fn copy(
        &mut self,
        mut list: List,
        made: bool,
        hard_links: bool,
        files: &dyn Files,
        go_on: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<(), End> {
        let (from, to) = (self.from.clone(), self.to.clone());
        let (from, to) = (from.as_path(), to.as_path());
        let data = self.record.local_data.clone();
        write_list(&self.record, &list, files).map_err(failed(&data))?;
        self.record.say(Some(&self.moving), files).map_err(failed(&data))?;
        (|| {
            if made {
                // Its disk may be gone: nothing is made where it was.
                if to.parent().map_or(Ok(None), |parent| files.kind(parent))?.is_none() {
                    return Err(ErrorKind::NotFound.into());
                }
                files.create_dir_all(to)?;
                sync_parent(to, files)?;
            } else {
                place::clear_vacant(to, false, files)?;
            }
            files.replace(&to.join(MOVE_MARK), list.id.as_bytes())?;
            files.sync(to)
        })()
        .map_err(failed(to))?;
        for dir in &list.dirs {
            let dir = to.join(dir.path());
            // A disk that takes two names for one has no place for the second.
            let free = files.kind(&dir).and_then(|there| if there.is_some() { Err(ErrorKind::AlreadyExists.into()) } else { Ok(()) });
            free.and_then(|()| files.create_dir_all(&dir)).map_err(failed(&dir))?;
        }
        // Each byte is written and read again.
        let (mut done, total) = (0, list.files.iter().filter(|f| f.same_as.is_none() || !hard_links).map(|f| f.size).sum::<u64>());
        let mut tick = |bytes: u64| {
            done += bytes;
            go_on(done / 2, total)
        };
        let marker = Path::new(MARKER);
        for file in list.files.iter().filter(|file| file.path.path() != marker) {
            let path = file.path.path();
            let state = match file.same_as.filter(|_| hard_links) {
                Some(first) => {
                    let first = list.files[first].path.path();
                    files.hard_link(&to.join(first), &to.join(path)).map(|()| self.placed[first])
                }
                None => copy_file(file, from, to, files, &mut tick),
            }
            .map_err(failed(&from.join(path)))?;
            self.placed.insert(path.to_path_buf(), state);
        }
        self.adapt(&mut list, files).map_err(failed(to))?;
        for dir in list.dirs.iter().rev() {
            let dir = dir.path();
            keep_dir(&from.join(dir), &to.join(dir));
            files.sync(&to.join(dir)).map_err(failed(&to.join(dir)))?;
        }
        // The copy is whole: from here on it can be taken for an engines-and-games folder.
        for file in list.files.iter().filter(|file| file.path.path() == marker) {
            let state = copy_file(file, from, to, files, &mut tick).map_err(failed(&from.join(marker)))?;
            self.placed.insert(marker.to_path_buf(), state);
        }
        (|| {
            keep_dir(from, to);
            files.sync(to)?;
            sync_parent(to, files)
        })()
        .map_err(failed(to))?;
        // The old folder is known as this move's from here on, also at a start after the switch.
        (|| {
            marked(from).map_err(|_| io::Error::from(ErrorKind::NotFound))?;
            files.replace(&from.join(MOVE_MARK), list.id.as_bytes())?;
            files.sync(from)
        })()
        .map_err(failed(from))?;
        if !tick(0) {
            return Err(End::Cancelled);
        }
        Ok(())
    }

    /// Makes what the folder says of its own files true of the copy: the weights' recorded times,
    /// and the identity of configurations that engines from LizzieYzy Next (Java) share.
    fn adapt(&mut self, list: &mut List, files: &dyn Files) -> io::Result<()> {
        let (from, to) = (&self.from, &self.to);
        for file in &list.files {
            if let Some((_, modified)) = self.placed.get(file.path.path()).filter(|(_, modified)| *modified != file.modified) {
                self.follow.times.push((file.path.clone(), file.size, file.modified, *modified));
            }
        }
        let receipts = receipts_after_copy(from, to)?;
        let receipt = |id: &str| Path::new(JAVA_IMPORT).join("history").join(format!("{id}.json"));
        let mut writes = Vec::new();
        for (name, size, before, now) in &self.follow.times {
            if name.path().parent() != Some(Path::new(WEIGHTS)) {
                continue;
            }
            let receipt = crate::resources::weight_receipt_path(name.path());
            let bytes = files.read(&to.join(&receipt))?;
            if let Some(bytes) = bytes.and_then(|bytes| crate::resources::weight_receipt_at(&bytes, *size, *before, *now)) {
                writes.push((receipt, bytes));
            }
        }
        let mut replaced = Vec::new();
        for (before, now, bytes) in receipts {
            writes.push((receipt(&now), bytes));
            replaced.push(receipt(&before));
            self.follow.receipts.insert(before, now);
        }
        list.follow = self.follow.clone();
        list.written = writes.iter().map(|(path, bytes)| (Name::new(path), Sha256::digest(bytes).into())).collect();
        write_list(&self.record, list, files)?;
        for (path, bytes) in writes {
            files.replace(&to.join(path), &bytes)?;
        }
        for path in replaced {
            files.remove_file(&to.join(path))?;
        }
        Ok(())
    }

    /// The switch: the record names the new place, `named` (none: the default one). On an error it
    /// does not, and the move has to be taken back ([`Moved::undo`]). What is left to do then.
    pub fn switch(&mut self, named: Option<PathBuf>, left: Vec<PathBuf>, files: &dyn Files) -> io::Result<Option<Removal>> {
        let record = Record { local_data: self.record.local_data.clone(), named, left };
        let removing = match &self.moving {
            Move::Copying { id, .. } => Some(Move::Removing { from: self.from.clone(), id: id.clone() }),
            _ => None,
        };
        location::write_during(&record.local_data, record.named.as_deref(), &record.left, removing.as_ref(), files)?;
        // The new name of the record; before anything is removed it has to be on disk.
        let _ = files.sync(&record.local_data);
        Ok(removing.map(|moving| Removal { from: self.from.clone(), to: self.to.clone(), moving, record }))
    }

    /// Takes the move back before the switch: the folder is where it was.
    pub fn undo(&self, files: &dyn Files) -> Ended {
        // Whatever failed, the record names the old folder while the new one goes.
        let result = self.record.say(Some(&self.moving), files).map(|()| match &self.moving {
            Move::Copying { to, id, made } => undo_copy(&self.record, &self.from, to, id, *made, Some(&self.placed), files),
            _ => self.undo_rename(files),
        });
        result.unwrap_or_else(|_| Ended { pending: Some(self.moving.clone()), ..Ended::default() })
    }

    fn undo_rename(&self, files: &dyn Files) -> Ended {
        let back = (|| {
            if files.kind(&self.from)?.is_none() && marked(&self.to).is_ok() {
                files.rename(&self.to, &self.from)?;
                sync_parent(&self.from, files)?;
                sync_parent(&self.to, files)?;
            }
            self.record.forget(&self.from, files)
        })();
        Ended { pending: back.err().map(|_| self.moving.clone()), ..Ended::default() }
    }

    /// The earlier folders once [`Moved::undo`] `ended` so.
    pub fn left(&self, ended: &Ended) -> Vec<PathBuf> {
        let left = self.record.left.clone();
        if ended.pending.is_some() { with(left, &self.to) } else { left }
    }
}

fn write_list(record: &Record, list: &List, files: &dyn Files) -> io::Result<()> {
    files.replace(&record.list(), &serde_json::to_vec(list)?)
}

fn sync_parent(path: &Path, files: &dyn Files) -> io::Result<()> {
    path.parent().map_or(Ok(()), |parent| files.sync(parent))
}

/// Copies the listed file and compares the copy, read from the disk, with what was read; then the
/// copy gets its name, unless something came there. Its size and time.
fn copy_file(file: &Listed, from: &Path, to: &Path, files: &dyn Files, tick: &mut dyn FnMut(u64) -> bool) -> io::Result<(u64, u64)> {
    let (from, part, to) = (from.join(file.path.path()), to.join(MOVE_PART), to.join(file.path.path()));
    let unchanged = || match state(&from)? {
        Some(now) if now == (file.size, file.modified) => Ok(()),
        _ => Err(io::Error::other("it changed while it was copied")),
    };
    unchanged()?;
    let content = files.copy_new(&from, &part, tick)?;
    unchanged()?;
    let different = || io::Error::new(ErrorKind::InvalidData, "the copy differs from it");
    let copy = state(&part)?.filter(|(size, _)| *size == file.size).ok_or_else(different)?;
    if files.digest_while(&part, tick)? != content {
        return Err(different());
    }
    files.rename_new(&part, &to)?;
    Ok(copy)
}

/// Gives the folder `to` the permissions and modified time of `from`, where the disk keeps them.
fn keep_dir(from: &Path, to: &Path) {
    #[cfg(unix)]
    if let Ok(meta) = from.metadata() {
        if let Ok(modified) = meta.modified() {
            let _ = std::fs::File::open(to).and_then(|dir| dir.set_modified(modified));
        }
        let _ = std::fs::set_permissions(to, meta.permissions());
    }
    // Windows: a folder takes the access of the place it is in.
    #[cfg(not(unix))]
    let _ = (from, to);
}

// ------------------------------------------------------------------------ removing

/// The old folder after the switch.
#[derive(Debug)]
pub struct Removal {
    from: PathBuf,
    to: PathBuf,
    moving: Move,
    record: Record,
}

impl Removal {
    /// The folder in use.
    pub fn to(&self) -> &Path {
        &self.to
    }
    /// Removes what was copied from the old folder, once the folder in use is known to be the copy.
    /// `go_on` is told the files looked at and all of them; stopped, or where a file cannot be
    /// removed, or while another folder is at the new place, the next start goes on. With `settled`
    /// false the settings do not say yet what the new place changed, and the next start sees to it.
    /// The earlier folders the record names then.
    pub fn run(self, settled: bool, files: &dyn Files, go_on: &mut dyn FnMut(u64, u64) -> bool) -> (Ended, Vec<PathBuf>) {
        let Move::Removing { id, .. } = &self.moving else { return (Ended::default(), self.record.left) };
        let mut record = self.record;
        let pending = Some(self.moving.clone());
        // No original goes unless the record that names the copy is on disk.
        let list = files.sync(&record.local_data).and_then(|()| record.read_list(id, files));
        let list = match list {
            Ok(list) => list,
            Err(e) => {
                record.left = with(record.left, &self.from);
                let from = vec![self.from.clone()];
                let ended = if !is_lost(&e) {
                    Ended { remaining: from, pending, ..Ended::default() }
                } else {
                    let pending = record.forget(&self.to, files).err().and(pending);
                    Ended { kept: from, pending, ..Ended::default() }
                };
                return (ended, record.left);
            }
        };
        if !is_side(&self.to, id, files) {
            let ended = Ended { kept: vec![self.from.clone()], pending, unconfirmed: true, ..Ended::default() };
            return (ended, with(record.left, &self.from));
        }
        let cleaned = clean(&self.from, id, &list, Side::Old, files, go_on);
        let whole = cleaned.whole();
        let ended = cleaned.ended();
        let left = if whole && !self.from.exists() { record.left.clone() } else { with(record.left.clone(), &self.from) };
        if !whole || !settled {
            return (Ended { pending, ..ended }, left);
        }
        record.left = left;
        let pending = record.forget(&self.to, files).err().and(pending);
        (Ended { pending, ..ended }, record.left)
    }
}

/// Whether the engines-and-games folder `folder` is a side of the move `id`. One that cannot be
/// read is not known to be.
fn is_side(folder: &Path, id: &str, files: &dyn Files) -> bool {
    marked(folder).is_ok() && files.read(&folder.join(MOVE_MARK)).is_ok_and(|found| found.as_deref() == Some(id.as_bytes()))
}

fn with(mut left: Vec<PathBuf>, folder: &Path) -> Vec<PathBuf> {
    if !left.iter().any(|known| known == folder) {
        left.insert(0, folder.to_path_buf());
    }
    left
}

/// Removes the copy in `to`, which the switch never named. `placed` names the copies when this
/// process made them.
fn undo_copy(
    record: &Record,
    from: &Path,
    to: &Path,
    id: &str,
    made: bool,
    placed: Option<&HashMap<PathBuf, (u64, u64)>>,
    files: &dyn Files,
) -> Ended {
    let pending = Some(Move::Copying { to: to.to_path_buf(), id: id.into(), made });
    let list = match record.read_list(id, files) {
        Ok(list) => list,
        Err(e) => {
            let there = if made && !matches!(files.kind(to), Ok(None)) { vec![to.to_path_buf()] } else { Vec::new() };
            if !is_lost(&e) {
                return Ended { remaining: there, pending, ..Ended::default() };
            }
            let pending = record.forget(from, files).err().and(pending);
            return Ended { kept: there, pending, ..Ended::default() };
        }
    };
    let cleaned = clean(to, id, &list, Side::New { made, from, placed }, files, &mut |_, _| true);
    let over = cleaned.whole() && record.forget(from, files).is_ok();
    Ended { pending: pending.filter(|_| !over), ..cleaned.ended() }
}

/// The list is not there or damaged: nobody knows what is this move's, so everything stays.
fn is_lost(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::InvalidData | ErrorKind::UnexpectedEof)
}

/// The side of the move that is removed.
#[derive(Clone, Copy)]
enum Side<'a> {
    /// The originals: a file goes only as it was copied.
    Old,
    /// The copy of `from`: a file goes only as this move wrote it, which `placed` says when it was
    /// this process. Without `made` the folder itself was there before.
    New { made: bool, from: &'a Path, placed: Option<&'a HashMap<PathBuf, (u64, u64)>> },
}

#[derive(Default)]
struct Cleaned {
    /// Not this move's.
    kept: Vec<PathBuf>,
    failed: Vec<PathBuf>,
    stopped: bool,
}

impl Cleaned {
    /// Nothing is left that this move has to remove.
    fn whole(&self) -> bool {
        self.failed.is_empty() && !self.stopped
    }

    fn ended(mut self) -> Ended {
        self.failed.sort();
        self.kept.sort();
        Ended { remaining: self.failed, kept: self.kept, ..Ended::default() }
    }
}

/// How far the time of a copy may be from its original's where a disk keeps times less exactly.
const COARSE: u64 = 2_000_000_000;

struct Cleaning<'a> {
    root: &'a Path,
    side: Side<'a>,
    dirs: HashSet<&'a Path>,
    listed: HashMap<&'a Path, &'a Listed>,
    written: HashMap<&'a Path, [u8; 32]>,
    /// The times of the copies that are not their originals'.
    times: HashMap<&'a Path, u64>,
    files: &'a dyn Files,
    go_on: &'a mut dyn FnMut(u64, u64) -> bool,
    looked_at: u64,
    done: Cleaned,
}

/// Removes from `root` what `list` names, when `root` carries the number `id`, and `root` itself
/// once it is empty.
fn clean(root: &Path, id: &str, list: &List, side: Side, files: &dyn Files, go_on: &mut dyn FnMut(u64, u64) -> bool) -> Cleaned {
    let mut done = Cleaned::default();
    let removes_root = !matches!(side, Side::New { made: false, .. });
    match files.kind(root) {
        // Removed already, unless its disk is away.
        Ok(None) if root.parent().is_some_and(|parent| matches!(files.kind(parent), Ok(Some(_)))) => return done,
        Ok(Some(Kind::Dir)) => {}
        Ok(Some(_)) => {
            done.kept.push(root.to_path_buf());
            return done;
        }
        Ok(None) | Err(_) => {
            done.failed.push(root.to_path_buf());
            return done;
        }
    }
    let mark = root.join(MOVE_MARK);
    match files.read(&mark) {
        Ok(Some(bytes)) if bytes == id.as_bytes() => {}
        Err(_) => {
            done.failed.push(root.to_path_buf());
            return done;
        }
        // Cut off between the folder and its number, or after the number went: only an empty
        // folder, or what a cut-off write of the number left in it, is this move's.
        Ok(_) => {
            let entries = files.list(root).unwrap_or_default();
            let (staged, others): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(name, kind)| *kind == Kind::File && is_staged(Path::new(name)));
            if !others.is_empty() || !removes_root {
                if removes_root {
                    done.kept.push(root.to_path_buf());
                }
                return done;
            }
            let gone = staged.iter().try_for_each(|(name, _)| files.remove_file(&root.join(name))).and_then(|()| files.remove_dir(root));
            if gone.is_err() {
                done.failed.push(root.to_path_buf());
            }
            return done;
        }
    }
    let mut cleaning = Cleaning {
        root,
        side,
        dirs: list.dirs.iter().map(Name::path).collect(),
        listed: list.files.iter().map(|file| (file.path.path(), file)).collect(),
        written: list.written.iter().map(|(name, content)| (name.path(), *content)).collect(),
        times: list.follow.times.iter().map(|(name, _, _, now)| (name.path(), *now)).collect(),
        files,
        go_on,
        looked_at: 0,
        done,
    };
    // What is left of it is no engines-and-games folder from now on.
    if files.kind(&root.join(MARKER)).is_ok_and(|kind| kind == Some(Kind::File)) {
        cleaning.file(Path::new(MARKER));
    }
    if cleaning.done.whole() {
        cleaning.dir(Path::new(""));
    }
    let mut done = cleaning.done;
    if done.whole() {
        let last = files.remove_file(&mark).and_then(|()| {
            if removes_root && files.list(root)?.is_empty() {
                files.remove_dir(root)?;
                let _ = sync_parent(root, files);
            }
            Ok(())
        });
        if last.is_err() {
            done.failed.push(root.to_path_buf());
        }
    }
    done
}

fn is_staged(path: &Path) -> bool {
    path.file_name().is_some_and(|name| crate::formats::is_staged_name(&name.to_string_lossy()))
}

impl Cleaning<'_> {
    /// Removes what is this move's in the folder `dir`, a path in the root. Only real folders are
    /// entered.
    fn dir(&mut self, dir: &Path) {
        let Ok(mut entries) = self.files.list(&self.root.join(dir)) else {
            self.done.failed.push(self.root.join(dir));
            return;
        };
        entries.sort();
        for (name, kind) in entries {
            if self.done.stopped {
                return;
            }
            let path = dir.join(name);
            match kind {
                Kind::File if path == Path::new(MOVE_MARK) || path == Path::new(MARKER) => {}
                Kind::File => self.file(&path),
                Kind::Dir if self.dirs.contains(path.as_path()) => {
                    self.dir(&path);
                    let at = self.root.join(&path);
                    let gone = self.files.list(&at).and_then(|left| {
                        if left.is_empty() { self.removed(&at, |files| files.remove_dir(&at)) } else { Ok(()) }
                    });
                    if gone.is_err() && !self.done.stopped {
                        self.done.failed.push(at);
                    }
                }
                _ => self.done.kept.push(self.root.join(path)),
            }
        }
    }

    fn file(&mut self, path: &Path) {
        let at = self.root.join(path);
        match self.is_ours(path, &at) {
            Ok(false) => self.done.kept.push(at),
            Ok(true) if self.removed(&at, |files| files.remove_file(&at)).is_ok() => {}
            _ => self.done.failed.push(at),
        }
        self.looked_at += 1;
        if !(self.go_on)(self.looked_at, self.listed.len() as u64) {
            self.done.stopped = true;
        }
    }

    /// Whether the file `path` of the root, which is at `at`, is the original that was copied, or
    /// as this move wrote it.
    fn is_ours(&self, path: &Path, at: &Path) -> io::Result<bool> {
        let Some(now) = state(at)? else { return Ok(false) };
        let listed = self.listed.get(path);
        let Side::New { from, placed, .. } = self.side else {
            return Ok(listed.is_some_and(|file| now == (file.size, file.modified)));
        };
        if let Some(written) = self.written.get(path) {
            if self.files.digest(at)?.1 == *written {
                return Ok(true);
            }
        }
        let Some(file) = listed else {
            // What a write of this move that was cut off left beside its file.
            let beside = || path.parent() == Some(Path::new("")) || self.written.keys().any(|written| written.parent() == path.parent());
            return Ok(path == Path::new(MOVE_PART) || is_staged(path) && beside());
        };
        if let Some(placed) = placed {
            return Ok(placed.get(path) == Some(&now));
        }
        let (size, modified) = now;
        if size != file.size {
            return Ok(false);
        }
        if modified == file.modified || self.times.get(path) == Some(&modified) {
            return Ok(true);
        }
        // Cut off before the list said how this disk keeps the time.
        Ok(modified.abs_diff(file.modified) <= COARSE && self.files.digest(at)? == self.files.digest(&from.join(path))?)
    }

    /// Carries out `remove`, which removes `path`; once more when a mark against changes kept it.
    fn removed(&self, path: &Path, remove: impl Fn(&dyn Files) -> io::Result<()>) -> io::Result<()> {
        match remove(self.files) {
            Err(e) if e.kind() == ErrorKind::PermissionDenied && unlocked(path) => remove(self.files),
            result => result,
        }
    }
}

/// Takes the mark against changes from `path`, or where that keeps it from being removed from the
/// folder it is in; false when there was none.
fn unlocked(path: &Path) -> bool {
    #[cfg(unix)]
    let (at, writable) = {
        use std::os::unix::fs::PermissionsExt;
        (path.parent().unwrap_or(path), |permissions: &mut std::fs::Permissions| permissions.set_mode(permissions.mode() | 0o300))
    };
    #[cfg(not(unix))]
    let (at, writable) = (path, |permissions: &mut std::fs::Permissions| permissions.set_readonly(false));
    let Ok(meta) = at.symlink_metadata() else { return false };
    #[cfg(unix)]
    let marked = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o300 != 0o300
    };
    #[cfg(not(unix))]
    let marked = meta.permissions().readonly();
    let mut permissions = meta.permissions();
    writable(&mut permissions);
    marked && std::fs::set_permissions(at, permissions).is_ok()
}

// ------------------------------------------------------------------------ after an interruption

/// How a start found a move that was not finished.
#[derive(Debug)]
pub enum Resumed {
    /// It was cut off before the switch: the folder is where it was.
    Undone(Ended),
    /// It was cut off after the switch: the folder is at the new place.
    Done(Ended),
}

/// Goes on with the unfinished move of `found`, the location in the local data root `local_data`,
/// with this process the only one that uses the data: takes back a copy that was not whole, or
/// removes the old folder. `settings`, the settings file, is made to follow where it still has to.
/// `None` while the folder in use cannot be reached: then nothing is touched.
pub fn resume(local_data: &Path, found: &Location, settings: Option<&Path>, files: &dyn Files) -> Option<Resumed> {
    let Some(moving) = &found.moving else {
        // Cut off before the record said so, or after it said that the move is over.
        tidy(local_data, &found.folder, files);
        return None;
    };
    // The default folder has its marker too: the program was running in it.
    marked(&found.folder).ok()?;
    let named = (found.place != location::FolderPlace::Default).then(|| found.folder.clone());
    let record = |other: &Path| Record {
        local_data: local_data.to_path_buf(),
        named: named.clone(),
        left: found.left.iter().filter(|left| *left != other).cloned().collect(),
    };
    let follow = |from: &Path, follow: &Follow| settings.map_or(Ok(()), |file| follow.settings_file(file, from, &found.folder));
    Some(match moving {
        Move::Renaming { to } => {
            let renamed = found.folder == *to;
            let other = if renamed { found.left.first().unwrap_or(to) } else { to };
            let over = (if renamed { follow(other, &Follow::default()) } else { Ok(()) }).and_then(|()| record(other).forget(&found.folder, files));
            let ended = Ended { pending: over.err().map(|_| moving.clone()), ..Ended::default() };
            if renamed { Resumed::Done(ended) } else { Resumed::Undone(ended) }
        }
        Move::Copying { to, id, made } => Resumed::Undone(undo_copy(&record(to), &found.folder, to, id, *made, None, files)),
        Move::Removing { from, id } => {
            let record = record(from);
            // The settings follow the copy, not another folder in its place.
            let settled = is_side(&found.folder, id, files)
                && record.read_list(id, files).and_then(|list| follow(from, &list.follow)).is_ok();
            let removal = Removal { from: from.clone(), to: found.folder.clone(), moving: moving.clone(), record };
            Resumed::Done(removal.run(settled, files, &mut |_, _| true).0)
        }
    })
}

/// Ends the unfinished move of `found` so that another one can begin: what [`resume`] cannot finish
/// stays where it is, among the earlier folders. These then.
pub fn settle(local_data: &Path, found: &Location, files: &dyn Files) -> io::Result<Vec<PathBuf>> {
    resume(local_data, found, None, files);
    let now = location::read(local_data, found.place);
    if now.moving.is_some() {
        let named = (now.place != location::FolderPlace::Default).then(|| now.folder.clone());
        Record { local_data: local_data.to_path_buf(), named, left: now.left.clone() }.forget(&now.folder, files)?;
    }
    Ok(now.left)
}

// ------------------------------------------------------------------------ the settings

impl Follow {
    /// [`Follow::settings`] for the settings file `file`.
    fn settings_file(&self, file: &Path, from: &Path, to: &Path) -> io::Result<()> {
        settings::rewrite::<Config>(file, |config| {
            config.convert_resource_paths(to, PathForm::Actual);
            self.settings(config, from, to);
            config.convert_resource_paths(to, PathForm::Stored);
        })
    }

    /// Makes `config`, whose paths are those of the new place `to`, say of the files that came from
    /// `from` what is true there: their times in the benchmark and tuning results, the benchmark
    /// notice the user closed, and the receipts of the Java import. Nothing changes the second time.
    pub(crate) fn settings(&self, config: &mut Config, from: &Path, to: &Path) {
        let engine = &mut config.engine;
        let origins = engine.java_origins.values_mut().filter_map(|origin| origin.receipt.as_mut());
        for receipt in origins.chain(engine.java_file_receipts.values_mut()).chain(&mut engine.java_analysis_receipt) {
            if let Some(now) = self.receipts.get(receipt) {
                receipt.clone_from(now);
            }
        }
        let places = Places {
            from: [from.to_path_buf(), place::real(from).unwrap_or_default()],
            to: [to.to_path_buf(), place::real(to).unwrap_or_default()],
            times: self.times.iter().map(|(name, size, before, now)| (key(name.path()), (*size, *before / MILLI, *now / MILLI))).collect(),
        };
        for policy in engine.engines.iter_mut().filter_map(|profile| profile.thread_policy.as_mut()) {
            for record in [&mut policy.environment, &mut policy.tuning_profiles, &mut policy.measured_scenes].into_iter().flatten() {
                places.record(record);
            }
        }
        places.signature(&mut engine.startup_benchmark_dismissed_signature);
    }
}

const MILLI: u64 = 1_000_000;

fn key(path: &Path) -> String {
    plain(&path.to_string_lossy())
}

/// The two places, each also as it really is, and the times of the files in them.
struct Places {
    from: [PathBuf; 2],
    to: [PathBuf; 2],
    times: HashMap<String, (u64, u64, u64)>,
}

impl Places {
    /// The path in the folder that `path` names, and whether it names the old place.
    fn inside(&self, path: &str) -> Option<(PathBuf, bool)> {
        let path = display_path(path);
        let at = |dirs: &[PathBuf; 2]| {
            dirs.iter().filter(|dir| !dir.as_os_str().is_empty()).find_map(|dir| inside(&path, Path::new(&display_path(&dir.to_string_lossy()))))
        };
        at(&self.to).map(|path| (path, false)).or_else(|| at(&self.from).map(|path| (path, true)))
    }

    /// The modified time of the file `path` in the new place, when `state` is how it was before.
    fn time(&self, path: &Path, state: (u64, u64)) -> Option<u64> {
        let (size, before, now) = *self.times.get(&key(path))?;
        (state == (size, before)).then_some(now)
    }

    /// A benchmark's or tuning's record ([`crate::engine::tuning::environment`]), at any depth.
    fn record(&self, value: &mut Value) {
        match value {
            Value::Object(map) => {
                if let Some((path, old)) = map.get("path").and_then(Value::as_str).and_then(|path| self.inside(path)) {
                    let state = map.get("size").and_then(Value::as_u64).zip(map.get("modified").and_then(Value::as_u64));
                    if let Some(now) = state.and_then(|state| self.time(&path, state)) {
                        map.insert("modified".into(), now.into());
                    }
                    if old {
                        map.insert("path".into(), self.to[1].join(path).to_string_lossy().into_owned().into());
                    }
                }
                map.values_mut().for_each(|value| self.record(value));
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.record(item)),
            _ => {}
        }
    }

    /// [`crate::engine::benchmark::startup_signature`]: `|<path>:<size>:<milliseconds>` for each file.
    fn signature(&self, signature: &mut String) {
        let mut changed = false;
        let parts: Vec<String> = signature
            .split('|')
            .map(|part| {
                let mut fields = part.rsplitn(3, ':');
                let (modified, size, path) = (fields.next(), fields.next(), fields.next());
                let state = size.and_then(|n| n.parse().ok()).zip(modified.and_then(|n| n.parse().ok()));
                let (Some(path), Some((size, modified))) = (path, state) else { return part.to_string() };
                let Some((inside, true)) = self.inside(path) else { return part.to_string() };
                changed = true;
                let now = self.time(&inside, (size, modified)).unwrap_or(modified);
                format!("{}:{size}:{now}", self.to[1].join(inside).display())
            })
            .collect();
        if changed {
            *signature = parts.join("|");
        }
    }
}

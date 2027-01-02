//! 位置记录: where the 引擎与棋谱文件夹 is.
//!
//! The folder is `resources/` in the local data root unless the record ([`RECORD`], in the local
//! data root, which never roams) names another one. [`locate`] reads the record at start-up; it
//! creates nothing and takes no window, so the uninstaller asks the same way. A record that cannot
//! be read, or that says something this version does not know, is no default: the folder is then
//! unknown ([`FolderPlace::Unknown`]) and the record stays as it is until the user chooses a place
//! ([`write`] keeps its bytes beside it). The portable program has its folder in `user-data/` and
//! neither reads nor writes a record.
//!
//! While the folder moves ([`super::moving`]) the record also says how ([`Move`]), so that whatever
//! ends the move, [`locate`] finds the folder that is whole: the one the record names, or, in the
//! moment after a rename, the one it became. The move's other place is among [`Location::left`].
//!
//! [`problem`] says why the folder cannot be used now. Only a folder the record names is asked for
//! its marker: the default one is made, and marked, by the start-up arrangement.

use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::arrangement::inside;
use super::folder::ResourcesFolder;
use super::migration::Files;
use super::StorageRoots;
use crate::settings::resource_paths::RESOURCES;
use crate::settings::Storage;

/// The record's file name in the local data root.
pub const RECORD: &str = "engines-and-games-folder.json";

const VERSION: u32 = 1;

/// How the folder's location is decided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub enum FolderPlace {
    /// `resources/` in the local data root.
    #[default]
    Default,
    /// The portable program's own: it moves with the program folder.
    Portable,
    /// The folder the record names.
    Chosen,
    /// The record cannot be read: nobody knows where the folder is.
    Unknown,
}

/// The record. Another field than these makes it one of a later version, which is not guessed at.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    version: u32,
    /// The folder; none is the default one.
    folder: Option<PathBuf>,
    /// The folders used before that were not removed, latest first.
    left: Vec<PathBuf>,
    /// A move that is not finished.
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    moving: Option<Move>,
}

/// An unfinished move of the folder, as its record says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Move {
    /// The folder the record names is being renamed to `to`: it is at the one or the other.
    Renaming { to: PathBuf },
    /// It is being copied to `to`, which is not whole yet. `made`: nothing was at `to` before.
    Copying { to: PathBuf, id: String, made: bool },
    /// The record names the whole copy; `from`, where the folder was, is being removed.
    Removing { from: PathBuf, id: String },
}

/// Where the folder is, and the earlier ones that are still somewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub place: FolderPlace,
    /// The folder. For [`FolderPlace::Unknown`] the settings file's `{resources}` itself, which is
    /// no path: every stored path then stays as it is written.
    pub folder: PathBuf,
    /// The folders used before, latest first, and the other place of an unfinished move. They only
    /// tell the user where they are: no one reads, writes or removes anything in them, except the
    /// move its own.
    pub left: Vec<PathBuf>,
    /// The move that is not finished ([`super::moving::resume`] goes on with it).
    pub moving: Option<Move>,
    /// Why the record cannot be read.
    pub unreadable: Option<String>,
}

/// Why the folder cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "type")]
pub enum FolderProblem {
    /// The record cannot be read.
    Record { detail: String },
    /// Nothing is there: moved, deleted, or its drive is not connected.
    Missing,
    /// It has no marker ([`super::folder::MARKER`]), so it is not this program's.
    NotMarked,
    Unreadable { detail: String },
}

/// The record's path in the local data root `local_data`.
pub fn record_file(local_data: &Path) -> PathBuf {
    local_data.join(RECORD)
}

/// Reads where the folder of `roots` is.
pub fn locate(roots: &StorageRoots) -> Location {
    read(&roots.local_data, roots.place)
}

/// Reads where the folder of the local data root `local_data` is; `place` only says whether it is a
/// portable program's.
pub fn read(local_data: &Path, place: FolderPlace) -> Location {
    let default = Storage::in_dirs(local_data, local_data).default_resources();
    let at = |place, folder, left| Location {
        place,
        folder,
        left,
        moving: None,
        unreadable: None,
    };
    if place == FolderPlace::Portable {
        return at(FolderPlace::Portable, default, Vec::new());
    }
    match read_record(&record_file(local_data)) {
        Ok(None) => at(FolderPlace::Default, default, Vec::new()),
        Ok(Some(Record { folder, left, moving, .. })) => {
            let named = match folder {
                None => at(FolderPlace::Default, default.clone(), left),
                Some(folder) => at(FolderPlace::Chosen, folder, left),
            };
            match moving {
                None => named,
                Some(moving) => during(named, moving, &default),
            }
        }
        Err(e) => Location {
            unreadable: Some(e.to_string()),
            ..at(FolderPlace::Unknown, PathBuf::from(RESOURCES), Vec::new())
        },
    }
}

/// The location while `moving` is not finished; `named` is what the record says without it.
fn during(mut named: Location, moving: Move, default: &Path) -> Location {
    let other = match &moving {
        Move::Copying { to, .. } => to.clone(),
        Move::Removing { from, .. } => from.clone(),
        Move::Renaming { to } => {
            // A rename leaves the folder whole at one of the two places. Only its absence there
            // says that it left the first: one that cannot be read may still be there.
            let gone = matches!(marked(&named.folder), Err(FolderProblem::Missing | FolderProblem::NotMarked));
            // With neither in reach (their disk is away) the folder is not known to be at the
            // default place, and nothing may be made there.
            if gone && (marked(to).is_ok() || named.place == FolderPlace::Default) {
                let whole = *to == default && marked(to).is_ok();
                named.place = if whole { FolderPlace::Default } else { FolderPlace::Chosen };
                std::mem::replace(&mut named.folder, to.clone())
            } else {
                to.clone()
            }
        }
    };
    named.left.retain(|left| *left != other);
    named.left.insert(0, other);
    named.moving = Some(moving);
    named
}

impl Location {
    /// Why the folder cannot be used at this moment.
    pub fn problem(&self) -> Option<FolderProblem> {
        match &self.unreadable {
            Some(detail) => Some(FolderProblem::Record { detail: detail.clone() }),
            None => problem(self.place, &self.folder),
        }
    }
}

fn read_record(file: &Path) -> io::Result<Option<Record>> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let record: Record = serde_json::from_slice(&bytes)?;
    let other = record.moving.as_ref().map(|moving| match moving {
        Move::Renaming { to } | Move::Copying { to, .. } => to,
        Move::Removing { from, .. } => from,
    });
    if record.version != VERSION || record.folder.iter().chain(other).any(|folder| !folder.is_absolute()) {
        return Err(io::Error::new(ErrorKind::InvalidData, "not a record of this version"));
    }
    Ok(Some(record))
}

/// Records `folder` (`None`: the default one) and the earlier folders `left`: from then on the
/// program uses it, and no move is unfinished. The record is replaced as a whole and on disk when
/// this returns; on an error it is as it was. With `keep_unreadable` the record in place says
/// nothing this version can use, and its bytes are kept beside it first; a record whose bytes
/// cannot be read stays, as an error.
pub fn write(
    local_data: &Path,
    folder: Option<&Path>,
    left: &[PathBuf],
    keep_unreadable: bool,
    files: &dyn Files,
) -> io::Result<()> {
    if keep_unreadable {
        let file = record_file(local_data);
        let old = std::fs::read(&file)?;
        crate::settings::keep_unusable(&file, &old)?;
    }
    write_during(local_data, folder, left, None, files)
}

/// [`write`] with the unfinished move `moving`.
pub(super) fn write_during(
    local_data: &Path,
    folder: Option<&Path>,
    left: &[PathBuf],
    moving: Option<&Move>,
    files: &dyn Files,
) -> io::Result<()> {
    let file = record_file(local_data);
    let record = Record {
        version: VERSION,
        folder: folder.map(Path::to_path_buf),
        left: left.to_vec(),
        moving: moving.cloned(),
    };
    let bytes = serde_json::to_vec_pretty(&record)?;
    files.replace(&file, &bytes)?;
    // The new name; the record is in force either way.
    let _ = files.sync(local_data);
    Ok(())
}

/// Removes the record: from then on the folder is the default one.
pub fn clear(local_data: &Path, files: &dyn Files) -> io::Result<()> {
    let file = record_file(local_data);
    if files.kind(&file)?.is_none() {
        return Ok(());
    }
    files.remove_file(&file)?;
    // The removed name; the record is gone either way.
    let _ = files.sync(local_data);
    Ok(())
}

/// The 引擎与棋谱文件夹 in use, for whoever makes files in it: a chosen one that is not there is
/// never made again.
#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub place: FolderPlace,
    pub path: PathBuf,
}

impl Folder {
    /// Why it cannot be used at this moment.
    pub fn problem(&self) -> Option<FolderProblem> {
        problem(self.place, &self.path)
    }

    /// Whether `path` is the folder or in it. While nobody knows where it is, that is what a
    /// stored path still says.
    pub fn holds(&self, path: &Path) -> bool {
        if self.place == FolderPlace::Unknown {
            return path.components().any(|part| part.as_os_str() == RESOURCES);
        }
        path.starts_with(&self.path) || self.relative(path).is_some()
    }

    /// `path` relative to the folder, when it is in it.
    fn relative(&self, path: &Path) -> Option<PathBuf> {
        let mut plain = PathBuf::new();
        for part in path.components() {
            match part {
                Component::ParentDir => drop(plain.pop()),
                Component::CurDir => {}
                part => plain.push(part),
            }
        }
        match plain.strip_prefix(&self.path) {
            Ok(relative) => Some(relative.to_path_buf()),
            Err(_) => inside(&plain.to_string_lossy(), &self.path),
        }
    }

    /// Makes `dir` with its missing parents. In this folder only while it can be used, and a
    /// chosen folder itself is never made, even when it goes away meanwhile.
    pub fn make_dir(&self, dir: &Path) -> io::Result<()> {
        if !self.holds(dir) {
            return std::fs::create_dir_all(dir);
        }
        if self.problem().is_some() {
            return Err(io::Error::new(ErrorKind::NotFound, format!("{} cannot be used", self.path.display())));
        }
        match self.relative(dir).filter(|_| self.place == FolderPlace::Chosen) {
            Some(relative) => make_below(&self.path, &self.path.join(relative)),
            None => std::fs::create_dir_all(dir),
        }
    }
}

/// Makes `dir` and its missing parents in the folder `base`, which has to exist.
pub(crate) fn make_below(base: &Path, dir: &Path) -> io::Result<()> {
    let missing: Vec<&Path> = dir.ancestors().take_while(|dir| *dir != base && !dir.is_dir()).collect();
    missing.into_iter().rev().try_for_each(make_one)
}

/// Makes the folder `dir`, unless it is there, in its parent, which has to exist.
pub(crate) fn make_one(dir: &Path) -> io::Result<()> {
    match std::fs::create_dir(dir) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        made => made,
    }
}

/// Why the folder `folder` of `place` cannot be used at this moment.
pub fn problem(place: FolderPlace, folder: &Path) -> Option<FolderProblem> {
    match place {
        FolderPlace::Default | FolderPlace::Portable => None,
        FolderPlace::Unknown => Some(FolderProblem::Record { detail: String::new() }),
        FolderPlace::Chosen => marked(folder).err(),
    }
}

/// Whether `folder` is an engines-and-games folder this program can read.
pub fn marked(folder: &Path) -> Result<(), FolderProblem> {
    let unreadable = |e: io::Error| FolderProblem::Unreadable { detail: e.to_string() };
    match std::fs::read_dir(folder) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(FolderProblem::Missing),
        Err(e) => return Err(unreadable(e)),
    }
    match std::fs::File::open(ResourcesFolder::new(folder).marker()).and_then(|file| file.metadata()) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(FolderProblem::NotMarked),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(FolderProblem::NotMarked),
        Err(e) => Err(unreadable(e)),
    }
}

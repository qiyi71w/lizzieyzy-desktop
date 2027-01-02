//! Places the 引擎与棋谱文件夹 can be at: what a folder the user chose offers ([`find`]), why it
//! cannot be used ([`PlaceRefusal`]), and what a folder holds ([`is_empty`], [`size`]). Nothing
//! here changes anything.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::folder::{ResourcesFolder, CONFIGS, MARKER, MARKER_TEXT};
use super::location::{marked, FolderProblem};
use super::migration::{Files, Kind, SystemFiles};
use super::moving::{state, Ended};
use super::portable;
use crate::resources::{ResourceStore, ANALYSIS_EXAMPLE};

/// The name of a folder made where the user chose.
pub const FOLDER_NAME: &str = "lizzieyzy-next-data";

/// The folders around this program that a place is checked against.
#[derive(Clone, Debug, Default)]
pub struct Surroundings {
    /// The program's own folder.
    pub program: Option<PathBuf>,
    /// The system's folders for the programs' settings, data and caches.
    pub system: Vec<PathBuf>,
}

/// Why the 引擎与棋谱文件夹 cannot be at a place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "type")]
pub enum PlaceRefusal {
    /// It is the folder in use.
    Current,
    InsideCurrent,
    /// It holds the folder in use.
    HoldsCurrent,
    /// Inside the program's folder, or a portable program's.
    InsideProgram { folder: String },
    /// Inside a folder the system keeps the programs' data in.
    InsideSystem { folder: String },
    /// Its path has a character the engine commands cannot carry; none when it is no text at all.
    Character { character: Option<char> },
    /// 选用已有文件夹: there is no folder of this program.
    NotMarked,
    /// A folder or file of that name is there, with something else in it.
    Taken { path: String },
    Unreadable { detail: String },
    NotWritable { detail: String },
}

/// What a folder the user chose offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub folder: PathBuf,
    /// It is an engines-and-games folder already; otherwise nothing is there, or an empty folder.
    pub existing: bool,
}

/// The folder of this program at `chosen`: `chosen` itself or [`FOLDER_NAME`] in it. Without one,
/// unless only an `existing` one is asked for, the place of a new one: [`FOLDER_NAME`] in `chosen`,
/// or `chosen` itself when it is an empty folder of that name.
pub fn find(chosen: &Path, existing: bool) -> Result<Found, PlaceRefusal> {
    let inside = chosen.join(FOLDER_NAME);
    for folder in [chosen, &inside] {
        match marked(folder) {
            Ok(()) => return Ok(Found { folder: folder.to_path_buf(), existing: true }),
            Err(FolderProblem::Unreadable { detail }) => return Err(PlaceRefusal::Unreadable { detail }),
            Err(_) => {}
        }
    }
    if existing {
        return Err(PlaceRefusal::NotMarked);
    }
    let named = chosen.file_name().is_some_and(|name| name == FOLDER_NAME);
    let folder = if named && vacant(chosen)? { chosen.to_path_buf() } else { inside };
    if !vacant(&folder)? {
        return Err(PlaceRefusal::Taken { path: folder.to_string_lossy().into_owned() });
    }
    Ok(Found { folder, existing: false })
}

/// Whether nothing is at `path`, or an empty folder: also one where the program left only what it
/// makes itself ([`is_empty`]).
pub fn vacant(path: &Path) -> Result<bool, PlaceRefusal> {
    match std::fs::read_dir(path) {
        Ok(_) => Ok(!path.join(MARKER).exists() && is_empty(path, &SystemFiles).map_err(unreadable)?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(path.symlink_metadata().is_err()),
        Err(e) if e.kind() == ErrorKind::NotADirectory => Ok(false),
        Err(e) => Err(unreadable(e)),
    }
}

/// The folder in use, as a new place is checked against it.
#[derive(Clone, Copy, Debug)]
pub struct InUse<'a> {
    pub folder: &'a Path,
    /// It can be used now. One that cannot may be chosen again.
    pub usable: bool,
}

/// Whether `folder` is what the link `link` points to, and no link itself.
pub fn is_target(folder: &Path, link: &Path) -> bool {
    let is_link = |path: &Path| path.symlink_metadata().is_ok_and(|meta| meta.is_symlink());
    is_link(link) && !is_link(folder) && matches!((real(folder), real(link)), (Ok(a), Ok(b)) if a == b)
}

/// Why `folder` cannot be the 引擎与棋谱文件夹 while it is at `current` (`None`: nobody knows
/// where). The default one, `default`, is where the program itself put it. Of a folder in use by a
/// link to it, the folder itself can be chosen: from then on it can move.
pub fn refusal(
    folder: &Path,
    current: Option<InUse>,
    default: &Path,
    around: &Surroundings,
) -> Option<PlaceRefusal> {
    check(folder, current, default, around).err()
}

fn check(folder: &Path, current: Option<InUse>, default: &Path, around: &Surroundings) -> Result<(), PlaceRefusal> {
    // Quotes end an argument, a comma ends a value of KataGo's `-override-config`, and a command is
    // one line of text.
    let text = folder.to_str().ok_or(PlaceRefusal::Character { character: None })?;
    if let Some(character) = text.chars().find(|c| matches!(c, '"' | ',') || c.is_control()) {
        return Err(PlaceRefusal::Character { character: Some(character) });
    }
    let real = real(folder).map_err(unreadable)?;
    if let Some(InUse { folder: named, usable }) = current {
        let current = match self::real(named) {
            Ok(current) => current,
            Err(e) if usable => return Err(unreadable(e)),
            // Its drive is gone, and no other place is on it.
            Err(_) => named.to_path_buf(),
        };
        if real == current {
            if usable && !is_target(folder, named) {
                return Err(PlaceRefusal::Current);
            }
        } else if real.starts_with(&current) {
            return Err(PlaceRefusal::InsideCurrent);
        } else if current.starts_with(&real) {
            return Err(PlaceRefusal::HoldsCurrent);
        }
    }
    if !self::real(default).is_ok_and(|default| default == real) {
        let name = |folder: &Path| folder.to_string_lossy().into_owned();
        let within = |outer: &Path| self::real(outer).is_ok_and(|outer| real.starts_with(outer));
        let program = around.program.as_deref().filter(|program| within(program));
        if let Some(program) = program.or_else(|| real.ancestors().find(|dir| portable::is_marked(dir))) {
            return Err(PlaceRefusal::InsideProgram { folder: name(program) });
        }
        if let Some(system) = around.system.iter().find(|system| within(system)) {
            return Err(PlaceRefusal::InsideSystem { folder: name(system) });
        }
    }
    writable(&real).map_err(|e| PlaceRefusal::NotWritable { detail: e.to_string() })
}

fn unreadable(e: io::Error) -> PlaceRefusal {
    PlaceRefusal::Unreadable { detail: e.to_string() }
}

/// `path` with every link on the way followed, as far as it exists.
pub(super) fn real(path: &Path) -> io::Result<PathBuf> {
    let at = nearest(path)?;
    Ok(std::fs::canonicalize(at)?.join(path.strip_prefix(at).unwrap_or(Path::new(""))))
}

/// The nearest folder on the way to `path` that exists, `path` itself when it does.
pub fn nearest(path: &Path) -> io::Result<&Path> {
    for dir in path.ancestors().filter(|dir| !dir.as_os_str().is_empty()) {
        match std::fs::metadata(dir) {
            Ok(_) => return Ok(dir),
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::NotFound.into())
}

/// Tries whether a file can be made where `path` is or will be. The file is gone again.
pub(crate) fn writable(path: &Path) -> io::Result<()> {
    tempfile::tempfile_in(nearest(path)?).map(drop)
}

/// Whether nothing of the user's is in the folder: only its marker, empty folders, or the
/// configuration this program made itself, unchanged. A folder that is not there is empty.
pub fn is_empty(folder: &Path, files: &dyn Files) -> io::Result<bool> {
    let generated = ResourceStore::new(folder).analysis_config();
    let mut dirs = vec![folder.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = match files.list(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound && dir == folder => return Ok(true),
            Err(e) => return Err(e),
        };
        for (name, kind) in entries {
            let path = dir.join(name);
            match kind {
                Kind::Dir => dirs.push(path),
                Kind::File if path == ResourcesFolder::new(folder).marker() => {}
                Kind::File if path == generated && files.read(&path)?.as_deref() == Some(ANALYSIS_EXAMPLE) => {}
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

/// Something an attempt made, to be taken back when it ends.
#[derive(Clone, Debug)]
pub struct Made {
    pub path: PathBuf,
    /// The size and modified time a finished file had; none for a folder, and while it is written.
    pub(super) state: Option<(u64, u64)>,
}

/// Makes `folder` an engines-and-games folder: an empty one is made and marked; the content of
/// the default one, when it has some, is this program's anyway. What the configuration made by
/// this program itself in `from` says is made here too, as the settings may name it. The folders
/// and files made, for [`unmake`].
pub fn make(folder: &Path, from: Option<&Path>, files: &dyn Files) -> Result<Vec<Made>, (Vec<Made>, io::Error)> {
    let mut made = Vec::new();
    let result = (|| {
        let config = ResourceStore::new(folder).analysis_config();
        let generated = from
            .map(|from| files.read(&ResourceStore::new(from).analysis_config()))
            .transpose()?
            .flatten()
            .is_some_and(|bytes| bytes == ANALYSIS_EXAMPLE);
        make_dir(folder, files, &mut made)?;
        if generated && files.kind(&config)?.is_none() {
            make_dir(&folder.join(CONFIGS), files, &mut made)?;
            make_file(config, ANALYSIS_EXAMPLE, files, &mut made)?;
        }
        let marker = folder.join(MARKER);
        if files.kind(&marker)?.is_none() {
            make_file(marker, MARKER_TEXT, files, &mut made)?;
        }
        files.sync(folder)
    })();
    match result {
        Ok(()) => Ok(made),
        Err(e) => Err((made, e)),
    }
}

fn make_file(path: PathBuf, bytes: &[u8], files: &dyn Files, made: &mut Vec<Made>) -> io::Result<()> {
    made.push(Made { path: path.clone(), state: None });
    files.replace(&path, bytes)?;
    if let Some(made) = made.last_mut() {
        made.state = state(&path)?;
    }
    Ok(())
}

/// Makes the missing folders on the way to `dir`, adding them to `made`.
pub(super) fn make_dir(dir: &Path, files: &dyn Files, made: &mut Vec<Made>) -> io::Result<()> {
    let mut missing = Vec::new();
    for dir in dir.ancestors() {
        if files.kind(dir)?.is_some() {
            break;
        }
        missing.push(dir.to_path_buf());
    }
    for dir in missing.into_iter().rev() {
        files.create_dir_all(&dir)?;
        made.push(Made { path: dir.clone(), state: None });
        if let Some(parent) = dir.parent() {
            files.sync(parent)?;
        }
    }
    Ok(())
}

/// Takes back what an attempt `made`, and nothing else: a file that was written since stays, and
/// so does a folder something else came into.
pub fn unmake(made: &[Made], files: &dyn Files) -> Ended {
    let mut ended = Ended::default();
    for Made { path, state: then } in made.iter().rev() {
        // Whether it is as it was made, and gone.
        let gone = match files.kind(path) {
            Ok(Some(Kind::Dir)) => match files.list(path) {
                Ok(inside) if !inside.is_empty() => Ok(false),
                Ok(_) => files.remove_dir(path).map(|()| true),
                Err(e) => Err(e),
            },
            Ok(Some(_)) => match state(path) {
                Ok(now) if then.is_some() && now != *then => Ok(false),
                Ok(_) => files.remove_file(path).map(|()| true),
                Err(e) => Err(e),
            },
            Ok(None) => Ok(true),
            Err(e) => Err(e),
        };
        match gone {
            Ok(true) => {}
            // What is named in the folder already is why it stays.
            Ok(false) if ended.kept.iter().chain(&ended.remaining).any(|inside| inside.starts_with(path)) => {}
            Ok(false) => ended.kept.push(path.clone()),
            Err(_) => ended.remaining.push(path.clone()),
        }
    }
    ended
}

/// Removes the marker and the empty folders of `folder`, and `folder` itself when nothing else is
/// in it. Everything else stays.
pub fn clear_empty(folder: &Path, files: &dyn Files) {
    fn clear(dir: &Path, files: &dyn Files) {
        for (name, kind) in files.list(dir).unwrap_or_default() {
            if kind == Kind::Dir {
                clear(&dir.join(name), files);
            }
        }
        // Refused while something is in it.
        let _ = files.remove_dir(dir);
    }
    let _ = files.remove_file(&ResourcesFolder::new(folder).marker());
    clear(folder, files);
}

/// Empties the [`vacant`] folder `folder`, and removes it with `whole`.
pub(super) fn clear_vacant(folder: &Path, whole: bool, files: &dyn Files) -> io::Result<()> {
    let generated = ResourceStore::new(folder).analysis_config();
    if files.read(&generated)?.as_deref() == Some(ANALYSIS_EXAMPLE) {
        files.remove_file(&generated)?;
    }
    for (name, kind) in files.list(folder)? {
        if kind == Kind::Dir {
            clear_vacant(&folder.join(name), true, files)?;
        }
    }
    // Refused while something is in it.
    if whole { files.remove_dir(folder) } else { Ok(()) }
}

/// The size of the files below `folder`; links count for nothing. `None` when `stop` said so.
pub fn size(folder: &Path, stop: &dyn Fn() -> bool) -> io::Result<Option<u64>> {
    let mut total = 0;
    let mut dirs = vec![folder.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if stop() {
            return Ok(None);
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if kind.is_file() {
                total += entry.metadata()?.len();
            }
        }
    }
    Ok(Some(total))
}

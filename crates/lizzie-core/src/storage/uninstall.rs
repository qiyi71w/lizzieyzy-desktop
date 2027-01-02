//! 卸载: deleting what the user ticked in the Windows uninstaller, and nothing else.
//!
//! The uninstaller's page asks [`engines_and_games`] which folder the program uses, shows it, and
//! passes the ticked parts to [`delete`]. This is the only place that says what each part is:
//! - **settings and logs** ([`Choice::settings`]): everything in the program's own system folders
//!   (configuration root, local data root, cache), the stored sign-in information among it, except
//!   what belongs to the other part there: the default 引擎与棋谱文件夹, the names earlier versions
//!   kept engines and games under, any folder with the marker, and the location record;
//! - **engines and games** ([`Choice::games`]): in the folder in use, [`SUBFOLDERS`] with all they
//!   hold, then [`ROOT_FILES`], then the folder when nothing else is in it, then the location
//!   record. The order makes a deletion that stops part way recognizable and repeatable: the marker
//!   and the record go only once the rest is gone.
//!
//! A link (a symbolic link or a directory junction, at any depth) is never followed. One inside a
//! deleted folder goes as itself and what it points to is reported; a folder that is itself a link
//! is left alone. Neither part removes a folder of the other, or an earlier 引擎与棋谱文件夹, when it
//! lies inside what is deleted.
//!
//! While another process of this program runs ([`super::process_lock`]), or nobody can tell,
//! nothing is deleted. Nothing is made either: a lock file this needs for itself is gone again
//! when it returns. A portable program's data is not the uninstaller's.

use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::folder::{ResourcesFolder, FROM_LOCAL_DATA, GAME_FOLDERS, ROOT_FILES, SUBFOLDERS};
use super::location::{self, FolderPlace, FolderProblem, Location};
use super::migration::{Files, Kind};
use super::process_lock::{NotAlone, ProcessLock, Start, IN_USE, SWITCH};
use super::portable::RESOURCES;
use super::{Platform, StorageRoots};

/// The ticked parts. The default is none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub settings: bool,
    /// The engines and games in this folder, the one the user was shown. When the program uses
    /// another one by now, they stay.
    pub games: Option<PathBuf>,
}

/// Something the user is told about: it was not deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another process of this program runs.
    Running,
    /// Whether one runs could not be found out.
    RunningUnknown(String),
    /// The data of a portable program.
    Portable,
    /// The folder is missing, unmarked or unreadable; for [`FolderProblem::Record`] the path is the
    /// location record's.
    Folder(FolderProblem),
    /// It is not the folder the user was shown.
    Moved,
    /// A link: what it points to (`None` when that cannot be read) was not deleted.
    Link(Option<PathBuf>),
    Failed(String),
    /// The folder stays for the files in it that are not the program's.
    OtherFiles,
    /// It lies inside a deleted folder and belongs to the other part, or is an earlier
    /// 引擎与棋谱文件夹.
    Kept,
    /// An earlier place that may still hold engines and games; only listed.
    Earlier,
}

/// The engines and games, for the uninstaller's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnginesAndGames {
    /// The folder in use; `None` when nobody knows where it is.
    pub folder: Option<PathBuf>,
    /// Why they cannot be deleted.
    pub problem: Option<Left>,
    /// Earlier places that may still hold some. They are never deleted.
    pub earlier: Vec<PathBuf>,
}

/// What [`delete`] tells its caller and asks it while it works.
#[derive(Clone, Copy)]
pub struct Progress<'a> {
    /// Another entry is gone.
    pub step: &'a dyn Fn(),
    /// Something could not be deleted: whether to try that again, after waiting for whatever still
    /// holds it (the web view's processes outlive the program for a moment).
    pub again: &'a dyn Fn() -> bool,
}

/// Where the engines and games of `roots` are, and whether they can be deleted. Reads only.
pub fn engines_and_games(roots: &StorageRoots, files: &dyn Files) -> EnginesAndGames {
    let location = location::locate(roots);
    EnginesAndGames {
        folder: (location.place != FolderPlace::Unknown).then(|| location.folder.clone()),
        problem: obstacle(roots, &location, files),
        earlier: earlier(roots, &location),
    }
}

/// Deletes the parts of `choice` in `roots`. What the user is told was not deleted; empty when all
/// that was ticked is gone and there is nothing else to say.
pub fn delete(roots: &StorageRoots, choice: &Choice, files: &dyn Files, progress: Progress) -> Vec<Left> {
    if *choice == Choice::default() {
        return Vec::new();
    }
    if roots.place == FolderPlace::Portable {
        return vec![Left { path: roots.local_data.clone(), why: Why::Portable }];
    }
    let hold = match Hold::take(&roots.local_data) {
        Ok(hold) => hold,
        Err(why) => {
            let mut paths = Vec::new();
            if choice.settings {
                paths.push(roots.config.clone());
                if roots.local_data != roots.config {
                    paths.push(roots.local_data.clone());
                }
            }
            paths.extend(choice.games.clone());
            return paths.into_iter().map(|path| Left { path, why: why.clone() }).collect();
        }
    };
    // No other process can change it from here on.
    let location = location::locate(roots);
    let mut job = Job { roots, location: &location, files, progress, left: Vec::new() };
    if let Some(shown) = &choice.games {
        job.games(shown);
    }
    let emptied = if choice.settings { job.settings() } else { Vec::new() };
    let local = std::fs::canonicalize(&roots.local_data).ok();
    hold.end(emptied.iter().any(|(real, _)| local.as_ref() == Some(real)), &mut job.left);
    for root in emptied {
        job.remove_if_empty(&root.0, &root.1);
    }
    if choice.games.is_some() {
        let earlier = earlier(roots, &location);
        job.left.extend(earlier.into_iter().map(|path| Left { path, why: Why::Earlier }));
    }
    job.left
}

/// Why the engines and games at `location` are not deleted.
fn obstacle(roots: &StorageRoots, location: &Location, files: &dyn Files) -> Option<Left> {
    let at = |path: &Path, why| Some(Left { path: path.to_path_buf(), why });
    let folder = location.folder.as_path();
    match location.place {
        FolderPlace::Portable => return at(folder, Why::Portable),
        FolderPlace::Unknown => {
            let detail = location.unreadable.clone().unwrap_or_default();
            return at(&location::record_file(&roots.local_data), Why::Folder(FolderProblem::Record { detail }));
        }
        FolderPlace::Default | FolderPlace::Chosen => {}
    }
    match files.kind(folder) {
        Ok(Some(Kind::Link)) => return at(folder, Why::Link(target(folder, folder, files))),
        Ok(_) => {}
        Err(e) => return at(folder, Why::Folder(FolderProblem::Unreadable { detail: e.to_string() })),
    }
    // The default one too: without its marker it is not known to be this program's.
    location::marked(folder).err().and_then(|problem| at(folder, Why::Folder(problem)))
}

/// The places other than the folder in use that may still hold engines and games: those the
/// location names, and what earlier versions' names still have in the system folders.
fn earlier(roots: &StorageRoots, location: &Location) -> Vec<PathBuf> {
    let mut found = location.left.clone();
    for root in [&roots.local_data, &roots.config] {
        for name in games_names() {
            let path = root.join(name);
            if path != location.folder && !found.contains(&path) && path.symlink_metadata().is_ok() {
                found.push(path);
            }
        }
    }
    found
}

/// The names directly in a system folder that hold, or once held, engines and games.
fn games_names() -> impl Iterator<Item = &'static str> {
    std::iter::once(RESOURCES).chain(FROM_LOCAL_DATA).chain(GAME_FOLDERS)
}

/// Whether the entry `name` of a system folder belongs to the engines and games: one of
/// [`games_names`], also with an addition (`resources.move-0.1.0`, a copy that was cut off), a name
/// of the folder's own content, or the location record. Without regard to case on every system: an
/// entry kept by mistake does no harm.
fn is_games(name: &str) -> bool {
    let compare = Platform::Windows;
    SUBFOLDERS.into_iter().chain(ROOT_FILES).chain([location::RECORD]).any(|known| compare.same_name(name, known))
        || games_names().any(|known| compare.same_name(name, known) || compare.name_starts_with(name, &format!("{known}.")))
}

/// What the link `link`, `shown` to the user, points to.
fn target(link: &Path, shown: &Path, files: &dyn Files) -> Option<PathBuf> {
    let written = files.link_target(link).ok()?;
    Some(match shown.parent() {
        Some(dir) => dir.join(written),
        None => written,
    })
}

struct Job<'a> {
    roots: &'a StorageRoots,
    location: &'a Location,
    files: &'a dyn Files,
    progress: Progress<'a>,
    left: Vec<Left>,
}

impl Job<'_> {
    fn leave(&mut self, path: &Path, why: Why) {
        self.left.push(Left { path: path.to_path_buf(), why });
    }

    fn unreadable(&mut self, path: &Path, e: &io::Error) {
        self.leave(path, Why::Folder(FolderProblem::Unreadable { detail: e.to_string() }));
    }

    fn games(&mut self, shown: &Path) {
        if let Some(left) = obstacle(self.roots, self.location, self.files) {
            return self.left.push(left);
        }
        let folder = self.location.folder.as_path();
        if folder != shown {
            return self.leave(shown, Why::Moved);
        }
        let real = match std::fs::canonicalize(folder) {
            Ok(real) => real,
            Err(e) => return self.unreadable(folder, &e),
        };
        let others = [&self.roots.config, &self.roots.local_data, &self.roots.update_cache, &self.roots.credentials];
        let keep = real_paths(others.into_iter().chain(&self.location.left));
        let gone = self.remove_all(&real, folder, &keep, &|| {
            let mut entries = Vec::new();
            for name in SUBFOLDERS {
                // A file of that name is not the program's.
                if let Some(kind @ (Kind::Dir | Kind::Link)) = self.files.kind(&real.join(name))? {
                    entries.push((real.join(name), kind));
                }
            }
            Ok(entries)
        });
        self.left.extend(gone.left);
        if !gone.all {
            return;
        }
        let gone = self.remove_all(&real, folder, &keep, &|| {
            let mut entries = Vec::new();
            for name in ROOT_FILES {
                if let Some(kind @ (Kind::File | Kind::Link)) = self.files.kind(&real.join(name))? {
                    entries.push((real.join(name), kind));
                }
            }
            Ok(entries)
        });
        self.left.extend(gone.left);
        if !gone.all {
            return;
        }
        if !self.remove_if_empty(&real, folder) {
            self.leave(folder, Why::OtherFiles);
        }
        if let Err(e) = location::clear(&self.roots.local_data, self.files) {
            self.leave(&location::record_file(&self.roots.local_data), Why::Failed(e.to_string()));
        }
    }

    /// Deletes the settings part. The system folders (as they really are, and as they are named) to
    /// remove once they are empty.
    fn settings(&mut self) -> Vec<(PathBuf, PathBuf)> {
        let default = self.roots.default_resources();
        let folder = (self.location.place != FolderPlace::Unknown).then_some(&self.location.folder);
        let keep = real_paths(self.location.left.iter().chain(folder).chain([&default]));
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut system = vec![self.roots.config.as_path(), &self.roots.local_data];
        system.extend(self.roots.update_cache.parent());
        for (at, &root) in system.iter().enumerate() {
            if system[..at].contains(&root) {
                continue;
            }
            match self.files.kind(root) {
                Ok(Some(Kind::Dir)) => {}
                Ok(Some(Kind::Link)) => {
                    self.leave(root, Why::Link(target(root, root, self.files)));
                    continue;
                }
                // The system's own folder is there, so this one never was; otherwise it cannot be
                // reached (Roaming redirected to a server that is off).
                Ok(None) if root.parent().is_some_and(Path::is_dir) => continue,
                Ok(_) => {
                    self.leave(root, Why::Folder(FolderProblem::Missing));
                    continue;
                }
                Err(e) => {
                    self.unreadable(root, &e);
                    continue;
                }
            }
            let real = match std::fs::canonicalize(root) {
                Ok(real) => real,
                Err(e) => {
                    self.unreadable(root, &e);
                    continue;
                }
            };
            if done.iter().any(|(seen, _)| *seen == real) {
                continue;
            }
            let gone = self.remove_all(&real, root, &keep, &|| {
                let mut entries = Vec::new();
                for (name, kind) in self.files.list(&real)? {
                    let path = real.join(&name);
                    let name = name.to_string_lossy();
                    let marked = kind == Kind::Dir && self.files.kind(&ResourcesFolder::new(&path).marker())?.is_some();
                    // The locks are held; they go last.
                    if !marked && !is_games(&name) && name != IN_USE && name != SWITCH {
                        entries.push((path, kind));
                    }
                }
                Ok(entries)
            });
            // What is kept in them belongs to the part that was not ticked, or is listed with it.
            self.left.extend(gone.left.into_iter().filter(|left| left.why != Why::Kept));
            done.push((real, root.to_path_buf()));
        }
        done
    }

    /// Removes the `entries` below the folder `real`, named `shown` to the user, except the folders
    /// `keep`; again for what failed, while the caller waits for it.
    fn remove_all(
        &self,
        real: &Path,
        shown: &Path,
        keep: &[PathBuf],
        entries: &dyn Fn() -> io::Result<Vec<(PathBuf, Kind)>>,
    ) -> Gone {
        let mut removal = Removal { files: self.files, step: self.progress.step, real, shown, keep, left: Vec::new() };
        loop {
            removal.left.retain(|left| matches!(left.why, Why::Link(_)));
            let mut all = true;
            match entries() {
                Ok(entries) => {
                    for (path, kind) in entries {
                        all &= removal.remove(&path, kind);
                    }
                }
                Err(e) => {
                    all = false;
                    removal.leave(real, Why::Failed(e.to_string()));
                }
            }
            let failed = removal.left.iter().any(|left| matches!(left.why, Why::Failed(_)));
            if !failed || !(self.progress.again)() {
                return Gone { all, left: removal.left };
            }
        }
    }

    /// Removes the folder `real` when nothing is in it; whether nothing was.
    fn remove_if_empty(&mut self, real: &Path, shown: &Path) -> bool {
        let removed = match self.files.list(real) {
            Ok(entries) if !entries.is_empty() => return false,
            Ok(_) => self.files.remove_dir(real),
            Err(e) => Err(e),
        };
        match removed {
            Err(e) if e.kind() != ErrorKind::NotFound => self.leave(shown, Why::Failed(e.to_string())),
            _ => {}
        }
        true
    }
}

/// Where `paths` really are. One that is not there is inside nothing.
fn real_paths<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    paths
        .filter_map(|path| match std::fs::canonicalize(path) {
            Ok(real) => Some(real),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(_) => Some(path.clone()),
        })
        .collect()
}

struct Gone {
    /// Every entry is gone.
    all: bool,
    left: Vec<Left>,
}

/// Removes entries below one folder.
struct Removal<'a> {
    files: &'a dyn Files,
    step: &'a dyn Fn(),
    /// The folder with every link on the way to it followed: below it paths compare by name.
    real: &'a Path,
    /// The same folder as the user knows it.
    shown: &'a Path,
    keep: &'a [PathBuf],
    left: Vec<Left>,
}

impl Removal<'_> {
    fn leave(&mut self, path: &Path, why: Why) {
        let path = self.shown(path);
        self.left.push(Left { path, why });
    }

    /// `path`, below the folder, as the user knows it.
    fn shown(&self, path: &Path) -> PathBuf {
        path.strip_prefix(self.real).map_or_else(|_| path.to_path_buf(), |below| self.shown.join(below))
    }

    /// Removes `path`, a folder with all it holds but the folders to keep; whether it is gone. A
    /// failure does not keep the rest from going.
    fn remove(&mut self, path: &Path, kind: Kind) -> bool {
        let removed = match kind {
            Kind::File => self.files.remove_file(path),
            Kind::Link => {
                // What it points to inside the folder goes with the folder.
                let to = target(path, &self.shown(path), self.files);
                let inside = match std::fs::canonicalize(path) {
                    Ok(to) => to.starts_with(self.real),
                    // Nothing is there, or it has gone already.
                    Err(_) => to.as_ref().is_some_and(|to| {
                        to.starts_with(self.shown) && !to.components().any(|part| part == Component::ParentDir)
                    }),
                };
                // A link to a folder is removed as a folder on Windows, and only the link.
                let removed = self.files.remove_file(path).or_else(|e| self.files.remove_dir(path).map_err(|_| e));
                if removed.is_ok() && !inside {
                    self.leave(path, Why::Link(to));
                }
                removed
            }
            Kind::Dir if self.keep.iter().any(|keep| keep == path) => {
                self.leave(path, Why::Kept);
                return false;
            }
            Kind::Dir => match self.files.list(path) {
                Ok(entries) => {
                    let mut empty = true;
                    for (name, kind) in entries {
                        empty &= self.remove(&path.join(name), kind);
                    }
                    if !empty {
                        return false;
                    }
                    self.files.remove_dir(path)
                }
                Err(e) => Err(e),
            },
        };
        match removed {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                self.leave(path, Why::Failed(e.to_string()));
                false
            }
            _ => {
                (self.step)();
                true
            }
        }
    }
}

/// The data for this process alone.
struct Hold {
    /// `None` without a local data root: every running process has made one.
    lock: Option<ProcessLock>,
    files: [PathBuf; 2],
    /// Those this made itself.
    made: Vec<PathBuf>,
}

impl Hold {
    fn take(local_data: &Path) -> Result<Hold, Why> {
        let files = [IN_USE, SWITCH].map(|name| local_data.join(name));
        match local_data.try_exists() {
            Ok(true) => {}
            Ok(false) => return Ok(Hold { lock: None, files, made: Vec::new() }),
            Err(e) => return Err(Why::RunningUnknown(e.to_string())),
        }
        let made: Vec<PathBuf> = files.iter().filter(|file| file.symlink_metadata().is_err()).cloned().collect();
        let alone = match ProcessLock::start(local_data) {
            Start::Switching => Err(Why::Running),
            Start::Go(mut lock) => match lock.alone() {
                Ok(()) => Ok(lock),
                Err(NotAlone::OtherProcess) => Err(Why::Running),
                Err(NotAlone::Unsupported(e)) => Err(Why::RunningUnknown(e)),
            },
        };
        match alone {
            Ok(lock) => Ok(Hold { lock: Some(lock), files, made }),
            Err(why) => {
                for file in made {
                    let _ = std::fs::remove_file(file);
                }
                Err(why)
            }
        }
    }

    /// Lets go, removing the lock files with the rest of their folder (`all`), otherwise those made
    /// here. They go while they are held: a process that opened one before finds it taken, and one
    /// that comes later starts with its own.
    fn end(self, all: bool, left: &mut Vec<Left>) {
        if self.lock.is_none() {
            return;
        }
        for file in if all { &self.files[..] } else { &self.made } {
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    left.push(Left { path: file.clone(), why: Why::Failed(e.to_string()) });
                }
                _ => {}
            }
        }
    }
}

//! 卸载: deleting what the user ticked in the Windows uninstaller, and nothing else.
//!
//! The uninstaller's page asks [`engines_and_games`] which folder the program uses, shows it, and
//! passes the ticked parts to [`delete`]. This is the only place that says what each part is:
//! - **settings and logs** ([`Choice::settings`]): everything in the program's own system folders
//!   (configuration root, local data root, cache), the stored sign-in information among it, except
//!   what belongs to the other part there: the default 引擎与棋谱文件夹, the names earlier versions
//!   kept engines and games under, any folder with the marker, the location record and the list of
//!   an unfinished move;
//! - **engines and games** ([`Choice::games`]): the list of an unfinished move, then in the folder
//!   in use [`SUBFOLDERS`] with all they hold, then [`ROOT_FILES`], then the folder when nothing else
//!   is in it, then the location record. The order makes a deletion that stops part way recognizable
//!   and repeatable: the marker and the record go only once the rest is gone.
//!
//! While a move of the folder is not finished ([`super::moving`]), the folder in use is the one the
//! location record finds, and the move's other place is one of the earlier ones: listed, never
//! deleted. Without the settings nothing is lost that the next start needs to go on with the move.
//! Without the engines and games the move is over: its list goes first, so that no later start
//! removes anything in the other place either, wherever the deletion stops. While the list cannot be
//! removed, the folder in use stays whole.
//!
//! A link (a symbolic link or a directory junction, at any depth) is never followed. One inside a
//! deleted folder goes as itself and what it points to is reported; a folder that is itself a link
//! is left alone. Neither part removes a folder of the other, or an earlier 引擎与棋谱文件夹, when it
//! lies inside what is deleted; which folder is which, the file system says, not its spelling.
//!
//! While another process of this program runs ([`super::process_lock`]), or nobody can tell,
//! nothing is deleted. Nothing is made either: a lock file this needs for itself is gone again
//! when it returns. A portable program's data is not the uninstaller's.
//!
//! The user deletes by hand what this could not, so what it names holds nothing that was not
//! ticked. Where that cannot be seen (a folder that cannot be read), [`not_ticked_in`] says what has
//! to stay.

use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::folder::{ResourcesFolder, FROM_LOCAL_DATA, GAME_FOLDERS, ROOT_FILES, SUBFOLDERS};
use super::location::{self, FolderPlace, FolderProblem, Location};
use super::migration::{Files, Kind};
use super::moving;
use super::process_lock::{NotAlone, ProcessLock, Start, IN_USE, SWITCH};
use super::portable::RESOURCES;
use super::{Platform, StorageRoots};

/// The files in the local data root that belong to the engines and games.
const FOLDER_FILES: [&str; 2] = [moving::LIST, location::RECORD];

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
        Err(why) => return by_hand(roots, choice, &why, files),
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

/// What the user has to delete by hand to get what `choice` would have deleted, which `why` kept
/// from starting: whole folders where nothing else is in them, otherwise the ticked entries.
fn by_hand(roots: &StorageRoots, choice: &Choice, why: &Why, files: &dyn Files) -> Vec<Left> {
    let location = location::locate(roots);
    // The folder of the engines and games, when all in it goes.
    let mut whole = None;
    let games = choice.games.as_ref().map(|shown| {
        let real = games_folder(roots, &location, shown, files)?;
        let mut paths = program_entries(files, &real, &SUBFOLDERS, Kind::Dir)
            .and_then(|mut entries| {
                entries.extend(program_entries(files, &real, &ROOT_FILES, Kind::File)?);
                ticked_paths(files, &real, shown, entries, &kept_by_games(roots, &location, files))
            })
            .map_err(|e| unreadable(shown, &e))?;
        whole = (paths == [shown.as_path()]).then_some(real);
        // With the settings it comes with the folder it is in.
        if !choice.settings {
            let about = FOLDER_FILES.map(|name| roots.local_data.join(name));
            paths.extend(about.into_iter().filter(|file| matches!(files.kind(file), Ok(Some(_)))));
        }
        Ok(paths)
    });
    let mut parts: Vec<Result<Vec<PathBuf>, Left>> = Vec::new();
    if choice.settings {
        let mut keep = kept_by_settings(roots, &location, files);
        keep.retain(|kept| !whole.as_ref().is_some_and(|folder| same(files, &kept.real, folder)));
        for root in system_folders(roots, files) {
            let (real, root) = match root {
                Ok(folder) => folder,
                Err(left) => {
                    parts.push(Err(left));
                    continue;
                }
            };
            let paths = settings_entries(files, &real).and_then(|mut entries| {
                // The other part's, when it is ticked too.
                for (name, kind) in files.list(&real)? {
                    let path = real.join(&name);
                    let folder = || kind == Kind::Dir && whole.as_ref().is_some_and(|folder| same(files, &path, folder));
                    if (matches!(games, Some(Ok(_))) && FOLDER_FILES.iter().any(|file| name == *file)) || folder() {
                        entries.push((path, kind));
                    }
                }
                let mut paths = ticked_paths(files, &real, root, entries, &keep)?;
                // The folder of the engines and games comes with its own part.
                paths.retain(|path| choice.games.as_ref() != Some(path));
                Ok(paths)
            });
            parts.push(paths.map_err(|e| unreadable(root, &e)));
        }
    }
    parts.extend(games);
    let mut left = Vec::new();
    for part in parts {
        match part {
            Ok(paths) => left.extend(paths.into_iter().map(|path| Left { path, why: why.clone() })),
            Err(stays) => left.push(stays),
        }
    }
    left
}

/// `entries` of the folder `real`, as the user knows them (the folder as `shown`): the folder itself
/// when nothing else is in it, and never a folder of `keep` or one around it.
fn ticked_paths(files: &dyn Files, real: &Path, shown: &Path, entries: Vec<(PathBuf, Kind)>, keep: &[Kept]) -> io::Result<Vec<PathBuf>> {
    let inside = |dir: &Path| keep.iter().any(|kept| within(files, &kept.real, dir));
    if files.list(real)?.len() == entries.len() && !inside(real) {
        return Ok(vec![shown.to_path_buf()]);
    }
    let mut paths = Vec::new();
    for (path, kind) in entries {
        let shown = shown.join(path.strip_prefix(real).unwrap_or(&path));
        if kind != Kind::Dir || !inside(&path) {
            paths.push(shown);
        } else if !keep.iter().any(|kept| same(files, &kept.real, &path)) {
            let below = files.list(&path)?.into_iter().map(|(name, kind)| (path.join(name), kind)).collect();
            paths.extend(ticked_paths(files, &path, &shown, below, keep)?);
        }
    }
    Ok(paths)
}

/// What is, or may be, in the folders of `left` and has to stay when the user deletes those by hand:
/// what `choice` did not tick, and earlier places.
pub fn not_ticked_in(roots: &StorageRoots, choice: &Choice, left: &[Left], files: &dyn Files) -> Vec<PathBuf> {
    let location = location::locate(roots);
    let mut keep = location.left.clone();
    keep.extend(left.iter().filter(|left| matches!(left.why, Why::Kept | Why::Earlier)).map(|left| left.path.clone()));
    if choice.games.is_none() && location.place != FolderPlace::Unknown {
        keep.push(location.folder.clone());
    }
    if !choice.settings {
        keep.extend([roots.config.clone(), roots.local_data.clone()]);
    }
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut found: Vec<PathBuf> = Vec::new();
    for Left { path, why } in left {
        // The reasons that have the user delete the folder; what is named for a running program is
        // all ticked.
        if !matches!(why, Why::Failed(_) | Why::Folder(FolderProblem::Missing | FolderProblem::NotMarked | FolderProblem::Unreadable { .. })) {
            continue;
        }
        let mut inside: Vec<PathBuf> = Vec::new();
        if [&roots.config, &roots.local_data].contains(&path) {
            inside = match files.list(path) {
                Ok(entries) => {
                    let games = |(name, kind): &(_, Kind)| is_games_entry(files, &path.join(name), *kind).unwrap_or(true);
                    entries.into_iter().filter(games).map(|(name, _)| path.join(name)).collect()
                }
                // Whatever may be there.
                Err(_) => system_folder_names().map(|name| path.join(name)).collect(),
            };
            if choice.games.is_some() {
                let about = FOLDER_FILES.map(|name| roots.local_data.join(name));
                inside.retain(|path| !about.contains(path) && !same(files, path, &location.folder));
            }
        }
        let folder = real(path);
        inside.extend(keep.iter().filter(|kept| *kept != path && (kept.starts_with(path) || real(kept).starts_with(&folder))).cloned());
        for path in inside {
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// The names in a system folder that are not the settings': what holds, or once held, engines and
/// games, the list of an unfinished move and the location record.
pub fn system_folder_names() -> impl Iterator<Item = &'static str> {
    games_names().chain(FOLDER_FILES)
}

/// The folder of the engines and games at `location` as it really is, when they can be deleted and
/// it is the one `shown`.
fn games_folder(roots: &StorageRoots, location: &Location, shown: &Path, files: &dyn Files) -> Result<PathBuf, Left> {
    if let Some(left) = obstacle(roots, location, files) {
        return Err(left);
    }
    if location.folder != shown {
        return Err(Left { path: shown.to_path_buf(), why: Why::Moved });
    }
    std::fs::canonicalize(shown).map_err(|e| unreadable(shown, &e))
}

/// The entries of the engines-and-games folder `folder` that have one of `names` and are a `kind`,
/// or a link: anything else of that name is not the program's.
fn program_entries(files: &dyn Files, folder: &Path, names: &[&str], kind: Kind) -> io::Result<Vec<(PathBuf, Kind)>> {
    let mut entries = Vec::new();
    for name in names {
        let path = folder.join(name);
        if let Some(found) = files.kind(&path)?.filter(|found| *found == kind || *found == Kind::Link) {
            entries.push((path, found));
        }
    }
    Ok(entries)
}

/// The system folders that are there, as they really are and as they are named, and why another one
/// cannot be reached or is left alone.
fn system_folders<'a>(roots: &'a StorageRoots, files: &dyn Files) -> Vec<Result<(PathBuf, &'a Path), Left>> {
    let mut found: Vec<Result<(PathBuf, &Path), Left>> = Vec::new();
    let mut system = vec![roots.config.as_path(), &roots.local_data];
    system.extend(roots.update_cache.parent());
    for (at, &root) in system.iter().enumerate() {
        if system[..at].contains(&root) {
            continue;
        }
        let left = |why| Err(Left { path: root.to_path_buf(), why });
        let folder = match files.kind(root) {
            Ok(Some(Kind::Dir)) => std::fs::canonicalize(root).map(|real| (real, root)).map_err(|e| unreadable(root, &e)),
            Ok(Some(Kind::Link)) => left(Why::Link(target(root, root, files))),
            // The system's own folder is there, so this one never was; otherwise it cannot be
            // reached (Roaming redirected to a server that is off).
            Ok(None) if root.parent().is_some_and(Path::is_dir) => continue,
            Ok(_) => left(Why::Folder(FolderProblem::Missing)),
            Err(e) => Err(unreadable(root, &e)),
        };
        let seen = |real: &PathBuf| found.iter().flatten().any(|(seen, _)| seen == real);
        if !folder.as_ref().is_ok_and(|(real, _)| seen(real)) {
            found.push(folder);
        }
    }
    found
}

/// The entries of the system folder `folder` that are settings and logs, the lock files among them.
fn settings_entries(files: &dyn Files, folder: &Path) -> io::Result<Vec<(PathBuf, Kind)>> {
    let mut entries = Vec::new();
    for (name, kind) in files.list(folder)? {
        let path = folder.join(name);
        if !is_games_entry(files, &path, kind)? {
            entries.push((path, kind));
        }
    }
    Ok(entries)
}

/// Whether the entry `path` of a system folder belongs to the engines and games: by its name
/// ([`is_games`]), or as a folder with the marker.
fn is_games_entry(files: &dyn Files, path: &Path, kind: Kind) -> io::Result<bool> {
    Ok(path.file_name().is_some_and(|name| is_games(&name.to_string_lossy()))
        || kind == Kind::Dir && files.kind(&ResourcesFolder::new(path).marker())?.is_some())
}

fn unreadable(path: &Path, e: &io::Error) -> Left {
    Left { path: path.to_path_buf(), why: Why::Folder(FolderProblem::Unreadable { detail: e.to_string() }) }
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
/// of the folder's own content, or one of [`FOLDER_FILES`]. Without regard to case on every system:
/// an entry kept by mistake does no harm.
fn is_games(name: &str) -> bool {
    let compare = Platform::Windows;
    SUBFOLDERS.into_iter().chain(ROOT_FILES).chain(FOLDER_FILES).any(|known| compare.same_name(name, known))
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

    fn games(&mut self, folder: &Path) {
        let real = match games_folder(self.roots, self.location, folder, self.files) {
            Ok(real) => real,
            Err(left) => return self.left.push(left),
        };
        let local = &self.roots.local_data;
        let gone = self.remove_all(local, local, &[], &|| program_entries(self.files, local, &[moving::LIST], Kind::File));
        let why = gone.left.first().filter(|_| !gone.all).map(|left| left.why.clone());
        self.left.extend(gone.left);
        if let Some(why) = why {
            return self.leave(folder, why);
        }
        let keep = kept_by_games(self.roots, self.location, self.files);
        let gone = self.remove_all(&real, folder, &keep, &|| program_entries(self.files, &real, &SUBFOLDERS, Kind::Dir));
        self.left.extend(gone.left);
        if !gone.all {
            return;
        }
        let gone = self.remove_all(&real, folder, &keep, &|| program_entries(self.files, &real, &ROOT_FILES, Kind::File));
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
        let keep = kept_by_settings(self.roots, self.location, self.files);
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        for folder in system_folders(self.roots, self.files) {
            let (real, root) = match folder {
                Ok(folder) => folder,
                Err(left) => {
                    self.left.push(left);
                    continue;
                }
            };
            let gone = self.remove_all(&real, root, &keep, &|| {
                let mut entries = settings_entries(self.files, &real)?;
                // The locks are held; they go last.
                entries.retain(|(path, _)| !path.ends_with(IN_USE) && !path.ends_with(SWITCH));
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
        keep: &[Kept],
        entries: &dyn Fn() -> io::Result<Vec<(PathBuf, Kind)>>,
    ) -> Gone {
        // One elsewhere is not met here.
        let keep = keep.iter().filter(|kept| within(self.files, &kept.real, real)).collect();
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

/// A folder that stays when it lies inside what is deleted.
struct Kept {
    /// As the program names it.
    named: PathBuf,
    /// With the links on the way to it followed.
    real: PathBuf,
}

/// The folders that stay when the engines and games go.
fn kept_by_games(roots: &StorageRoots, location: &Location, files: &dyn Files) -> Vec<Kept> {
    let others = [&roots.config, &roots.local_data, &roots.update_cache, &roots.credentials];
    kept(others.into_iter().chain(&location.left), files)
}

/// The folders that stay when the settings and logs go.
fn kept_by_settings(roots: &StorageRoots, location: &Location, files: &dyn Files) -> Vec<Kept> {
    let folder = (location.place != FolderPlace::Unknown).then_some(&location.folder);
    kept(location.left.iter().chain(folder).chain([&roots.default_resources()]), files)
}

/// Those of `paths` that are there, or may be.
fn kept<'a>(paths: impl Iterator<Item = &'a PathBuf>, files: &dyn Files) -> Vec<Kept> {
    paths
        .filter_map(|path| {
            let real = match std::fs::canonicalize(path) {
                Ok(real) => real,
                Err(_) if matches!(files.kind(path), Ok(None)) => return None,
                Err(_) => path.clone(),
            };
            Some(Kept { named: path.clone(), real })
        })
        .collect()
}

/// Whether `a` and `b` are one folder. One that cannot be opened to find out is only known by its
/// path; it cannot be listed either, so nothing in it is deleted.
fn same(files: &dyn Files, a: &Path, b: &Path) -> bool {
    a == b || files.same_folder(a, b).unwrap_or(false)
}

/// Whether `path` is the folder `dir` or in it.
fn within(files: &dyn Files, path: &Path, dir: &Path) -> bool {
    path.starts_with(dir) || path.ancestors().any(|at| same(files, at, dir))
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
    /// The folders to keep that are in it.
    keep: Vec<&'a Kept>,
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
        if kind == Kind::Dir {
            if let Some(kept) = self.keep.iter().find(|kept| same(self.files, &kept.real, path)) {
                self.left.push(Left { path: kept.named.clone(), why: Why::Kept });
                return false;
            }
        }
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

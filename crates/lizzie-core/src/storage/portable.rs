//! 便携版: the portable zip keeps its data in the program folder.
//!
//! The portable zip carries the marker file [`MARKER`] next to the program; with it, the
//! configuration root, the local data root, the resources directory, the update cache and the
//! WebView data are in the program folder's [`USER_DATA`] folder ([`StorageRoots::portable`]), so
//! the whole folder can move to another drive or computer. The credential storage and the trusted
//! SSH host keys are not in it: they stay in the installed program's configuration folder, where
//! Windows DPAPI entries can still be read (they open only on the computer and for the user that
//! wrote them). Only the marker decides this: the installation form (installer or portable zip)
//! is recognized as before.
//!
//! At the portable program's first start, when its `user-data/` folder does not exist yet and the
//! program installed on this computer has settings, the user is asked once whether to copy that
//! data into the folder ([`ExistingData`]). Before the question's window opens, the question's
//! work folder [`WORK`] is made in `user-data/`: the window's web view keeps its data in
//! `user-data/` too, so the work folder, not the folder's absence, is what says that the question
//! is still open. A `user-data/` folder without it holds the portable program's own data and is
//! never asked about.
//!
//! The installed program's engines and games come from where its location record says they are
//! ([`super::location`]) and go to the portable program's own place; the record and the process
//! locks are that program's alone. While that folder cannot be read, or a move of it is not finished
//! ([`super::moving`]), the copy does not begin. Both programs may run while the question is open,
//! so the copy goes by what the record says when it begins, not by what it said when the user was
//! asked, and a copy during which the folder began to move or went elsewhere is no copy of it.
//!
//! Copying only reads the installed program's folders. A link in them (a symbolic link or a
//! directory junction, at any depth) is never followed or made again; the copy names it, with what
//! the installed program's 0.1.0 data migration left in Roaming and the copy does not bring, and
//! on Windows a migration that is not finished stops the copy before it begins. The copy is put
//! together in the work folder and moved into place only once complete; the names being moved are
//! written down first, so whatever stops the move (a failed rename, a crash, a power cut) the next
//! start or choice removes them again before anything else happens. The answer is recorded in
//! [`ANSWER`], and only then is the work folder removed; after either answer the question never
//! comes again.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::location::{self, FolderPlace, Location};
use super::migration::{self, Recorded};
use super::{arrangement, moving, process_lock, Platform, StorageRoots};
use crate::settings::resource_paths::PathForm;
use crate::settings::{self, Config, Persisted, Storage};

/// The marker file next to the program: its presence makes the program portable. Java's portable
/// package uses `.lizzie-portable`, which the Java settings import looks for, so this one differs.
pub const MARKER: &str = ".lizzieyzy-next-portable";

/// The folder next to the program that holds all of the portable program's data.
pub const USER_DATA: &str = "user-data";

/// The answer to the first start's question, in the `user-data/` folder.
pub const ANSWER: &str = "first-start.json";

/// The question's work folder inside `user-data/`: there while the question is open, with the copy
/// being put together in it.
pub const WORK: &str = ".copying-existing-data";

/// The copy being put together, in [`WORK`].
const STAGED: &str = "copy";

/// The names being moved from [`STAGED`] into `user-data/`, in [`WORK`] while they move.
const PLACING: &str = "placing.json";

/// The 引擎与棋谱文件夹's name in the portable program's `user-data/`.
pub(super) const RESOURCES: &str = "resources";

/// WebView2's own folder in its data directory. The portable program's web view already has its
/// own when the question is asked (it shows the question), and the web pages' data (sign-ins,
/// caches) belongs to the web view of the installed program.
const WEBVIEW2: &str = "EBWebView";

/// Whether `program_folder` holds the portable marker.
pub fn is_marked(program_folder: &Path) -> bool {
    program_folder.join(MARKER).is_file()
}

/// How a copy ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyOutcome {
    /// The data is in the `user-data/` folder, except what is named here, which stays where it is
    /// in the installed program's folders; sorted by path.
    Copied(Vec<NotCopied>),
    /// The copy was stopped: nothing of it is left, and the question stays open.
    Cancelled,
}

/// An entry of the installed program's folders that the copy does not bring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCopied {
    /// Its full path.
    pub path: PathBuf,
    /// The installed folder it is in, and its path relative to that folder (for the log, which
    /// names no full paths).
    pub folder: Folder,
    pub entry: PathBuf,
    pub why: Why,
}

/// One of the installed program's folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// The configuration root (on Windows the Roaming folder, which also holds what the 0.1.0
    /// data migration left there).
    Config,
    /// The local data root.
    LocalData,
    /// The 引擎与棋谱文件夹 somewhere else.
    Resources,
}

/// Why an entry is not copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A link (a symbolic link, or a directory junction on Windows), at any depth: what it points
    /// at is never read, and the link is not made again.
    Link,
    /// The 0.1.0 data migration left it in the Roaming folder ([`migration::Kept`]), and the copy
    /// takes that name from the local data root.
    KeptByMove,
}

/// Why a copy did not finish, and whether part of it is still in `user-data/`.
#[derive(Debug)]
pub struct CopyFailure {
    pub error: io::Error,
    /// Part of the copy could not be removed; the next start or choice removes it.
    pub left: bool,
    /// The installed program's 0.1.0 data migration began and is not finished: nothing is copied
    /// until the installed program has started once and finished it.
    pub move_unfinished: bool,
    /// The installed program's 引擎与棋谱文件夹 cannot be read: nothing is copied.
    pub folder_unavailable: bool,
    /// A move of that folder began and is not finished: nothing is copied until the installed
    /// program has finished it, or started once after an interruption.
    pub folder_moving: bool,
}

impl fmt::Display for CopyFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

/// A copy that did not begin.
fn refused(error: io::Error, move_unfinished: bool) -> CopyFailure {
    CopyFailure { error, left: false, move_unfinished, folder_unavailable: false, folder_moving: false }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Answer {
    copied: bool,
}

/// The installed program's data a portable program can copy at its first start.
#[derive(Clone, Debug)]
pub struct ExistingData {
    /// The portable program's `user-data/` folder.
    target: PathBuf,
    /// The entries to copy and the name each gets directly in `target`; the settings files last.
    entries: Vec<(PathBuf, OsString)>,
    /// The resources directory the copied settings' paths point into.
    resources: PathBuf,
    bytes: u64,
    /// The first folder or entry of the installed program that could not be read: the copy
    /// would miss it, so it does not start.
    unreadable: Option<String>,
    /// The installed program's 0.1.0 data migration is not finished: the copy does not start.
    move_unfinished: bool,
    /// Why its 引擎与棋谱文件夹 cannot be read: the copy does not start.
    folder_unavailable: Option<String>,
    /// Where it is, and whether a move of it is not finished: the copy does not start then, and
    /// does not count once this changes.
    location: Location,
    /// What the 0.1.0 data migration left in the Roaming folder that the copy does not bring.
    kept: Vec<NotCopied>,
    /// What was asked: the portable program's roots, the installed program's, and how names compare.
    asked: (StorageRoots, StorageRoots, Platform),
}

impl ExistingData {
    /// What the program installed on this computer (`installed`; where its 引擎与棋谱文件夹 is,
    /// its own location record says) has to copy into the portable
    /// program's roots `roots` at its first start; `None` when there is no question to ask: the
    /// roots are the installed ones, the portable program's `user-data/` folder exists without the
    /// question's work folder ([`WORK`]) or has an answer, or the installed program has no
    /// settings. When the question is asked, the work folder is made first, and what an earlier,
    /// stopped copy left is removed.
    ///
    /// The entries are those of the installed configuration root and local data root (the local
    /// data root's for local data, the configuration root's for configuration, either when only one
    /// has an entry, as with version 0.1.0's folder), without the credential storage and the
    /// trusted SSH host keys (the portable program shares them), the update cache, the 0.1.0
    /// move's journal and WebView2's data. Names compare as `platform` compares them
    /// ([`Platform::same_name`]). A root that does not exist has nothing to copy; one that exists
    /// but cannot be read, or an entry in it that cannot be, makes the copy fail
    /// ([`ExistingData::copy`]), and so does an installed settings file that cannot even be looked
    /// up for another reason than its absence.
    ///
    /// On Windows (an installation with a 0.1.0 folder, [`StorageRoots::previous`]) the journal of
    /// the 0.1.0 data migration is read, never acted on ([`migration::recorded`]): a migration that
    /// began and is not finished makes the copy fail ([`CopyFailure::move_unfinished`]); the
    /// entries a finished one left in the Roaming folder that the copy does not take from there are
    /// named in its outcome ([`Why::KeptByMove`]).
    pub fn find(
        roots: &StorageRoots,
        installed: &StorageRoots,
        platform: Platform,
    ) -> io::Result<Option<ExistingData>> {
        if roots.config == installed.config {
            return Ok(None);
        }
        let asked = (roots.clone(), installed.clone(), platform);
        let location = location::locate(installed);
        let installed = &installed.clone().with_location(&location);
        let target = roots.config.clone();
        let work = target.join(WORK);
        if target.join(ANSWER).exists() {
            // A copy or a decline recorded its answer and stopped before removing the work folder.
            remove_tree(&work)?;
            return Ok(None);
        }
        let open = fs::symlink_metadata(&work).is_ok_and(|meta| meta.is_dir());
        if !open && fs::symlink_metadata(&target).is_ok() {
            return Ok(None);
        }
        if open {
            recover(&target)?;
        }
        if roots.storage().config_file.exists() {
            remove_tree(&work)?;
            return Ok(None);
        }
        let mut unreadable = None;
        let mut problem = |path: &Path, e: io::Error| {
            unreadable.get_or_insert_with(|| format!("{}: {e}", path.display()));
        };
        let settings = installed.storage().config_file;
        match fs::metadata(&settings) {
            Ok(meta) if meta.is_file() => {}
            Err(e) if e.kind() != io::ErrorKind::NotFound => problem(&settings, e),
            _ => {
                remove_tree(&work)?;
                return Ok(None);
            }
        }
        let mut skipped = vec![
            installed.credentials.clone(),
            installed.known_hosts.clone(),
            installed.update_cache.clone(),
            installed.local_data.join(migration::JOURNAL),
            installed.local_data.join(process_lock::IN_USE),
            installed.local_data.join(process_lock::SWITCH),
            installed.local_data.join(moving::LIST),
        ];
        // The folder is somewhere else: one of its name here is an earlier one.
        let elsewhere = installed.place != FolderPlace::Default;
        skipped.extend(installed.webview_data.as_ref().map(|dir| dir.join(WEBVIEW2)));
        // Each name once: from the root it belongs to when that root has it. Names in the two roots
        // compare as `platform` compares them; within one root two names are two entries. Folders
        // compare as what they are on disk: the two roots may be one folder under two names, which
        // is read once and whose skipped entries are skipped under either name.
        let mut chosen: Vec<(OsString, PathBuf, bool, usize)> = Vec::new();
        let mut roots_seen: Vec<&Path> = Vec::new();
        for (index, root) in [&installed.config, &installed.local_data].into_iter().enumerate() {
            let mut seen = false;
            for earlier in &roots_seen {
                match super::same_folder(earlier, root) {
                    Ok(same) => seen |= same || *earlier == root.as_path(),
                    Err(e) => problem(root, e),
                }
            }
            if seen {
                continue;
            }
            roots_seen.push(root);
            let mut skipped_here = Vec::new();
            for skip in &skipped {
                let (Some(folder), Some(name)) = (skip.parent(), skip.file_name()) else { continue };
                match super::same_folder(folder, root) {
                    Ok(same) if same || folder == root.as_path() => skipped_here.push(name.to_string_lossy()),
                    Ok(_) => {}
                    Err(e) => problem(folder, e),
                }
            }
            let entries = match fs::read_dir(root) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => {
                    problem(root, e);
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        problem(root, e);
                        continue;
                    }
                };
                let path = entry.path();
                let name = entry.file_name();
                let text = name.to_string_lossy();
                let record = platform.name_starts_with(&text, location::RECORD);
                let earlier = elsewhere && platform.same_name(&text, RESOURCES);
                if record || earlier || skipped_here.iter().any(|skip| platform.same_name(skip, &text)) {
                    continue;
                }
                let config = Storage::in_config_root(&text, platform);
                let owner = if config { &installed.config } else { &installed.local_data };
                let belongs = root == owner;
                let same = |known: &OsString, at: usize| {
                    if at == index { *known == name } else { platform.same_name(&known.to_string_lossy(), &text) }
                };
                match chosen.iter_mut().find(|(known, _, _, at)| same(known, *at)) {
                    Some((_, _, true, _)) => {}
                    Some(_) if !belongs => {}
                    Some(found) => *found = (name, path, belongs, index),
                    None => chosen.push((name, path, belongs, index)),
                }
            }
        }
        chosen.sort_by(|a, b| a.0.cmp(&b.0));
        let resources = chosen
            .iter()
            .find(|(name, ..)| platform.same_name(&name.to_string_lossy(), RESOURCES))
            .map(|(_, path, ..)| path.clone())
            .unwrap_or_else(|| installed.resources.clone());
        // The settings go into place last.
        let last = |path: &PathBuf| match path.file_name().and_then(|n| n.to_str()) {
            Some("config.json") => 2,
            Some("persist.json") => 1,
            _ => 0,
        };
        let mut entries: Vec<(PathBuf, OsString)> = chosen.into_iter().map(|(name, path, ..)| (path, name)).collect();
        entries.sort_by_key(|(path, _)| last(path));
        let folder_unavailable = location::problem(installed.place, &installed.resources).map(|_| {
            let at = match installed.place {
                FolderPlace::Unknown => location::record_file(&installed.local_data),
                _ => installed.resources.clone(),
            };
            at.display().to_string()
        });
        if elsewhere && folder_unavailable.is_none() {
            // The user may have chosen a link to it; only links in it are passed over.
            let folder = &installed.resources;
            let linked = fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_symlink());
            let real = linked.then(|| fs::canonicalize(folder).ok()).flatten();
            entries.insert(0, (real.unwrap_or_else(|| folder.clone()), RESOURCES.into()));
        }
        let mut bytes = 0;
        for (path, _) in &entries {
            match size(path) {
                Ok(size) => bytes += size,
                Err((at, e)) => problem(&at, e),
            }
        }
        let mut move_unfinished = false;
        let mut kept = Vec::new();
        if let Some(roaming) = &installed.previous {
            match migration::recorded(&installed.local_data) {
                Ok(Recorded::Nothing) => {}
                Ok(Recorded::Unfinished) => move_unfinished = true,
                // An entry kept under a name the copy takes from the Roaming folder comes along.
                Ok(Recorded::Finished { kept: entries_kept }) => {
                    kept = entries_kept
                        .into_iter()
                        .filter(|k| {
                            let top = k.entry.components().next().map(|c| roaming.join(c));
                            !top.is_some_and(|top| entries.iter().any(|(path, _)| *path == top))
                        })
                        .map(|k| NotCopied {
                            path: roaming.join(&k.entry),
                            folder: Folder::Config,
                            entry: k.entry,
                            why: Why::KeptByMove,
                        })
                        .collect();
                }
                Err(e) => problem(&installed.local_data.join(migration::JOURNAL), e),
            }
        }
        fs::create_dir_all(&work)?;
        Ok(Some(ExistingData {
            target,
            entries,
            resources,
            bytes,
            unreadable,
            move_unfinished,
            folder_unavailable,
            location,
            kept,
            asked,
        }))
    }

    /// Why the installed program's 引擎与棋谱文件夹 cannot be read: its path, or the location
    /// record's. [`ExistingData::copy`] is refused; [`ExistingData::look_again`] once it is back.
    pub fn folder_unavailable(&self) -> Option<&str> {
        self.folder_unavailable.as_deref()
    }

    /// Whether the installed program has not finished moving that folder. [`ExistingData::copy`] is
    /// refused until it has.
    pub fn folder_moving(&self) -> bool {
        self.location.moving.is_some()
    }

    /// Whether the folder is no longer where it was, or is being moved.
    fn has_moved(&self) -> bool {
        location::locate(&self.asked.1) != self.location
    }

    /// [`ExistingData::find`] again, as things are now.
    pub fn look_again(&self) -> io::Result<Option<ExistingData>> {
        let (roots, installed, platform) = &self.asked;
        ExistingData::find(roots, installed, *platform)
    }

    /// The space the copy needs: the size of every file it copies.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Copies the data, as it is now ([`ExistingData::look_again`]), into the `user-data/` folder.
    /// `progress` is told the bytes copied so far, often; when it returns false the copy stops and
    /// is removed ([`CopyOutcome::Cancelled`]). When the 引擎与棋谱文件夹 goes elsewhere or begins to
    /// meanwhile, the copy fails ([`CopyFailure::folder_moving`]). The copied settings' paths into
    /// the installed program's resources directory are stored relative to the resources directory
    /// ([`settings::resource_paths`]), so they name the copied resources; the recent records and
    /// remembered folders among the saved games name the copies too. A link at any depth is not
    /// copied: it is named in the outcome with what the 0.1.0 data migration left behind
    /// ([`NotCopied`]). An entry the folder already has keeps its own
    /// content. On an error the copy is removed as well; what cannot be removed is reported
    /// ([`CopyFailure::left`]) and goes at the next start or choice. Finally the answer is
    /// recorded.
    pub fn copy(&self, progress: &mut dyn FnMut(u64) -> bool) -> Result<CopyOutcome, CopyFailure> {
        match self.look_again() {
            Ok(Some(now)) => now.copy_found(progress),
            Ok(None) => Err(refused(io::Error::other("the question is answered already"), false)),
            Err(error) => Err(refused(error, false)),
        }
    }

    fn copy_found(&self, progress: &mut dyn FnMut(u64) -> bool) -> Result<CopyOutcome, CopyFailure> {
        let moving = |left| CopyFailure {
            folder_moving: true,
            left,
            ..refused(io::Error::other("the engines and games folder is being moved"), false)
        };
        if self.folder_moving() {
            return Err(moving(false));
        }
        if self.move_unfinished {
            let error = io::Error::other("the installed program's 0.1.0 data migration is not finished");
            return Err(refused(error, true));
        }
        if let Some(why) = &self.folder_unavailable {
            return Err(CopyFailure { folder_unavailable: true, ..refused(io::Error::other(why.clone()), false) });
        }
        if let Some(unreadable) = &self.unreadable {
            return Err(refused(io::Error::other(format!("cannot read {unreadable}")), false));
        }
        let failed = |error, left| CopyFailure { left, ..refused(error, false) };
        recover(&self.target).map_err(|error| failed(error, true))?;
        let staged = self.target.join(WORK).join(STAGED);
        let links = match self.copy_into(&staged, progress) {
            Ok(links) => links,
            Err(error) => {
                let left = remove_tree(&staged).is_err();
                return Err(if self.has_moved() { moving(left) } else { failed(error, left) });
            }
        };
        let Some(links) = links else {
            remove_tree(&staged).map_err(|error| failed(error, true))?;
            return Ok(CopyOutcome::Cancelled);
        };
        if self.has_moved() {
            return Err(moving(remove_tree(&staged).is_err()));
        }
        if let Err(error) = self.place(&staged).and_then(|()| record(&self.target, true)) {
            let left = recover(&self.target).is_err();
            return Err(failed(error, left));
        }
        // The answer is recorded: a work folder that cannot be removed now goes at the next start.
        let _ = remove_tree(&self.target.join(WORK));
        let mut not_copied = self.kept.clone();
        let StorageRoots { config, local_data, .. } = &self.asked.1;
        // Every entry copied is in one of these folders.
        not_copied.extend(links.into_iter().map(|path| {
            let (folder, entry) = [
                (Folder::LocalData, local_data),
                (Folder::Config, config),
                (Folder::Resources, &self.resources),
            ]
            .into_iter()
            .find_map(|(folder, root)| Some((folder, path.strip_prefix(root).ok()?.to_path_buf())))
            .unwrap_or_else(|| (Folder::Config, path.clone()));
            NotCopied { path, folder, entry, why: Why::Link }
        }));
        not_copied.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(CopyOutcome::Copied(not_copied))
    }

    /// Starts the portable program without the installed program's data: what a stopped copy left
    /// is removed and the answer recorded.
    pub fn start_empty(&self) -> io::Result<()> {
        recover(&self.target)?;
        record(&self.target, false)?;
        let _ = remove_tree(&self.target.join(WORK));
        Ok(())
    }

    /// Puts the copy together in `staged`; the links it passed over, or `None` when stopped.
    fn copy_into(&self, staged: &Path, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<Option<Vec<PathBuf>>> {
        fs::create_dir_all(staged)?;
        let mut copy = Copier {
            copied: 0,
            buffer: vec![0; 1 << 20],
            progress,
            has_moved: &|| self.has_moved(),
            links: Vec::new(),
        };
        for (from, name) in &self.entries {
            if !copy.entry(from, &staged.join(name))? {
                return Ok(None);
            }
        }
        // A setting naming a resource behind a link that was not copied keeps naming it where it
        // is (the resources directory itself as the link is the empty relative path).
        let keep: Vec<PathBuf> = copy
            .links
            .iter()
            .filter_map(|link| link.strip_prefix(&self.resources).ok().map(Path::to_path_buf))
            .collect();
        let (config, persist) = (staged.join("config.json"), staged.join("persist.json"));
        settings::store_resource_paths(&config, &self.resources, &keep)?;
        settings::rewrite::<Config>(&config, |config| {
            config.recent_files.iter_mut().for_each(|record| self.name_copy(staged, record));
        })?;
        settings::rewrite::<Persisted>(&persist, |persisted| {
            persisted.convert_resource_paths(&self.resources, PathForm::Actual);
            persisted.store_resource_paths_keeping(&self.resources, &keep);
            for folder in [&mut persisted.last_folder, &mut persisted.last_image_folder].into_iter().flatten() {
                self.name_copy(staged, folder);
            }
        })?;
        Ok(Some(copy.links))
    }

    /// Makes `path`, when it is in a folder the installed program still has beside its resources
    /// directory and the copy in `staged` has it, name the copy where it is going: the portable
    /// program's first start brings that folder, and the path with it, to its place
    /// ([`arrangement`]).
    fn name_copy(&self, staged: &Path, path: &mut String) {
        let platform = Platform::current();
        let copy = self.entries.iter().find_map(|(from, name)| {
            let name = name.to_string_lossy();
            let relative = arrangement::inside(path, from.parent()?)?;
            let first = relative.iter().next()?.to_string_lossy();
            (arrangement::arranges(&name, platform) && platform.same_name(&name, &first)).then_some(relative)
        });
        if let Some(relative) = copy.filter(|relative| fs::symlink_metadata(staged.join(relative)).is_ok()) {
            *path = self.target.join(relative).to_string_lossy().into_owned();
        }
    }

    /// Moves the complete copy's entries into place, the settings last, after writing down their
    /// names ([`recover`] removes them again until the answer is recorded).
    fn place(&self, staged: &Path) -> io::Result<()> {
        let names: Vec<String> = self
            .entries
            .iter()
            .map(|(_, name)| name)
            .filter(|name| fs::symlink_metadata(staged.join(name)).is_ok())
            .filter(|name| fs::symlink_metadata(self.target.join(name)).is_err())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        let journal = serde_json::to_vec(&names).map_err(io::Error::other)?;
        settings::write_atomic(&self.target.join(WORK).join(PLACING), &journal)?;
        for name in &names {
            fs::rename(staged.join(name), self.target.join(name))?;
        }
        Ok(())
    }
}

/// Removes from `user_data` what a copy that did not record its answer left: the entries it was
/// moving into place, then the copy itself and the list of names. The work folder stays.
fn recover(user_data: &Path) -> io::Result<()> {
    let work = user_data.join(WORK);
    let journal = work.join(PLACING);
    match fs::read(&journal) {
        Ok(bytes) => {
            let names: Vec<String> = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
            for name in names {
                remove_entry(&user_data.join(name))?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    remove_tree(&work.join(STAGED))?;
    remove_entry(&journal)
}

/// Writes the answer into `user_data`.
fn record(user_data: &Path, copied: bool) -> io::Result<()> {
    fs::create_dir_all(user_data)?;
    let bytes = serde_json::to_vec(&Answer { copied }).map_err(io::Error::other)?;
    settings::write_atomic(&user_data.join(ANSWER), &bytes)
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Removes the file, link or folder `path`; nothing there is fine.
fn remove_entry(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The size of the files under `path`; a link counts for nothing, as it is not copied. The error
/// names what could not be read.
fn size(path: &Path) -> Result<u64, (PathBuf, io::Error)> {
    let at = |e| (path.to_path_buf(), e);
    let meta = fs::symlink_metadata(path).map_err(at)?;
    if meta.file_type().is_symlink() {
        return Ok(0);
    }
    if !meta.is_dir() {
        return Ok(meta.len());
    }
    let mut total = 0;
    for entry in fs::read_dir(path).map_err(at)? {
        total += size(&entry.map_err(at)?.path())?;
    }
    Ok(total)
}

struct Copier<'a> {
    copied: u64,
    buffer: Vec<u8>,
    progress: &'a mut dyn FnMut(u64) -> bool,
    /// Whether what is copied is no longer there as it was found.
    has_moved: &'a dyn Fn() -> bool,
    /// The links passed over.
    links: Vec<PathBuf>,
}

impl Copier<'_> {
    /// Copies `from` to `to`; false when stopped. A link (a symbolic link or a directory junction)
    /// is passed over without reading what it points at.
    fn entry(&mut self, from: &Path, to: &Path) -> io::Result<bool> {
        if (self.has_moved)() {
            return Err(io::Error::other("the engines and games folder moved"));
        }
        let meta = fs::symlink_metadata(from)?;
        if meta.file_type().is_symlink() {
            self.links.push(from.to_path_buf());
            return Ok(true);
        }
        if meta.is_dir() {
            fs::create_dir(to)?;
            for entry in fs::read_dir(from)? {
                let entry = entry?;
                if !self.entry(&entry.path(), &to.join(entry.file_name()))? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let mut reader = File::open(from)?;
        let mut writer = File::create_new(to)?;
        loop {
            let read = reader.read(&mut self.buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&self.buffer[..read])?;
            self.copied += read as u64;
            if !(self.progress)(self.copied) {
                return Ok(false);
            }
        }
        writer.set_permissions(meta.permissions())?;
        if let Ok(modified) = meta.modified() {
            writer.set_modified(modified)?;
        }
        Ok((self.progress)(self.copied))
    }
}

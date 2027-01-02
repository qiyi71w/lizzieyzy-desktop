//! 首次启动整理: bringing what was directly in the local data root into the 引擎与棋谱文件夹.
//!
//! Earlier versions kept the strength-estimate models and cache, KataGo's working folder of
//! 跑谱贡献 and the four folders of automatically saved games beside `resources/`. [`run`], at
//! start-up after the `0.1.0` data migration ([`super::migration`]) and before the settings are
//! read, moves what is still there to its place ([`super::folder`]), for a normal installation and
//! a portable program alike, and puts the folder's marker where it is missing.
//!
//! It moves with the migration's file operations and in its way: a rename on one volume; across
//! volumes (also when the folder is itself a link to another one) a copy that is checked and made
//! durable before its source goes; links never followed. It differs in these points:
//! - it has no end: every start looks at the old places, and does nothing when they are empty;
//! - a game record whose name the destination has with another content is put beside that one under
//!   a free name (`<name> (2).sgf`); any other file in conflict stays in its old place;
//! - a link that names its target relative to its own folder stays, as it would name something else
//!   in the new place;
//! - a folder that cannot be moved does not keep the others from moving.
//!
//! The recent records and the folders the choosers start in follow the files to where they are,
//! also those of a move that was cut off or that left some files behind: the journal
//! ([`JOURNAL`]) holds the new names of renamed records. Every start looks at them, whether or not
//! it moves anything, so that each one in the folder is kept in the stored form
//! ([`crate::settings::resource_paths`]) and moves with it.

use std::io;
use std::path::{Path, PathBuf};

use super::folder::{ResourcesFolder, FROM_LOCAL_DATA, GAME_FOLDERS, MARKER_TEXT};
use super::migration::{self, key, Files, Journal, Kept, Mover, Why};
use super::{same_folder, Platform, StorageRoots};
use crate::settings::resource_paths::{dir_prefix, is_separator, PathForm, Paths};
use crate::settings::{self, Config, Persisted};

/// The journal of the arrangement, in the local data root: one JSON value per line.
pub const JOURNAL: &str = "arrangement.jsonl";

/// What [`run`] did in this start.
#[derive(Debug, Default)]
pub struct Arrangement {
    /// The folders that left their old place.
    pub moved: Vec<&'static str>,
    /// The entries that stay in the local data root, relative to it, at this start or an earlier
    /// one.
    pub kept: Vec<Kept>,
    /// The first step that failed: the arrangement is not finished and the next start goes on.
    pub error: Option<io::Error>,
    /// What the user is told is still in its old place: every folder a failure left there, and the
    /// entries that stay since this start.
    pub left: Vec<Left>,
}

/// Something still in its old place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub path: PathBuf,
    pub why: LeftWhy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftWhy {
    /// A step failed; the next start goes on.
    Unfinished,
    /// The folder has a different file of that name ([`Why::Different`]).
    Different,
    /// It is a link ([`Why::Link`]).
    Link,
}

/// Arranges the program's data in `roots`; `None` when `migrated`, the outcome of this start's
/// `0.1.0` data migration, is unfinished: then nothing is touched, and a later start arranges what
/// the finished migration brought.
pub fn run(roots: &StorageRoots, migrated: &migration::Outcome, files: &dyn Files) -> Option<Arrangement> {
    if matches!(migrated, migration::Outcome::Unfinished { .. }) {
        return None;
    }
    let mut done = Arrangement::default();
    let path = roots.local_data.join(JOURNAL);
    let (journal, readable) = match files.read(&path) {
        Ok(bytes) => (Journal::read_for(&bytes.unwrap_or_default(), &roots.local_data, &roots.resources), true),
        Err(e) => {
            done.error = Some(e);
            (Journal::default(), false)
        }
    };
    let folder = ResourcesFolder::new(&roots.resources);
    if let Err(e) = mark(folder, files) {
        done.error.get_or_insert(e);
    }
    let known = journal.kept.len();
    let mut mover = Mover::new(files, &roots.local_data, folder.root(), path, journal);
    mover.arranging = true;
    if let Err(e) = mover.take_back() {
        done.error.get_or_insert(e);
    }
    let mut failed: Vec<&'static str> = Vec::new();
    for (names, into, games) in [
        (&FROM_LOCAL_DATA[..], folder.root().to_path_buf(), false),
        (&GAME_FOLDERS[..], folder.games(), true),
    ] {
        mover.into = into;
        mover.both_records = games;
        let mut ready = false;
        for name in names.iter().copied() {
            let relative = Path::new(name);
            let source = roots.local_data.join(relative);
            let result = (|| {
                let Some(kind) = files.kind(&source)? else {
                    return Ok(());
                };
                if !readable {
                    return Err(io::Error::other("the journal of the arrangement cannot be read"));
                }
                if !ready {
                    mover.make_root()?;
                    files.create_dir_all(&mover.into)?;
                    mover.one_volume = mover.on_one_volume();
                    ready = true;
                }
                // The old place itself under another name: everything is where it belongs.
                if same_folder(&roots.local_data, &mover.into)? {
                    return Ok(());
                }
                mover.whole(relative, kind)?;
                if files.kind(&source)?.is_none() {
                    done.moved.push(name);
                }
                Ok(())
            })();
            if let Err(e) = result {
                mover.give_up();
                done.error.get_or_insert(e);
                failed.push(name);
            }
        }
    }
    // Without the journal the new names of renamed records are not known.
    if readable {
        let open = mover.journal.open();
        let places = Places {
            roots,
            folder,
            files,
            journal: &mover.journal,
            kept: &mover.kept,
            failed: &failed,
        };
        let followed = places.settings_follow();
        if let Err(e) = followed.and_then(|()| if open { mover.settings_follow() } else { Ok(()) }) {
            done.error.get_or_insert(e);
        }
    }
    let left = |entry: &Path, why| Left {
        path: roots.local_data.join(entry),
        why,
    };
    done.left
        .extend(failed.iter().map(|name| left(Path::new(name), LeftWhy::Unfinished)));
    for (entry, why) in &mover.journal.kept[known..] {
        let entry = Path::new(entry);
        if !failed.iter().any(|name| entry.starts_with(name)) {
            let why = match why {
                Why::Different => LeftWhy::Different,
                Why::Link | Why::HoldsLink => LeftWhy::Link,
            };
            done.left.push(left(entry, why));
        }
    }
    done.kept = mover.kept;
    Some(done)
}

/// Writes the folder's marker when it has none, making the folder first.
fn mark(folder: ResourcesFolder, files: &dyn Files) -> io::Result<()> {
    let marker = folder.marker();
    if files.kind(&marker)?.is_some() {
        return Ok(());
    }
    files.create_dir_all(folder.root())?;
    files.replace(&marker, MARKER_TEXT)
}

/// Where the files that were in the local data root are now.
struct Places<'a> {
    roots: &'a StorageRoots,
    folder: ResourcesFolder<'a>,
    files: &'a dyn Files,
    journal: &'a Journal,
    /// The entries left in the local data root in this start.
    kept: &'a [Kept],
    /// The folders a step failed for.
    failed: &'a [&'static str],
}

impl Places<'_> {
    /// Rewrites the recent records and the remembered folders that name an old place to where the
    /// files are now, and gives those in the folder their stored form. Everything else in the two
    /// files stays as it was written; a file with nothing to change is not written.
    fn settings_follow(&self) -> io::Result<()> {
        let storage = self.roots.storage();
        self.rewrite::<Config>(&storage.config_file, |config| {
            config
                .recent_files
                .iter_mut()
                .try_for_each(|record| self.follow(record, false))
        })?;
        self.rewrite::<Persisted>(&storage.persist_file, |persisted| {
            [&mut persisted.last_folder, &mut persisted.last_image_folder]
                .into_iter()
                .flatten()
                .try_for_each(|folder| self.follow(folder, true))
        })
    }

    fn rewrite<T: Clone + serde::Serialize + for<'de> serde::Deserialize<'de>>(
        &self,
        file: &Path,
        change: impl FnOnce(&mut T) -> io::Result<()>,
    ) -> io::Result<()> {
        let Some(bytes) = self.files.read(file)? else {
            return Ok(());
        };
        match settings::rewritten(&bytes, change)? {
            Some(bytes) => self.files.replace(file, &bytes),
            None => Ok(()),
        }
    }

    /// Makes `path` name the place its file (with `folder`, its folder) is at now, in the stored
    /// form.
    fn follow(&self, path: &mut String, folder: bool) -> io::Result<()> {
        let resources = self.folder.root();
        Paths::new(resources, PathForm::Actual).path(path);
        if let Some(now) = self.place(path, folder)? {
            *path = now.to_string_lossy().into_owned();
        }
        Paths::new(resources, PathForm::Stored).path(path);
        Ok(())
    }

    /// Where the file or folder `path` in an old place is now; `None` when it is in no old place,
    /// is still there, or is nowhere. Version 0.1.0's `resources/` in Roaming is an old place too:
    /// the migration brought its content to the folder.
    fn place(&self, path: &str, folder: bool) -> io::Result<Option<PathBuf>> {
        let local = &self.roots.local_data;
        // Before the local data root, version 0.1.0 had these folders in Roaming.
        let earlier = self.roots.previous.as_ref().filter(|previous| *previous != local);
        let Some((relative, from_earlier)) = inside(path, local)
            .map(|relative| (relative, false))
            .or_else(|| Some((inside(path, earlier?)?, true)))
        else {
            return Ok(None);
        };
        let first = relative.iter().next().unwrap_or_default().to_string_lossy();
        let named = |names: &[&str]| names.iter().any(|name| Platform::current().same_name(name, &first));
        let into = if named(&GAME_FOLDERS) {
            self.folder.games()
        } else if named(&FROM_LOCAL_DATA) {
            self.folder.root().to_path_buf()
        } else if from_earlier && named(&["resources"]) {
            let now = self.folder.root().join(relative.iter().skip(1).collect::<PathBuf>());
            let brought = self.files.kind(Path::new(path))?.is_none() && self.files.kind(&now)?.is_some();
            return Ok(brought.then_some(now));
        } else {
            return Ok(None);
        };
        if from_earlier && self.files.kind(Path::new(path))?.is_some() {
            return Ok(None);
        }
        let old = local.join(&relative);
        let here = self.files.kind(&old)?.is_some();
        // A folder that was emptied but for what stays is where most of its files went.
        let stays = here
            && (!folder
                || self.failed.iter().any(|name| relative.starts_with(name))
                || self.kept.iter().any(|kept| relative.starts_with(&kept.entry)));
        if !stays {
            let now = into.join(
                self.journal
                    .renamed
                    .get(&key(&relative))
                    .map_or(relative.as_path(), Path::new),
            );
            if self.files.kind(&now)?.is_some() {
                return Ok(Some(now));
            }
        }
        Ok((here && from_earlier).then_some(old))
    }
}

/// Whether the entry `name` of a local data root is one that [`run`] brings to its place.
pub(super) fn arranges(name: &str, platform: Platform) -> bool {
    FROM_LOCAL_DATA
        .iter()
        .chain(&GAME_FOLDERS)
        .any(|known| platform.same_name(known, name))
}

/// The path of `path` relative to `dir`, when it is below it.
pub(crate) fn inside(path: &str, dir: &Path) -> Option<PathBuf> {
    let dir = dir.to_string_lossy();
    let rest = &path[dir_prefix(path, dir.trim_end_matches(is_separator))?..];
    if !rest.starts_with(is_separator) {
        return None;
    }
    let relative: PathBuf = Path::new(rest.trim_start_matches(is_separator)).components().collect();
    (!relative.as_os_str().is_empty()).then_some(relative)
}

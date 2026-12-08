//! Moving the data of version `0.1.0` on Windows.
//!
//! Version `0.1.0` kept everything in the Roaming folder that is now the configuration root.
//! [`run`], at start-up before the log, the settings or an engine are touched, moves every entry
//! of that folder that is not configuration ([`Storage::in_config_root`]) to the local data root:
//! - on the same volume an entry is renamed;
//! - across volumes (a redirected or network Roaming folder) an entry is copied beside its
//!   destination under a name of its own ([`PARTIAL`]), each file checked against its source by
//!   size and SHA-256, and then renamed into place: the destination's name only ever holds a whole
//!   checked copy. The entry's sources go once it is in place;
//! - where the destination already has a file of that name, the source goes only when the two are
//!   the same; otherwise neither is replaced or removed: the source file stays where it is, and
//!   [`Outcome`] names it. This holds as well for a destination this move wrote at an earlier start
//!   and the program changed since (a game saved over);
//! - the save folder (`save/`, the slot list and its games) moves only as a whole: when the local
//!   data root already has saves of its own, the whole folder stays where it is, so neither slot
//!   list ever names the other's games;
//! - a Roaming folder that cannot be read is left as it is, and the next start tries again.
//!
//! Each step is recorded in the journal [`JOURNAL`] in the local data root, so an interrupted move
//! continues at the next start. When every entry is done, the settings file's paths into `0.1.0`'s
//! resources directory are rewritten in their stored form (`{resources}…`,
//! [`crate::settings::resource_paths`]), except paths naming a resource file that stayed in Roaming,
//! which keep naming it; then the journal records the move as finished and it never runs again.
//! Entries are named relative to the two folders, as [`Outcome`] gives them to the log.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::StorageRoots;
use crate::settings::{self, Storage};

/// The journal of the move, in the local data root: one JSON value per line.
pub const JOURNAL: &str = "migration-0.1.0.jsonl";

/// What the name of a copy across volumes ends with until it is checked and in place.
pub const PARTIAL: &str = ".move-0.1.0";

/// What a directory entry is; a link counts as a file (it is moved, not followed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    File,
    Dir,
}

/// The file operations of the move. [`SystemFiles`] is the file system; tests put failures,
/// other volumes and interruptions between the operations.
pub trait Files {
    /// The entries of `dir`.
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>>;
    /// What is at `path`; `None` when nothing is there.
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>>;
    /// Renames `from` to `to`, where nothing is; [`ErrorKind::CrossesDevices`] when they are on
    /// different volumes.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn create_dir_all(&self, dir: &Path) -> io::Result<()>;
    /// Copies the file `from` to `to`, replacing what is there.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// The size and SHA-256 of the file `file`.
    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])>;
    fn remove_file(&self, file: &Path) -> io::Result<()>;
    /// Removes the empty folder `dir`.
    fn remove_dir(&self, dir: &Path) -> io::Result<()>;
    /// The content of `file`; `None` when it is not there.
    fn read(&self, file: &Path) -> io::Result<Option<Vec<u8>>>;
    /// Appends `text` to `file` (created when missing) and waits until it is on disk.
    fn append(&self, file: &Path, text: &str) -> io::Result<()>;
    /// Rewrites the settings file `config_file` so that its paths into `resources_dir` take the
    /// stored form, except those naming `keep` ([`settings::store_resource_paths`]).
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path, keep: &[PathBuf]) -> io::Result<()>;
}

/// [`Files`] on the file system.
pub struct SystemFiles;

impl Files for SystemFiles {
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>> {
        std::fs::read_dir(dir)?
            .map(|entry| {
                let entry = entry?;
                let kind = if entry.file_type()?.is_dir() {
                    Kind::Dir
                } else {
                    Kind::File
                };
                Ok((entry.file_name(), kind))
            })
            .collect()
    }

    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        match path.symlink_metadata() {
            Ok(meta) => Ok(Some(if meta.is_dir() { Kind::Dir } else { Kind::File })),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::copy(from, to).map(drop)
    }

    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])> {
        let mut file = std::fs::File::open(file)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        let mut size = 0;
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                return Ok((size, hasher.finalize().into()));
            }
            size += n as u64;
            hasher.update(&buffer[..n]);
        }
    }

    fn remove_file(&self, file: &Path) -> io::Result<()> {
        std::fs::remove_file(file)
    }

    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        std::fs::remove_dir(dir)
    }

    fn read(&self, file: &Path) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(file) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn append(&self, file: &Path, text: &str) -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()
    }

    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path, keep: &[PathBuf]) -> io::Result<()> {
        settings::store_resource_paths(config_file, resources_dir, keep)
    }
}

/// What [`run`] did. Entries are paths relative to the Roaming folder and the local data root.
#[derive(Debug)]
pub enum Outcome {
    /// Nothing to move: not a normal installation on Windows, or the move finished at an earlier
    /// start.
    NotNeeded,
    /// The move finished in this start. `moved` names the entries moved now; `kept` the source
    /// entries left in place because the destination already had a different one of that name.
    Finished { moved: Vec<String>, kept: Vec<PathBuf> },
    /// The move stopped at `error` (a Roaming folder that cannot be read included). What is not
    /// moved yet stays where it is; the next start continues.
    Unfinished { error: io::Error, kept: Vec<PathBuf> },
}

/// Moves `0.1.0`'s local data from `roots.previous` to `roots.local_data` (see the module), or
/// continues an interrupted move.
pub fn run(roots: &StorageRoots, files: &dyn Files) -> Outcome {
    let Some(from) = roots.previous.as_deref() else {
        return Outcome::NotNeeded;
    };
    let path = roots.local_data.join(JOURNAL);
    let journal = match files.read(&path) {
        Ok(bytes) => Journal::read(&bytes.unwrap_or_default()),
        Err(error) => {
            return Outcome::Unfinished {
                error,
                kept: Vec::new(),
            }
        }
    };
    if journal.done {
        return Outcome::NotNeeded;
    }
    // 0.1.0's places, by the rules that place them in the data root.
    let old = Storage::in_dirs(from, from);
    let relative = |dir: &Path| dir.strip_prefix(from).map(Path::to_path_buf).unwrap_or_default();
    let mut mover = Mover {
        files,
        from,
        to: &roots.local_data,
        save: relative(&old.save_dir),
        resources: relative(&old.resources_dir),
        path,
        journal,
        moved: Vec::new(),
        kept: Vec::new(),
        copied: Vec::new(),
        emptied: Vec::new(),
    };
    match mover.all(&roots.storage().config_file) {
        Ok(()) => Outcome::Finished {
            moved: mover.moved,
            kept: mover.kept,
        },
        Err(error) => Outcome::Unfinished {
            error,
            kept: mover.kept,
        },
    }
}

/// One line of the journal. Entries are paths relative to both folders.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Line {
    /// The move began, from the Roaming folder to the local data root.
    Start { from: String, to: String },
    /// The checked copy of the entry is being renamed into place: when its [`PARTIAL`] copy is
    /// gone, what is at the destination came from the source.
    Placing(String),
    /// The source entry stays: the destination had a different one of that name.
    Kept(String),
    /// The entry of the Roaming folder is done.
    Moved(String),
    /// The settings file's paths are in the stored form.
    Settings,
    /// The move is finished.
    Done,
}

#[derive(Default)]
struct Journal {
    started: bool,
    placing: HashSet<String>,
    kept: HashSet<String>,
    moved: HashSet<String>,
    settings: bool,
    done: bool,
    /// The last line was cut off: the next line starts on a new one.
    cut: bool,
}

impl Journal {
    /// The journal's lines; a line cut off by an interruption is passed over.
    fn read(bytes: &[u8]) -> Journal {
        let mut journal = Journal {
            cut: bytes.last().is_some_and(|b| *b != b'\n'),
            ..Journal::default()
        };
        for line in bytes.split(|b| *b == b'\n') {
            match serde_json::from_slice(line) {
                Ok(Line::Start { .. }) => journal.started = true,
                Ok(Line::Placing(path)) => {
                    journal.placing.insert(path);
                }
                Ok(Line::Kept(path)) => {
                    journal.kept.insert(path);
                }
                Ok(Line::Moved(name)) => {
                    journal.moved.insert(name);
                }
                Ok(Line::Settings) => journal.settings = true,
                Ok(Line::Done) => journal.done = true,
                Err(_) => {}
            }
        }
        journal
    }
}

fn key(relative: &Path) -> String {
    relative.to_string_lossy().into_owned()
}

struct Mover<'a> {
    files: &'a dyn Files,
    from: &'a Path,
    to: &'a Path,
    /// The save folder and the resources directory, relative to both folders.
    save: PathBuf,
    resources: PathBuf,
    path: PathBuf,
    journal: Journal,
    moved: Vec<String>,
    kept: Vec<PathBuf>,
    /// The source files of the current entry that are at the destination, which go once the whole
    /// entry is done.
    copied: Vec<PathBuf>,
    /// The source folders of the current entry whose content went, innermost first.
    emptied: Vec<PathBuf>,
}

impl Mover<'_> {
    fn record(&mut self, line: &Line) -> io::Result<()> {
        let mut text = if self.journal.cut {
            "\n".to_string()
        } else {
            String::new()
        };
        text.push_str(&serde_json::to_string(line)?);
        text.push('\n');
        self.files.append(&self.path, &text)?;
        self.journal.cut = false;
        Ok(())
    }

    fn all(&mut self, config_file: &Path) -> io::Result<()> {
        self.files.create_dir_all(self.to)?;
        if !self.journal.started {
            let (from, to) = (key(self.from), key(self.to));
            self.record(&Line::Start { from, to })?;
            self.journal.started = true;
        }
        let mut entries = match self.files.list(self.from) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        entries.sort();
        for (name, kind) in entries {
            let name = PathBuf::from(name);
            let text = key(&name);
            if Storage::in_config_root(&text) || self.journal.moved.contains(&text) {
                continue;
            }
            self.entry(&name, kind)?;
            for file in std::mem::take(&mut self.copied) {
                self.files.remove_file(&self.from.join(file))?;
            }
            for dir in std::mem::take(&mut self.emptied) {
                if !self.kept.iter().any(|kept| kept.starts_with(&dir)) {
                    self.files.remove_dir(&self.from.join(dir))?;
                }
            }
            self.record(&Line::Moved(text.clone()))?;
            self.journal.moved.insert(text.clone());
            self.moved.push(text);
        }
        if !self.journal.settings {
            // A setting naming a resource that stayed keeps naming it, not the local file of that name.
            let keep: Vec<PathBuf> = self
                .journal
                .kept
                .iter()
                .filter_map(|kept| Path::new(kept).strip_prefix(&self.resources).ok().map(Path::to_path_buf))
                .collect();
            let resources = self.from.join(&self.resources);
            self.files.store_resource_paths(config_file, &resources, &keep)?;
            self.record(&Line::Settings)?;
            self.journal.settings = true;
        }
        self.record(&Line::Done)
    }

    /// Moves the source entry `relative` (a path relative to both folders) of kind `kind`.
    fn entry(&mut self, relative: &Path, kind: Kind) -> io::Result<()> {
        let (source, target, partial) = (self.from.join(relative), self.to.join(relative), self.partial(relative));
        // A copy left by an earlier start that had not reached its place is taken again.
        let placed = match self.files.kind(&partial)? {
            Some(partial_kind) => {
                self.remove(&partial, partial_kind)?;
                false
            }
            None => self.journal.placing.contains(&key(relative)),
        };
        let mut present = self.files.kind(&target)?;
        if relative == self.save && kind == Kind::Dir && present == Some(Kind::Dir) && !placed {
            if !self.files.list(&target)?.is_empty() {
                return self.keep(relative);
            }
            self.files.remove_dir(&target)?;
            present = None;
        }
        match (kind, present) {
            (_, None) => match self.files.rename(&source, &target) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == ErrorKind::CrossesDevices => self.place(relative, kind),
                Err(e) => Err(e),
            },
            (Kind::Dir, Some(Kind::Dir)) => self.children(relative),
            (Kind::File, Some(Kind::File)) if self.files.digest(&source)? == self.files.digest(&target)? => {
                self.copied.push(relative.to_path_buf());
                Ok(())
            }
            _ => self.keep(relative),
        }
    }

    fn children(&mut self, relative: &Path) -> io::Result<()> {
        let mut entries = self.files.list(&self.from.join(relative))?;
        entries.sort();
        for (name, kind) in entries {
            self.entry(&relative.join(name), kind)?;
        }
        self.emptied.push(relative.to_path_buf());
        Ok(())
    }

    /// The source entry `relative` stays where it is.
    fn keep(&mut self, relative: &Path) -> io::Result<()> {
        let name = key(relative);
        if !self.journal.kept.contains(&name) {
            self.record(&Line::Kept(name.clone()))?;
            self.journal.kept.insert(name);
        }
        self.kept.push(relative.to_path_buf());
        Ok(())
    }

    /// Where the copy of `relative` across volumes is made.
    fn partial(&self, relative: &Path) -> PathBuf {
        let mut name = self.to.join(relative).into_os_string();
        name.push(PARTIAL);
        PathBuf::from(name)
    }

    /// Copies the source entry `relative` across volumes beside its destination, checks it, and
    /// renames it into place.
    fn place(&mut self, relative: &Path, kind: Kind) -> io::Result<()> {
        let partial = self.partial(relative);
        self.copy(relative, &partial, kind)?;
        self.record(&Line::Placing(key(relative)))?;
        self.journal.placing.insert(key(relative));
        self.files.rename(&partial, &self.to.join(relative))
    }

    /// Copies the source entry `relative` of kind `kind` to `to`, each file checked.
    fn copy(&mut self, relative: &Path, to: &Path, kind: Kind) -> io::Result<()> {
        let source = self.from.join(relative);
        match kind {
            Kind::File => {
                let digest = self.files.digest(&source)?;
                self.files.copy(&source, to)?;
                if self.files.digest(to)? != digest {
                    return Err(io::Error::new(
                        ErrorKind::InvalidData,
                        format!("the copy of {} differs from its source", relative.display()),
                    ));
                }
                self.copied.push(relative.to_path_buf());
            }
            Kind::Dir => {
                self.files.create_dir_all(to)?;
                let mut entries = self.files.list(&source)?;
                entries.sort();
                for (name, kind) in entries {
                    self.copy(&relative.join(&name), &to.join(&name), kind)?;
                }
                self.emptied.push(relative.to_path_buf());
            }
        }
        Ok(())
    }

    /// Removes the copy `path` of kind `kind` this move left unfinished.
    fn remove(&self, path: &Path, kind: Kind) -> io::Result<()> {
        match kind {
            Kind::File => self.files.remove_file(path),
            Kind::Dir => {
                for (name, kind) in self.files.list(path)? {
                    self.remove(&path.join(name), kind)?;
                }
                self.files.remove_dir(path)
            }
        }
    }
}

//! Moving the data of version `0.1.0` on Windows.
//!
//! Version `0.1.0` kept everything in the Roaming folder that is now the configuration root.
//! [`run`], at start-up before the log, the settings or an engine are touched, moves every entry
//! of that folder that is not configuration ([`Storage::in_config_root`]) to the local data root:
//! - on the same volume an entry is renamed;
//! - across volumes (a redirected or network Roaming folder) each of its files is copied and
//!   checked against its source by size and SHA-256; only then are the entry's sources removed;
//! - a file already at the destination that this move did not write is not replaced: the source
//!   file stays where it is, and [`Outcome`] names it;
//! - a Roaming folder that cannot be read is left as it is, and the next start tries again.
//!
//! Each step is recorded in the journal [`JOURNAL`] in the local data root, so an interrupted move
//! continues at the next start, and a partial copy it left there is recognised as its own. When
//! every entry is done, the settings file's paths into `0.1.0`'s resources directory are rewritten
//! in their stored form (`{resources}…`, [`crate::settings::resource_paths`]); then the journal
//! records the move as finished and it never runs again.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::StorageRoots;
use crate::settings::{self, SettingsFile, Storage};

/// The journal of the move, in the local data root: one JSON value per line.
pub const JOURNAL: &str = "migration-0.1.0.jsonl";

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
    /// stored form; a missing file is left missing.
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path) -> io::Result<()>;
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

    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path) -> io::Result<()> {
        let loaded = settings::load_config(config_file, resources_dir);
        match loaded.file {
            SettingsFile::Missing => Ok(()),
            SettingsFile::LeftAsItIs(cause) => Err(io::Error::other(format!("{}: {cause}", config_file.display()))),
            SettingsFile::Usable => settings::save_config(config_file, &loaded.config, resources_dir),
        }
    }
}

/// What [`run`] did.
#[derive(Debug)]
pub enum Outcome {
    /// Nothing to move: not a normal installation on Windows, or the move finished at an earlier
    /// start.
    NotNeeded,
    /// The move finished in this start. `moved` names the entries moved now; `kept` are the
    /// source files left in place because the destination already had a file of that name.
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
    let mut mover = Mover {
        files,
        from,
        to: &roots.local_data,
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

/// One line of the journal.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Line {
    /// The move began, from the Roaming folder to the local data root.
    Start { from: String, to: String },
    /// This move is writing the destination file (a path relative to both folders): whatever is
    /// there is its own copy.
    Own(String),
    /// The source file stays: the destination had a file of that name.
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
    own: HashSet<String>,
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
                Ok(Line::Own(path)) => {
                    journal.own.insert(path);
                }
                Ok(Line::Moved(name)) => {
                    journal.moved.insert(name);
                }
                Ok(Line::Settings) => journal.settings = true,
                Ok(Line::Done) => journal.done = true,
                Ok(Line::Kept(_)) | Err(_) => {}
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
    path: PathBuf,
    journal: Journal,
    moved: Vec<String>,
    kept: Vec<PathBuf>,
    /// The copied files of the current entry, whose sources go once the whole entry is copied.
    copied: Vec<PathBuf>,
    /// The folders of the current entry whose content went, innermost first.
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
                let dir = self.from.join(dir);
                if !self.kept.iter().any(|kept| kept.starts_with(&dir)) {
                    self.files.remove_dir(&dir)?;
                }
            }
            self.record(&Line::Moved(text.clone()))?;
            self.journal.moved.insert(text.clone());
            self.moved.push(text);
        }
        if !self.journal.settings {
            // 0.1.0's resources directory, by the rule that places it in the data root.
            let resources = Storage::in_dirs(self.from, self.from).resources_dir;
            self.files.store_resource_paths(config_file, &resources)?;
            self.record(&Line::Settings)?;
            self.journal.settings = true;
        }
        self.record(&Line::Done)
    }

    /// Moves the source entry `relative` (a path relative to both folders) of kind `kind`.
    fn entry(&mut self, relative: &Path, kind: Kind) -> io::Result<()> {
        let (source, target) = (self.from.join(relative), self.to.join(relative));
        match (kind, self.files.kind(&target)?) {
            (_, None) => match self.files.rename(&source, &target) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == ErrorKind::CrossesDevices => match kind {
                    Kind::File => self.copy(relative, false),
                    Kind::Dir => {
                        self.files.create_dir_all(&target)?;
                        self.children(relative)
                    }
                },
                Err(e) => Err(e),
            },
            (Kind::Dir, Some(Kind::Dir)) => self.children(relative),
            (Kind::File, Some(Kind::File)) if self.journal.own.contains(&key(relative)) => self.copy(relative, true),
            _ => {
                self.record(&Line::Kept(key(relative)))?;
                self.kept.push(source);
                Ok(())
            }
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

    /// Copies the source file `relative` across volumes; `present` when this move's own copy is
    /// already at the destination, complete or not.
    fn copy(&mut self, relative: &Path, present: bool) -> io::Result<()> {
        let name = key(relative);
        if !self.journal.own.contains(&name) {
            self.record(&Line::Own(name.clone()))?;
            self.journal.own.insert(name);
        }
        let (source, target) = (self.from.join(relative), self.to.join(relative));
        let digest = self.files.digest(&source)?;
        if !present || self.files.digest(&target)? != digest {
            self.files.copy(&source, &target)?;
            if self.files.digest(&target)? != digest {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    format!("the copy {} differs from {}", target.display(), source.display()),
                ));
            }
        }
        self.copied.push(relative.to_path_buf());
        Ok(())
    }
}

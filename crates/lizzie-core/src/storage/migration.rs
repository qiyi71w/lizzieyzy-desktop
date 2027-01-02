//! Moving the data of version `0.1.0` on Windows.
//!
//! Version `0.1.0` kept everything in the Roaming folder that is now the configuration root.
//! [`run`], at start-up before the log, the settings or an engine are touched, moves every entry
//! of that folder that is not configuration ([`Storage::in_config_root`], names compared as
//! Windows compares them) to the local data root:
//! - on the same volume an entry is renamed; a link moves as itself, never what it points at;
//! - across volumes (a redirected or network Roaming folder) an entry is copied beside its
//!   destination under a name of its own ([`PARTIAL`]), each file checked against its source by
//!   size and SHA-256 and made durable ([`Files::sync`]), each folder of the copy made durable once
//!   its content is, and then renamed into place: the destination's name only ever holds a whole
//!   checked copy. The entry's sources go only after that and after every name on the way from the
//!   local data root to each copy is durable (the root's own name included); a copy placed at an
//!   earlier start, or a file already at the destination that is the same as its source, is made
//!   durable the same way before its source goes. A file marked read-only stays so;
//! - across volumes a link (a symbolic link or a directory junction, at any depth) is never read
//!   or copied: it stays where it is, and [`Outcome`] names it. A save folder holding a link stays
//!   as a whole;
//! - where the destination already has a file of that name, the source goes only when the two are
//!   the same; otherwise neither is replaced or removed: the source file stays where it is, and
//!   [`Outcome`] names it. This holds as well for a destination this move wrote at an earlier start
//!   and the program changed since (a game saved over);
//! - the save folder (`save/`, the slot list and its games) moves only as a whole: when the local
//!   data root already has saves of its own, the whole folder stays where it is, so neither slot
//!   list ever names the other's games;
//! - what a cut-off write of the settings left directly in the Roaming folder (a staged file of
//!   [`crate::formats::write_file_atomic`]) stays where it is: its name cannot tell a settings
//!   write from another;
//! - a Roaming folder that cannot be read is left as it is, and the next start tries again.
//!
//! Each step is recorded in the journal [`JOURNAL`] in the local data root, so an interrupted move
//! continues at the next start. When every entry is done, the settings file's paths into `0.1.0`'s
//! resources directory are rewritten in their stored form (`{resources}…`,
//! [`crate::settings::resource_paths`]), except paths naming a resource that stayed in Roaming (the
//! resources directory itself when it is a link), which keep naming it; then the journal records
//! the move as finished and it never runs again.
//! Entries are named relative to the two folders, as [`Outcome`] gives them to the log.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Platform, StorageRoots};
use crate::settings::{self, Storage};

/// The journal of the move, in the local data root: one JSON value per line.
pub const JOURNAL: &str = "migration-0.1.0.jsonl";

/// What the name of a copy across volumes has after its destination's name until it is checked and
/// in place.
pub const PARTIAL: &str = ".move-0.1.0";

/// What a directory entry is. A link (a symbolic link, or a directory junction on Windows) is
/// never followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    File,
    Dir,
    Link,
}

/// The file operations of the move and of the arrangement ([`super::arrangement`]).
/// [`SystemFiles`] is the file system; tests put failures, other volumes and interruptions between
/// the operations.
pub trait Files {
    /// The entries of `dir`.
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>>;
    /// What is at `path`; `None` when nothing is there.
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>>;
    /// Renames `from` to `to`, where nothing is; [`ErrorKind::CrossesDevices`] when they are on
    /// different volumes.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn create_dir_all(&self, dir: &Path) -> io::Result<()>;
    /// Copies the file `from` to `to` with its modified time, replacing what is there.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Waits until the content of the file `path`, or the names in the folder `path`, are on disk
    /// (for a folder, where the system can tell its file system to).
    fn sync(&self, path: &Path) -> io::Result<()>;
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
    /// Replaces the content of `file` (created when missing) as a whole and waits until it is on
    /// disk ([`settings::write_atomic`]).
    fn replace(&self, file: &Path, bytes: &[u8]) -> io::Result<()>;
    /// What the link `link` names, as it is written in the link.
    fn link_target(&self, link: &Path) -> io::Result<PathBuf>;
    /// The volume the existing folder `dir` is on (Unix: its device; Windows: the volume serial
    /// number): two folders with the same one are on one volume.
    fn volume(&self, dir: &Path) -> io::Result<u64>;
    /// Whether `a` and `b` are one folder on disk, however each is written; one that is not there
    /// is no other one.
    fn same_folder(&self, a: &Path, b: &Path) -> io::Result<bool> {
        super::same_folder(a, b)
    }

    // What the move of the 引擎与棋谱文件夹 ([`super::moving`]) needs beside these; given for the file
    // system itself.

    /// Copies the file `from` to `to`, where nothing is, with its permissions and modified time,
    /// and waits until it is on disk; the SHA-256 of what was read. `go_on` is told the bytes of
    /// each part; on its `false` the copy stops ([`ErrorKind::Interrupted`]) as it is.
    fn copy_new(&self, from: &Path, to: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<[u8; 32]> {
        copy_new(from, to, go_on)
    }
    /// The SHA-256 of the file `file`, read as [`Files::copy_new`] reads.
    fn digest_while(&self, file: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<[u8; 32]> {
        hash_parts(&mut std::fs::File::open(file)?, go_on, |_| Ok(()))
    }
    /// Renames the file `from` to `to` on the same volume; [`ErrorKind::AlreadyExists`] when
    /// something is there, which stays.
    fn rename_new(&self, from: &Path, to: &Path) -> io::Result<()> {
        rename_new(from, to)
    }
    /// Gives the file `from` the second name `to`, where nothing is.
    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::hard_link(from, to)
    }
    /// Whether a file in the existing folder `dir` can have two names. Tried with a file that is
    /// gone again.
    fn takes_hard_links(&self, dir: &Path) -> io::Result<bool> {
        let probe = tempfile::Builder::new().prefix(".lizzieyzy-next-").tempdir_in(dir)?;
        let file = probe.path().join("a");
        std::fs::write(&file, b"")?;
        Ok(std::fs::hard_link(&file, probe.path().join("b")).is_ok())
    }
    /// The space left on the disk of the existing folder `dir`.
    fn free_space(&self, dir: &Path) -> io::Result<u64> {
        super::disk::free_space(dir)
    }
}

fn hash_parts(
    from: &mut std::fs::File,
    go_on: &mut dyn FnMut(u64) -> bool,
    mut each: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let n = match from.read(&mut buffer) {
            // A signal, not the stop `go_on` asks for.
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            read => read?,
        };
        if n == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buffer[..n]);
        each(&buffer[..n])?;
        if !go_on(n as u64) {
            return Err(ErrorKind::Interrupted.into());
        }
    }
}

fn copy_new(from: &Path, to: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<[u8; 32]> {
    let mut input = std::fs::File::open(from)?;
    let meta = input.metadata()?;
    let mut output = std::fs::File::create_new(to)?;
    let digest = hash_parts(&mut input, go_on, |part| output.write_all(part))?;
    // The time before the permissions: a file marked read-only may take none afterwards. A file
    // system that keeps neither leaves the copy as good, unless a program would not start.
    if let Ok(modified) = meta.modified() {
        let _ = output.set_modified(modified);
    }
    if let Err(e) = output.set_permissions(meta.permissions()) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let runs = |mode: u32| mode & 0o100 != 0;
            if runs(meta.permissions().mode()) && !runs(output.metadata()?.permissions().mode()) {
                return Err(e);
            }
        }
        #[cfg(not(unix))]
        drop(e);
    }
    output.sync_all()?;
    Ok(digest)
}

#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    crate::formats::publish_new(from, to)
}

#[cfg(not(windows))]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let Err(refused) = tempfile::TempPath::try_from_path(from)?.persist_noclobber(to) else { return Ok(()) };
    // The file stays: it is no temporary one that goes with its guard.
    let _ = refused.path.keep();
    if refused.error.kind() == ErrorKind::AlreadyExists || to.symlink_metadata().is_ok() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    // A file system that has neither this rename nor second names.
    std::fs::rename(from, to)
}

/// [`Files`] on the file system.
pub struct SystemFiles;

fn kind_of(file_type: std::fs::FileType) -> Kind {
    // A directory junction is a link too (`is_symlink` on Windows), never a folder.
    if file_type.is_symlink() {
        Kind::Link
    } else if file_type.is_dir() {
        Kind::Dir
    } else {
        Kind::File
    }
}

impl Files for SystemFiles {
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>> {
        std::fs::read_dir(dir)?
            .map(|entry| {
                let entry = entry?;
                Ok((entry.file_name(), kind_of(entry.file_type()?)))
            })
            .collect()
    }

    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        match path.symlink_metadata() {
            Ok(meta) => Ok(Some(kind_of(meta.file_type()))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    #[cfg(unix)]
    fn volume(&self, dir: &Path) -> io::Result<u64> {
        use std::os::unix::fs::MetadataExt;
        Ok(std::fs::metadata(dir)?.dev())
    }

    #[cfg(windows)]
    fn volume(&self, dir: &Path) -> io::Result<u64> {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS};
        // Opened for nothing but its information; a folder needs backup semantics to be opened.
        let folder = std::fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir)?;
        // SAFETY: an all-zero BY_HANDLE_FILE_INFORMATION is valid; the handle lives through the call.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(folder.as_raw_handle() as _, &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(u64::from(info.dwVolumeSerialNumber))
    }

    #[cfg(not(any(unix, windows)))]
    fn volume(&self, _: &Path) -> io::Result<u64> {
        Err(ErrorKind::Unsupported.into())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::copy(from, to)?;
        // Windows copies the modified time with the content. A file system that does not keep it
        // leaves the copy as good.
        #[cfg(unix)]
        let _ = std::fs::metadata(from)
            .and_then(|meta| meta.modified())
            .and_then(|modified| std::fs::File::open(to)?.set_modified(modified));
        Ok(())
    }

    #[cfg(unix)]
    fn sync(&self, path: &Path) -> io::Result<()> {
        std::fs::File::open(path)?.sync_all()
    }

    /// Windows flushes a file or a folder only through a handle open for writing; a folder opens
    /// with backup semantics. A file system that cannot flush a folder (not NTFS) says so with
    /// an invalid function or parameter: its folders' names cannot be made durable there. A file
    /// marked read-only opens for writing only once the mark is lifted: it is lifted for the flush
    /// and put back.
    #[cfg(windows)]
    fn sync(&self, path: &Path) -> io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let open = || {
            std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
        };
        let file = match open() {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                let marked = std::fs::symlink_metadata(path)?.permissions();
                if !marked.readonly() {
                    return Err(e);
                }
                let mut writable = marked.clone();
                writable.set_readonly(false);
                std::fs::set_permissions(path, writable)?;
                let flushed = open().and_then(|file| file.sync_all());
                let restored = std::fs::set_permissions(path, marked);
                return flushed.and(restored);
            }
            Err(e) => return Err(e),
        };
        match file.sync_all() {
            Err(e) if matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput) && file.metadata()?.is_dir() => Ok(()),
            result => result,
        }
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

    fn replace(&self, file: &Path, bytes: &[u8]) -> io::Result<()> {
        settings::write_atomic(file, bytes)
    }

    fn link_target(&self, link: &Path) -> io::Result<PathBuf> {
        std::fs::read_link(link)
    }
}

/// Why a source entry stays where it is: in the Roaming folder for the move, in the local data root
/// for the arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The local data root already has a different one of that name; or it is a folder directly
    /// in the Roaming folder holding, at some depth, two names Windows takes for one (differing
    /// only in case), which stays whole.
    Different,
    /// It is a link, and the local data root is on another volume: the move does not copy what a
    /// link points at. For the arrangement also a link on the same volume that names its target
    /// relative to its own folder.
    Link,
    /// It is the save folder, which moves only as a whole, and it holds a link that cannot go to
    /// the other volume.
    HoldsLink,
}

/// A source entry that stays where it is, relative to the folder it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub entry: PathBuf,
    pub why: Why,
}

/// What [`run`] did. Entries are paths relative to the Roaming folder and the local data root.
#[derive(Debug)]
pub enum Outcome {
    /// Nothing to move: not a normal installation on Windows, the move finished at an earlier
    /// start, or the local data root is the Roaming folder itself under another name (a link, a
    /// junction, another case): its data is where it belongs already.
    NotNeeded,
    /// The move finished in this start. `moved` names the entries moved now; `kept` every source
    /// entry the move has left in place, at this start or an earlier one.
    Finished { moved: Vec<String>, kept: Vec<Kept> },
    /// The move stopped at `error` (a Roaming folder that cannot be read included). What is not
    /// moved yet stays where it is; the next start continues. `kept` as for
    /// [`Outcome::Finished`].
    Unfinished { error: io::Error, kept: Vec<Kept> },
}

/// Moves `0.1.0`'s local data from `roots.previous` to `roots.local_data` (see the module), or
/// continues an interrupted move.
pub fn run(roots: &StorageRoots, files: &dyn Files) -> Outcome {
    let Some(from) = roots.previous.as_deref() else {
        return Outcome::NotNeeded;
    };
    // One folder under two names: every file would be its own identical copy, and go.
    match super::same_folder(from, &roots.local_data) {
        Ok(true) => return Outcome::NotNeeded,
        Ok(false) => {}
        Err(error) => {
            return Outcome::Unfinished {
                error,
                kept: Vec::new(),
            }
        }
    }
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
    let mut mover = Mover::new(files, from, &roots.local_data, path, journal);
    mover.save = Some(relative(&old.save_dir));
    mover.unclaimed_copies = true;
    let result = mover.all(&roots.storage().config_file, &relative(&old.resources_dir));
    let kept = mover.journal.into_kept();
    match result {
        Ok(()) => Outcome::Finished {
            moved: mover.moved,
            kept,
        },
        Err(error) => Outcome::Unfinished { error, kept },
    }
}

/// What the journal in the local data root says about the move, for a reader of an installation's
/// folders that moves nothing itself (the portable program's first copy, [`super::portable`]).
#[derive(Debug)]
pub enum Recorded {
    /// There is no journal: the move never began.
    Nothing,
    /// The move began and is not finished, by the rule that lets [`run`] go on: no line of the
    /// journal records the finish (an empty journal, or one whose finish was cut off, included).
    Unfinished,
    /// The move is finished; `kept` names every source entry it left in the Roaming folder.
    Finished { kept: Vec<Kept> },
}

/// Reads the journal in `local_data` ([`Recorded`]) without changing anything.
pub fn recorded(local_data: &Path) -> io::Result<Recorded> {
    let bytes = match std::fs::read(local_data.join(JOURNAL)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Recorded::Nothing),
        Err(e) => return Err(e),
    };
    let journal = Journal::read(&bytes);
    Ok(if journal.done {
        Recorded::Finished {
            kept: journal.into_kept(),
        }
    } else {
        Recorded::Unfinished
    })
}

/// One line of a journal. Entries are paths relative to both folders.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Line {
    /// The move began, from the Roaming folder to the local data root.
    Start { from: String, to: String },
    /// The checked copy of the entry is being renamed into place: when its [`PARTIAL`] copy is
    /// gone, what is at the destination came from the source.
    Placing(String),
    /// The copy about to be made at this path, relative to the destination, where nothing is: what
    /// is there from now on is the mover's own, until [`Line::Released`].
    Copying(String),
    /// Nothing of the mover's is at the path of that [`Line::Copying`] any more.
    Released(String),
    /// The source entry stays: the destination had a different one of that name.
    Kept(String),
    /// The source entry stays: it is a link ([`Why::Link`]).
    KeptLink(String),
    /// The source entry stays: it is the save folder holding a link ([`Why::HoldsLink`]).
    KeptHoldingLink(String),
    /// The entry of the Roaming folder is done.
    Moved(String),
    /// The arrangement: the source entry `from` is being put at `to`, as the destination has a
    /// different record of its name.
    Renamed { from: String, to: String },
    /// The settings file's paths are in the stored form; for the arrangement, the settings name
    /// everything put in its place since the last [`Line::Start`].
    Settings,
    /// The move is finished.
    Done,
}

#[derive(Default)]
pub(super) struct Journal {
    started: bool,
    placing: std::collections::HashSet<String>,
    /// The unfinished copies that are the mover's own ([`Line::Copying`]).
    copying: BTreeSet<String>,
    /// The source entries that stay, in the order they were recorded.
    pub(super) kept: Vec<(String, Why)>,
    moved: std::collections::HashSet<String>,
    /// Where the arrangement put a source entry under another name.
    pub(super) renamed: std::collections::HashMap<String, String>,
    settings: bool,
    done: bool,
    /// The last line was cut off: the next line starts on a new one.
    cut: bool,
}

impl Journal {
    /// The journal's lines; a line cut off by an interruption is passed over.
    pub(super) fn read(bytes: &[u8]) -> Journal {
        Journal::read_where(bytes, |_, _| true)
    }

    /// [`Journal::read`] for a move from `from` to `to`, where earlier ones may have gone to another
    /// folder: what they say of their destination (the copies under way, the new names, whether the
    /// settings followed) is not about `to`. A destination in the source folder is the same one
    /// wherever that is now.
    pub(super) fn read_for(bytes: &[u8], from: &Path, to: &Path) -> Journal {
        fn place<'a>(from: &Path, to: &'a Path) -> &'a Path {
            to.strip_prefix(from).unwrap_or(to)
        }
        Journal::read_where(bytes, |began, went| place(Path::new(began), Path::new(went)) == place(from, to))
    }

    /// The lines, those about a destination only after a [`Line::Start`] whose folders are `ours`.
    fn read_where(bytes: &[u8], ours: impl Fn(&str, &str) -> bool) -> Journal {
        let mut here = true;
        let mut journal = Journal {
            cut: bytes.last().is_some_and(|b| *b != b'\n'),
            ..Journal::default()
        };
        for line in bytes.split(|b| *b == b'\n') {
            match serde_json::from_slice(line) {
                Ok(Line::Start { from, to }) => {
                    here = ours(&from, &to);
                    if here {
                        journal.start();
                    } else {
                        // The next change here begins with a line of its own.
                        journal.started = false;
                    }
                }
                Ok(Line::Placing(_) | Line::Copying(_) | Line::Released(_) | Line::Renamed { .. } | Line::Settings) if !here => {}
                Ok(Line::Placing(path)) => {
                    journal.placing.insert(path);
                }
                Ok(Line::Copying(path)) => {
                    journal.copying.insert(path);
                }
                Ok(Line::Released(path)) => {
                    journal.copying.remove(&path);
                }
                Ok(Line::Kept(path)) => journal.keep(path, Why::Different),
                Ok(Line::KeptLink(path)) => journal.keep(path, Why::Link),
                Ok(Line::KeptHoldingLink(path)) => journal.keep(path, Why::HoldsLink),
                Ok(Line::Moved(name)) => {
                    journal.moved.insert(name);
                }
                Ok(Line::Renamed { from, to }) => {
                    journal.renamed.insert(from, to);
                }
                Ok(Line::Settings) => journal.settings = true,
                Ok(Line::Done) => journal.done = true,
                Err(_) => {}
            }
        }
        journal
    }

    fn start(&mut self) {
        self.started = true;
        self.settings = false;
        self.renamed.clear();
    }

    /// Entries were moved that the settings may still name at their old place.
    pub(super) fn open(&self) -> bool {
        self.started && !self.settings
    }

    fn keeps(&self, path: &str) -> bool {
        self.kept.iter().any(|(kept, _)| kept == path)
    }

    fn keep(&mut self, path: String, why: Why) {
        if !self.keeps(&path) {
            self.kept.push((path, why));
        }
    }

    /// The source entries that stay, in the order they were recorded.
    fn into_kept(self) -> Vec<Kept> {
        self.kept
            .into_iter()
            .map(|(entry, why)| Kept {
                entry: PathBuf::from(entry),
                why,
            })
            .collect()
    }
}

pub(super) fn key(relative: &Path) -> String {
    relative.to_string_lossy().into_owned()
}

/// Whether the file name of `path` is a game record's.
fn is_record(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sgf") || e.eq_ignore_ascii_case("gib"))
}

/// The copy of a folder in the local data root does not hold every name its source has: that
/// drive takes two of them for one (or changes one), so the folder cannot move as it is.
#[derive(Debug)]
struct Unholdable;

impl std::fmt::Display for Unholdable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the local data folder cannot hold every name of the folder")
    }
}

impl std::error::Error for Unholdable {}

/// Moves entries from one folder to another with [`Files`]: the `0.1.0` move ([`run`]), and the
/// arrangement with the rules of its own that [`Mover::arranging`] names.
pub(super) struct Mover<'a> {
    files: &'a dyn Files,
    from: &'a Path,
    to: &'a Path,
    /// The folder the entries go into: `to`, or one in it.
    pub(super) into: PathBuf,
    /// The save folder, relative to both folders: it moves only as a whole.
    save: Option<PathBuf>,
    /// Whatever has the name of an unfinished copy is taken for one. Only the `0.1.0` move does so:
    /// the journal a released version left may tell of none. Every other move removes only what its
    /// journal claims ([`Line::Copying`]), and copies under a free name.
    unclaimed_copies: bool,
    /// The arrangement ([`super::arrangement`]) moves, not the `0.1.0` move: a link that names its
    /// target relative to its own folder stays, the rest of its folder moves around it; the journal
    /// gets a [`Line::Start`] only with the first change; names are not checked beforehand, as two
    /// taken for one end as two copies or a kept source either way.
    pub(super) arranging: bool,
    /// A record whose name the destination has with another content goes beside it under a free
    /// name instead of staying.
    pub(super) both_records: bool,
    path: PathBuf,
    pub(super) journal: Journal,
    moved: Vec<String>,
    /// The source entries left in place in this start.
    pub(super) kept: Vec<Kept>,
    /// The copy under way, not in its place yet.
    under_way: Option<PathBuf>,
    /// The source files of the current entry that are durable at the destination, which go once
    /// the whole entry is done.
    copied: Vec<PathBuf>,
    /// The source folders of the current entry whose content went, innermost first.
    emptied: Vec<PathBuf>,
    /// The folders of the local data root that names of the current entry's copies went into, or
    /// lead through, since they were last made durable: each is made so before a source goes.
    unnamed: BTreeSet<PathBuf>,
    /// The current top-level entry, and whether its names were checked yet ([`Mover::check_names`]).
    top: Option<(PathBuf, Kind, bool)>,
    /// Both folders are on one volume ([`Files::volume`]): entries are renamed as they are and
    /// their names never checked. A rename refused for crossing volumes overrules it.
    pub(super) one_volume: bool,
}

impl<'a> Mover<'a> {
    pub(super) fn new(files: &'a dyn Files, from: &'a Path, to: &'a Path, path: PathBuf, journal: Journal) -> Mover<'a> {
        Mover {
            files,
            from,
            to,
            into: to.to_path_buf(),
            save: None,
            unclaimed_copies: false,
            arranging: false,
            both_records: false,
            path,
            journal,
            moved: Vec::new(),
            kept: Vec::new(),
            under_way: None,
            copied: Vec::new(),
            emptied: Vec::new(),
            unnamed: BTreeSet::new(),
            top: None,
            one_volume: false,
        }
    }

    /// Whether both folders are on one volume. Where either volume cannot be told, they are taken
    /// for two.
    pub(super) fn on_one_volume(&self) -> bool {
        matches!((self.files.volume(self.from), self.files.volume(self.to)), (Ok(a), Ok(b)) if a == b)
    }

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

    fn start(&mut self) -> io::Result<()> {
        let (from, to) = (key(self.from), key(self.to));
        self.record(&Line::Start { from, to })?;
        self.journal.start();
        Ok(())
    }

    /// Before a change of the arrangement: the journal says that the settings have to follow.
    fn begin(&mut self) -> io::Result<()> {
        if self.arranging && !self.journal.open() {
            self.start()?;
        }
        Ok(())
    }

    /// Records that the settings name everything in its place ([`Journal::open`]).
    pub(super) fn settings_follow(&mut self) -> io::Result<()> {
        self.record(&Line::Settings)?;
        self.journal.settings = true;
        Ok(())
    }

    /// The `0.1.0` move; `resources` is its resources directory, relative to both folders.
    fn all(&mut self, config_file: &Path, resources: &Path) -> io::Result<()> {
        self.make_root()?;
        // Decided once, before anything moves: on one volume every entry is renamed as it is.
        self.one_volume = self.on_one_volume();
        if !self.journal.started {
            self.start()?;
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
            // The move happens on Windows only: names compare as Windows compares them.
            if Storage::in_config_root(&text, Platform::Windows)
                || crate::formats::is_staged_name(&text)
                || self.journal.moved.contains(&text)
            {
                continue;
            }
            // An entry kept at an earlier start stays. Otherwise, across volumes, a folder holding
            // names the local data root's drive takes for one cannot go there as it is: it stays
            // whole ([`Unholdable`]); on one volume a rename takes it as it is, and nothing is checked.
            if self.journal.keeps(&text) {
                self.keep(&name, Why::Different)?;
            } else {
                self.whole(&name, kind)?;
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
                .filter_map(|(kept, _)| Path::new(kept).strip_prefix(resources).ok().map(Path::to_path_buf))
                .collect();
            self.files.store_resource_paths(config_file, &self.from.join(resources), &keep)?;
            self.settings_follow()?;
        }
        self.record(&Line::Done)
    }

    /// Moves the top-level entry `name` of kind `kind` with everything in it: its sources go once
    /// its copies and every name on the way to them are durable.
    pub(super) fn whole(&mut self, name: &Path, kind: Kind) -> io::Result<()> {
        self.top = Some((name.to_path_buf(), kind, false));
        match self.entry(name, kind) {
            Err(e) if e.get_ref().is_some_and(|e| e.is::<Unholdable>()) => {
                // Nothing of the source goes; what reached the destination stays a copy.
                self.copied.clear();
                self.emptied.clear();
                self.keep(name, Why::Different)?;
            }
            other => other?,
        }
        for dir in std::mem::take(&mut self.unnamed) {
            self.files.sync(&dir)?;
        }
        let copied = std::mem::take(&mut self.copied);
        let mut emptied = std::mem::take(&mut self.emptied);
        emptied.retain(|dir| !self.kept.iter().any(|kept| kept.entry.starts_with(dir)));
        if !copied.is_empty() || !emptied.is_empty() {
            self.begin()?;
        }
        for file in copied {
            self.files.remove_file(&self.from.join(file))?;
        }
        for dir in emptied {
            self.files.remove_dir(&self.from.join(dir))?;
        }
        Ok(())
    }

    /// After [`Mover::whole`] failed: forgets the entry, so that the next one can be moved, and
    /// removes the copy under way where that works (the next start takes it again otherwise).
    pub(super) fn give_up(&mut self) {
        self.copied.clear();
        self.emptied.clear();
        self.unnamed.clear();
        if let Some(partial) = self.under_way.take() {
            let _ = self.discard(&partial);
        }
    }

    /// Removes the copies an earlier start left unfinished, by the journal's claims.
    pub(super) fn take_back(&mut self) -> io::Result<()> {
        for copy in self.journal.copying.clone() {
            self.discard(&self.to.join(copy))?;
        }
        Ok(())
    }

    /// Removes the unfinished copy `partial`, if it is there, and gives up the claim to its name.
    fn discard(&mut self, partial: &Path) -> io::Result<()> {
        if let Some(kind) = self.files.kind(partial)? {
            self.remove(partial, kind)?;
        }
        self.release(partial)
    }

    /// The unfinished copy `partial` is gone: what gets its name from now on is not the mover's.
    fn release(&mut self, partial: &Path) -> io::Result<()> {
        let name = key(partial.strip_prefix(self.to).unwrap_or(partial));
        if self.journal.copying.contains(&name) {
            self.begin()?;
            self.record(&Line::Released(name.clone()))?;
            self.journal.copying.remove(&name);
        }
        Ok(())
    }

    fn target(&self, relative: &Path) -> PathBuf {
        self.into.join(relative)
    }

    /// Moves the source entry `relative` (a path relative to both folders) of kind `kind`.
    fn entry(&mut self, relative: &Path, kind: Kind) -> io::Result<()> {
        let (source, target) = (self.from.join(relative), self.target(relative));
        let mut placed = self.journal.placing.contains(&key(relative));
        if self.unclaimed_copies {
            // A copy left by an earlier start that had not reached its place is taken again.
            let partial = self.partial(relative);
            if let Some(partial_kind) = self.files.kind(&partial)? {
                self.remove(&partial, partial_kind)?;
                placed = false;
            }
        }
        let mut present = self.files.kind(&target)?;
        if let (true, Some(placed_kind)) = (placed, present) {
            // Placed at an earlier start, maybe not yet durable: its folders' names are made so
            // here, its files as they are compared with their sources below.
            self.sync_folders(&target, placed_kind)?;
            self.reach(&target);
        }
        if self.is_save(relative) && kind == Kind::Dir && present == Some(Kind::Dir) && !placed {
            if !self.files.list(&target)?.is_empty() {
                return self.keep(relative, Why::Different);
            }
            self.files.remove_dir(&target)?;
            present = None;
        }
        if self.arranging {
            match (kind, present) {
                (Kind::Link, None) if !self.one_volume || self.files.link_target(&source)?.is_relative() => {
                    return self.keep(relative, Why::Link);
                }
                (Kind::Dir, None) if self.one_volume && self.holds_relative_link(&source) => {
                    self.begin()?;
                    self.files.create_dir_all(&target)?;
                    return self.children(relative);
                }
                // One folder under two names: it is in its place, and each of its files would be
                // its own identical copy, and go.
                (Kind::Dir, Some(Kind::Dir)) if super::same_folder(&source, &target)? => return Ok(()),
                _ => {}
            }
        }
        match (kind, present) {
            (_, None) => self.put(relative, relative, kind),
            (Kind::Dir, Some(Kind::Dir)) => self.children(relative),
            (Kind::File, Some(Kind::File)) if self.files.digest(&source)? == self.files.digest(&target)? => {
                // Across volumes the file there may be another name's, taken for this one by that
                // drive.
                self.check_names()?;
                self.files.sync(&target)?;
                self.reach(&target);
                self.copied.push(relative.to_path_buf());
                Ok(())
            }
            (Kind::File, Some(_)) if self.both_records && is_record(relative) => self.beside(relative),
            _ => self.keep(relative, Why::Different),
        }
    }

    fn is_save(&self, relative: &Path) -> bool {
        self.save.as_deref() == Some(relative)
    }

    /// Puts the source entry `relative` at `to` (relative to [`Mover::into`]), where nothing is.
    fn put(&mut self, relative: &Path, to: &Path, kind: Kind) -> io::Result<()> {
        self.begin()?;
        match self.files.rename(&self.from.join(relative), &self.target(to)) {
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                self.one_volume = false;
                self.check_names()?;
                self.place(relative, to, kind)
            }
            other => other,
        }
    }

    /// Puts the source record `relative`, whose name the destination has with another content,
    /// beside that one as `<name> (2).<extension>`, `(3)`, …: the first name that neither folder
    /// has. One of them already holding its content is its copy, placed at an earlier start.
    fn beside(&mut self, relative: &Path) -> io::Result<()> {
        let digest = self.files.digest(&self.from.join(relative))?;
        let mut n = 2_u32;
        loop {
            let mut name = relative.file_stem().unwrap_or_default().to_os_string();
            name.push(format!(" ({n})"));
            if let Some(extension) = relative.extension() {
                name.push(".");
                name.push(extension);
            }
            let to = relative.with_file_name(name);
            let target = self.target(&to);
            let placed = match self.files.kind(&target)? {
                None if self.files.kind(&self.from.join(&to))?.is_none() => false,
                Some(Kind::File) if self.files.digest(&target)? == digest => true,
                _ => {
                    n += 1;
                    continue;
                }
            };
            self.begin()?;
            let (from, renamed) = (key(relative), key(&to));
            self.record(&Line::Renamed { from: from.clone(), to: renamed.clone() })?;
            self.journal.renamed.insert(from, renamed);
            if !placed {
                return self.put(relative, &to, Kind::File);
            }
            self.files.sync(&target)?;
            self.reach(&target);
            self.copied.push(relative.to_path_buf());
            return Ok(());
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

    /// The source entry `relative` stays where it is, for `why`.
    fn keep(&mut self, relative: &Path, why: Why) -> io::Result<()> {
        let name = key(relative);
        if !self.journal.keeps(&name) {
            self.record(&match why {
                Why::Different => Line::Kept(name.clone()),
                Why::Link => Line::KeptLink(name.clone()),
                Why::HoldsLink => Line::KeptHoldingLink(name.clone()),
            })?;
            self.journal.keep(name, why);
        }
        self.kept.push(Kept {
            entry: relative.to_path_buf(),
            why,
        });
        Ok(())
    }

    /// Where the copy of `relative` across volumes is made, when that name is free.
    fn partial(&self, relative: &Path) -> PathBuf {
        let mut name = self.target(relative).into_os_string();
        name.push(PARTIAL);
        PathBuf::from(name)
    }

    /// Takes a name for the copy of `relative` across volumes: [`Mover::partial`], or, as something
    /// that is not the mover's may have it, the first free one of `… (2)`, `… (3)`, …; the journal
    /// claims it before anything is there.
    fn claim(&mut self, relative: &Path) -> io::Result<PathBuf> {
        let first = self.partial(relative);
        if self.unclaimed_copies {
            return Ok(first);
        }
        let mut partial = first.clone();
        let mut n = 2_u32;
        while self.files.kind(&partial)?.is_some() {
            let mut name = first.clone().into_os_string();
            name.push(format!(" ({n})"));
            partial = PathBuf::from(name);
            n += 1;
        }
        let name = key(partial.strip_prefix(self.to).unwrap_or(&partial));
        self.record(&Line::Copying(name.clone()))?;
        self.journal.copying.insert(name);
        Ok(partial)
    }

    /// Copies the source entry `relative` across volumes beside its destination `to`, checks it,
    /// makes it durable, and renames it into place; a link, or the save folder holding one, stays.
    fn place(&mut self, relative: &Path, to: &Path, kind: Kind) -> io::Result<()> {
        if kind == Kind::Link {
            return self.keep(relative, Why::Link);
        }
        if self.is_save(relative) && kind == Kind::Dir && self.holds_link(&self.from.join(relative))? {
            return self.keep(relative, Why::HoldsLink);
        }
        let partial = self.claim(to)?;
        self.under_way = Some(partial.clone());
        let (copied, emptied) = (self.copied.len(), self.emptied.len());
        let held = match self.copy(relative, &partial, kind) {
            Ok(()) => kind != Kind::Dir || self.holds_every_name(&self.from.join(relative), &partial)?,
            // Two names of the source went to one place in the copy, one a file and one a folder.
            Err(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::IsADirectory | ErrorKind::NotADirectory) => false,
            Err(e) => return Err(e),
        };
        if !held {
            self.discard(&partial)?;
            self.under_way = None;
            self.copied.truncate(copied);
            self.emptied.truncate(emptied);
            return Err(io::Error::other(Unholdable));
        }
        self.record(&Line::Placing(key(to)))?;
        self.journal.placing.insert(key(to));
        let target = self.target(to);
        self.files.rename(&partial, &target)?;
        self.under_way = None;
        self.reach(&target);
        self.release(&partial)
    }

    /// Whether the copy `copy` of the source folder `source` holds each of its names (but its
    /// links, which stay) exactly as the source has it, at every depth: a drive that takes two of
    /// them for one, or changes a name, does not.
    fn holds_every_name(&self, source: &Path, copy: &Path) -> io::Result<bool> {
        let mut want: Vec<(OsString, Kind)> = self.files.list(source)?.into_iter().filter(|(_, kind)| *kind != Kind::Link).collect();
        let mut have = self.files.list(copy)?;
        want.sort();
        have.sort();
        if want != have {
            return Ok(false);
        }
        for (name, kind) in &want {
            if *kind == Kind::Dir && !self.holds_every_name(&source.join(name), &copy.join(name))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Copies the source entry `relative` of kind `kind` to `to`, each file checked and made
    /// durable, each folder made durable after its content; a link in it stays where it is.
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
                self.files.sync(to)?;
                self.copied.push(relative.to_path_buf());
            }
            Kind::Dir => {
                self.files.create_dir_all(to)?;
                let mut entries = self.files.list(&source)?;
                entries.sort();
                for (name, kind) in entries {
                    self.copy(&relative.join(&name), &to.join(&name), kind)?;
                }
                self.files.sync(to)?;
                self.emptied.push(relative.to_path_buf());
            }
            Kind::Link => self.keep(relative, Why::Link)?,
        }
        Ok(())
    }

    /// Across volumes, before anything of the current top-level entry is put in the local data
    /// root (once per entry): a folder holding two names the local drive may take for one
    /// ([`Mover::holds_one_name_twice`]) cannot go there as it is ([`Unholdable`]). On one volume
    /// nothing is checked.
    fn check_names(&mut self) -> io::Result<()> {
        let Some((top, kind, checked)) = self.top.as_mut().filter(|_| !self.one_volume && !self.arranging) else { return Ok(()) };
        if std::mem::replace(checked, true) || *kind != Kind::Dir {
            return Ok(());
        }
        let top = self.from.join(top.clone());
        if self.holds_one_name_twice(&top)? {
            return Err(io::Error::other(Unholdable));
        }
        Ok(())
    }

    /// Whether the source folder `dir`, or a folder in it (links not followed), holds two names
    /// that Windows takes for one ([`Platform::same_name`]), or that are one in lowercase (as
    /// NTFS's uppercase table takes U+1F80 and U+1F88 for one): when in doubt, one.
    fn holds_one_name_twice(&self, dir: &Path) -> io::Result<bool> {
        let entries = self.files.list(dir)?;
        for (i, (name, kind)) in entries.iter().enumerate() {
            let text = name.to_string_lossy();
            let one = |other: &OsString| {
                let other = other.to_string_lossy();
                Platform::Windows.same_name(&other, &text) || other.to_lowercase() == text.to_lowercase()
            };
            if entries[..i].iter().any(|(other, _)| one(other)) || (*kind == Kind::Dir && self.holds_one_name_twice(&dir.join(name))?) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the source folder `dir` has a link at any depth.
    fn holds_link(&self, dir: &Path) -> io::Result<bool> {
        for (name, kind) in self.files.list(dir)? {
            let found = match kind {
                Kind::Link => true,
                Kind::Dir => self.holds_link(&dir.join(name))?,
                Kind::File => false,
            };
            if found {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the source folder `dir` has, at any depth, a link that names its target relative to
    /// the link's own folder, which a rename of `dir` would break. A folder that cannot be listed
    /// is renamed as it is.
    fn holds_relative_link(&self, dir: &Path) -> bool {
        self.files.list(dir).is_ok_and(|entries| {
            entries.into_iter().any(|(name, kind)| match kind {
                Kind::Link => self.files.link_target(&dir.join(name)).is_ok_and(|target| target.is_relative()),
                Kind::Dir => self.holds_relative_link(&dir.join(name)),
                Kind::File => false,
            })
        })
    }

    /// Makes the names in the folder `path` and in every folder below it durable.
    fn sync_folders(&self, path: &Path, kind: Kind) -> io::Result<()> {
        if kind != Kind::Dir {
            return Ok(());
        }
        for (name, kind) in self.files.list(path)? {
            self.sync_folders(&path.join(name), kind)?;
        }
        self.files.sync(path)
    }

    /// Makes the name of `path` in its folder durable.
    fn sync_parent(&self, path: &Path) -> io::Result<()> {
        match path.parent() {
            Some(parent) => self.files.sync(parent),
            None => Ok(()),
        }
    }

    /// Notes that the names on the way from the local data root to `path` must be made durable
    /// before a source goes: the folder holding `path` and each folder above it up to the root.
    fn reach(&mut self, path: &Path) {
        for dir in path.ancestors().skip(1).take_while(|dir| dir.starts_with(self.to)) {
            // A folder noted already has the folders above it noted too.
            if !self.unnamed.insert(dir.to_path_buf()) {
                break;
            }
        }
    }

    /// Makes the local data root and its name in the system's folder durable: at every start, as
    /// an earlier start may have ended after making it.
    pub(super) fn make_root(&self) -> io::Result<()> {
        self.files.create_dir_all(self.to)?;
        self.sync_parent(self.to)
    }

    /// Removes the copy `path` of kind `kind` this move left unfinished.
    fn remove(&self, path: &Path, kind: Kind) -> io::Result<()> {
        match kind {
            Kind::File | Kind::Link => self.files.remove_file(path),
            Kind::Dir => {
                for (name, kind) in self.files.list(path)? {
                    self.remove(&path.join(name), kind)?;
                }
                self.files.remove_dir(path)
            }
        }
    }
}

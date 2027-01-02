//! The import's choice to copy the Java engine files: the engine programs, weights and engine
//! configs that imported engines (and a customized local 精析 command) use from the Java work
//! directory or the given Java program folder (the two roots) come into this product's resources
//! directory, so the engines keep working once the Java program is gone. Where a file really is,
//! links and `..` resolved, decides whether it is in the roots (themselves taken as they really
//! are): files outside them, also through a link in them, keep their paths and are not copied;
//! the Java files are only read.
//!
//! [`plan`] fixes source identities, fingerprints, destinations and command references together.
//! Programs bring their dependencies, weights share by content, configs share by source only.
//! Staging verifies the preview while copying. Publication is create-only under the import lock;
//! files and provenance are undone together unless the workbench saves the settings.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use super::{JavaSource, MappedEngine};
use crate::engine::command_line::launch_file_option;
use crate::engine::gtp::split_command;
use crate::engine::ikatago;
use crate::resources::{Catalog, ResourceError, ResourceResult, ResourceStore};
use crate::storage::location::Folder;

use crate::api::{ImportEngineView, ImportFileKind, ImportFileView};

mod planning;
pub use planning::{plan, ConfigInputs, CopyPlan};
pub(crate) use planning::{plan_with_configs, receipts_after_copy};
use planning::{guard, Stamp};
/// The folder of the resources directory holding what Java imports copy.
const IMPORT_DIR: &str = crate::storage::folder::JAVA_IMPORT;
/// The file in [`IMPORT_DIR`] an import holds locked while it puts its files in place.
const LOCK_FILE: &str = ".lock";
/// Shared libraries an engine program right in a Java root loads from beside it.
const LIBRARY_ENDINGS: [&str; 3] = [".dll", ".dylib", ".so"];
/// Options whose value is a weight file (`FILE_PATH_OPTIONS`).
const WEIGHT_OPTIONS: [&str; 4] = ["model", "human-model", "analysis-model", "evaluation-model"];

/// The index [`EngineFiles`] and [`Committed`] give the customized local 精析 command
/// (`ui.analysis-engine-command`), besides the Java indexes of the engines.
pub const ANALYSIS_COMMAND: usize = usize::MAX;
/// Stable entry key for the customized local analysis command.
pub const ANALYSIS_COMMAND_ID: &str = "analysis-command";

static NEXT_STAGE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Program { whole: bool },
    Weight,
    Config,
    Certificate,
}

impl Role {
    fn kind(self) -> ImportFileKind {
        match self {
            Self::Program { .. } => ImportFileKind::Program,
            Self::Weight => ImportFileKind::Weight,
            Self::Config => ImportFileKind::Config,
            Self::Certificate => ImportFileKind::Certificate,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct JavaFile {
    /// Where the file really is.
    path: PathBuf,
    /// Stable within the survey, including distinct hard-link names.
    identity: usize,
    /// The paths the command names it by.
    names: Vec<PathBuf>,
    /// The file name to start this program by, when it is not the file's own: the launcher reads
    /// what a command means from its program's name.
    launch: Option<OsString>,
    role: Role,
    inside: bool,
}

/// The two roots: where they really are, and (to tell from a link's target alone that it leads
/// out of them) also as given.
#[derive(Clone, Debug, Default, PartialEq)]
struct Roots {
    real: Vec<PathBuf>,
    named: Vec<PathBuf>,
}

impl Roots {
    fn new(given: &[&Path]) -> Roots {
        let real: Vec<PathBuf> = given.iter().filter_map(|r| fs::canonicalize(r).ok()).collect();
        let mut named: Vec<PathBuf> = real.iter().map(|r| lexical(r)).chain(given.iter().map(|r| lexical(r))).collect();
        named.dedup();
        Roots { real, named }
    }

    /// Where the file `path` names really is, with its metadata, when that is in the roots.
    fn file(&self, path: &Path) -> Option<(PathBuf, fs::Metadata)> {
        let real = fs::canonicalize(path).ok()?;
        if !self.real.iter().any(|r| real.starts_with(r)) {
            return None;
        }
        let meta = fs::metadata(&real).ok().filter(fs::Metadata::is_file)?;
        Some((real, meta))
    }

    /// The same for the link `link`; a target that does not even name a place in the roots is
    /// not looked at.
    fn link(&self, link: &Path) -> Option<(PathBuf, fs::Metadata)> {
        let target = lexical(&link.parent()?.join(fs::read_link(link).ok()?));
        if !self.named.iter().any(|r| target.starts_with(r)) {
            return None;
        }
        self.file(link)
    }
}

/// `path` with `.` and `..` taken as written and Windows' verbatim prefixes (`\\?\C:`,
/// `\\?\UNC\…`) in their plain form, to compare paths without reading the disk.
fn lexical(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => match p.kind() {
                Prefix::VerbatimDisk(d) => out.push(format!("{}:", d as char)),
                Prefix::VerbatimUNC(server, share) => {
                    let mut plain = std::ffi::OsString::from(r"\\");
                    plain.push(server);
                    plain.push(r"\");
                    plain.push(share);
                    out.push(plain);
                }
                _ => out.push(c),
            },
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            _ => out.push(c),
        }
    }
    out
}

/// Files named by each local engine, by Java index, and
/// those of the customized local 精析 command under [`ANALYSIS_COMMAND`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineFiles {
    engines: Vec<(usize, Vec<JavaFile>)>,
    roots: Roots,
    settings: Option<(PathBuf, PathBuf, Stamp)>,
    /// The engine commands that carry a password, those an SSH host runs too.
    logins: BTreeMap<usize, Login>,
    /// Physical identities of the source's named configs, including unchecked
    /// rows. A split alias cannot claim a different file's active destination.
    config_nodes: std::collections::BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Login {
    /// With the placeholder for the password.
    command: String,
    remote: bool,
}

impl Login {
    fn of(command: &str, remote: bool) -> Option<Login> {
        Some(Login { command: ikatago::login(command)?, remote })
    }
}

impl EngineFiles {
    pub(crate) fn same_settings(&self, next: &Self) -> bool {
        self.settings.is_some() && self.settings == next.settings
    }

    // Survey-local identity numbers depend on which other rows were present. Match the
    // resolved launch targets themselves, including a link whose spelling did not change.
    pub(crate) fn same_targets(&self, index: usize, old: &Self, previous: usize) -> bool {
        fn targets(files: &EngineFiles, index: usize) -> impl Iterator<Item = (&Path, &[PathBuf])> {
            files.engines.iter().find(|(i, _)| *i == index).into_iter()
                .flat_map(|(_, refs)| refs).map(|f| (f.path.as_path(), f.names.as_slice()))
        }
        targets(self, index).eq(targets(old, previous))
    }

    /// Whether the engine of Java index `index` (or [`ANALYSIS_COMMAND`]) uses files in the Java
    /// folders.
    pub fn uses_java_folders(&self, index: usize) -> bool {
        self.engines.iter().any(|(i, files)| *i == index && files.iter().any(|file| file.inside))
    }
}

/// The files each local engine of `engines`, and the local 精析 command `analysis` (given when it
/// is customized and runs here), name locally. Keep external references for the report only.
pub(super) fn survey(source: &JavaSource, engines: &[MappedEngine], analysis: Option<&str>) -> EngineFiles {
    let commands = engines
        .iter()
        .filter(|m| m.profile.ssh.is_none() && m.profile.cloud.is_none())
        .map(|m| (m.java_index, m.profile.command.as_str()))
        .chain(analysis.map(|c| (ANALYSIS_COMMAND, c)));
    let mut files = survey_local(source, commands);
    files.logins.extend(engines.iter().filter(|m| m.profile.ssh.is_some())
        .filter_map(|m| Some((m.java_index, Login::of(&m.profile.command, true)?))));
    files
}

pub(super) fn survey_local<'a>(source: &JavaSource, commands: impl Iterator<Item = (usize, &'a str)>) -> EngineFiles {
    let given: Vec<&Path> = [Some(source.config_dir.as_path()), source.program_dir.as_deref()].into_iter().flatten().collect();
    let roots = Roots::new(&given);
    let mut out = Vec::new();
    let mut logins = BTreeMap::new();
    let mut config_nodes = std::collections::BTreeSet::new();
    let mut identities = std::collections::HashMap::new();
    let mut ids = std::collections::HashMap::new();
    for (index, command) in commands {
        if index != ANALYSIS_COMMAND { logins.extend(Login::of(command, false).map(|login| (index, login))); }
        let mut files = command_files(command, &roots);
        for file in &mut files {
            let next = ids.len();
            file.identity = *ids.entry(file.path.clone()).or_insert_with(|| {
                if file.inside && file.role == Role::Config {
                    if let Some(node) = planning::config_node(&file.path) { config_nodes.insert(node); }
                }
                same_file::Handle::from_path(&file.path).map(|handle| *identities.entry(handle).or_insert(next)).unwrap_or(next)
            });
        }
        if !files.is_empty() {
            out.push((index, files));
        }
    }
    let config = source.config_dir.join(super::CONFIG_FILE);
    let settings = fs::canonicalize(&config).ok().and_then(|real| {
        let stamp = Stamp::read(&real).ok()?;
        Some((config, real, stamp))
    });
    EngineFiles { engines: out, roots, settings, logins, config_nodes }
}

/// The name a copy of the program `real` has to keep for a command that starts it as `name`.
fn launch_name(name: &Path, real: &Path, tokens: &[String]) -> Option<OsString> {
    let (name, real) = (name.file_name()?, real.file_name()?);
    let client = |name: &OsStr| ikatago::is_ikatago_program(&name.to_string_lossy());
    // The one exception: a client started under another name is an iKataGo command only by its
    // file's name, which keeps the command's password out of the settings.
    let hidden = !client(name) && client(real) && tokens.iter().any(|t| t == "--password");
    (name != real && !hidden).then(|| name.to_owned())
}

fn command_files(command: &str, roots: &Roots) -> Vec<JavaFile> {
    if crate::engine::ssh::is_external_ssh(command) { return Vec::new(); }
    let tokens = split_command(command.trim());
    let mut files: Vec<JavaFile> = Vec::new();
    // The program (no option), then every option's value.
    let named = tokens.first().map(|p| (None, p.as_str())).into_iter().chain(tokens.iter().enumerate().skip(1).filter_map(|(i, arg)| {
        let (option, inline) = launch_file_option(&tokens[0], arg)?;
        let value = inline.or_else(|| tokens.get(i + 1).map(String::as_str))?;
        Some((Some(option.trim_start_matches('-')), value))
    }));
    for (option, name) in named {
        let name = Path::new(name);
        let program = match option {
            None | Some("jar") => true,
            Some(o) if matches!(o, "config" | "cacerts") || WEIGHT_OPTIONS.contains(&o) => false,
            Some(_) => continue,
        };
        if !name.is_absolute() {
            continue;
        }
        let Ok(path) = fs::canonicalize(name) else { continue };
        let inside = roots.real.iter().any(|root| path.starts_with(root));
        if !path.is_file() {
            continue;
        }
        if let Some(file) = files.iter_mut().find(|f| f.path == path && (f.role == Role::Certificate) == (option == Some("cacerts"))) {
            if !file.names.iter().any(|n| n == name) {
                file.names.push(name.to_path_buf());
            }
            continue;
        }
        let role = if program {
            Role::Program { whole: !roots.real.iter().any(|r| path.parent() == Some(r.as_path())) }
        } else if option == Some("cacerts") {
            Role::Certificate
        } else if option == Some("config") {
            Role::Config
        } else {
            Role::Weight
        };
        let launch = if option.is_none() { launch_name(name, &path, &tokens) } else { None };
        files.push(JavaFile { path, identity: 0, names: vec![name.to_path_buf()], launch, role, inside });
    }
    files
}

fn library(name: &OsStr) -> bool {
    let lower = name.to_string_lossy().to_lowercase();
    LIBRARY_ENDINGS.iter().any(|e| lower.ends_with(e) || lower.contains(&format!("{e}.")))
}

/// The files of `folder` (relative paths), sorted: every file below it, or
/// with `only` those programs and the libraries beside them. Linked folders are not followed; a
/// linked file is listed only when it really is a file in `roots`.
fn folder_files(folder: &Path, only: Option<&[PathBuf]>, roots: &Roots) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in fs::read_dir(folder.join(&rel))? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let child = rel.join(&name);
            let kind = entry.file_type()?;
            if kind.is_symlink() && roots.real.is_empty() {
                // A destination with extra links is not an unchanged program folder.
                return Err(std::io::Error::other(changed()));
            }
            if kind.is_dir() {
                if planning::linked(&fs::symlink_metadata(&path)?) {
                    return Err(std::io::Error::other(changed()));
                }
                if only.is_none() {
                    stack.push(child);
                }
                continue;
            }
            let meta = if kind.is_symlink() {
                let Some((_, meta)) = roots.link(&path) else { continue };
                meta
            } else {
                fs::metadata(&path)?
            };
            if !meta.is_file() {
                continue;
            }
            if only.is_some_and(|programs| !programs.contains(&path) && !library(&name)) { continue; }
            out.push(child);
        }
    }
    out.sort();
    Ok(out)
}

/// The refusal when a file the plan was made from is not as it was: nothing was put in place.
fn changed() -> ResourceError {
    ResourceError::Invalid("the engine files changed since the import was previewed; preview it again".into())
}

/// The copies made in the staging folder; dropping it removes them.
#[derive(Debug)]
pub struct Staged {
    pub(crate) job: Option<std::sync::Arc<AtomicBool>>,
    plan: CopyPlan,
    dir: PathBuf,
    owner: same_file::Handle,
    staged_files: Vec<(usize, Stamp)>,
    /// The folders above `dir` the staging created, outermost first.
    made: Vec<PathBuf>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        // Empty once committed: `commit` takes the folder over.
        if !self.dir.as_os_str().is_empty() && self.owns_staging() {
            let _ = fs::remove_dir_all(&self.dir);
            remove_empty(&self.made);
        }
    }
}

/// Creates `dir`, which is in `folder`, with its missing parents; the folders it created,
/// outermost first.
fn make_dirs(folder: &Folder, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let missing: Vec<PathBuf> = dir.ancestors().take_while(|d| !d.exists()).map(Path::to_path_buf).collect();
    folder.make_dir(dir)?;
    Ok(missing.into_iter().rev().collect())
}

/// Removes the folders `made` (outermost first) that are empty, innermost first.
fn remove_empty(made: &[PathBuf]) {
    for dir in made.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
}

/// Creates a new staging folder in `parent` (with its missing parents, returned outermost first):
/// a name in use is never taken, as whatever is there is not this import's.
fn new_staging(folder: &Folder, parent: &Path) -> std::io::Result<(PathBuf, Vec<PathBuf>)> {
    let made = make_dirs(folder, parent)?;
    loop {
        let dir = parent.join(format!(".staging-{}-{}", std::process::id(), NEXT_STAGE.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((dir, made)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                remove_empty(&made);
                return Err(e);
            }
        }
    }
}

/// The SHA-256 of the file at `path`, read until `cancel` is set.
fn hash_file(path: &Path, cancel: &AtomicBool) -> ResourceResult<String> {
    let mut input = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        crate::resources::check_cancel(cancel)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            return Ok(format!("{:x}", hasher.finalize()));
        }
        hasher.update(&buffer[..n]);
    }
}

impl CopyPlan {
    /// Copy to a private staging directory and verify even the sources of reused files.
    pub fn stage(self, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> ResourceResult<Staged> {
        self.stage_named(cancel, |_, done, total| progress(done, total))
    }

    pub(crate) fn stage_named(self, cancel: &AtomicBool, mut progress: impl FnMut(&str, u64, u64)) -> ResourceResult<Staged> {
        crate::resources::check_cancel(cancel)?;
        self.validate()?;
        let (dir, made) = new_staging(&self.folder, &self.root.join(IMPORT_DIR))?;
        let total = self.bytes;
        let owner = match same_file::Handle::from_path(&dir) {
            Ok(owner) => owner,
            Err(e) => {
                let _ = fs::remove_dir(&dir);
                remove_empty(&made);
                return Err(e.into());
            }
        };
        let mut staged = Staged { plan: self, dir, made, owner, staged_files: Vec::new(), job: None };
        planning::require_space(&staged.dir, total)?;
        let mut done = 0;
        for (i, item) in staged.plan.items.iter().enumerate() {
            if !staged.owns_staging() { return Err(changed()); }
            item.check_source()?;
            let name = crate::sanitize::sanitize(&item.real.file_name().unwrap_or_default().to_string_lossy());
            let digest = if item.reuse || item.restore_from.is_some() {
                progress(&name, done, total);
                let local = item.restore_from.as_ref().unwrap_or(&item.target);
                if hash_file(local, cancel)? != item.local_digest() {
                    return Err(changed());
                }
                hash_file(&item.real, cancel)?
            } else {
                let mut hasher = Sha256::new();
                let path = staged.dir.join(i.to_string());
                copy(&item.real, &path, cancel, &mut |n| {
                    done += n;
                    progress(&name, done, total);
                }, &mut hasher)?;
                staged.staged_files.push((i, Stamp::read(&path)?));
                format!("{:x}", hasher.finalize())
            };
            if digest != item.digest {
                return Err(changed());
            }
        }
        crate::resources::check_cancel(cancel)?;
        Ok(staged)
    }
}

/// Copies `source` to the new file `target` with its permissions and modified time, counting
/// the bytes and feeding `hasher`.
fn copy(source: &Path, target: &Path, cancel: &AtomicBool, tick: &mut impl FnMut(u64), hasher: &mut Sha256) -> ResourceResult<()> {
    let mut input = fs::File::open(source)?;
    let meta = input.metadata()?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(target)?;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        crate::resources::check_cancel(cancel)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        hasher.update(&buffer[..n]);
        tick(n as u64);
    }
    output.set_permissions(meta.permissions())?;
    if let Ok(modified) = meta.modified() {
        output.set_modified(modified)?;
    }
    output.sync_all()?;
    Ok(())
}

/// The resources directory's import lock ([`LOCK_FILE`]), held by one import at a time, in any
/// process, from putting its files in place until it keeps or takes them back. The holder
/// removes the file before letting go, so a lock taken on a file that is no longer there is no
/// lock: such a taker refuses as when the lock is held.
#[derive(Debug)]
pub(crate) struct ImportLock {
    path: PathBuf,
    file: Option<fs::File>,
    made: Vec<PathBuf>,
}

impl ImportLock {
    /// Even a list-only append competes with placement. It has no staging object to
    /// create the lock directory or take back empty parents after a failed write.
    pub(crate) fn for_settings(store: &ResourceStore) -> ResourceResult<Self> {
        let dir = store.root().join(IMPORT_DIR);
        guard(store.root(), &dir)?;
        let made = make_dirs(store.folder(), &dir)?;
        let mut lock = Self::take(&dir).inspect_err(|_| remove_empty(&made))?;
        lock.made = made;
        Ok(lock)
    }

    fn take(dir: &Path) -> ResourceResult<Self> {
        let busy = || ResourceError::Invalid("another import is putting engine files in place; try again".into());
        let path = dir.join(LOCK_FILE);
        guard(dir, &path)?;
        let file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(busy()),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        if file.metadata()?.len() != 0 || !same_file(&file, &path) {
            return Err(busy());
        }
        Ok(Self { path, file: Some(file), made: Vec::new() })
    }
}

impl Drop for ImportLock {
    fn drop(&mut self) {
        // Unlink while held, then close the handle before removing empty parents:
        // Windows finishes deleting the file when the last handle is closed.
        if let Some(file) = self.file.take() {
            if same_file(&file, &self.path) { let _ = fs::remove_file(&self.path); }
        }
        remove_empty(&self.made);
    }
}

/// Whether `path` still names the open file `file`.
#[cfg(unix)]
fn same_file(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Whether `path` still names the open file `file`: on Windows a removed file that is still open
/// cannot be opened or read through its path until every handle is closed.
#[cfg(not(unix))]
fn same_file(_: &fs::File, path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

/// One step of putting staged files in place, and how to take it back.
#[derive(Debug)]
enum Undo {
    Remove(PathBuf),
    RemoveEmpty(PathBuf),
}

/// Creates `dir` with its missing parents, to be removed again on undo.
fn make_dirs_undone(folder: &Folder, dir: &Path, undo: &mut Vec<Undo>) -> std::io::Result<()> {
    undo.extend(make_dirs(folder, dir)?.into_iter().map(Undo::RemoveEmpty));
    Ok(())
}

/// Dropping before [`Self::keep`] removes just this import's additions, under the lock.
#[derive(Debug)]
pub struct Committed {
    pub(crate) receipt: String,
    staging: PathBuf,
    /// The folders above the staging folder its staging created, outermost first.
    made: Vec<PathBuf>,
    undo: Vec<Undo>,
    /// Held until the files are kept or taken back.
    lock: Option<ImportLock>,
    plan: CopyPlan,
}

impl Staged {
    pub(crate) fn restores(&self) -> bool { self.plan.restores() }

    pub(crate) fn current_configs(&self, config: &crate::settings::Config) -> bool { self.plan.current_configs(config) }

    fn owns_staging(&self) -> bool {
        guard(&self.plan.root, &self.dir).is_ok()
            && same_file::Handle::from_path(&self.dir).is_ok_and(|current| current == self.owner)
    }

    /// The bytes staged.
    pub fn bytes(&self) -> u64 {
        self.plan.bytes
    }

    pub(crate) fn bind_entries(&mut self, entries: Vec<(usize, String)>) -> bool {
        if !self.plan.entries.iter().map(|e| e.0).eq(entries.iter().map(|e| e.0)) { return false; }
        self.plan.entries = entries;
        true
    }

    pub(crate) fn matches(&self, engines: &[(usize, String)]) -> bool {
        self.plan.entries == engines
    }

    pub(crate) fn plan(&self) -> &CopyPlan { &self.plan }

    pub fn commit(mut self, store: &ResourceStore, catalog: &Catalog) -> ResourceResult<Committed> {
        if store.root() != self.plan.root || !self.owns_staging() {
            return Err(changed());
        }
        let parent = store.root().join(IMPORT_DIR);
        guard(store.root(), &parent)?;
        let lock = ImportLock::take(&parent)?;
        self.plan.validate()?;
        for (i, stamp) in &self.staged_files {
            if Stamp::read(&self.dir.join(i.to_string()))? != *stamp { return Err(changed()); }
        }
        let mut done = Committed {
            receipt: String::new(),
            staging: std::mem::take(&mut self.dir),
            made: std::mem::take(&mut self.made),
            undo: Vec::new(),
            lock: Some(lock),
            plan: std::mem::take(&mut self.plan),
        };
        for dir in &done.plan.new_dirs {
            make_dirs_undone(store.folder(), dir.parent().unwrap(), &mut done.undo)?;
            fs::create_dir(dir)?;
            done.undo.push(Undo::RemoveEmpty(dir.clone()));
        }
        for (i, item) in done.plan.items.iter().enumerate().filter(|(_, item)| !item.reuse) {
            let path = &item.target;
            let staged = done.staging.join(i.to_string());
            guard(store.root(), &staged)?;
            guard(store.root(), path)?;
            make_dirs_undone(store.folder(), path.parent().unwrap(), &mut done.undo)?;
            if let Some(alias) = &item.restore_from {
                guard(store.root(), alias)?;
                crate::resources::hard_link(alias, path)?;
            } else if path.parent() == Some(store.weights_dir().as_path()) {
                let receipt = store.add_weight(catalog, &staged, path, item.digest.clone())?;
                done.undo.push(Undo::Remove(receipt));
            } else {
                crate::resources::place_new(&staged, path, None)?;
            }
            done.undo.push(Undo::Remove(path.clone()));
        }
        for link in done.plan.links.iter().filter(|link| !link.reuse) {
            let file = done.plan.destination(&link.real).ok_or_else(changed)?;
            guard(store.root(), &file.target)?;
            guard(store.root(), &link.target)?;
            make_dirs_undone(store.folder(), link.target.parent().unwrap(), &mut done.undo)?;
            crate::resources::hard_link(&file.target, &link.target)?;
            done.undo.push(Undo::Remove(link.target.clone()));
        }
        let (record, bytes) = done.plan.record()?;
        done.receipt = record.file_stem().unwrap().to_string_lossy().into_owned();
        guard(store.root(), &record)?;
        if !record.try_exists()? {
            make_dirs_undone(store.folder(), record.parent().unwrap(), &mut done.undo)?;
            let staged = done.staging.join("record");
            let mut file = fs::File::create_new(&staged)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            crate::resources::place_new(&staged, &record, None)?;
            done.undo.push(Undo::Remove(record));
        } else if fs::read(record)? != bytes {
            return Err(changed());
        }
        Ok(done)
    }
}

impl Drop for Committed {
    fn drop(&mut self) {
        for undo in self.undo.drain(..).rev() {
            let (Undo::Remove(path) | Undo::RemoveEmpty(path)) = &undo;
            if guard(&self.plan.root, path).is_err() { continue; }
            let _ = match undo {
                Undo::Remove(path) => fs::remove_file(path),
                Undo::RemoveEmpty(path) => fs::remove_dir(path),
            };
        }
        if guard(&self.plan.root, &self.staging).is_ok() {
            let _ = fs::remove_dir_all(&self.staging);
        }
        // Let go only once everything is kept or taken back; then the folders made for it go
        // when empty (the lock file is no longer in them).
        drop(self.lock.take());
        remove_empty(&self.made);
    }
}

impl Committed {
    /// Keeps the files in place.
    pub fn keep(mut self) {
        self.undo.clear();
    }

    /// Whether the engine of Java index `index` (or [`ANALYSIS_COMMAND`]) uses copies.
    pub fn copied(&self, index: usize) -> bool {
        self.plan.references(index).any(|copied| copied)
    }

    /// Whether that engine still names files in the Java folders, beside any copies.
    pub fn keeps_originals(&self, index: usize) -> bool {
        self.plan.references(index).any(|copied| !copied)
    }

    pub(crate) fn complete_configs(&mut self, config: &crate::settings::Config) {
        self.plan.complete_configs(config);
    }

    pub(crate) fn describe_selected(&self, rows: &mut [crate::api::JavaEngineRow]) {
        self.plan.files.describe_selected(rows, Some(&self.plan));
    }
    pub(crate) fn describe(&self, engines: &mut [ImportEngineView]) -> Vec<ImportFileView> {
        self.plan.files.describe(engines, Some(&self.plan))
    }

    /// The command of the engine of Java index `index` (or the 精析 command, [`ANALYSIS_COMMAND`])
    /// using the copies.
    pub fn rewrite(&self, index: usize, command: &str) -> Option<String> { self.plan.rewrite(index, command) }
}

impl CopyPlan {
    /// For each file in the Java folders that command names, whether it becomes a copy.
    fn references(&self, index: usize) -> impl Iterator<Item = bool> + '_ {
        self.files.engines.iter().filter(move |(i, _)| *i == index).flat_map(|(_, files)| files)
            .filter(|f| f.inside).map(|f| self.reference(f).is_some())
    }

    /// Equal text in unrelated arguments is not a reference.
    fn rewrite(&self, index: usize, command: &str) -> Option<String> {
        if !self.references(index).any(|copied| copied) {
            return None;
        }
        let mut program = None;
        let mut operand = false;
        crate::engine::command_line::replace_paths(command, |value| {
            let inline = if let Some(program) = program.as_deref() {
                if std::mem::take(&mut operand) && !value.starts_with('-') {
                    None
                } else {
                    let (option, inline) = launch_file_option(program, value)?;
                    if option.trim_start_matches('-') == "cacerts" { return None; }
                    operand = inline.is_none();
                    Some(inline?)
                }
            } else {
                program = Some(value.to_owned());
                None
            };
            let file = self.files.named(index, Path::new(inline.unwrap_or(value)))?;
            let target = self.reference(file)?.target.to_string_lossy();
            Some(match inline {
                Some(old) => format!("{}{target}", &value[..value.len() - old.len()]),
                None => target.into_owned(),
            })
        })
    }
}

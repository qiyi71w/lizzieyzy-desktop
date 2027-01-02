//! Planning is read-only. A successful import adds one immutable receipt. Receipts are
//! evidence for reusing an exact version, never instructions for where to read or write.
use super::*;
use crate::resources::{sha256_file, weight_extension_len, weight_receipt_path};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, ErrorKind};
use std::time::SystemTime;

mod configs;
pub use configs::ConfigInputs;
pub(super) fn config_node(path: &Path) -> Option<String> { configs::physical(path).ok()?.0 }

fn stale() -> io::Error {
    io::Error::other(changed())
}

fn key(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn identity(path: &Path) -> String {
    key(path.as_os_str().as_encoded_bytes())
}

pub(super) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT, including junctions
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Check every existing component, including dangling links. The resource directory is
/// selected by the application; a link below it must never select another write root.
pub(super) fn guard(root: &Path, path: &Path) -> io::Result<()> {
    let relative = path.strip_prefix(root).map_err(|_| stale())?;
    if relative.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(stale());
    }
    let mut component = root.to_path_buf();
    for step in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(step) = step { component.push(step); }
        match fs::symlink_metadata(&component) {
            Ok(meta) if linked(&meta) => return Err(io::Error::other("the resource destination contains a symbolic link or junction")),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    node: (u64, u64, i64, i64),
    #[cfg(windows)]
    created: u64,
}

impl Stamp {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(windows)]
        use std::os::windows::fs::MetadataExt;
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_file() || linked(&meta) {
            return Err(stale());
        }
        Ok(Self {
            size: meta.len(), modified: meta.modified().ok(),
            #[cfg(unix)]
            node: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
            #[cfg(windows)]
            created: meta.creation_time(),
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    source: PathBuf,
    pub(super) real: PathBuf,
    pub(super) digest: String,
    pub(super) target: PathBuf,
    pub(super) reuse: bool,
    pub(super) restore_from: Option<PathBuf>,
    config: Option<configs::Baseline>,
    history: Option<crate::api::ConfigHistoryView>,
    stamp: Stamp,
    local: Option<Stamp>,
}

impl Item {
    fn read(source: &Path, roots: &Roots) -> io::Result<Self> {
        let (real, _) = roots.file(source).ok_or_else(stale)?;
        let stamp = Stamp::read(&real)?;
        let digest = sha256_file(&real).map_err(io::Error::other)?;
        Ok(Self {
            source: source.to_path_buf(), real, digest, stamp,
            target: PathBuf::new(), reuse: false, local: None, restore_from: None, config: None, history: None,
        })
    }

    pub(super) fn check_source(&self) -> io::Result<()> {
        if fs::canonicalize(&self.source)? != self.real || Stamp::read(&self.real)? != self.stamp {
            return Err(stale());
        }
        Ok(())
    }

    pub(super) fn local_digest(&self) -> &str {
        self.config.as_ref().map_or(&self.digest, |c| &c.local)
    }

    fn matches(&self, target: &Path) -> bool {
        Stamp::read(target).is_ok_and(|s| s.size == self.stamp.size)
            && sha256_file(target).is_ok_and(|d| d == self.digest)
    }
}

/// An implicit, loader-visible name for a command file. It is linked only between
/// managed files, never to the Java source, and cannot fall back to a divergent copy.
#[derive(Clone, Debug)]
pub(super) struct DependencyLink {
    source: PathBuf,
    pub(super) real: PathBuf,
    pub(super) target: PathBuf,
    pub(super) reuse: bool,
}

#[derive(Clone, Debug)]
struct Folder {
    source: PathBuf,
    only: Option<Vec<PathBuf>>,
    listing: Vec<PathBuf>,
    published: Vec<PathBuf>,
    target: PathBuf,
}

/// A source is identified by the canonical path, not by its contents, a profile id or a
/// basename. No command, credential, source directory name or raw profile id is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Version {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    config: Option<configs::Baseline>,
    source: String,
    baseline: String,
    target: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    index: Option<u32>,
    profile: String,
    files: Vec<Version>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dependencies: Vec<configs::Dependency>,
    origin: String,
    entries: Vec<Entry>,
    versions: Vec<Version>,
}

#[derive(Default)]
struct History {
    versions: Vec<Version>,
    records: BTreeMap<String, Receipt>,
}

fn history(root: &Path, active: &ConfigInputs) -> io::Result<History> {
    let dir = root.join(IMPORT_DIR).join("history");
    guard(root, &dir)?;
    let mut history = History::default();
    let active = active.receipts();
    if dir.try_exists()? {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() || entry.path().extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let bytes = fs::read(entry.path())?;
            let id = key(&bytes);
            if entry.file_name().to_str() != Some(format!("{id}.json").as_str()) {
                continue;
            }
            if let Ok(mut record) = serde_json::from_slice::<Receipt>(&bytes) {
                history.versions.append(&mut record.versions);
                if active.contains(id.as_str()) { history.records.insert(id, record); }
            }
        }
    }
    Ok(history)
}

/// The receipts in `to`, a copy of the resources folder `from`, that know a shared config by what it
/// was on the disk of `from`: the name of each, its new one and its new content. The shared files
/// are shared in the copy too.
pub(crate) fn receipts_after_copy(from: &Path, to: &Path) -> io::Result<Vec<(String, String, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut nodes = BTreeMap::new();
    for path in files_below(&to.join(IMPORT_DIR).join("history"))? {
        let bytes = fs::read(&path)?;
        let id = key(&bytes);
        let Ok(mut receipt) = serde_json::from_slice::<Receipt>(&bytes) else { continue };
        if path.file_stem().and_then(OsStr::to_str) != Some(id.as_str()) { continue; }
        nodes.extend(receipt.nodes().map(|node| (node.clone(), None)));
        found.push((id, receipt));
    }
    if nodes.is_empty() { return Ok(Vec::new()); }
    for dir in ["configs", "engines"] {
        for path in files_below(&from.join(IMPORT_DIR).join(dir))? {
            let Some(node) = config_node(&path) else { continue };
            if let Some(now) = nodes.get_mut(&node) {
                *now = config_node(&to.join(path.strip_prefix(from).map_err(|_| stale())?));
            }
        }
    }
    let mut changed = Vec::new();
    for (id, mut receipt) in found {
        for node in receipt.nodes() {
            if let Some(Some(now)) = nodes.get(node) { node.clone_from(now); }
        }
        let bytes = serde_json::to_vec(&receipt)?;
        let now = key(&bytes);
        if now != id { changed.push((id, now, bytes)); }
    }
    Ok(changed)
}

/// The files below `dir`, no link followed; none when it is not there.
fn files_below(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        let entries = match fs::read_dir(&at) {
            Err(e) if e.kind() == ErrorKind::NotFound && at == dir => break,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() { dirs.push(entry.path()); } else if kind.is_file() { files.push(entry.path()); }
        }
    }
    Ok(files)
}

#[derive(Clone, Debug, Default)]
pub struct CopyPlan {
    pub(super) root: PathBuf,
    /// What is at `root`, for making files in it.
    pub(super) folder: crate::storage::location::Folder,
    pub(super) files: EngineFiles,
    pub(crate) entries: Vec<(usize, String)>,
    pub(super) items: Vec<Item>,
    pub(super) new_dirs: Vec<PathBuf>,
    pub(super) links: Vec<DependencyLink>,
    folders: Vec<Folder>,
    /// Each program (where it really is) to start under another name, with the item copied under
    /// that name; `None` where a different file has the name.
    launchers: BTreeMap<(PathBuf, OsString), Option<usize>>,
    /// The files (where they really are, and the name a program is started by) that stay in use in
    /// the Java folders because a command cannot name their copies.
    left: Vec<(PathBuf, Option<OsString>)>,
    /// Two names that differ only in case are one file in the resources folder.
    ignore_case: bool,
    aliases: BTreeMap<PathBuf, (usize, Stamp)>,
    versions: Vec<Version>,
    decisions: configs::Decisions,
    pub bytes: u64,
}

impl EngineFiles {
    fn validate_sources(&self) -> io::Result<()> {
        let (name, real, stamp) = self.settings.as_ref().ok_or_else(stale)?;
        if fs::canonicalize(name)? != *real || Stamp::read(real)? != *stamp { return Err(stale()); }
        for (_, refs) in &self.engines {
            for file in refs.iter().filter(|f| f.inside) {
                for name in &file.names {
                    if fs::canonicalize(name)? != file.path { return Err(stale()); }
                }
            }
        }
        Ok(())
    }
    pub(super) fn named(&self, index: usize, name: &Path) -> Option<&JavaFile> {
        self.engines.iter().find(|(i, _)| *i == index)?.1.iter().find(|f| f.names.iter().any(|n| n == name))
    }

    pub(crate) fn describe(&self, engines: &mut [ImportEngineView], plan: Option<&CopyPlan>) -> Vec<ImportFileView> {
        let active: BTreeSet<_> = engines.iter().filter(|e| e.status == crate::api::ImportStatus::Imported)
            .map(|e| e.index as usize).chain([ANALYSIS_COMMAND]).collect();
        let mut analysis = Vec::new();
        self.describe_files(engines.iter_mut().map(|e| (e.index as usize, &mut e.files))
            .chain([(ANALYSIS_COMMAND, &mut analysis)]), &active, plan);
        analysis
    }

    pub(crate) fn describe_selected<'a>(&self, rows: &mut [crate::api::JavaEngineRow], plan: Option<&'a CopyPlan>) {
        let active = rows.iter().filter(|r| r.skip.is_none()).map(|r| r.index as usize).collect();
        self.describe_files(rows.iter_mut().map(|r| (r.index as usize, &mut r.files)), &active, plan);
        // Account for each physical file once, on the first selected row that needs it.
        // A program owns its implicit dependencies, including nested program folders.
        let mut counted = BTreeSet::new();
        for row in rows.iter_mut().filter(|r| r.skip.is_none()) {
            let Some(plan) = plan else { continue };
            let Some((_, refs)) = self.engines.iter().find(|(i, _)| *i == row.index as usize) else { continue };
            if refs.iter().any(|f| f.inside) {
                row.depends_on_java = refs.iter().any(|f| {
                    if f.inside { return plan.reference(f).is_none(); }
                    f.names.iter().any(|n| self.roots.named.iter().any(|root| n.starts_with(root)))
                });
            }
            let mut account = |item: &'a Item| {
                if counted.insert(&item.target) {
                    if item.reuse || item.restore_from.is_some() { row.reused_files += 1; } else { row.copied_bytes += item.stamp.size; }
                }
            };
            for file in refs {
                let Some(item) = plan.reference(file) else { continue };
                account(item);
                if matches!(file.role, Role::Program { .. }) {
                    let folder = plan.folders.iter().find(|d| file.path.parent() == Some(d.source.as_path())
                        || (d.only.is_none() && file.path.starts_with(&d.source)));
                    if let Some(folder) = folder {
                        for item in &plan.items {
                            if item.target.starts_with(&folder.target) { account(item); }
                        }
                    }
                }
            }
        }
    }

    fn describe_files<'a>(&self, outputs: impl Iterator<Item = (usize, &'a mut Vec<ImportFileView>)>,
                          active: &BTreeSet<usize>, plan: Option<&CopyPlan>) {
        let target = |f: &JavaFile| plan.and_then(|p| p.reference(f));
        for (index, output) in outputs {
            output.clear();
            if !active.contains(&index) { continue; }
            let Some((_, files)) = self.engines.iter().find(|(i, _)| *i == index) else { continue };
            for file in files {
                let item = target(file);
                let mut view = ImportFileView {
                    config: item.and_then(|it| it.history.clone()),
                    kind: file.role.kind(),
                    source: crate::sanitize::sanitize(&file.names[0].to_string_lossy()),
                    destination: item.map(|it| crate::sanitize::sanitize(&it.target.to_string_lossy())),
                    reuse: item.is_some_and(|it| it.reuse),
                    users: Vec::new(), analysis: false, original_users: Vec::new(), original_analysis: false,
                };
                for (other, refs) in &self.engines {
                    if *other == index || !active.contains(other) { continue; }
                    let original = refs.iter().any(|f| f.identity == file.identity);
                    let shared = match item {
                        Some(it) => refs.iter().any(|f| target(f).is_some_and(|t| t.target == it.target)),
                        None => refs.iter().any(|f| f.identity == file.identity && target(f).is_none()),
                    };
                    if *other == ANALYSIS_COMMAND {
                        view.analysis = shared;
                        view.original_analysis = original;
                    } else {
                        if shared { view.users.push(*other as u32); }
                        if original { view.original_users.push(*other as u32); }
                    }
                }
                output.push(view);
            }
        }
    }
}

impl CopyPlan {
    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    pub(crate) fn matches(&self, entries: &[(usize, String)]) -> bool { self.entries == entries }

    pub(super) fn destination(&self, path: &Path) -> Option<&Item> {
        self.destination_in(path, &[])
    }

    /// The copy a rewritten command names for `file`, if any. A certificate can be copied
    /// with its program folder, but the command keeps naming the original.
    pub(super) fn reference(&self, file: &JavaFile) -> Option<&Item> {
        if !file.inside || file.role == Role::Certificate || self.leaves(file) { return None; }
        if let Some(name) = &file.launch {
            if let Some(item) = self.launchers.get(&(file.path.clone(), name.clone())) { return self.items.get((*item)?); }
        }
        self.destination(&file.path)
    }

    fn leaves(&self, file: &JavaFile) -> bool {
        self.left.iter().any(|(path, launch)| *path == file.path && *launch == file.launch)
    }

    /// The files whose copies a command cannot name: the Java command syntax has no way to write a
    /// value with both kinds of quotes.
    fn unnameable(&self) -> Vec<(PathBuf, Option<OsString>)> {
        self.files.engines.iter().flat_map(|(_, refs)| refs).filter(|file| self.reference(file).is_some_and(|item| {
            item.target.to_str().is_none_or(|path| path.contains('"') && path.contains('\''))
        })).map(|file| (file.path.clone(), file.launch.clone())).collect()
    }

    /// Decide which programs can keep the name their command starts them by. A copy never gives a
    /// name to two files, nor a program another name: the later command keeps its original.
    fn claim_names(&mut self) -> io::Result<()> {
        let same = |a: &OsStr, b: &OsStr| self.same_name(a, b);
        let mut launchers: BTreeMap<(PathBuf, OsString), Option<usize>> = BTreeMap::new();
        let programs: Vec<_> = self.files.engines.iter().flat_map(|(_, refs)| refs)
            .filter(|f| f.inside && matches!(f.role, Role::Program { .. }) && !self.leaves(f)).collect();
        for file in &programs {
            let (Some(name), Some(dir), Some(own)) = (&file.launch, file.path.parent(), file.path.file_name()) else { continue };
            if same(name, own) || launchers.contains_key(&(file.path.clone(), name.clone())) { continue; }
            let whole = programs.iter().any(|p| p.role == Role::Program { whole: true } && dir.starts_with(p.path.parent().unwrap()));
            let mut free = !launchers.iter().any(|((real, other), item)| item.is_some() && *real != file.path
                && real.parent() == Some(dir) && same(name, other));
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                if !same(name, &entry.file_name())
                    || !whole && !library(name) && !programs.iter().any(|p| p.path == path) { continue; }
                // A link the copy leaves out does not take the name in it.
                let left_out = entry.file_type()?.is_symlink() && self.files.roots.link(&path).is_none();
                free &= left_out || same_file::is_same_file(&path, &file.path)?;
            }
            launchers.insert((file.path.clone(), name.clone()), free.then_some(usize::MAX));
        }
        self.launchers = launchers;
        Ok(())
    }

    fn same_name(&self, a: &OsStr, b: &OsStr) -> bool {
        a == b || self.ignore_case && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }

    // Aliases in the folder being versioned already have their final indices, but
    // that folder's items cannot join the published plan until we choose its path.
    fn destination_in<'a>(&'a self, path: &Path, folder: &'a [Item]) -> Option<&'a Item> {
        let mut items = self.items.iter().chain(folder);
        match self.aliases.get(path) {
            Some((i, _)) => items.nth(*i),
            None => items.find(|it| it.source == path),
        }
    }

    pub(super) fn record(&mut self) -> ResourceResult<(PathBuf, Vec<u8>)> {
        let dependencies = self.dependencies()?;
        let mut entries = Vec::new();
        for (index, id) in &self.entries {
            let Some((_, refs)) = self.files.engines.iter().find(|(i, _)| i == index) else { continue };
            let files = refs.iter().filter_map(|f| {
                let it = self.reference(f)?;
                Some(Version {
                    config: it.config.clone(), source: identity(&f.path), baseline: it.digest.clone(),
                    target: it.target.strip_prefix(&self.root).ok()?.to_path_buf(),
                })
            }).collect();
            entries.push(Entry { index: u32::try_from(*index).ok(), profile: key(id.as_bytes()), files });
        }
        let origin = identity(&self.files.roots.real[0]);
        let bytes = serde_json::to_vec(&Receipt { dependencies, origin, entries, versions: self.versions.clone() })?;
        Ok((self.root.join(IMPORT_DIR).join("history").join(format!("{}.json", key(&bytes))), bytes))
    }

    pub(super) fn validate(&self) -> ResourceResult<()> {
        guard(&self.root, &self.root.join(IMPORT_DIR))?;
        if !self.resolved() { return Err(changed()); }
        let history = history(&self.root, &self.decisions.inputs)?;
        self.decisions.validate(&self.root, &history)?;
        let previous = history.versions;
        for version in &self.versions {
            let target = self.root.join(&version.target);
            if self.new_dirs.contains(&target) {
                if previous.iter().any(|v| v.target == version.target) { return Err(changed()); }
            } else if !previous.contains(version) {
                return Err(changed());
            }
        }
        self.files.validate_sources()?;
        for (path, (_, stamp)) in &self.aliases {
            if Stamp::read(path)? != *stamp { return Err(changed()); }
        }
        for folder in &self.folders {
            guard(&self.root, &folder.target)?;
            if !self.new_dirs.contains(&folder.target) && folder_files(&folder.target, None, &Roots::default())? != folder.published {
                return Err(changed());
            }
            if fs::canonicalize(&folder.source)? != folder.source
                || folder_files(&folder.source, folder.only.as_deref(), &self.files.roots)? != folder.listing {
                return Err(changed());
            }
        }
        for link in &self.links {
            guard(&self.root, &link.target)?;
            let item = self.destination(&link.real).ok_or_else(changed)?;
            let (actual, _) = self.files.roots.file(&link.source).ok_or_else(changed)?;
            if actual != link.real && !same_file::is_same_file(&actual, &link.real)? { return Err(changed()); }
            if link.reuse {
                if !item.reuse || !same_file::is_same_file(&link.target, &item.target)? { return Err(changed()); }
            } else if link.target.try_exists()? { return Err(changed()); }
        }
        for dir in &self.new_dirs {
            guard(&self.root, dir)?;
            if dir.try_exists()? { return Err(changed()); }
        }
        for item in &self.items {
            item.check_source()?;
            guard(&self.root, &item.target)?;
            match &item.local {
                Some(stamp) if Stamp::read(&item.target)? != *stamp => return Err(changed()),
                None if item.target.try_exists()? => return Err(changed()),
                _ => {}
            }
        }
        Ok(())
    }
}

/// Issue a new directory when a previous copy is modified, missing, untracked, or even
/// just occupied. Only compare stored paths with generated candidates; never join a path
/// from a receipt to the resource root to discover a file.
fn version_dir(plan: &mut CopyPlan, previous: &[Version], source: &Path, baseline: String,
               parent: &str, label: &str, matches: impl Fn(&Path) -> bool) -> io::Result<(PathBuf, bool)> {
    let source = identity(source);
    let base = format!("{label}-{}-{}", &source[..16], &baseline[..16]);
    let parent = plan.root.join(IMPORT_DIR).join(parent);
    guard(&plan.root, &parent)?;
    for n in 0u64.. {
        let dir = parent.join(if n == 0 { base.clone() } else { format!("{base}-{n}") });
        let relative = dir.strip_prefix(&plan.root).unwrap();
        if plan.new_dirs.contains(&dir) { continue; }
        let old = previous.iter().find(|v| v.target == relative);
        let reuse = if let Some(v) = old {
            if v.source != source || v.baseline != baseline || guard(&plan.root, &dir).is_err() || !matches(&dir) { continue; }
            true
        } else {
            // A missing managed folder is not vacant while a launch still names it.
            if plan.decisions.inputs.reserved(&dir) { continue; }
            match fs::symlink_metadata(&dir) {
                Ok(_) => continue,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            plan.new_dirs.push(dir.clone());
            false
        };
        plan.versions.push(Version { source, baseline, target: relative.to_path_buf(), config: None });
        return Ok((dir, reuse));
    }
    unreachable!()
}

/// Whether the drive of the resources folder takes two names that differ only in case for one.
fn ignores_case(root: &Path) -> bool {
    if cfg!(any(windows, target_os = "macos")) { return true; }
    let Some(dir) = root.ancestors().find(|dir| dir.exists()) else { return false };
    let Some(name) = dir.file_name().map(OsStr::to_string_lossy) else { return false };
    let upper = name.to_uppercase();
    let other = dir.with_file_name(if upper == name { name.to_lowercase() } else { upper });
    other != dir && same_file::is_same_file(dir, other).unwrap_or(false)
}

fn weight_target(plan: &CopyPlan, item: &Item, store: &ResourceStore, catalog: &Catalog) -> io::Result<(PathBuf, bool)> {
    let model = catalog.models.values().find(|m| m.size_bytes == item.stamp.size && m.sha256.eq_ignore_ascii_case(&item.digest));
    let human = model.is_some_and(|m| !m.analysis);
    let name = model.map(|m| m.file_name.as_str()).unwrap_or_else(|| item.real.file_name().unwrap().to_str().unwrap_or("weight"));
    let extension = weight_extension_len(name);
    let dir = if human { store.human_sl_models_dir() } else if extension.is_some() { store.weights_dir() }
        else { plan.root.join(IMPORT_DIR).join("weights").join(&item.digest) };
    guard(&plan.root, &dir)?;
    if dir.try_exists()? {
        let mut paths = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && (extension.is_none() || weight_extension_len(&entry.file_name().to_string_lossy()).is_some()) {
                paths.push(entry.path());
            }
        }
        paths.sort();
        if let Some(path) = paths.iter().find(|p| item.matches(p)) { return Ok((path.clone(), true)); }
    }
    let (stem, suffix) = name.split_at(name.len() - extension.unwrap_or(0));
    let separator = if human { '_' } else { '-' };
    for n in 0u64.. {
        let path = dir.join(if n == 0 { name.to_owned() } else { format!("{stem}{separator}{n}{suffix}") });
        if plan.items.iter().any(|it| it.target.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()) { continue; }
        let free = |p: &Path| match fs::symlink_metadata(p) {
            Ok(_) => Ok(false),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
            Err(e) => Err(e),
        };
        if free(&path)? && (dir != store.weights_dir() || free(&weight_receipt_path(&path))?) {
            return Ok((path, false));
        }
    }
    unreachable!()
}

/// A changed program folder need not take its unchanged model with it again. Inspect
/// actual managed directories, using receipts only to recognize a prior source version.
fn earlier_model(root: &Path, previous: &[Version], source: &Path, baseline: &str, rel: &Path, item: &Item)
    -> io::Result<Option<(PathBuf, Version)>> {
    let engines = root.join(IMPORT_DIR).join("engines");
    guard(root, &engines)?;
    let source = identity(source);
    if !previous.iter().any(|v| v.source == source && v.baseline != baseline) || !engines.try_exists()? { return Ok(None); }
    let mut folders = Vec::new();
    for entry in fs::read_dir(&engines)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() { continue; }
        let path = entry.path();
        if let Some(v) = previous.iter().find(|v| v.source == source && v.baseline != baseline && root.join(&v.target) == path) {
            folders.push((path, v));
        }
    }
    folders.sort_by(|a, b| a.0.cmp(&b.0));
    for (dir, version) in folders {
        let path = dir.join(rel);
        if guard(root, &path).is_ok() && item.matches(&path) { return Ok(Some((path, version.clone()))); }
    }
    Ok(None)
}

/// Pick the first embedded file in preference to a standalone copy. Deduplicate only
/// explicit command references, not unrelated files such as loader-visible library aliases.
#[derive(Default)]
struct SharedFiles {
    configs: BTreeMap<PathBuf, usize>,
    weights: BTreeMap<String, usize>,
}

impl SharedFiles {
    fn representative(&mut self, role: Role, item: &Item, index: usize,
                      groups: &HashMap<same_file::Handle, Vec<&PathBuf>>) -> io::Result<usize> {
        Ok(match role {
            Role::Config => {
                if let Some(first) = self.configs.get(&item.real) { return Ok(*first); }
                let names = groups.get(&same_file::Handle::from_path(&item.real)?).ok_or_else(stale)?;
                for &name in names { if name != &item.real { self.configs.insert(name.clone(), index); } }
                index
            }
            Role::Weight => *self.weights.entry(item.digest.clone()).or_insert(index),
            Role::Program { .. } | Role::Certificate => index,
        })
    }
}

pub fn plan(files: &EngineFiles, engines: &[(usize, String)], store: &ResourceStore, catalog: &Catalog) -> io::Result<CopyPlan> {
    plan_with_configs(files, engines, store, catalog, ConfigInputs::default())
}

pub(crate) fn plan_with_configs(files: &EngineFiles, engines: &[(usize, String)], store: &ResourceStore, catalog: &Catalog,
    inputs: ConfigInputs) -> io::Result<CopyPlan> {
    // Where a copy goes is known only once it is planned: without those no command can name, the
    // rest is planned again.
    let mut plan = place(files, engines, store, catalog, inputs.clone(), Vec::new())?;
    loop {
        let unnameable = plan.unnameable();
        if unnameable.is_empty() { break; }
        plan.left.extend(unnameable);
        plan = place(files, engines, store, catalog, inputs.clone(), std::mem::take(&mut plan.left))?;
    }
    match plan.files.password_blocked(Some(&plan), &inputs.roots) {
        Some(reason) => Err(io::Error::other(reason)),
        None => Ok(plan),
    }
}

/// The name `path` itself has in its real folder: a link there is not followed.
fn in_real_folder(path: &Path) -> PathBuf {
    let real = path.parent().zip(path.file_name()).and_then(|(dir, name)| Some(fs::canonicalize(dir).ok()?.join(name)));
    lexical(real.as_deref().unwrap_or(path))
}

/// The plan that copies everything but the files `left`.
fn place(files: &EngineFiles, engines: &[(usize, String)], store: &ResourceStore, catalog: &Catalog,
    inputs: ConfigInputs, left: Vec<(PathBuf, Option<OsString>)>) -> io::Result<CopyPlan> {
    let mut plan = CopyPlan { root: store.root().to_path_buf(), folder: store.folder().clone(), entries: engines.to_vec(), files: files.of(engines), left,
        decisions: configs::Decisions::new(inputs), ignore_case: ignores_case(store.root()), ..Default::default() };
    plan.claim_names()?;
    let mut chosen = BTreeMap::new();
    for (_, refs) in &plan.files.engines {
        // A certificate can follow a program directory we copy anyway. Never copy a
        // separate certificate or its directory just because the command names it.
        for file in refs.iter().filter(|f| f.inside && f.role != Role::Certificate) {
            let taken = file.launch.as_ref().is_some_and(|name|
                plan.launchers.get(&(file.path.clone(), name.clone())).is_some_and(Option::is_none));
            if !taken && !plan.leaves(file) { chosen.insert(file.path.clone(), file.role); }
        }
    }
    if chosen.is_empty() { return Ok(plan); }
    plan.files.validate_sources()?;
    let history = history(&plan.root, &plan.decisions.inputs)?;
    // Resolve a physical config only once. The option covers every selected name
    // and user, regardless of which program folder gets published first.
    let mut groups: HashMap<same_file::Handle, Vec<&PathBuf>> = HashMap::new();
    for (path, role) in &chosen {
        if *role == Role::Config {
            groups.entry(same_file::Handle::from_path(path)?).or_default().push(path);
        }
    }
    let mut pending = BTreeMap::new();
    for names in groups.values() {
        let mut item = Item::read(names[0], &files.roots)?;
        plan.decisions.resolve(&plan.root, &history, &plan.files, names, &mut item)?;
        for &name in &names[1..] {
            if Stamp::read(name)? != item.stamp { return Err(stale()); }
            let mut alias = item.clone();
            alias.source.clone_from(name);
            alias.real.clone_from(name);
            pending.insert(name.clone(), alias);
        }
        pending.insert(names[0].clone(), item);
    }
    let previous = history.versions;
    let mut sources: BTreeMap<PathBuf, Option<Vec<PathBuf>>> = BTreeMap::new();
    for (path, role) in &chosen {
        if let Role::Program { whole } = role {
            let programs = sources.entry(path.parent().unwrap().to_path_buf()).or_insert_with(|| (!*whole).then(Vec::new));
            if let Some(programs) = programs { programs.push(path.clone()); }
        }
    }
    let mut shared = SharedFiles::default();
    for (source, only) in sources {
        if plan.folders.iter().any(|f| f.only.is_none() && source.starts_with(&f.source)) { continue; }
        let listing = folder_files(&source, only.as_deref(), &files.roots)?;
        let mut items = Vec::with_capacity(listing.len());
        let mut published = Vec::with_capacity(listing.len());
        let mut tree = Sha256::new();
        let mut links = Vec::new();
        let mut models = Vec::new();
        for rel in &listing {
            let path = source.join(rel);
            let real = fs::canonicalize(&path)?;
            // An explicit alias disappears when its command is rewritten. A separate
            // dependency name (for example default.cfg) must still resolve beside the program.
            let explicit = if real != path && matches!(chosen.get(&real), Some(Role::Config | Role::Weight)) {
                Some(&real)
            } else if !groups.is_empty() && !chosen.contains_key(&path) {
                groups.get(&same_file::Handle::from_path(&real)?).map(|names| names[0])
            } else { None };
            if let Some(explicit) = explicit {
                let alias = in_real_folder(&path);
                if !plan.files.engines.iter().flat_map(|(_, refs)| refs).any(|f| f.names.iter().any(|n| in_real_folder(n) == alias)) {
                    tree.update(identity(rel));
                    tree.update(identity(&real));
                    let file = match plan.destination_in(explicit, &items) {
                        Some(item) => item,
                        None => match pending.entry(explicit.clone()) {
                            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::btree_map::Entry::Vacant(e) => e.insert(Item::read(explicit, &files.roots)?),
                        },
                    };
                    tree.update(&file.digest);
                    links.push((rel.clone(), explicit.clone()));
                }
                continue;
            }
            let item = match pending.remove(&path) {
                Some(item) => item,
                None => Item::read(&path, &files.roots)?,
            };
            if let Some(&role) = chosen.get(&path) {
                let index = plan.items.len() + items.len();
                let first = shared.representative(role, &item, index, &groups)?;
                if role == Role::Weight && first == index { models.push(items.len()); }
                if first != index {
                    plan.aliases.insert(path, (first, item.stamp));
                    continue;
                }
            }
            tree.update(identity(rel));
            tree.update(&item.digest);
            published.push(rel.clone());
            items.push(item);
        }
        // A program started by another name is also there under that one, beside what it loads.
        // A copy, not a hard link: the drive may have none, and a program is never edited here.
        let first = plan.items.len();
        let wanted: Vec<_> = plan.launchers.iter().filter(|((real, _), item)| item.is_some()
            && if only.is_none() { real.starts_with(&source) } else { real.parent() == Some(source.as_path()) })
            .map(|(key, _)| key.clone()).collect();
        for (real, name) in wanted {
            let rel = real.parent().unwrap().strip_prefix(&source).unwrap().join(&name);
            let index = match published.iter().position(|p| p.parent() == rel.parent() && plan.same_name(p.file_name().unwrap(), &name)) {
                Some(index) => index,
                None => {
                    let mut item = plan.destination_in(&real, &items).ok_or_else(stale)?.clone();
                    (item.target, item.reuse) = (PathBuf::new(), false);
                    tree.update(identity(&rel));
                    tree.update(&item.digest);
                    published.push(rel);
                    items.push(item);
                    items.len() - 1
                }
            };
            plan.launchers.insert((real, name), Some(first + index));
        }
        let label = source.file_name().and_then(|s| s.to_str()).unwrap_or("engine");
        let baseline = format!("{:x}", tree.finalize());
        for i in models {
            if let Some((path, version)) = earlier_model(&plan.root, &previous, &source, &baseline, &published[i], &items[i])? {
                items[i].target = path;
                items[i].reuse = true;
                if !plan.versions.contains(&version) { plan.versions.push(version); }
            }
        }
        let mut expected: Vec<_> = items.iter().zip(&published).filter(|(it, _)| !it.reuse || it.config.is_some()).map(|(_, p)| p.clone()).collect();
        expected.extend(links.iter().map(|(rel, _)| rel.clone()));
        expected.sort();
        // Check co-reference, not just content: an edited alias may have been replaced
        // by a byte-identical independent file since the previous import.
        let mut linked_targets = Vec::with_capacity(links.len());
        for (_, real) in &links {
            let file = plan.destination_in(real, &items).or_else(|| pending.get(real)).ok_or_else(stale)?;
            let target = if file.reuse {
                Some(file.target.clone())
            } else if file.config.is_some() || !file.target.as_os_str().is_empty() {
                None
            } else if let Ok(rel) = file.source.strip_prefix(&source) {
                // An embedded model in this folder has no absolute destination yet.
                Some(rel.to_path_buf())
            } else {
                let (path, reuse) = weight_target(&plan, file, store, catalog)?;
                reuse.then_some(path)
            };
            linked_targets.push(target);
        }
        let (target, reuse) = version_dir(&mut plan, &previous, &source, baseline, "engines", label, |dir| {
            folder_files(dir, None, &Roots::default()).is_ok_and(|there| there == expected)
                && items.iter().zip(&published).all(|(it, rel)| {
                    if it.config.is_some() { it.reuse && same_file::is_same_file(&it.target, dir.join(rel)).unwrap_or(false) }
                    else { it.reuse || it.matches(&dir.join(rel)) }
                })
                && links.iter().zip(&linked_targets).all(|((rel, _), target)| target.as_ref().is_some_and(|target|
                    same_file::is_same_file(dir.join(target), dir.join(rel)).unwrap_or(false)))
        })?;
        for (mut item, rel) in items.into_iter().zip(&published) {
            if item.target.as_os_str().is_empty() {
                item.target = target.join(rel);
                item.reuse = reuse;
            } else if item.config.is_some() && item.target != target.join(rel) {
                plan.links.push(DependencyLink { source: item.source.clone(), real: item.real.clone(), target: target.join(rel), reuse });
            }
            plan.items.push(item);
        }
        for (rel, real) in links {
            plan.links.push(DependencyLink { source: source.join(&rel), real, target: target.join(rel), reuse });
        }
        let published = expected;
        plan.folders.push(Folder { source, only, listing, published, target });
    }
    for (path, &role) in &chosen {
        if plan.destination(path).is_some() { continue; }
        if matches!(role, Role::Program { .. }) { return Err(stale()); }
        let mut item = match pending.remove(path) {
            Some(item) => item,
            None => Item::read(path, &files.roots)?,
        };
        let first = shared.representative(role, &item, plan.items.len(), &groups)?;
        if first != plan.items.len() {
            plan.aliases.insert(path.clone(), (first, item.stamp));
            continue;
        }
        if !item.target.as_os_str().is_empty() {
            plan.items.push(item);
            continue;
        }
        let (target, reuse) = if role == Role::Weight {
            weight_target(&plan, &item, store, catalog)?
        } else {
            let name = path.file_name().unwrap();
            // For an inactive standalone copy we can still prove the exact version
            // from the generated directory name and both recorded identities. Never
            // use this shortcut for a live reference or to circumvent a choice.
            let inputs = &plan.decisions.inputs;
            let inactive = previous.iter().filter(|v| item.history.is_none() && v.config == item.config
                && !inputs.references(&plan.root.join(&v.target).join(name))).map(|v| plan.root.join(&v.target)).collect::<BTreeSet<_>>();
            let (dir, reuse) = version_dir(&mut plan, &previous, path, item.digest.clone(), "configs", "config",
                |dir| inactive.contains(dir) && item.matches(&dir.join(name)))?;
            plan.versions.last_mut().unwrap().config.clone_from(&item.config);
            (dir.join(name), reuse)
        };
        item.target = target;
        item.reuse = reuse;
        plan.items.push(item);
    }
    for item in &mut plan.items {
        guard(&plan.root, &item.target)?;
        if item.reuse { item.local = Some(Stamp::read(&item.target)?); }
        else if item.restore_from.is_none() { plan.bytes = plan.bytes.checked_add(item.stamp.size).ok_or_else(stale)?; }
    }
    Ok(plan)
}

/// These engines have a password but no user name to keep it by.
const NAME_BLOCKED: &str = "product.jei_nameBlocked";
/// These could not use a saved password wherever their files are.
const PATH_BLOCKED: &str = "product.jei_pathBlocked";
/// These could, were their files not copied.
const COPY_BLOCKED: &str = "product.jei_copyBlocked";

impl EngineFiles {
    /// The files and logins of `engines` only.
    pub(crate) fn of(&self, engines: &[(usize, String)]) -> EngineFiles {
        let selected = |index: &usize| engines.iter().any(|(i, _)| i == index);
        EngineFiles {
            engines: self.engines.iter().filter(|(i, _)| selected(i)).cloned().collect(),
            logins: self.logins.iter().filter(|(i, _)| selected(i)).map(|(i, login)| (*i, login.clone())).collect(),
            roots: self.roots.clone(), settings: self.settings.clone(), config_nodes: self.config_nodes.clone(),
        }
    }

    /// Why these engines must not be imported with the copies of `plan` (`None`: with nothing
    /// copied), with their numbers in the Java list: a password would stay in the settings or not
    /// reach the client. The commands finally saved decide, for a plan as for its submission.
    pub(crate) fn password_blocked(&self, plan: Option<&CopyPlan>, roots: &[PathBuf]) -> Option<String> {
        let mut blocked = [(NAME_BLOCKED, Vec::new()), (PATH_BLOCKED, Vec::new()), (COPY_BLOCKED, Vec::new())];
        for (&index, Login { command, remote }) in &self.logins {
            let loss = |after: &str| ikatago::password_loss(command, after, *remote, roots);
            let copied = plan.and_then(|plan| plan.rewrite(index, command));
            let reason = match loss(copied.as_deref().unwrap_or(command)) {
                None => continue,
                Some(ikatago::PasswordLoss::UserName) => 0,
                Some(ikatago::PasswordLoss::Launch) if copied.is_some() && loss(command).is_none() => 2,
                Some(ikatago::PasswordLoss::Launch) => 1,
            };
            blocked[reason].1.push((index + 1).to_string());
        }
        let (key, engines) = blocked.into_iter().find(|(_, engines)| !engines.is_empty())?;
        Some(format!("{key}\n{}", engines.join(", ")))
    }
}

pub(super) fn require_space(dir: &Path, bytes: u64) -> io::Result<()> {
    if crate::storage::disk::free_space(dir)? < bytes { return Err(io::Error::from(ErrorKind::StorageFull)); }
    Ok(())
}

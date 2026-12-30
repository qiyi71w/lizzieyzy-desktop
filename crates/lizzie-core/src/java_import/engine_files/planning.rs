//! Planning is read-only. A successful import adds one immutable receipt. Receipts are
//! evidence for reusing an exact version, never instructions for where to read or write.
use super::*;
use crate::resources::{sha256_file, weight_extension_len, weight_receipt_path};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::time::SystemTime;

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
            Ok(meta) if linked(&meta) => return Err(stale()),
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
    stamp: Stamp,
    local: Option<Stamp>,
    folder: Option<PathBuf>,
}

impl Item {
    fn read(source: &Path, roots: &Roots) -> io::Result<Self> {
        let (real, _) = roots.file(source).ok_or_else(stale)?;
        let stamp = Stamp::read(&real)?;
        let digest = sha256_file(&real).map_err(io::Error::other)?;
        Ok(Self {
            source: source.to_path_buf(), real, digest, stamp,
            target: PathBuf::new(), reuse: false, local: None, folder: None,
        })
    }

    pub(super) fn check_source(&self) -> io::Result<()> {
        if fs::canonicalize(&self.source)? != self.real || Stamp::read(&self.real)? != self.stamp {
            return Err(stale());
        }
        Ok(())
    }

    fn matches(&self, target: &Path) -> bool {
        Stamp::read(target).is_ok_and(|s| s.size == self.stamp.size)
            && sha256_file(target).is_ok_and(|d| d == self.digest)
    }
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
    origin: String,
    entries: Vec<Entry>,
    versions: Vec<Version>,
}

fn history(root: &Path) -> io::Result<Vec<Version>> {
    let dir = root.join(IMPORT_DIR).join("history");
    guard(root, &dir)?;
    let mut versions = Vec::new();
    if dir.try_exists()? {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() || entry.path().extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let bytes = fs::read(entry.path())?;
            if entry.file_name().to_str() != Some(format!("{}.json", key(&bytes)).as_str()) {
                continue;
            }
            if let Ok(record) = serde_json::from_slice::<Receipt>(&bytes) {
                versions.extend(record.versions);
            }
        }
    }
    Ok(versions)
}

#[derive(Clone, Debug, Default)]
pub struct CopyPlan {
    pub(super) root: PathBuf,
    pub(super) files: EngineFiles,
    pub(super) entries: Vec<(usize, String)>,
    pub(super) items: Vec<Item>,
    pub(super) new_dirs: Vec<PathBuf>,
    folders: Vec<Folder>,
    aliases: BTreeMap<PathBuf, (usize, Stamp)>,
    versions: Vec<Version>,
    settings: Option<(PathBuf, Stamp)>,
    pub bytes: u64,
}

impl EngineFiles {
    pub(super) fn named(&self, index: usize, name: &Path) -> Option<&JavaFile> {
        self.engines.iter().find(|(i, _)| *i == index)?.1.iter().find(|f| f.names.iter().any(|n| n == name))
    }

    pub(crate) fn describe(&self, engines: &mut [ImportEngineView], plan: Option<&CopyPlan>) {
        let active: BTreeSet<_> = engines.iter().filter(|e| e.status == crate::api::ImportStatus::Imported)
            .map(|e| e.index as usize).chain([ANALYSIS_COMMAND]).collect();
        let target = |f: &JavaFile| plan.filter(|_| f.inside).and_then(|p| p.destination(&f.path));
        for engine in engines {
            engine.files.clear();
            let index = engine.index as usize;
            if !active.contains(&index) { continue; }
            let Some((_, files)) = self.engines.iter().find(|(i, _)| *i == index) else { continue };
            for file in files {
                let item = target(file);
                let mut view = ImportFileView {
                    kind: file.role.kind(),
                    source: crate::sanitize::sanitize(&file.names[0].to_string_lossy()),
                    destination: item.map(|it| crate::sanitize::sanitize(&it.target.to_string_lossy())),
                    reuse: item.is_some_and(|it| it.reuse),
                    users: Vec::new(), analysis: false, original_users: Vec::new(), original_analysis: false,
                };
                for (other, refs) in &self.engines {
                    if *other == index || !active.contains(other) { continue; }
                    let original = refs.iter().any(|f| f.path == file.path);
                    let shared = match item {
                        Some(it) => refs.iter().any(|f| target(f).is_some_and(|t| t.target == it.target)),
                        None => original,
                    };
                    if *other == ANALYSIS_COMMAND {
                        view.analysis = shared;
                        view.original_analysis = original;
                    } else {
                        if shared { view.users.push(*other as u32); }
                        if original { view.original_users.push(*other as u32); }
                    }
                }
                engine.files.push(view);
            }
        }
    }
}

impl CopyPlan {
    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    pub(super) fn destination(&self, path: &Path) -> Option<&Item> {
        self.aliases.get(path).map(|(i, _)| &self.items[*i]).or_else(|| self.items.iter().find(|it| it.source == path))
    }

    /// Selection can narrow the preview (credential consent), never add files. Keep a whole
    /// dependency tree only when a selected command needs a program from it.
    pub(crate) fn selected(&self, entries: Vec<(usize, String)>) -> Self {
        let mut plan = self.clone();
        plan.entries = entries;
        plan.files.engines.retain(|(i, _)| plan.entries.iter().any(|(index, _)| index == i));
        if self.entries == plan.entries { return plan; }
        let selected: Vec<_> = plan.files.engines.iter().flat_map(|(_, refs)| refs).filter(|f| f.inside).collect();
        // If the representative of a shared weight was declined, read a selected source
        // instead. Its preview fingerprint must match the exact bytes we publish.
        for (index, item) in plan.items.iter_mut().enumerate() {
            if item.folder.is_some() || selected.iter().any(|f| f.path == item.real) { continue; }
            if let Some((path, (_, stamp))) = self.aliases.iter().find(|(path, (i, _))| {
                *i == index && selected.iter().any(|f| &f.path == *path)
            }) {
                item.source = path.clone();
                item.real = path.clone();
                item.stamp = stamp.clone();
            }
        }
        let needed: BTreeSet<_> = selected.iter().filter_map(|f| self.destination(&f.path)).map(|it| &it.target).collect();
        let folders: BTreeSet<_> = selected.iter().filter(|f| matches!(f.role, Role::Program { .. }))
            .filter_map(|f| self.destination(&f.path)?.folder.as_ref()).collect();
        plan.items.retain(|it| needed.contains(&it.target) || it.folder.as_ref().is_some_and(|dir| {
            folders.contains(dir) && !self.folders.iter().any(|f| &f.target == dir && f.only.as_ref().is_some_and(|p| p.contains(&it.source)))
        }));
        plan.aliases.retain(|source, (index, _)| {
            if !selected.iter().any(|f| f.path == *source) { return false; }
            *index = plan.items.iter().position(|it| it.target == self.items[*index].target).unwrap();
            true
        });
        plan.folders.retain(|f| folders.contains(&f.target));
        plan.new_dirs.retain(|d| plan.items.iter().any(|it| it.target.starts_with(d)));
        plan.versions.retain(|v| plan.items.iter().any(|it| it.target.starts_with(plan.root.join(&v.target))));
        plan.bytes = plan.items.iter().filter(|it| !it.reuse).map(|it| it.stamp.size).sum();
        plan
    }

    pub(super) fn record(&self) -> ResourceResult<(PathBuf, Vec<u8>)> {
        let mut entries = Vec::new();
        for (index, id) in &self.entries {
            let Some((_, refs)) = self.files.engines.iter().find(|(i, _)| i == index) else { continue };
            let files = refs.iter().filter(|f| f.inside).filter_map(|f| {
                let it = self.destination(&f.path)?;
                Some(Version {
                    source: identity(&f.path), baseline: it.digest.clone(),
                    target: it.target.strip_prefix(&self.root).ok()?.to_path_buf(),
                })
            }).collect();
            entries.push(Entry { index: u32::try_from(*index).ok(), profile: key(id.as_bytes()), files });
        }
        let origin = identity(&self.files.roots.real[0]);
        let bytes = serde_json::to_vec(&Receipt { origin, entries, versions: self.versions.clone() })?;
        Ok((self.root.join(IMPORT_DIR).join("history").join(format!("{}.json", key(&bytes))), bytes))
    }

    pub(super) fn validate(&self) -> ResourceResult<()> {
        guard(&self.root, &self.root.join(IMPORT_DIR))?;
        let previous = history(&self.root)?;
        for version in &self.versions {
            let target = self.root.join(&version.target);
            if self.new_dirs.contains(&target) {
                if previous.iter().any(|v| v.target == version.target) { return Err(changed()); }
            } else if !previous.contains(version) {
                return Err(changed());
            }
        }
        if let Some((path, stamp)) = &self.settings {
            if Stamp::read(path)? != *stamp { return Err(changed()); }
        }
        for (_, files) in &self.files.engines {
            for f in files.iter().filter(|f| f.inside) {
                for name in &f.names {
                    if fs::canonicalize(name)? != f.path { return Err(changed()); }
                }
            }
        }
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
            match fs::symlink_metadata(&dir) {
                Ok(_) => continue,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            plan.new_dirs.push(dir.clone());
            false
        };
        plan.versions.push(Version { source, baseline, target: relative.to_path_buf() });
        return Ok((dir, reuse));
    }
    unreachable!()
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

/// Pick the first embedded file in preference to a standalone copy. Deduplicate only
/// explicit command references, not unrelated files such as loader-visible library aliases.
#[derive(Default)]
struct SharedFiles {
    configs: Vec<(same_file::Handle, usize)>,
    weights: BTreeMap<String, usize>,
}

impl SharedFiles {
    fn representative(&mut self, role: Role, item: &Item, index: usize) -> io::Result<usize> {
        match role {
            Role::Config => {
                let handle = same_file::Handle::from_path(&item.real)?;
                if let Some((_, first)) = self.configs.iter().find(|(other, _)| *other == handle) {
                    return Ok(*first);
                }
                self.configs.push((handle, index));
                Ok(index)
            }
            Role::Weight => Ok(*self.weights.entry(item.digest.clone()).or_insert(index)),
            Role::Program { .. } => Ok(index),
        }
    }
}

pub fn plan(files: &EngineFiles, engines: &[(usize, String)], store: &ResourceStore, catalog: &Catalog) -> io::Result<CopyPlan> {
    let mut plan = CopyPlan { root: store.root().to_path_buf(), entries: engines.to_vec(), files: files.clone(), ..Default::default() };
    plan.files.engines.retain(|(i, _)| engines.iter().any(|(index, _)| index == i));
    let mut chosen = BTreeMap::new();
    for (_, refs) in &plan.files.engines {
        for file in refs.iter().filter(|f| f.inside) {
            chosen.insert(file.path.clone(), file.role);
        }
    }
    if chosen.is_empty() { return Ok(plan); }
    let config = files.roots.real.first().ok_or_else(stale)?.join(super::super::CONFIG_FILE);
    plan.settings = Some((config.clone(), Stamp::read(&config)?));
    let previous = history(&plan.root)?;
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
        for rel in &listing {
            let path = source.join(rel);
            let real = fs::canonicalize(&path)?;
            // A command can name a config or model via a link beside the executable. Its
            // canonical file will be brought by the folder or by the standalone plan, not
            // both. Library aliases, in contrast, must retain their loader-visible names.
            if real != path && matches!(chosen.get(&real), Some(Role::Config | Role::Weight)) {
                continue;
            }
            let item = Item::read(&path, &files.roots)?;
            if let Some(&role) = chosen.get(&path) {
                let index = plan.items.len() + items.len();
                let first = shared.representative(role, &item, index)?;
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
        let label = source.file_name().and_then(|s| s.to_str()).unwrap_or("engine");
        let (target, reuse) = version_dir(&mut plan, &previous, &source, format!("{:x}", tree.finalize()), "engines", label, |dir| {
            folder_files(dir, None, &Roots::default()).is_ok_and(|there| there == published)
                && items.iter().zip(&published).all(|(it, rel)| it.matches(&dir.join(rel)))
        })?;
        for (mut item, rel) in items.into_iter().zip(&published) {
            item.target = target.join(rel);
            item.reuse = reuse;
            item.folder = Some(target.clone());
            plan.items.push(item);
        }
        plan.folders.push(Folder { source, only, listing, published, target });
    }
    for (path, role) in chosen {
        if plan.destination(&path).is_some() { continue; }
        if matches!(role, Role::Program { .. }) { return Err(stale()); }
        let mut item = Item::read(&path, &files.roots)?;
        let first = shared.representative(role, &item, plan.items.len())?;
        if first != plan.items.len() {
            plan.aliases.insert(path, (first, item.stamp));
            continue;
        }
        let (target, reuse) = if role == Role::Weight {
            weight_target(&plan, &item, store, catalog)?
        } else {
            let name = path.file_name().unwrap();
            let (dir, reuse) = version_dir(&mut plan, &previous, &path, item.digest.clone(), "configs", "config", |dir| item.matches(&dir.join(name)))?;
            (dir.join(name), reuse)
        };
        item.target = target;
        item.reuse = reuse;
        plan.items.push(item);
    }
    for item in &mut plan.items {
        guard(&plan.root, &item.target)?;
        if item.reuse { item.local = Some(Stamp::read(&item.target)?); }
        else { plan.bytes = plan.bytes.checked_add(item.stamp.size).ok_or_else(stale)?; }
    }
    Ok(plan)
}

pub(super) fn require_space(dir: &Path, bytes: u64) -> io::Result<()> {
    #[cfg(unix)]
    let free = {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
        let mut stat = std::mem::MaybeUninit::uninit();
        // SAFETY: the path is NUL-terminated; statvfs initializes the output on success.
        let stat = unsafe {
            if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 { return Err(io::Error::last_os_error()); }
            stat.assume_init()
        };
        (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64)
    };
    #[cfg(windows)]
    let free = {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0;
        // SAFETY: `path` is terminated and the only requested output is writable.
        if unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        free
    };
    if free < bytes { return Err(io::Error::from(ErrorKind::StorageFull)); }
    Ok(())
}

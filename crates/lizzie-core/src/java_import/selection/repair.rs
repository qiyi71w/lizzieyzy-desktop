//! A repair names a parsed operand, never a token or destination supplied by the UI.
//! Only original local commands can acquire edits. Re-read and resolve them on every retry.
use super::*;
use crate::api::JavaEngineRepair;
use sha2::{Digest, Sha256};
use std::path::Component;

#[cfg(windows)]
mod windows;

#[derive(PartialEq)]
pub(in crate::java_import) struct Operand {
    token: usize,
    pub(super) kind: ImportFileKind,
    pub(super) path: PathBuf,
    pub(super) missing: bool,
    pub(super) group: usize,
}

impl Operand {
    pub(super) fn new(token: usize, kind: ImportFileKind, path: PathBuf, missing: bool) -> Self {
        Self { token, kind, path, missing, group: 0 }
    }
}

// Canonicalize the deepest existing parent of a moved path. A broken link, a parent
// traversal through a missing directory or denied access is not evidence of containment.
fn physical_prefix(path: &Path) -> Option<(PathBuf, &Path)> {
    use std::io::ErrorKind::NotFound;
    if !path.is_absolute() { return None; }
    #[cfg(windows)]
    windows::check_traversal(path)?;
    for parent in path.ancestors() {
        match parent.canonicalize() {
            Ok(real) => {
                let tail = path.strip_prefix(parent).ok()?;
                if !tail.as_os_str().is_empty() && (!real.is_dir() || !normal_tail(tail)) { return None; }
                return Some((real, tail));
            }
            Err(e) if e.kind() == NotFound && parent.symlink_metadata().is_err_and(|e| e.kind() == NotFound) => {}
            Err(_) => return None,
        }
    }
    None
}

fn normal_tail(tail: &Path) -> bool {
    tail.components().all(|part| match part {
        #[cfg(windows)]
        Component::Normal(name) => windows::ordinary_name(name),
        #[cfg(not(windows))]
        Component::Normal(_) => true,
        _ => false,
    })
}

// A destination always needs a physical anchor. The comparison name of an old
// reference is never used as a file name or as evidence for a write.
fn location(path: &Path) -> Option<PathBuf> {
    let (mut real, tail) = physical_prefix(path)?;
    real.extend(tail.components());
    Some(real)
}

fn destination_root(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    if windows::absent_drive(path)? { return None; }
    let (real, tail) = physical_prefix(path)?;
    (tail.as_os_str().is_empty() && real.is_dir()).then_some(real)
}

#[derive(Hash, PartialEq, Eq)]
struct SourceName {
    anchor: PathBuf,
    missing: PathBuf,
}

impl SourceName {
    // Return the unmodified tail alongside its comparison key for relocation.
    fn read(path: &Path) -> Option<(Self, &Path)> {
        #[cfg(windows)]
        if windows::absent_drive(path)? {
            return Some((Self { anchor: PathBuf::new(), missing: windows::comparison_name(path) }, path));
        }
        let (anchor, tail) = physical_prefix(path)?;
        #[cfg(windows)]
        if !tail.as_os_str().is_empty() && windows::ignores_case(&anchor) {
            return Some((Self { anchor, missing: windows::comparison_name(tail) }, tail));
        }
        Some((Self { anchor, missing: tail.to_owned() }, tail))
    }

    fn relative(&self, path: &Path) -> Option<PathBuf> {
        let (name, tail) = Self::read(path)?;
        // A missing root and the operand must agree on the exact physical prefix.
        // An existing root can contain additional real directories, including links.
        let mut relative = if self.missing.as_os_str().is_empty() {
            name.anchor.strip_prefix(&self.anchor).ok()?.to_owned()
        } else {
            if self.anchor != name.anchor { return None; }
            PathBuf::new()
        };
        if !name.missing.starts_with(&self.missing) { return None; }
        relative.extend(tail.components().skip(self.missing.components().count()));
        Some(relative)
    }
}

#[derive(Default)]
pub(super) struct Users {
    names: HashMap<SourceName, usize>,
    handles: HashMap<same_file::Handle, usize>,
    groups: Vec<Vec<u32>>,
}

impl Users {
    pub(super) fn register(&mut self, index: u32, path: &Path) -> usize {
        let resolved = SourceName::read(path);
        let existing = resolved.as_ref().is_some_and(|(_, tail)| tail.as_os_str().is_empty());
        let name = resolved.map(|(name, _)| name).unwrap_or_else(|| SourceName { anchor: path.to_owned(), missing: PathBuf::new() });
        let group = *self.names.entry(name).or_insert_with(|| {
            let next = self.groups.len();
            if existing && path.is_file() {
                if let Ok(handle) = same_file::Handle::from_path(path) {
                    return *self.handles.entry(handle).or_insert(next);
                }
            }
            next
        });
        if group == self.groups.len() { self.groups.push(Vec::new()); }
        if self.groups[group].last() != Some(&index) { self.groups[group].push(index); }
        group
    }

    pub(super) fn others(&self, group: usize, index: u32) -> impl Iterator<Item = u32> + '_ {
        self.groups[group].iter().copied().filter(move |&i| i != index)
    }
}

// Keep a private fingerprint, not a copy of the original settings. A unique entry
// can move. Equal entries have no independent key, so bind them to this exact list.
type Identity = [u8; 32];

pub(super) fn identities(engines: &[MappedEngine], entries: Option<&Vec<Value>>) -> Vec<Identity> {
    let mut counts = HashMap::new();
    let mut ids: Vec<Identity> = engines.iter().map(|engine| {
        let mut hash = Sha256::new();
        if let Some(list) = entries {
            serde_json::to_writer(&mut hash, &list[engine.java_index])
        } else {
            // Parallel lists in older profiles have no entry object or persisted id.
            let p = &engine.profile;
            serde_json::to_writer(&mut hash, &(&p.name, &p.command, p.width, p.height, p.komi))
        }.expect("JSON value writes to digest");
        let id = hash.finalize().into();
        *counts.entry(id).or_insert(0) += 1;
        id
    }).collect();
    if counts.len() != ids.len() {
        let order = Sha256::digest(ids.as_flattened());
        for (index, id) in ids.iter_mut().enumerate() {
            if counts[id] > 1 {
                *id = Sha256::new().chain_update(order).chain_update(index.to_le_bytes()).finalize().into();
            }
        }
    }
    ids
}

#[derive(PartialEq)]
pub(super) struct LocalCommand {
    pub(super) original: Identity,
    pub(super) operands: Vec<Operand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Replacement {
    path: String,
    target: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::java_import) struct Edit {
    paths: HashMap<usize, Replacement>,
}

impl Edit {
    pub(super) fn path(&self, token: usize) -> Option<&str> {
        self.paths.get(&token).map(|r| r.path.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::java_import) struct Repairs {
    directory: PathBuf,
    entries: HashMap<Identity, Edit>,
}

impl Repairs {
    pub(super) fn matching(&self, directory: &Path, id: &Identity) -> Option<Edit> {
        if self.directory != directory { return None; }
        let mut edit = self.entries.get(id)?.clone();
        // Never replay a move through a link that was redirected after the user chose it.
        edit.paths.retain(|_, r| location(Path::new(&r.path)).as_ref() == Some(&r.target));
        (!edit.paths.is_empty()).then_some(edit)
    }

    pub(super) fn insert(&mut self, directory: &Path, id: Identity, edit: Edit) {
        if self.entries.is_empty() { self.directory = directory.to_owned(); }
        self.entries.insert(id, edit);
    }
}

impl EngineBatch {
    pub(crate) fn same_local_origin(&self, index: usize, old: &Self, previous: usize) -> bool {
        fn original(local: &Option<LocalCommand>) -> Option<&Identity> { local.as_ref().map(|c| &c.original) }
        original(&self.local[index]) == original(&old.local[previous])
    }

    pub(crate) fn repaired_source(&self, repair: JavaEngineRepair, own: &[PathBuf]) -> Result<JavaSource, RepairFailure> {
        use RepairFailure::{InvalidRoots, Unchanged};
        let mut source = self.source.clone();
        let mut changed = false;
        let mut replace = |command: &LocalCommand, operand: &Operand, path: &Path, target: PathBuf| {
            let value = path.to_str().ok_or(Unchanged)?;
            if value.contains('"') && value.contains('\'') || sanitize(value) != value { return Err(Unchanged); }
            if source.repairs.entries.is_empty() { source.repairs.directory.clone_from(&self.directory); }
            let edit = source.repairs.entries.entry(command.original).or_default();
            edit.paths.insert(operand.token, Replacement { path: value.to_owned(), target });
            changed = true;
            Ok(())
        };
        match repair {
            JavaEngineRepair::Program { path } => {
                let path = PathBuf::from(path);
                if !path.is_absolute() || !path.is_dir() { return Err(Unchanged); }
                source.program_dir = Some(path);
                source.refused_program_dir = None;
                return Ok(source.without_own_program(own));
            }
            JavaEngineRepair::File { index, reference, path, only } => {
                let group = self.local.get(index as usize).and_then(Option::as_ref)
                    .and_then(|c| c.operands.get(reference as usize)).ok_or(Unchanged)?.group;
                let path = Path::new(&path);
                if !path.is_absolute() || !path.is_file() { return Err(Unchanged); }
                let target = path.canonicalize().map_err(|_| Unchanged)?;
                for (i, command) in self.local.iter().enumerate() {
                    if only && i != index as usize { continue; }
                    let Some(command) = command else { continue };
                    for operand in command.operands.iter().filter(|o| o.group == group) {
                        replace(command, operand, path, target.clone())?;
                    }
                }
            }
            JavaEngineRepair::Root { old, new } => {
                // The old folder may already have been moved. The destination must exist.
                let old = SourceName::read(Path::new(&old)).map(|(name, _)| name)
                    .filter(|p| !p.missing.as_os_str().is_empty() || p.anchor.is_dir());
                let new = Path::new(&new);
                let real_new = destination_root(new);
                let (Some(old), Some(real_new)) = (&old, &real_new) else {
                    return Err(InvalidRoots { old: old.is_none(), new: real_new.is_none() });
                };
                for command in self.local.iter().flatten() {
                    for operand in &command.operands {
                        let Some(relative) = old.relative(&operand.path) else { continue };
                        if relative.as_os_str().is_empty() { continue; }
                        let path = new.join(relative);
                        if let Some(target) = location(&path).filter(|p| p.starts_with(real_new)) {
                            replace(command, operand, &path, target)?;
                        }
                    }
                }
            }
        }
        changed.then_some(source).ok_or(Unchanged)
    }
}

//! A repair names a parsed operand, never a token or destination supplied by the UI.
//! Only original local commands can acquire edits. Re-read and resolve them on every retry.
use super::*;
use crate::api::JavaEngineRepair;
use sha2::{Digest, Sha256};
use std::path::Component;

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
fn location(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() { return None; }
    for parent in path.ancestors() {
        match parent.canonicalize() {
            Ok(mut real) => {
                for part in path.strip_prefix(parent).ok()?.components() {
                    let Component::Normal(name) = part else { return None };
                    real.push(name);
                }
                return Some(real);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && parent.symlink_metadata().is_err() => {}
            Err(_) => return None,
        }
    }
    None
}

#[derive(Default)]
pub(super) struct Users {
    names: HashMap<PathBuf, usize>,
    handles: HashMap<same_file::Handle, usize>,
    groups: Vec<Vec<u32>>,
}

impl Users {
    pub(super) fn register(&mut self, index: u32, path: &Path) -> usize {
        let name = location(path).unwrap_or_else(|| path.to_owned());
        let group = *self.names.entry(name).or_insert_with(|| {
            let next = self.groups.len();
            if path.is_absolute() && path.is_file() {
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
                let old = location(Path::new(&old)).filter(|p| !p.exists() || p.is_dir());
                let new = Path::new(&new);
                let real_new = location(new).filter(|p| p.is_dir());
                let (Some(old), Some(real_new)) = (&old, &real_new) else {
                    return Err(InvalidRoots { old: old.is_none(), new: real_new.is_none() });
                };
                for command in self.local.iter().flatten() {
                    for operand in &command.operands {
                        let Some(real) = location(&operand.path) else { continue };
                        let Ok(relative) = real.strip_prefix(old) else { continue };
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

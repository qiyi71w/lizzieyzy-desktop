//! A repair names a parsed operand, never a token or destination supplied by the UI.
//! Only original local commands can acquire edits. Re-read and resolve them on every retry.
use super::*;
use crate::api::JavaEngineRepair;
use sha2::{Digest, Sha256};
use std::path::Component;

#[derive(PartialEq)]
pub(in crate::java_import) struct Operand {
    token: usize,
    inline: bool,
    pub(super) kind: ImportFileKind,
    pub(super) path: PathBuf,
    pub(super) missing: bool,
    pub(super) group: usize,
}

impl Operand {
    pub(super) fn new(token: usize, kind: ImportFileKind, path: PathBuf, missing: bool, inline: bool) -> Self {
        Self { token, inline, kind, path, missing, group: 0 }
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
    inline: bool,
    path: String,
    target: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Edit {
    paths: HashMap<usize, Replacement>,
}

impl Edit {
    pub(super) fn apply(&self, command: &mut String) {
        let mut token = 0;
        if let Some(edited) = replace_values(command, |value| {
            let replacement = self.paths.get(&token);
            token += 1;
            let Replacement { inline, path, .. } = replacement?;
            Some(if *inline { format!("{}={path}", value.split_once('=')?.0) } else { path.clone() })
        }) { *command = edited; }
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

    pub(crate) fn repaired_source(&self, repair: JavaEngineRepair, own: &[PathBuf]) -> Option<JavaSource> {
        let mut source = self.source.clone();
        let mut changed = false;
        let mut replace = |command: &LocalCommand, operand: &Operand, path: &Path, target: PathBuf| {
            let value = path.to_str()?;
            if value.contains('"') && value.contains('\'') || sanitize(value) != value { return None; }
            if source.repairs.entries.is_empty() { source.repairs.directory.clone_from(&self.directory); }
            let edit = source.repairs.entries.entry(command.original).or_default();
            edit.paths.insert(operand.token, Replacement { inline: operand.inline, path: value.to_owned(), target });
            changed = true;
            Some(())
        };
        match repair {
            JavaEngineRepair::Program { path } => {
                let path = PathBuf::from(path);
                if !path.is_absolute() || !path.is_dir() { return None; }
                source.program_dir = Some(path);
                source.refused_program_dir = None;
                return Some(source.without_own_program(own));
            }
            JavaEngineRepair::File { index, reference, path, only } => {
                let group = self.local.get(index as usize)?.as_ref()?.operands.get(reference as usize)?.group;
                let path = Path::new(&path);
                if !path.is_absolute() || !path.is_file() { return None; }
                let target = path.canonicalize().ok()?;
                for (i, command) in self.local.iter().enumerate() {
                    if only && i != index as usize { continue; }
                    let Some(command) = command else { continue };
                    for operand in command.operands.iter().filter(|o| o.group == group) {
                        replace(command, operand, path, target.clone())?;
                    }
                }
            }
            JavaEngineRepair::Root { old, new } => {
                let old = location(Path::new(&old))?;
                let new = Path::new(&new);
                if !new.is_absolute() || !new.is_dir() { return None; }
                let real_new = new.canonicalize().ok()?;
                for command in self.local.iter().flatten() {
                    for operand in &command.operands {
                        let Some(real) = location(&operand.path) else { continue };
                        let Ok(relative) = real.strip_prefix(&old) else { continue };
                        if relative.as_os_str().is_empty() { continue; }
                        let path = new.join(relative);
                        if let Some(target) = location(&path).filter(|p| p.starts_with(&real_new)) {
                            replace(command, operand, &path, target)?;
                        }
                    }
                }
            }
        }
        changed.then_some(source)
    }
}

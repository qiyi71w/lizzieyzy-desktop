//! A repair names a parsed operand, never a token or destination supplied by the UI.
//! Only original local commands can acquire edits. Re-read and resolve them on every retry.
use super::*;
use crate::api::JavaEngineRepair;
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    id: Option<String>,
    name: String,
    command: String,
    initial: String,
}

#[derive(PartialEq)]
pub(super) struct LocalCommand {
    original: Identity,
    pub(super) operands: Vec<Operand>,
}

impl LocalCommand {
    pub(super) fn new(profile: &EngineProfile, original: Option<&Value>) -> Self {
        let original = Identity {
            id: original.and_then(|e| e.get("id")?.as_str()).filter(|s| !s.trim().is_empty()).map(str::to_owned),
            name: profile.name.clone(), command: profile.command.clone(), initial: profile.initial_command.clone(),
        };
        Self { original, operands: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    original: Identity,
    paths: HashMap<usize, (bool, String)>,
}

impl Edit {
    pub(super) fn apply(&self, command: &mut String) {
        let mut token = 0;
        if let Some(edited) = replace_values(command, |value| {
            let replacement = self.paths.get(&token);
            token += 1;
            let (inline, path) = replacement?;
            Some(if *inline { format!("{}={path}", value.split_once('=')?.0) } else { path.clone() })
        }) { *command = edited; }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::java_import) struct Repairs {
    directory: PathBuf,
    entries: HashMap<u32, Edit>,
}

impl Repairs {
    pub(super) fn matching(&self, directory: &Path, entries: Option<&Vec<Value>>, engines: &[MappedEngine]) -> HashMap<u32, Edit> {
        if self.directory != directory { return HashMap::new(); }
        self.entries.iter().filter_map(|(&index, edit)| {
            let original = &edit.original;
            let mut matches = engines.iter().filter(|e| {
                let id = entries.and_then(|list| list[e.java_index]["id"].as_str()).filter(|s| !s.trim().is_empty());
                id == original.id.as_deref() && e.profile.name == original.name && e.profile.command == original.command
                    && e.profile.initial_command == original.initial
            }).map(|e| e.java_index as u32);
            let first = matches.next()?;
            // Indistinguishable duplicates support independent edits within one unchanged
            // list. Never guess a new position for an ambiguous command.
            let next = match matches.next() {
                None => first,
                Some(second) if first == index || second == index || matches.any(|i| i == index) => index,
                Some(_) => return None,
            };
            Some((next, edit.clone()))
        }).collect()
    }

    pub(super) fn insert(&mut self, directory: &Path, index: u32, edit: Edit) {
        if self.entries.is_empty() { self.directory = directory.to_owned(); }
        self.entries.insert(index, edit);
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
        let mut replace = |index: usize, command: &LocalCommand, operand: &Operand, path: &Path| {
            let value = path.to_str()?;
            if value.contains('"') && value.contains('\'') || sanitize(value) != value { return None; }
            source.repairs.directory.clone_from(&self.directory);
            let edit = source.repairs.entries.entry(index as u32).or_insert_with(|| Edit {
                original: command.original.clone(), paths: HashMap::new(),
            });
            edit.paths.insert(operand.token, (operand.inline, value.to_owned()));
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
                for (i, command) in self.local.iter().enumerate() {
                    if only && i != index as usize { continue; }
                    let Some(command) = command else { continue };
                    for operand in command.operands.iter().filter(|o| o.group == group) {
                        replace(i, command, operand, path)?;
                    }
                }
            }
            JavaEngineRepair::Root { old, new } => {
                let old = location(Path::new(&old))?;
                let new = Path::new(&new);
                if !new.is_absolute() || !new.is_dir() { return None; }
                let real_new = new.canonicalize().ok()?;
                for (i, command) in self.local.iter().enumerate() {
                    let Some(command) = command else { continue };
                    for operand in &command.operands {
                        let Some(real) = location(&operand.path) else { continue };
                        let Ok(relative) = real.strip_prefix(&old) else { continue };
                        if relative.as_os_str().is_empty() { continue; }
                        let path = new.join(relative);
                        if location(&path).is_some_and(|p| p.starts_with(&real_new)) {
                            replace(i, command, operand, &path)?;
                        }
                    }
                }
            }
        }
        changed.then_some(source)
    }
}

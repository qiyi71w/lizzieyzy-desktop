//! Compare only active command references corroborated by the exact receipt that
//! introduced that entry. Neither a receipt nor a UI choice supplies a path to open.
use super::*;
use crate::api::{ConfigChange, ConfigHistoryView, ConfigVersionView};
use crate::sanitize::sanitize;
use crate::storage::folder::{CONFIGS, ENGINES};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Baseline {
    physical: Option<String>,
    linked: bool,
    pub(super) local: String,
    pub(super) origin: String,
    generation: u64,
}

/// A path follows an editor's atomic save. For *different* hard-link names, require
/// evidence of the same file, including birth time where available to avoid inode reuse.
pub(super) fn physical(path: &Path) -> io::Result<(Option<String>, bool)> {
    let meta = fs::metadata(path)?;
    #[cfg(unix)]
    let (volume, file, links) = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino(), meta.nlink())
    };
    #[cfg(windows)]
    let (volume, file, links) = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
        let handle = fs::File::open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: handle stays open and info is writable for this call.
        if unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        (info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow), info.nNumberOfLinks)
    };
    Ok((meta.created().ok().map(|birth| key(format!("{volume}:{file}:{birth:?}").as_bytes())), links > 1))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct User {
    position: usize,
    label: String,
    profile: String,
    receipt: Option<String>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ConfigInputs {
    users: BTreeMap<PathBuf, Vec<User>>,
    programs: BTreeMap<PathBuf, Vec<User>>,
    reserved: BTreeSet<PathBuf>,
    pub(super) roots: Vec<PathBuf>,
    preview: u64,
    choices: Vec<String>,
}

/// Where `path` really is, following parent aliases even when its last parts are missing.
fn located(path: &Path) -> Option<PathBuf> {
    let mut existing = path.to_owned();
    let mut suffix = PathBuf::new();
    let mut links = 0;
    let mut resolved = loop {
        match fs::canonicalize(&existing) {
            Ok(real) => break real,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // A dangling symlink can start working again on restore. Follow it
                // for impact only; guard() still forbids publication through links.
                if let Ok(alias) = fs::read_link(&existing) {
                    links += 1;
                    if links > 40 { return None; }
                    existing = existing.parent()?.join(alias);
                } else {
                    let parent = existing.parent()?;
                    let leaf = existing.strip_prefix(parent).ok()?;
                    suffix = if suffix.as_os_str().is_empty() { leaf.to_owned() } else { leaf.join(suffix) };
                    existing = parent.to_owned();
                }
            }
            Err(_) => return None,
        }
    };
    if !suffix.as_os_str().is_empty() { resolved.push(suffix); }
    Some(lexical(&resolved))
}

/// The managed file a launch names, from its working directory, also when it is missing.
/// Only the spelling stored by the importer proves origin.
fn managed(root: &Path, path: &Path) -> Option<PathBuf> {
    let absolute = located(path)?;
    let relative = absolute.strip_prefix(root).ok()?;
    if relative.starts_with(CONFIGS) || relative.starts_with(ENGINES) { Some(absolute) } else { None }
}

impl ConfigInputs {
    pub(super) fn references(&self, path: &Path) -> bool { self.users.contains_key(path) }

    pub(super) fn reserved(&self, dir: &Path) -> bool { self.reserved.contains(dir) }

    pub(super) fn receipts(&self) -> BTreeSet<&str> {
        self.users.values().chain(self.programs.values()).flatten().filter_map(|u| u.receipt.as_deref()).collect()
    }

    pub(crate) fn new(config: &crate::settings::Config, root: &Path, roots: &[PathBuf], preview: u64, choices: Vec<String>) -> Self {
        let mut inputs = Self { roots: roots.to_vec(), preview, choices, ..Self::default() };
        let import = root.join(IMPORT_DIR);
        // Also while the folder is missing: launches may still name files in it.
        let real = located(&import).unwrap_or_else(|| import.clone());
        let mut collect = |command: &str, id: &str, position, label: String, receipt: Option<&String>| {
            if crate::engine::ssh::is_external_ssh(command) { return; }
            let Some(launch) = crate::engine::gtp::prepare_launch(command, roots) else { return };
            let mut add = |path: &str, config: bool, program: bool| {
                let Some(actual) = managed(&real, &launch.resolve(Path::new(path))) else { return };
                let relative = actual.strip_prefix(&real).unwrap();
                let actual = import.join(relative);
                inputs.reserved.insert(import.join(relative.components().take(2).collect::<PathBuf>()));
                let users = if config { &mut inputs.users } else if program { &mut inputs.programs } else { return };
                let proof = (Path::new(path) == actual).then_some(receipt).flatten().cloned();
                let users = users.entry(actual).or_default();
                if !users.iter().any(|u| u.position == position) {
                    users.push(User { position, profile: key(id.as_bytes()), label: label.clone(), receipt: proof });
                }
            };
            add(&launch.program, false, true);
            for (i, arg) in launch.args.iter().enumerate() {
                let Some((flag, inline)) = launch_file_option(&launch.program, arg) else { continue };
                let Some(path) = inline.or_else(|| launch.args.get(i + 1).map(String::as_str)) else { continue };
                add(path, flag.trim_start_matches('-') == "config", flag == "-jar");
            }
        };
        for (i, p) in config.engine.engines.iter().enumerate() {
            if p.ssh.is_none() && p.cloud.is_none() {
                let receipt = config.engine.java_origins.get(&p.id).and_then(|origin| origin.receipt.as_ref())
                    .or_else(|| config.engine.java_file_receipts.get(&p.id));
                collect(&p.command, &p.id, i, format!("#{} {}", i + 1, crate::java_import::shown_name(&p.name)), receipt);
            }
        }
        if config.analysis_engine.command_customized && !config.analysis_engine.use_ssh {
            collect(&config.analysis_engine.command, ANALYSIS_COMMAND_ID, ANALYSIS_COMMAND, String::new(), config.engine.java_analysis_receipt.as_ref());
        }
        inputs
    }

    fn labels(&self, target: &Path, programs: Option<&BTreeSet<PathBuf>>) -> Vec<String> {
        let direct = self.users.get(target).into_iter().flatten();
        let implicit = programs.into_iter().flatten().filter_map(|path| self.programs.get(path)).flatten()
            .filter(|user| !self.users.values().flatten().any(|other| other.position == user.position));
        let mut labels = BTreeMap::new();
        for user in direct.chain(implicit) { labels.insert(user.position, user.label.clone()); }
        labels.into_values().collect()
    }
}

#[derive(Default, Clone, Debug)]
pub(super) struct Decisions {
    pub(super) inputs: ConfigInputs,
    evidence: Evidence,
    paths: BTreeMap<String, PathBuf>,
}

#[derive(Default, Clone, Debug)]
struct Evidence {
    observed: BTreeMap<PathBuf, Option<Stamp>>,
    records: BTreeSet<String>,
    implicit: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

impl CopyPlan {
    pub(crate) fn resolved(&self) -> bool {
        self.items.iter().filter_map(|it| it.history.as_ref()).all(|h| h.selected.is_some())
    }

    pub(crate) fn restores(&self) -> bool {
        self.items.iter().filter_map(|it| it.history.as_ref()).any(|h| h.versions.iter().any(|v|
            v.change == ConfigChange::Missing && h.selected.as_ref() == Some(&v.choice)))
    }

    pub(crate) fn current_configs(&self, config: &crate::settings::Config) -> bool {
        let inputs = &self.decisions.inputs;
        let current = ConfigInputs::new(config, &self.root, &inputs.roots, 0, Vec::new());
        inputs.users == current.users && inputs.programs == current.programs && inputs.reserved == current.reserved
    }

    // Reports describe committed destinations and the surviving catalog, never a
    // pending choice or a reference removed by a full import or replacement.
    pub(crate) fn complete_configs(&mut self, config: &crate::settings::Config) {
        if self.decisions.paths.is_empty() { return; }
        let current = ConfigInputs::new(config, &self.root, &self.decisions.inputs.roots, 0, Vec::new());
        for item in &mut self.items {
            let Some(history) = &mut item.history else { continue };
            let selected = history.selected.as_ref().expect("resolved copy");
            let restored = history.versions.iter().any(|v| &v.choice == selected && v.change == ConfigChange::Missing);
            history.versions.retain_mut(|version| {
                if !matches!(version.change, ConfigChange::Missing | ConfigChange::Unavailable) || &version.choice == selected { return false; }
                let path = &self.decisions.paths[&version.choice];
                version.users = current.labels(path, self.decisions.evidence.implicit.get(path));
                !version.users.is_empty()
            });
            history.versions.insert(0, ConfigVersionView {
                path: sanitize(&item.target.to_string_lossy()), choice: selected.clone(),
                users: current.labels(&item.target, self.decisions.evidence.implicit.get(&item.target)),
                change: if restored { ConfigChange::Restored } else if item.reuse { ConfigChange::Reused } else { ConfigChange::Copied },
            });
        }
    }
}

/// A loader-visible name that originally shared the copied config. The alias is
/// a fingerprint, not an instruction to open a file named by a receipt.
#[derive(Serialize, Deserialize)]
pub(super) struct Dependency {
    program: PathBuf,
    config: PathBuf,
    alias: String,
    node: Option<String>,
}

impl CopyPlan {
    pub(super) fn dependencies(&mut self) -> io::Result<Vec<Dependency>> {
        let mut records = Vec::new();
        for link in &self.links {
            let Some(item) = self.destination(&link.real).filter(|it| it.config.is_some()) else { continue };
            let target = item.target.clone();
            if !same_file::is_same_file(&target, &link.target)? { return Err(stale()); }
            let node = physical(&target)?.0;
            let folder = self.folders.iter().find(|f| link.target.starts_with(&f.target)).ok_or_else(stale)?;
            let mut programs = BTreeSet::new();
            for file in self.files.engines.iter().flat_map(|(_, files)| files) {
                if !matches!(file.role, Role::Program { .. }) { continue; }
                if let Some(program) = self.reference(file).filter(|p| p.target.starts_with(&folder.target)) {
                    programs.insert(program.target.clone());
                }
            }
            for program in &programs {
                records.push(Dependency {
                    program: program.strip_prefix(&self.root).unwrap().to_owned(),
                    config: target.strip_prefix(&self.root).unwrap().to_owned(),
                    alias: identity(link.target.strip_prefix(&self.root).unwrap()), node: node.clone(),
                });
            }
            self.decisions.evidence.implicit.entry(target).or_default().extend(programs);
        }
        Ok(records)
    }
}

#[derive(Default)]
struct Restore {
    from: Option<PathBuf>,
    blocked: bool,
}

impl Evidence {
    /// Search only the actual, active program folder. A surviving dependency
    /// can restore its other name only if both its identity and contents agree.
    fn dependencies(&mut self, inputs: &ConfigInputs, root: &Path, history: &History, target: &Path, missing: bool, digest: &str) -> io::Result<Restore> {
        let mut restore = Restore::default();
        let config = target.strip_prefix(root).map_err(|_| stale())?;
        let engines = root.join(IMPORT_DIR).join("engines");
        for (program, users) in &inputs.programs {
            let Ok(inside) = program.strip_prefix(&engines) else { continue };
            let Some(version) = inside.components().next() else { continue };
            let dir = engines.join(version);
            let rel = program.strip_prefix(root).map_err(|_| stale())?;
            let mut seen = BTreeSet::new();
            let mut listing = None;
            for user in users {
                let Some(id) = &user.receipt else { continue };
                let Some(record) = history.records.get(id) else { continue };
                if !record.entries.iter().any(|entry| entry.profile == user.profile && entry.files.iter().any(|v| v.target == rel)) { continue; }
                for link in record.dependencies.iter().filter(|d| d.config == config && d.program == rel) {
                    if !seen.insert(&link.alias) { continue; }
                    self.records.insert(id.clone());
                    let files = listing.get_or_insert_with(|| {
                        guard(root, &dir).and_then(|_| folder_files(&dir, None, &Roots::default())).ok()
                    });
                    let alias = files.as_ref().and_then(|names| names.iter().map(|name| dir.join(name))
                        .find(|path| identity(path.strip_prefix(root).unwrap()) == link.alias));
                    let Some(path) = alias else { restore.blocked = true; continue };
                    guard(root, &path)?;
                    let stamp = Stamp::read(&path)?;
                    self.observed.insert(path.clone(), Some(stamp));
                    if link.node.is_none() || physical(&path)?.0 != link.node {
                        restore.blocked = true;
                        continue;
                    }
                    if !missing && !same_file::is_same_file(target, &path)? { continue; }
                    self.implicit.entry(target.to_owned()).or_default().insert(program.clone());
                    if missing {
                        if sha256_file(&path).map_err(io::Error::other)? != digest { restore.blocked = true; }
                        restore.from = Some(path);
                    }
                }
            }
        }
        Ok(restore)
    }
}

impl Decisions {
    pub(super) fn new(inputs: ConfigInputs) -> Self { Self { inputs, ..Self::default() } }

    pub(super) fn validate(&self, root: &Path, history: &History) -> io::Result<()> {
        if !self.evidence.records.iter().all(|id| history.records.contains_key(id)) { return Err(stale()); }
        for (path, stamp) in &self.evidence.observed {
            guard(root, path)?;
            if &local_stamp(path)? != stamp { return Err(stale()); }
        }
        Ok(())
    }

    pub(super) fn resolve(&mut self, root: &Path, history: &History, files: &EngineFiles,
                          names: &[&PathBuf], item: &mut Item) -> io::Result<()> {
        let (physical, linked) = physical(&item.real)?;
        let origin = identity(&files.roots.real[0]);
        let mut baseline = Baseline { origin: origin.clone(), physical, linked, local: item.digest.clone(), generation: 0 };
        let sources: BTreeSet<_> = names.iter().map(|name| identity(name)).collect();
        let mut versions = Vec::new();
        let mut options = Vec::new();
        let mut binding = Sha256::new();
        binding.update(&origin);
        if let Some((_, settings, stamp)) = &files.settings {
            binding.update(identity(settings));
            binding.update(format!("{stamp:?}"));
        }
        for name in names { binding.update(identity(name)); }
        binding.update(&item.digest);
        binding.update(format!("{:?}", item.stamp));
        for (index, refs) in &files.engines {
            if refs.iter().any(|f| names.binary_search(&&f.path).is_ok()) { binding.update(index.to_le_bytes()); }
        }
        for (path, users) in &self.inputs.users {
            let rel = path.strip_prefix(root).map_err(|_| stale())?;
            let mut previous = None;
            let mut prior_names = BTreeSet::new();
            for user in users {
                let Some(id) = &user.receipt else { continue };
                let Some(record) = history.records.get(id).filter(|r| r.origin == origin) else { continue };
                for entry in record.entries.iter().filter(|e| e.profile == user.profile && e.index.is_none() == user.label.is_empty()) {
                    for file in entry.files.iter().filter(|f| f.target == rel) {
                        let Some(old) = &file.config else { continue };
                        self.evidence.records.insert(id.clone());
                        if previous.is_none_or(|(_, b): (&Version, &Baseline)| b.generation < old.generation) {
                            previous = Some((file, old));
                            prior_names.clear();
                        }
                        if previous.is_some_and(|(_, b)| b.generation == old.generation) { prior_names.insert(&file.source); }
                    }
                }
            }
            let Some((file, old)) = previous else { continue };
            // The most recent owner is authoritative, even when an older entry still
            // points at this path. A visible old node wins over a replacement at its
            // former name; otherwise a unique command path survives atomic saves.
            let same_node = old.physical.is_some() && old.physical == baseline.physical;
            let same_name = prior_names.iter().any(|name| sources.contains(*name));
            if !same_node && (!same_name || prior_names.len() != 1
                || old.physical.as_ref().is_some_and(|n| files.config_nodes.contains(n))) { continue; }
            let rebound = !same_name || baseline.physical != old.physical;
            guard(root, path)?;
            let stamp = local_stamp(path)?;
            if stamp.is_some() && same_file::is_same_file(path, &item.real)? { return Err(stale()); }
            let local = stamp.as_ref().map(|_| sha256_file(path).map_err(io::Error::other)).transpose()?;
            let restore = self.evidence.dependencies(&self.inputs, root, history, path, stamp.is_none(), &item.digest)?;
            let labels = self.inputs.labels(path, self.evidence.implicit.get(path));
            let change = match local.as_ref() {
                None if restore.blocked => ConfigChange::Unavailable,
                None => ConfigChange::Missing,
                Some(d) if d == &old.local && file.baseline == item.digest => ConfigChange::Unchanged,
                Some(d) if d == &item.digest => ConfigChange::Equal,
                Some(d) if d == &old.local => ConfigChange::Source,
                Some(_) if file.baseline == item.digest => ConfigChange::Local,
                Some(_) => ConfigChange::Both,
            };
            binding.update(identity(path));
            binding.update(format!("{users:?}{labels:?}{stamp:?}{local:?}{change:?}"));
            versions.push(ConfigVersionView { path: sanitize(&path.to_string_lossy()), change,
                users: labels, choice: String::new() });
            self.evidence.observed.insert(path.clone(), stamp);
            options.push((path, local, old.generation, rebound, restore.from));
        }
        if !versions.is_empty() {
            let identity = format!("{:x}", binding.finalize());
            let source_choice = key(format!("{}:{identity}", self.inputs.preview).as_bytes());
            let mut selected = None;
            for (i, v) in versions.iter_mut().enumerate() {
                v.choice = key(format!("{source_choice}:{i}").as_bytes());
                self.paths.insert(v.choice.clone(), options[i].0.clone());
                if v.change != ConfigChange::Unavailable && self.inputs.choices.contains(&v.choice) {
                    if selected.replace(v.choice.clone()).is_some() { return Err(stale()); }
                }
            }
            if self.inputs.choices.contains(&source_choice) {
                if selected.replace(source_choice.clone()).is_some() { return Err(stale()); }
            }
            if selected.is_none() {
                // An exact active version wins over an older divergent one. Multiple
                // equally good copies need a decision; never pick by directory order.
                let mut exact = versions.iter().filter(|v| matches!(v.change, ConfigChange::Equal | ConfigChange::Unchanged));
                if let Some(v) = exact.next() {
                    if exact.next().is_none() { selected = Some(v.choice.clone()); }
                } else if versions.iter().all(|v| v.change == ConfigChange::Source) {
                    selected = Some(source_choice.clone());
                }
            }
            if let Some(index) = versions.iter().position(|v| selected.as_ref() == Some(&v.choice)) {
                let (target, local, generation, rebound, from) = &options[index];
                item.restore_from.clone_from(from);
                item.target = target.to_path_buf();
                item.reuse = local.is_some();
                if let Some(d) = local { baseline.local.clone_from(d); }
                baseline.generation = generation.saturating_add(u64::from(*rebound || versions[index].change != ConfigChange::Unchanged));
            }
            item.history = Some(ConfigHistoryView { identity, source_choice, selected, versions });
        }
        item.config = Some(baseline);
        Ok(())
    }
}

fn local_stamp(path: &Path) -> io::Result<Option<Stamp>> {
    match Stamp::read(path) {
        Ok(stamp) => Ok(Some(stamp)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

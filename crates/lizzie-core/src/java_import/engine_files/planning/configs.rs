//! Compare only active command references corroborated by the exact receipt that
//! introduced that entry. Neither a receipt nor a UI choice supplies a path to open.
use super::*;
use crate::api::{ConfigChange, ConfigHistoryView, ConfigVersionView};
use crate::sanitize::sanitize;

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
fn physical(path: &Path) -> io::Result<(Option<String>, bool)> {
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
    label: String,
    profile: String,
    receipt: Option<String>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ConfigInputs {
    users: BTreeMap<PathBuf, Vec<User>>,
    preview: u64,
    choices: Vec<String>,
}

impl ConfigInputs {
    pub(super) fn references(&self, path: &Path) -> bool { self.users.contains_key(path) }

    pub(super) fn receipts(&self) -> BTreeSet<&str> {
        self.users.values().flatten().filter_map(|u| u.receipt.as_deref()).collect()
    }

    pub(crate) fn new(config: &crate::settings::Config, root: &Path, preview: u64, choices: Vec<String>) -> Self {
        let mut inputs = Self { preview, choices, ..Self::default() };
        let mut collect = |command: &str, id: &str, label: String, receipt: Option<&String>| {
            if crate::engine::ssh::is_external_ssh(command) { return; }
            let tokens = split_command(command.trim());
            for (i, arg) in tokens.iter().enumerate().skip(1) {
                let Some((flag, inline)) = launch_file_option(&tokens[0], arg) else { continue };
                if flag.trim_start_matches('-') != "config" { continue; }
                let Some(path) = inline.or_else(|| tokens.get(i + 1).map(String::as_str)) else { continue };
                let path = Path::new(path);
                if !path.starts_with(root.join(IMPORT_DIR).join("configs")) && !path.starts_with(root.join(IMPORT_DIR).join("engines")) { continue; }
                let users = inputs.users.entry(path.to_owned()).or_default();
                let user = User { profile: key(id.as_bytes()), label: label.clone(), receipt: receipt.cloned() };
                if !users.contains(&user) { users.push(user); }
            }
        };
        for (i, p) in config.engine.engines.iter().enumerate() {
            if p.ssh.is_none() && p.cloud.is_none() {
                let receipt = config.engine.java_origins.get(&p.id).and_then(|origin| origin.receipt.as_ref());
                collect(&p.command, &p.id, format!("#{} {}", i + 1, sanitize(&p.name)), receipt);
            }
        }
        if config.analysis_engine.command_customized && !config.analysis_engine.use_ssh {
            collect(&config.analysis_engine.command, ANALYSIS_COMMAND_ID, String::new(), config.engine.java_analysis_receipt.as_ref());
        }
        inputs
    }
}

#[derive(Default, Clone, Debug)]
pub(super) struct Decisions {
    pub(super) inputs: ConfigInputs,
    observed: BTreeMap<PathBuf, Option<Stamp>>,
    records: BTreeSet<String>,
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
        self.decisions.inputs.users == ConfigInputs::new(config, &self.root, 0, Vec::new()).users
    }
}

impl Decisions {
    pub(super) fn new(inputs: ConfigInputs) -> Self { Self { inputs, ..Self::default() } }

    pub(super) fn validate(&self, root: &Path, history: &History) -> io::Result<()> {
        if !self.records.iter().all(|id| history.records.contains_key(id)) { return Err(stale()); }
        for (path, stamp) in &self.observed {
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
        let source = identity(&item.real);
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
            for user in users {
                let Some(id) = &user.receipt else { continue };
                let Some(record) = history.records.get(id).filter(|r| r.origin == origin) else { continue };
                for entry in record.entries.iter().filter(|e| e.profile == user.profile && e.index.is_none() == user.label.is_empty()) {
                    for file in entry.files.iter().filter(|f| f.target == rel) {
                        let Some(old) = &file.config else { continue };
                        let same_node = old.physical.is_some() && old.physical == baseline.physical;
                        if !same_node && (file.source != source || old.linked || linked) { continue; }
                        self.records.insert(id.clone());
                        if previous.is_none_or(|(_, b): (&Version, &Baseline)| b.generation < old.generation) {
                            previous = Some((file, old));
                        }
                    }
                }
            }
            let Some((file, old)) = previous else { continue };
            guard(root, path)?;
            let stamp = local_stamp(path)?;
            if stamp.is_some() && same_file::is_same_file(path, &item.real)? { return Err(stale()); }
            let local = stamp.as_ref().map(|_| sha256_file(path).map_err(io::Error::other)).transpose()?;
            let change = match local.as_ref() {
                None => ConfigChange::Missing,
                Some(d) if d == &old.local && file.baseline == item.digest => ConfigChange::Unchanged,
                Some(d) if d == &item.digest => ConfigChange::Equal,
                Some(d) if d == &old.local => ConfigChange::Source,
                Some(_) if file.baseline == item.digest => ConfigChange::Local,
                Some(_) => ConfigChange::Both,
            };
            binding.update(identity(path));
            binding.update(format!("{users:?}{stamp:?}{local:?}"));
            versions.push(ConfigVersionView { path: sanitize(&path.to_string_lossy()), change,
                users: users.iter().map(|u| u.label.clone()).collect(), choice: String::new() });
            self.observed.insert(path.clone(), stamp);
            options.push((path, local, old.generation));
        }
        if !versions.is_empty() {
            let identity = format!("{:x}", binding.finalize());
            let source_choice = key(format!("{}:{identity}", self.inputs.preview).as_bytes());
            let mut selected = None;
            for (i, v) in versions.iter_mut().enumerate() {
                v.choice = key(format!("{source_choice}:{i}").as_bytes());
                if self.inputs.choices.contains(&v.choice) {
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
                let (target, local, generation) = &options[index];
                item.target = target.to_path_buf();
                item.reuse = local.is_some();
                if let Some(d) = local { baseline.local.clone_from(d); }
                baseline.generation = generation.saturating_add(u64::from(versions[index].change != ConfigChange::Unchanged));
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

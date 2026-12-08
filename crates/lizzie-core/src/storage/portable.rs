//! 便携版: the portable zip keeps its data in the program folder.
//!
//! The portable zip carries the marker file [`MARKER`] next to the program; with it, every storage
//! root is the program folder's [`USER_DATA`] folder ([`StorageRoots::portable`]), so the whole
//! folder can move to another drive or computer. Only the marker decides this: the installation
//! form (installer or portable zip) is recognized as before.
//!
//! At the portable program's first start, when its `user-data/` folder has neither settings nor an
//! earlier answer and the program installed on this computer has settings, the user is asked once
//! whether to copy that data into the folder ([`ExistingData`]). Copying only reads the installed
//! program's folders. It is put together in a work folder inside `user-data/` and moved into place
//! only once complete, so a cancelled, failed or interrupted copy leaves nothing behind and the
//! question comes again at the next start. The answer is recorded in [`ANSWER`]; after either
//! answer the question never comes again.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::{migration, StorageRoots};
use crate::settings::{self, Storage};

/// The marker file next to the program: its presence makes the program portable. Java's portable
/// package uses `.lizzie-portable`, which the Java settings import looks for, so this one differs.
pub const MARKER: &str = ".lizzieyzy-next-portable";

/// The folder next to the program that holds all of the portable program's data.
pub const USER_DATA: &str = "user-data";

/// The answer to the first start's question, in the `user-data/` folder.
pub const ANSWER: &str = "first-start.json";

/// The work folder inside `user-data/` where a copy is put together until it is complete.
const STAGING: &str = ".copying-existing-data";

/// WebView2's own folder in its data directory. The portable program's web view already has its
/// own when the question is asked (it shows the question), and the web pages' data (sign-ins,
/// caches) belongs to the web view of the installed program.
const WEBVIEW2: &str = "EBWebView";

/// Whether `program_folder` holds the portable marker.
pub fn is_marked(program_folder: &Path) -> bool {
    program_folder.join(MARKER).is_file()
}

/// How a copy ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOutcome {
    /// The data is in the `user-data/` folder.
    Copied,
    /// The copy was stopped: nothing of it is left, and the question comes again at the next
    /// start.
    Cancelled,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Answer {
    copied: bool,
}

/// The installed program's data a portable program can copy at its first start.
#[derive(Clone, Debug)]
pub struct ExistingData {
    /// The portable program's `user-data/` folder.
    target: PathBuf,
    /// The entries to copy, each to its name directly in `target`; the settings files last.
    entries: Vec<PathBuf>,
    /// The resources directory the copied settings' paths point into.
    resources: PathBuf,
    bytes: u64,
}

impl ExistingData {
    /// What the program installed on this computer (`installed`) has to copy into the portable
    /// program's roots `roots` at its first start; `None` when there is no question to ask: the
    /// roots are the installed ones, the portable program already has settings or an answer, or the
    /// installed program has no settings.
    ///
    /// The entries are those of the installed configuration root and local data root (the local
    /// data root's for local data, the configuration root's for configuration, either when only one
    /// has an entry, as with version 0.1.0's folder), without the credential storage (the portable
    /// program shares it), the update cache, the 0.1.0 move's journal and WebView2's data.
    pub fn find(roots: &StorageRoots, installed: &StorageRoots) -> Option<ExistingData> {
        if roots.config == installed.config {
            return None;
        }
        let target = roots.config.clone();
        let ours = roots.storage();
        if ours.config_file.exists() || target.join(ANSWER).exists() || !installed.storage().config_file.is_file() {
            return None;
        }
        let mut skipped = vec![
            installed.credentials.clone(),
            installed.update_cache.clone(),
            installed.local_data.join(migration::JOURNAL),
        ];
        skipped.extend(installed.webview_data.as_ref().map(|dir| dir.join(WEBVIEW2)));
        // Each name once: from the root it belongs to when that root has it.
        let mut chosen: BTreeMap<OsString, (PathBuf, bool)> = BTreeMap::new();
        let mut roots_seen: Vec<&Path> = Vec::new();
        for root in [&installed.config, &installed.local_data] {
            if roots_seen.contains(&root.as_path()) {
                continue;
            }
            roots_seen.push(root);
            let Ok(entries) = fs::read_dir(root) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if skipped.contains(&path) {
                    continue;
                }
                let name = entry.file_name();
                let config = Storage::in_config_root(&name.to_string_lossy());
                let owner = if config { &installed.config } else { &installed.local_data };
                let belongs = root == owner;
                match chosen.get(&name) {
                    Some((_, true)) => {}
                    Some(_) if !belongs => {}
                    _ => {
                        chosen.insert(name, (path, belongs));
                    }
                }
            }
        }
        let resources = chosen
            .get(std::ffi::OsStr::new("resources"))
            .map(|(path, _)| path.clone())
            .unwrap_or_else(|| installed.resources.clone());
        // The settings go into place last: once they are there, the question is answered.
        let last = |path: &PathBuf| match path.file_name().and_then(|n| n.to_str()) {
            Some("config.json") => 2,
            Some("persist.json") => 1,
            _ => 0,
        };
        let mut entries: Vec<PathBuf> = chosen.into_values().map(|(path, _)| path).collect();
        entries.sort_by_key(last);
        let bytes = entries.iter().map(|path| size(path)).sum();
        Some(ExistingData {
            target,
            entries,
            resources,
            bytes,
        })
    }

    /// The space the copy needs: the size of every file it copies.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Copies the data into the `user-data/` folder. `progress` is told the bytes copied so far,
    /// often; when it returns false the copy stops and is removed ([`CopyOutcome::Cancelled`]). The copied
    /// settings' paths into the installed program's resources directory are stored relative to the
    /// resources directory ([`settings::resource_paths`]), so they name the copied resources. An
    /// entry the folder already has keeps its own content. On an error nothing of the copy is left
    /// either. Finally the answer is recorded.
    pub fn copy(&self, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<CopyOutcome> {
        let staging = self.target.join(STAGING);
        remove_tree(&staging)?;
        let result = self.copy_into(&staging, progress).and_then(|copied| {
            if copied {
                self.place(&staging)?;
            }
            Ok(copied)
        });
        let removed = remove_tree(&staging);
        match result {
            Ok(true) => {
                removed?;
                record(&self.target, true)?;
                Ok(CopyOutcome::Copied)
            }
            Ok(false) => removed.map(|()| CopyOutcome::Cancelled),
            Err(e) => Err(e),
        }
    }

    /// Starts the portable program without the installed program's data: only the answer is
    /// recorded (with what an interrupted copy left removed).
    pub fn start_empty(&self) -> io::Result<()> {
        remove_tree(&self.target.join(STAGING))?;
        record(&self.target, false)
    }

    fn copy_into(&self, staging: &Path, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
        fs::create_dir_all(staging)?;
        let mut copy = Copier {
            copied: 0,
            buffer: vec![0; 1 << 20],
            progress,
        };
        for from in &self.entries {
            let Some(name) = from.file_name() else { continue };
            if !copy.entry(from, &staging.join(name))? {
                return Ok(false);
            }
        }
        settings::store_resource_paths(&staging.join("config.json"), &self.resources, &[])?;
        Ok(true)
    }

    /// Moves the complete copy's entries into place, the settings last.
    fn place(&self, staging: &Path) -> io::Result<()> {
        for from in &self.entries {
            let Some(name) = from.file_name() else { continue };
            let (staged, target) = (staging.join(name), self.target.join(name));
            if fs::symlink_metadata(&staged).is_ok() && fs::symlink_metadata(&target).is_err() {
                fs::rename(&staged, &target)?;
            }
        }
        Ok(())
    }
}

/// Writes the answer into `user_data`.
fn record(user_data: &Path, copied: bool) -> io::Result<()> {
    fs::create_dir_all(user_data)?;
    let bytes = serde_json::to_vec(&Answer { copied }).map_err(io::Error::other)?;
    settings::write_atomic(&user_data.join(ANSWER), &bytes)
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The size of the files under `path`; a link counts as itself.
fn size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path)
        .map(|entries| entries.flatten().map(|entry| size(&entry.path())).sum())
        .unwrap_or(0)
}

struct Copier<'a> {
    copied: u64,
    buffer: Vec<u8>,
    progress: &'a mut dyn FnMut(u64) -> bool,
}

impl Copier<'_> {
    /// Copies `from` to `to`; false when stopped.
    fn entry(&mut self, from: &Path, to: &Path) -> io::Result<bool> {
        let meta = fs::symlink_metadata(from)?;
        if meta.is_dir() {
            fs::create_dir(to)?;
            for entry in fs::read_dir(from)? {
                let entry = entry?;
                if !self.entry(&entry.path(), &to.join(entry.file_name()))? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if meta.file_type().is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
            // A Windows link to a file is copied as the file; a link to a folder is left out.
            #[cfg(not(unix))]
            if fs::metadata(from).is_ok_and(|target| target.is_file()) {
                fs::copy(from, to)?;
            }
            return Ok((self.progress)(self.copied));
        }
        let mut reader = File::open(from)?;
        let mut writer = File::create_new(to)?;
        loop {
            let read = reader.read(&mut self.buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&self.buffer[..read])?;
            self.copied += read as u64;
            if !(self.progress)(self.copied) {
                return Ok(false);
            }
        }
        writer.set_permissions(meta.permissions())?;
        if let Ok(modified) = meta.modified() {
            writer.set_modified(modified)?;
        }
        Ok((self.progress)(self.copied))
    }
}

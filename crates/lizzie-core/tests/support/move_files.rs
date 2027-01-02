//! The file operations of the `0.1.0` move and the arrangement, put through what can go wrong:
//! two volumes, copies that come out different, and a step at which the process ends or that fails.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use lizzie_core::storage::migration::{Files, Kind, SystemFiles};

/// Real file operations, with a folder optionally on another volume, copies that come out
/// different, a folder that cannot be listed, and the process ending or a step failing.
#[derive(Default)]
pub struct Fake {
    /// The folder on another volume: renaming into it is refused.
    pub other_volume: Option<PathBuf>,
    /// That volume takes the names that are one under this rule for one: a name in it means the
    /// entry there that is one with it ([`case_folding`], [`normalizing`]).
    pub fold: Option<fn(&str) -> String>,
    pub corrupt: bool,
    /// That volume gives a file one name only.
    pub one_name: bool,
    /// Copies keep their modified time in steps of two seconds, as on FAT.
    pub coarse_times: bool,
    /// The space left everywhere, instead of what is.
    pub free: Option<u64>,
    pub unreadable: Option<PathBuf>,
    /// The process ends during this change (1 is the first).
    pub end_at: Option<usize>,
    /// This change is refused; the process goes on.
    pub fail_at: Option<usize>,
    /// The change that was refused.
    pub refused: RefCell<String>,
    pub changes: Cell<usize>,
    pub ended: Cell<bool>,
    pub log: RefCell<Vec<String>>,
}

impl Fake {
    /// The entry `path` means: on a volume that folds names, the existing entry below the local
    /// data root that each name is one with.
    fn at(&self, path: &Path) -> PathBuf {
        let (Some(root), Some(fold)) = (self.other_volume.as_ref(), self.fold) else {
            return path.to_path_buf();
        };
        let Ok(rest) = path.strip_prefix(root) else {
            return path.to_path_buf();
        };
        let mut at = root.clone();
        for name in rest.iter() {
            let existing = std::fs::read_dir(&at).ok().and_then(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name())
                    .find(|n| fold(&n.to_string_lossy()) == fold(&name.to_string_lossy()))
            });
            at.push(existing.as_deref().unwrap_or(name));
        }
        at
    }
    fn alive(&self) -> io::Result<()> {
        if self.ended.get() {
            Err(io::Error::other("the process has ended"))
        } else {
            Ok(())
        }
    }
    /// The changes that were made: the one the process ended at never was.
    pub fn made(self) -> Vec<String> {
        let mut log = self.log.into_inner();
        if self.ended.get() {
            log.pop();
        }
        log
    }
    /// Counts a change; `Err` when the process ends at it, after `partial` did what a cut-off
    /// change leaves behind.
    fn change(&self, what: String, partial: impl FnOnce()) -> io::Result<()> {
        self.alive()?;
        self.changes.set(self.changes.get() + 1);
        self.log.borrow_mut().push(what);
        if self.end_at == Some(self.changes.get()) {
            partial();
            self.ended.set(true);
            return Err(io::Error::new(ErrorKind::Interrupted, "the process ended"));
        }
        if self.fail_at == Some(self.changes.get()) {
            *self.refused.borrow_mut() = self.log.borrow_mut().pop().unwrap();
            return Err(io::Error::new(ErrorKind::PermissionDenied, "refused"));
        }
        Ok(())
    }
}

impl Files for Fake {
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>> {
        self.alive()?;
        if self.unreadable.as_deref() == Some(dir) {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "refused"));
        }
        SystemFiles.list(&self.at(dir))
    }
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        self.alive()?;
        SystemFiles.kind(&self.at(path))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("rename {} -> {}", from.display(), to.display()), || {})?;
        if let Some(other) = &self.other_volume {
            if from.starts_with(other) != to.starts_with(other) {
                return Err(io::Error::new(ErrorKind::CrossesDevices, "another volume"));
            }
        }
        SystemFiles.rename(&self.at(from), &self.at(to))
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        // The folders this makes, outermost first, for the checker of durable names.
        let mut made: Vec<String> = dir
            .ancestors()
            .take_while(|d| !d.exists())
            .map(|d| d.display().to_string())
            .collect();
        made.reverse();
        self.change(format!("mkdir {} new {}", dir.display(), made.join("|")), || {})?;
        SystemFiles.create_dir_all(&self.at(dir))
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("copy {} -> {}", from.display(), to.display()), || {
            let bytes = std::fs::read(from).unwrap();
            std::fs::write(to, &bytes[..bytes.len() / 2]).unwrap();
        })?;
        SystemFiles.copy(from, &self.at(to))?;
        if self.corrupt {
            // As long as its source, so only the SHA-256 tells them apart.
            let mut bytes = std::fs::read(to).unwrap();
            bytes[0] ^= 0xff;
            std::fs::write(to, bytes).unwrap();
        }
        Ok(())
    }
    fn sync(&self, path: &Path) -> io::Result<()> {
        self.change(format!("sync {}", path.display()), || {})?;
        // No test can see what a flush adds, and thousands of them take minutes on Windows.
        self.at(path).symlink_metadata().map(|_| ())
    }
    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])> {
        self.alive()?;
        SystemFiles.digest(&self.at(file))
    }
    fn remove_file(&self, file: &Path) -> io::Result<()> {
        self.change(format!("rm {}", file.display()), || {})?;
        SystemFiles.remove_file(&self.at(file))
    }
    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        self.change(format!("rmdir {}", dir.display()), || {})?;
        SystemFiles.remove_dir(&self.at(dir))
    }
    fn read(&self, file: &Path) -> io::Result<Option<Vec<u8>>> {
        self.alive()?;
        SystemFiles.read(file)
    }
    fn append(&self, file: &Path, text: &str) -> io::Result<()> {
        let append = |text: &str| std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes());
        self.change(format!("journal {}", text.trim()), || append(&text[..text.len() / 2]).unwrap())?;
        append(text)
    }
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path, keep: &[PathBuf]) -> io::Result<()> {
        self.change("settings".into(), || {})?;
        SystemFiles.store_resource_paths(config_file, resources_dir, keep)
    }
    fn replace(&self, file: &Path, bytes: &[u8]) -> io::Result<()> {
        self.change(format!("replace {}", file.display()), || {})?;
        SystemFiles.replace(file, bytes)
    }
    fn link_target(&self, link: &Path) -> io::Result<PathBuf> {
        self.alive()?;
        SystemFiles.link_target(&self.at(link))
    }
    fn same_folder(&self, a: &Path, b: &Path) -> io::Result<bool> {
        self.alive()?;
        SystemFiles.same_folder(&self.at(a), &self.at(b))
    }
    fn copy_new(&self, from: &Path, to: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<[u8; 32]> {
        self.change(format!("copy {} -> {}", from.display(), to.display()), || {
            let bytes = std::fs::read(from).unwrap();
            std::fs::write(to, &bytes[..bytes.len() / 2]).unwrap();
        })?;
        let to = &self.at(to);
        let content = SystemFiles.copy_new(from, to, go_on)?;
        if self.corrupt {
            let mut bytes = std::fs::read(to).unwrap();
            bytes[0] ^= 0xff;
            std::fs::remove_file(to).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        if self.coarse_times {
            // For its owner also when it is marked read-only.
            let file = if cfg!(unix) { std::fs::File::open(to) } else { std::fs::File::options().append(true).open(to) }.unwrap();
            let time = from.metadata().unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(time / 2 * 2)).unwrap();
        }
        Ok(content)
    }
    fn digest_while(&self, file: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<[u8; 32]> {
        self.change(format!("compare {}", file.display()), || {})?;
        SystemFiles.digest_while(&self.at(file), go_on)
    }
    fn rename_new(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("name {} -> {}", from.display(), to.display()), || {})?;
        SystemFiles.rename_new(&self.at(from), &self.at(to))
    }
    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("link {} -> {}", from.display(), to.display()), || {})?;
        SystemFiles.hard_link(&self.at(from), &self.at(to))
    }
    fn takes_hard_links(&self, _: &Path) -> io::Result<bool> {
        self.alive()?;
        Ok(!self.one_name)
    }
    fn free_space(&self, dir: &Path) -> io::Result<u64> {
        self.alive()?;
        self.free.map_or_else(|| SystemFiles.free_space(dir), Ok)
    }
    fn volume(&self, dir: &Path) -> io::Result<u64> {
        self.alive()?;
        Ok(
            if self.other_volume.as_ref().is_some_and(|other| dir.starts_with(other)) {
                2
            } else {
                1
            },
        )
    }
}

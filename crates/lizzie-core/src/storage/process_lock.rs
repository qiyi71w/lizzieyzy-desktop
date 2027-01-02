//! 进程锁: which processes of this program use the same data.
//!
//! Every process holds the lock file [`IN_USE`] in the local data root shared for as long as it
//! runs. Changing the 引擎与棋谱文件夹 takes it alone ([`ProcessLock::alone`]), which another
//! process makes impossible; a process that starts meanwhile finds it taken and must not go on
//! ([`Start::Switching`]). Who changes the folder holds [`SWITCH`] too, so that a process giving up
//! its shared hold for a moment always gets it back.
//!
//! A file system without locks does not keep the program from starting: the lock then says why the
//! folder cannot be changed ([`ProcessLock::unsupported`]).

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// Held shared by every running process.
pub const IN_USE: &str = "in-use.lock";

/// Held by the process that changes the folder.
pub const SWITCH: &str = "folder-change.lock";

/// The outcome of [`ProcessLock::start`].
#[derive(Debug)]
pub enum Start {
    Go(ProcessLock),
    /// Another process is changing the folder: this one must not touch the data.
    Switching,
}

/// This process's hold, for as long as the value lives.
#[derive(Debug)]
pub struct ProcessLock {
    files: Result<(File, File), String>,
}

/// Why [`ProcessLock::alone`] was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum NotAlone {
    OtherProcess,
    Unsupported(String),
}

impl ProcessLock {
    /// Takes the shared hold in the local data root `dir`, which is made when missing.
    pub fn start(dir: &Path) -> Start {
        let files = std::fs::create_dir_all(dir)
            .and_then(|()| Ok((open(&dir.join(IN_USE))?, open(&dir.join(SWITCH))?)));
        let files = match files {
            Ok(files) => files,
            Err(e) => return Start::Go(ProcessLock { files: Err(e.to_string()) }),
        };
        match files.0.try_lock_shared() {
            Ok(()) => Start::Go(ProcessLock { files: Ok(files) }),
            Err(TryLockError::WouldBlock) => Start::Switching,
            Err(TryLockError::Error(e)) => Start::Go(ProcessLock { files: Err(e.to_string()) }),
        }
    }

    /// Why this process could not take its hold: the folder cannot be changed.
    pub fn unsupported(&self) -> Option<&str> {
        self.files.as_ref().err().map(String::as_str)
    }

    /// Makes this process the only one; [`ProcessLock::share`] ends it. Refused, with the shared
    /// hold as before, while another process runs.
    pub fn alone(&mut self) -> Result<(), NotAlone> {
        let (in_use, switch) = self.files.as_ref().map_err(|e| NotAlone::Unsupported(e.clone()))?;
        refused(switch.try_lock())?;
        let alone = refused(in_use.unlock().map_err(TryLockError::Error)).and_then(|()| refused(in_use.try_lock()));
        if alone.is_err() {
            self.share();
        }
        alone
    }

    /// Lets other processes start again.
    pub fn share(&mut self) {
        let Ok((in_use, switch)) = &self.files else { return };
        let _ = in_use.unlock();
        // Held alone only by who holds `switch`: this process.
        let shared = in_use.try_lock_shared();
        let _ = switch.unlock();
        if let Err(e) = shared {
            self.files = Err(e.to_string());
        }
    }
}

fn open(file: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(file)
}

fn refused(result: Result<(), TryLockError>) -> Result<(), NotAlone> {
    result.map_err(|e| match e {
        TryLockError::WouldBlock => NotAlone::OtherProcess,
        TryLockError::Error(e) => NotAlone::Unsupported(e.to_string()),
    })
}

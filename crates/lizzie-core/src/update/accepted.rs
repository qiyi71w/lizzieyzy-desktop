//! What this installation has accepted of each update channel: the highest 发布序号 and which
//! signed manifest it was. Kept across starts, so that a manifest older than one already seen (a
//! replayed or cached copy) cannot bring back a release a newer manifest withdrew.

use super::UpdateChannel;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io;
use std::path::Path;

/// The manifest accepted for one channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedRelease {
    pub sequence: u64,
    /// SHA-256 (lowercase hex) of the signed manifest text ([`super::Release::digest`]): another
    /// manifest with this sequence is the same release only with the same digest.
    pub sha256: String,
}

/// The manifests accepted for 正式 and 测试; none until a check has accepted one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcceptedReleases {
    pub stable: Option<AcceptedRelease>,
    pub beta: Option<AcceptedRelease>,
}

impl AcceptedReleases {
    pub fn get(&self, channel: UpdateChannel) -> Option<&AcceptedRelease> {
        match channel {
            UpdateChannel::Stable => self.stable.as_ref(),
            UpdateChannel::Beta => self.beta.as_ref(),
        }
    }

    pub(super) fn set(&mut self, channel: UpdateChannel, release: AcceptedRelease) {
        match channel {
            UpdateChannel::Stable => self.stable = Some(release),
            UpdateChannel::Beta => self.beta = Some(release),
        }
    }

    /// The record in `path`: none while the file does not exist; an error when it exists but
    /// cannot be read or parsed, so that it is never taken for empty and overwritten.
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Takes the lock of the record in `path` (`update-releases.lock` beside it), waiting while
    /// another program window holds it; it is released when the returned file is dropped. Whoever
    /// reads the record to save a change holds it throughout, so that no window writes a record
    /// it read before another window saved its newer one.
    pub fn lock(path: &Path) -> io::Result<File> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = File::options().create(true).truncate(false).write(true).open(path.with_extension("lock"))?;
        file.lock()?;
        Ok(file)
    }

    /// Replaces the record in `path` as a whole ([`crate::settings::write_atomic`]): an
    /// interrupted or failed save leaves the previous record.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        crate::settings::save_json(path, self)
    }
}

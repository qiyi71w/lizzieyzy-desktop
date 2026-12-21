//! 落子声 and 读秒声 files the user imports in place of the program's own: which files are
//! accepted, and the copies the settings keep of them. This product's own setting; Java plays
//! fixed files.

use std::path::{Path, PathBuf};

use crate::api::{ApiError, ErrorKind};
use crate::settings::{self, CustomStoneSound, Storage};

/// Largest file accepted. A 3-second sound is far below it in either format.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Audio formats every platform's webview plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundFormat {
    Wav,
    Mp3,
}

impl SoundFormat {
    /// The format `bytes` start with: a RIFF WAVE header, or MPEG audio layer III (an ID3v2 tag or
    /// a frame header).
    pub fn sniff(bytes: &[u8]) -> Option<SoundFormat> {
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            return Some(SoundFormat::Wav);
        }
        if bytes.starts_with(b"ID3") {
            return Some(SoundFormat::Mp3);
        }
        // Frame sync, a defined MPEG version, layer III.
        if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0 && (bytes[1] >> 3) & 3 != 1 && (bytes[1] >> 1) & 3 == 1 {
            return Some(SoundFormat::Mp3);
        }
        None
    }

    pub fn extension(self) -> &'static str {
        match self {
            SoundFormat::Wav => "wav",
            SoundFormat::Mp3 => "mp3",
        }
    }
}

/// Why a file is not accepted; the message is the interface text key the UI shows.
pub const UNREADABLE: &str = "stoneSoundUnreadable";
pub const TOO_LARGE: &str = "stoneSoundTooLarge";
pub const UNSUPPORTED: &str = "stoneSoundUnsupported";
/// A file chosen for a 落子声 slot can no longer be read or is not accepted when the settings are
/// saved; the path follows on the next line.
pub const SAVE_FAILED: &str = "product.stoneSoundSaveFailed";
/// A file chosen for a 读秒声 slot can no longer be read or is not accepted when the settings are
/// saved; the path follows on the next line.
pub const BYOYOMI_SAVE_FAILED: &str = "product.byoyomiSoundSaveFailed";

/// The bytes of the sound file at `path` and its format, or why it is not accepted. Only a regular
/// file is read, and never past the size limit: a pipe or device could block or never end, and a
/// file may grow after its size was read.
pub fn read(path: &Path) -> Result<(Vec<u8>, SoundFormat), ApiError> {
    use std::io::Read;
    let unreadable = || ApiError::new(ErrorKind::Io, UNREADABLE);
    let metadata = std::fs::metadata(path).map_err(|_| unreadable())?;
    if !metadata.is_file() {
        return Err(unreadable());
    }
    if metadata.len() > MAX_BYTES {
        return Err(ApiError::new(ErrorKind::InvalidArgument, TOO_LARGE));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ApiError::new(ErrorKind::InvalidArgument, TOO_LARGE));
    }
    let format = SoundFormat::sniff(&bytes).ok_or_else(|| ApiError::new(ErrorKind::InvalidArgument, UNSUPPORTED))?;
    Ok((bytes, format))
}

/// The folder holding the copies, in the configuration root.
pub fn sounds_dir(storage: &Storage) -> PathBuf {
    storage.config_dir.join("sounds")
}

/// Points each slot naming a copy kept in another folder's `sounds` at this program's copy of it
/// ([`crate::storage::moved_copy`]): the copies move with the configuration root, but the
/// settings name them by absolute path.
pub(crate) fn follow_moved<'a>(storage: &Storage, slots: impl IntoIterator<Item = &'a mut Option<CustomStoneSound>>) {
    let root = sounds_dir(storage);
    for slot in slots.into_iter().flatten() {
        if let Some(ours) = crate::storage::moved_copy(&root, &slot.path) {
            slot.path = ours;
        }
    }
}

/// Newly written copies belong to the settings change that made them until it is kept; dropped,
/// they are removed with the folder created for them.
pub(crate) struct SoundCopies {
    files: Vec<PathBuf>,
    created: Option<PathBuf>,
}

impl SoundCopies {
    pub(crate) fn keep(mut self) {
        self.files.clear();
        self.created = None;
    }
}

impl Drop for SoundCopies {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = std::fs::remove_file(path);
        }
        if let Some(dir) = &self.created {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// Whether `path` is one of the copies [`capture`] keeps: a file directly in the sounds folder
/// named by its content. Other files there are the user's.
fn is_copy(root: &Path, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    let Some((stem, extension)) = name.split_once('.') else { return false };
    path.parent() == Some(root)
        && stem.len() == 64
        && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && (extension == "wav" || extension == "mp3")
}

/// Why [`capture`] could not keep a chosen file.
pub(crate) enum CaptureError {
    /// The chosen file, by its path, can no longer be read or is not accepted.
    Source(String),
    /// Its copy could not be written in the settings folder.
    Write(std::io::Error),
}

/// Points every slot that names a file other than a kept copy at a copy in the sounds folder,
/// named by its content; a copy already there with other content is written again. A slot that
/// names a kept copy stays as it is, present or not.
pub(crate) fn capture<'a>(
    storage: &Storage,
    slots: impl IntoIterator<Item = &'a mut Option<CustomStoneSound>>,
) -> Result<SoundCopies, CaptureError> {
    use sha2::{Digest, Sha256};
    let root = sounds_dir(storage);
    let mut copies = SoundCopies { files: Vec::new(), created: (!root.exists()).then(|| root.clone()) };
    for slot in slots.into_iter().flatten() {
        let source = PathBuf::from(&slot.path);
        if is_copy(&root, &source) {
            continue;
        }
        let (bytes, format) = read(&source).map_err(|_| CaptureError::Source(slot.path.clone()))?;
        let file = root.join(format!("{:x}.{}", Sha256::digest(&bytes), format.extension()));
        let existing = std::fs::read(&file).ok();
        if existing.as_deref() != Some(&bytes[..]) {
            settings::write_atomic(&file, &bytes).map_err(CaptureError::Write)?;
            // A damaged copy written again stays: its name already belongs to these bytes.
            if existing.is_none() {
                copies.files.push(file.clone());
            }
        }
        slot.path = file.to_string_lossy().into_owned();
    }
    Ok(copies)
}

/// Removes the copies no sound slot (落子声 or 读秒声) names any more; the user's own files in the
/// folder stay. Best effort: a copy left behind is only unused space.
pub(crate) fn prune<'a>(storage: &Storage, slots: impl IntoIterator<Item = &'a Option<CustomStoneSound>>) {
    let root = sounds_dir(storage);
    let Ok(entries) = std::fs::read_dir(&root) else { return };
    let used: Vec<PathBuf> = slots
        .into_iter()
        .flatten()
        .map(|slot: &CustomStoneSound| PathBuf::from(&slot.path))
        .collect();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && is_copy(&root, &path) && !used.contains(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SoundFormat;

    #[test]
    fn sniffs_the_accepted_formats_only() {
        assert_eq!(SoundFormat::sniff(b"RIFF\x24\0\0\0WAVEfmt "), Some(SoundFormat::Wav));
        assert_eq!(SoundFormat::sniff(b"ID3\x04\0\0\0\0\0\0"), Some(SoundFormat::Mp3));
        // MPEG-1 layer III frame header.
        assert_eq!(SoundFormat::sniff(&[0xFF, 0xFB, 0x90, 0x64]), Some(SoundFormat::Mp3));
        // ADTS AAC (layer bits 00), Ogg and FLAC are not accepted.
        assert_eq!(SoundFormat::sniff(&[0xFF, 0xF1, 0x50, 0x80]), None);
        assert_eq!(SoundFormat::sniff(b"OggS\0\x02"), None);
        assert_eq!(SoundFormat::sniff(b"fLaC\0\0\0\x22"), None);
        assert_eq!(SoundFormat::sniff(b""), None);
    }
}

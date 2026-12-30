//! Only missing source components use Windows name comparison. Existing names
//! (including junction targets) keep the exact path returned by canonicalize.
use std::ffi::{OsStr, OsString};
use std::os::windows::{ffi::{OsStrExt, OsStringExt}, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED},
    Globalization::{LCMapStringEx, LCMAP_UPPERCASE, LOCALE_NAME_INVARIANT},
    Storage::FileSystem::{FileCaseSensitiveInfo, GetDriveTypeW, GetFileInformationByHandleEx, GetLogicalDrives,
        FILE_CASE_SENSITIVE_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES},
    System::{SystemServices::FILE_CS_FLAG_CASE_SENSITIVE_DIR, WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE}},
};

// A drive missing from the mount table is distinct from an inaccessible volume.
// Do not probe a UNC, device path or mapped share looking for an old folder.
pub(super) fn absent_drive(path: &Path) -> Option<bool> {
    let mut parts = path.components();
    let Component::Prefix(prefix) = parts.next()? else { return None };
    let (drive, plain) = match prefix.kind() {
        Prefix::Disk(d) => (d, true),
        Prefix::VerbatimDisk(d) => (d, false),
        _ => return None,
    };
    if parts.next()? != Component::RootDir { return None; }
    let drive = drive.to_ascii_uppercase();
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 { return None; }
    if mask & (1 << (drive - b'A')) == 0 {
        return (plain && super::normal_tail(parts.as_path())).then_some(true);
    }
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a nul-terminated, absolute drive root.
    match unsafe { GetDriveTypeW(root.as_ptr()) } {
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK | DRIVE_CDROM => Some(false),
        _ => None,
    }
}

// Win32 collapses parent components before opening the file. Check the part
// before each such step independently, so a missing parent cannot disappear.
pub(super) fn check_traversal(path: &Path) -> Option<()> {
    for parent in path.ancestors() {
        if parent.components().next_back() == Some(Component::ParentDir) && !parent.parent()?.is_dir() {
            return None;
        }
    }
    Some(())
}

pub(super) fn ordinary_name(name: &OsStr) -> bool {
    name.to_str().is_some_and(|s| !s.ends_with(['.', ' ']) && !s.contains([':', '"', '<', '>', '|', '?', '*', '\0']))
}

pub(super) fn ignores_case(dir: &Path) -> bool {
    let Ok(folder) = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir) else { return false };
    let mut info = FILE_CASE_SENSITIVE_INFO::default();
    // SAFETY: the open directory owns the handle; the class, buffer and size agree.
    let ok = unsafe { GetFileInformationByHandleEx(folder.as_raw_handle(), FileCaseSensitiveInfo,
        (&mut info as *mut FILE_CASE_SENSITIVE_INFO).cast(), size_of_val(&info) as u32) };
    if ok != 0 { return info.Flags & FILE_CS_FLAG_CASE_SENSITIVE_DIR == 0; }
    // Older Windows and volumes without per-directory case sensitivity use
    // ordinary Windows rules. Other errors do not justify folding names.
    matches!(std::io::Error::last_os_error().raw_os_error().map(|n| n as u32),
        Some(ERROR_INVALID_FUNCTION | ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED))
}

pub(super) fn comparison_name(tail: &Path) -> PathBuf {
    if tail.as_os_str().is_empty() { return PathBuf::new(); }
    let mut name: Vec<_> = tail.as_os_str().encode_wide().collect();
    let len = name.len() as i32;
    // SAFETY: LCMAP_UPPERCASE supports in-place mapping. Use invariant, non-
    // linguistic casing and keep the exact name if no length-preserving map exists.
    let n = unsafe { LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_UPPERCASE, name.as_ptr(), len,
        name.as_mut_ptr(), len, std::ptr::null(), std::ptr::null(), 0) };
    if n == len { OsString::from_wide(&name).into() } else { tail.to_owned() }
}

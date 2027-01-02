//! What the system says about the disk a folder is on.

use std::io;
use std::path::Path;

use serde::Serialize;

/// A disk that may not be connected the next time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
pub enum Attachment {
    Removable,
    Network,
}

/// The space the user may still fill on the disk of the existing folder `dir`.
#[cfg(unix)]
pub fn free_space(dir: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: the path is NUL-terminated; statvfs initializes the output on success.
    let stat = unsafe {
        if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        stat.assume_init()
    };
    Ok((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> io::Result<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path = wide(dir);
    let mut free = 0;
    // SAFETY: `path` is terminated and the only requested output is writable.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

/// What the file `path` is, whatever its name: its volume, its number there and how many names it
/// has.
#[cfg(unix)]
pub(crate) fn identity(path: &Path) -> io::Result<(u64, u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path)?;
    Ok((meta.dev(), meta.ino(), meta.nlink()))
}

#[cfg(windows)]
pub(crate) fn identity(path: &Path) -> io::Result<(u64, u64, u64)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    // Opened for nothing but its information.
    let file = std::fs::OpenOptions::new().access_mode(0).open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle stays open and `info` is writable for this call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let number = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((info.dwVolumeSerialNumber.into(), number, info.nNumberOfLinks.into()))
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Whether the existing folder `dir` is on a disk that may be disconnected; `None` when it is not,
/// or when the system does not tell.
#[cfg(windows)]
pub fn attachment(dir: &Path) -> Option<Attachment> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE};
    let path = wide(dir);
    let mut root = vec![0u16; path.len().max(260) + 1];
    // SAFETY: `path` is terminated and `root` holds the length it is given with.
    if unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return None;
    }
    // SAFETY: `root` was terminated by the call above.
    match unsafe { GetDriveTypeW(root.as_ptr()) } {
        DRIVE_REMOVABLE => Some(Attachment::Removable),
        DRIVE_REMOTE => Some(Attachment::Network),
        // A USB hard disk is reported as a fixed one: how it is connected tells it.
        DRIVE_FIXED => plugged_in(&root).then_some(Attachment::Removable),
        _ => None,
    }
}

/// Whether the volume mounted at `root` is on a device connected by USB, FireWire or a card reader.
#[cfg(windows)]
fn plugged_in(root: &[u16]) -> bool {
    use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BusType1394, BusTypeMmc, BusTypeSd, BusTypeUsb, GetVolumeNameForVolumeMountPointW,
    };
    use windows_sys::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR,
        STORAGE_PROPERTY_QUERY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    let mut name = [0u16; 64];
    // SAFETY: `root` is terminated and `name` holds the length it is given with.
    if unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32) } == 0 {
        return false;
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    // `\\?\Volume{…}\` is the volume's root folder; without the last separator, the device.
    let device = std::ffi::OsString::from_wide(&name[..end.saturating_sub(1)]);
    let Ok(device) = std::fs::OpenOptions::new().access_mode(0).open(device) else {
        return false;
    };
    // SAFETY: plain structures for which all zeros is a value.
    let (mut query, mut found): (STORAGE_PROPERTY_QUERY, STORAGE_DEVICE_DESCRIPTOR) = unsafe { std::mem::zeroed() };
    query.PropertyId = StorageDeviceProperty;
    query.QueryType = PropertyStandardQuery;
    let mut written = 0;
    // SAFETY: both buffers live through the call and are given with their own sizes; the handle is
    // open. The fixed part of the descriptor holds the bus type.
    let answered = unsafe {
        DeviceIoControl(
            device.as_raw_handle() as _,
            IOCTL_STORAGE_QUERY_PROPERTY,
            std::ptr::from_ref(&query).cast(),
            size_of_val(&query) as u32,
            std::ptr::from_mut(&mut found).cast(),
            size_of_val(&found) as u32,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    answered != 0 && [BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc].contains(&found.BusType)
}

#[cfg(target_os = "linux")]
pub fn attachment(dir: &Path) -> Option<Attachment> {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
    /// NFS, SMB, CIFS, SMB2 (`statfs(2)`).
    const NETWORK: [u32; 4] = [0x6969, 0x517b, 0xff53_4d42, 0xfe53_4d42];
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: the path is NUL-terminated; statfs initializes the output on success.
    let stat: libc::statfs = unsafe {
        if libc::statfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    if NETWORK.contains(&(stat.f_type as u32)) {
        return Some(Attachment::Network);
    }
    let device = std::fs::metadata(dir).ok()?.dev();
    let node = format!("/sys/dev/block/{}:{}", libc::major(device), libc::minor(device));
    // The disk, or for a partition the folder above it, says whether its medium comes out; a USB
    // disk does not say so, but its place among the devices does.
    let node = std::fs::canonicalize(node).ok()?;
    let taken_out = node
        .ancestors()
        .take(2)
        .any(|disk| std::fs::read(disk.join("removable")).is_ok_and(|text| text.first() == Some(&b'1')));
    let usb = node.iter().any(|part| part.as_bytes().starts_with(b"usb"));
    (taken_out || usb).then_some(Attachment::Removable)
}

#[cfg(target_os = "macos")]
pub fn attachment(dir: &Path) -> Option<Attachment> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: the path is NUL-terminated; statfs initializes the output on success.
    let stat: libc::statfs = unsafe {
        if libc::statfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    // The system does not tell an external disk from a built-in one here.
    (stat.f_flags & libc::MNT_LOCAL as u32 == 0).then_some(Attachment::Network)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn attachment(_: &Path) -> Option<Attachment> {
    None
}

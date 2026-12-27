//! Create the replacement with the file's own access list. Tightening an inherited
//! ACL after writing (or even before writing, after another reader got a handle)
//! would leave the new contents readable through that handle.
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{ffi::OsStrExt, fs::{MetadataExt, OpenOptionsExt}, io::{AsRawHandle, FromRawHandle}};
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Security::{DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION, GetKernelObjectSecurity,
        LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES},
    Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_NORMAL,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        GetVolumeInformationByHandleW, MoveFileExW, READ_CONTROL},
    System::SystemServices::FILE_PERSISTENT_ACLS,
};

pub(super) enum Access {
    New,
    NoAcls,
    Existing(Vec<u32>),
}

impl Access {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let mut options = File::options();
        options.access_mode(0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        let file = match options.open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::New),
            other => other?,
        };
        let mut flags = 0;
        // SAFETY: the borrowed handle stays open and only flags is requested.
        if unsafe { GetVolumeInformationByHandleW(file.as_raw_handle(), null_mut(), 0, null_mut(), null_mut(), &mut flags, null_mut(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if flags & FILE_PERSISTENT_ACLS == 0 {
            return Ok(Self::NoAcls);
        }
        let source = options.access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES).open(path)?;
        let metadata = source.metadata()?;
        // A link's ACL is not the target's, and a security descriptor does not
        // carry EFS encryption. Neither can safely authorize a staged copy.
        if metadata.is_symlink() || metadata.file_attributes() & FILE_ATTRIBUTE_ENCRYPTED != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        descriptor(&source).map(Self::Existing)
    }

    pub(super) fn create(&self, options: &OpenOptions, path: &Path) -> io::Result<File> {
        let Self::Existing(sd) = self else { return options.open(path) };
        let name = wide(path)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.as_ptr().cast_mut().cast(),
            bInheritHandle: 0,
        };
        // SAFETY: both inputs live through CreateFileW. CREATE_NEW cannot reuse
        // a stale name. No sharing until the descriptor has been checked and
        // the write has finished; the ACL still protects the closed file.
        let handle = unsafe { CreateFileW(name.as_ptr(), GENERIC_WRITE | READ_CONTROL, 0,
            &attributes, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, null_mut()) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: transfer sole ownership of the newly created handle.
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    pub(super) fn verify(&self, file: &File) -> io::Result<()> {
        if let Self::Existing(expected) = self {
            // NTFS can clear the auto-inheritance bookkeeping bit on creation.
            // Require the same protection bit and every ACE (including inherited flags).
            let mut actual = descriptor(file)?;
            let inherited = u32::from(windows_sys::Win32::Security::SE_DACL_AUTO_INHERITED) << 16;
            actual[0] ^= (actual[0] ^ expected[0]) & inherited;
            if actual != *expected {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        Ok(())
    }
}

// Keep the self-relative descriptor DWORD aligned. Compare the owner and group
// too: an owner change can grant control even with identical access rules.
fn descriptor(file: &File) -> io::Result<Vec<u32>> {
    // A mandatory integrity label can deny reads even when the DACL allows them.
    // Request only the label from the SACL; the audit list needs extra privileges.
    let parts = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION
        | LABEL_SECURITY_INFORMATION;
    let mut bytes = 0;
    // SAFETY: the size query writes only bytes, then the second call writes
    // at most that many bytes into initialized, aligned storage.
    unsafe {
        GetKernelObjectSecurity(file.as_raw_handle(), parts, null_mut(), 0, &mut bytes);
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(error);
        }
        let mut data = vec![0u32; (bytes as usize).div_ceil(4)];
        if GetKernelObjectSecurity(file.as_raw_handle(), parts, data.as_mut_ptr().cast(), bytes, &mut bytes) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(data)
    }
}

fn wide(path: &Path) -> io::Result<Vec<u16>> {
    // Unlike std::fs, the raw Win32 calls need an extended name even when
    // only the generated staging name takes the path past MAX_PATH.
    let absolute = std::path::absolute(path)?;
    let mut name: Vec<_> = absolute.as_os_str().encode_wide().collect();
    if name.len() >= 260 {
        // The file need not exist yet. Canonicalizing its directory supplies
        // the verbatim prefix for both local drives and network shares.
        if let (Some(dir), Some(file)) = (absolute.parent(), absolute.file_name()) {
            name = dir.canonicalize()?.join(file).as_os_str().encode_wide().collect();
        }
    }
    if name.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    Ok(name)
}

// Same-directory rename, without MOVEFILE_REPLACE_EXISTING: a destination
// that appeared during a first save has access rules we never inspected.
pub(super) fn publish_new(staged: &Path, target: &Path) -> io::Result<()> {
    let (from, to) = (wide(staged)?, wide(target)?);
    // SAFETY: the two NUL-terminated names live through the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

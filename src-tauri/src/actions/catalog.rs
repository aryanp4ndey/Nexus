use super::types::{ActionError, CatalogId};
use std::{fs, path::PathBuf};
use windows_sys::Win32::{
    Storage::FileSystem::{
        GetFileAttributesW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        INVALID_FILE_ATTRIBUTES,
    },
    System::SystemInformation::GetSystemDirectoryW,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTarget {
    pub id: CatalogId,
    pub path: PathBuf,
}

pub trait TargetResolver: Send + Sync {
    fn resolve(&self, id: CatalogId) -> Result<ResolvedTarget, ActionError>;
}

pub struct WindowsSystemResolver;

fn system_directory() -> Result<PathBuf, ActionError> {
    let mut buf = [0u16; 260];
    // SAFETY: buf is a valid writable UTF-16 buffer of length 260.
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 || (len as usize) >= buf.len() {
        return Err(ActionError::TargetUnavailable);
    }
    let os = std::ffi::OsString::from_wide(&buf[..len as usize]);
    Ok(PathBuf::from(os))
}

use std::os::windows::ffi::OsStrExt;
use std::os::windows::ffi::OsStringExt;

fn is_regular_non_reparse_file(path: &std::path::Path) -> bool {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: wide is null-terminated UTF-16 path.
    let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return false;
    }
    (attrs & FILE_ATTRIBUTE_DIRECTORY) == 0 && (attrs & FILE_ATTRIBUTE_REPARSE_POINT) == 0
}

impl TargetResolver for WindowsSystemResolver {
    fn resolve(&self, id: CatalogId) -> Result<ResolvedTarget, ActionError> {
        let sys_dir = system_directory()?;
        let exe_name = match id {
            CatalogId::Notepad => "notepad.exe",
            CatalogId::Calculator => "calc.exe",
        };
        let candidate = sys_dir.join(exe_name);
        if !is_regular_non_reparse_file(&candidate) {
            return Err(ActionError::TargetUnavailable);
        }
        let canon_sys = fs::canonicalize(&sys_dir).map_err(|_| ActionError::TargetUnavailable)?;
        let canon_exe = fs::canonicalize(&candidate).map_err(|_| ActionError::TargetUnavailable)?;
        if !canon_exe.starts_with(&canon_sys) {
            return Err(ActionError::TargetUnavailable);
        }
        Ok(ResolvedTarget {
            id,
            path: canon_exe,
        })
    }
}

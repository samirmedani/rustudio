//! Files shared by the effect, the agent and the window. Only administrators may create them.

use rustudio_dsp::Flow;
use rustudio_link::{FILE_ACCESS, Link};
use rustudio_system::os;
use rustudio_system::security::Access;
use std::fs::File;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use windows::Win32::Storage::FileSystem::*;
use windows::core::HSTRING;

/// Reading for everyone, writing for Windows and administrators.
const FOLDER_ACCESS: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;;0x1200a9;;;LS)(A;;0x1200a9;;;IU)";

fn folder(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let access = Access::new(FOLDER_ACCESS)?;
    let name = HSTRING::from(path.as_os_str());
    match unsafe { CreateDirectoryW(&name, Some(&access.attributes())) }.map_err(os) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            // Somebody else may have prepared it: refuse a link, then take its permissions back.
            let meta = std::fs::symlink_metadata(path)?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            access.apply(path)
        }
        other => other,
    }
}

/// Creates the shared file of a device, or keeps the existing one and its settings.
pub fn prepare(guid: &str, flow: Flow) -> io::Result<Link> {
    let dir = rustudio_link::folder();
    folder(&dir)?;
    let path = rustudio_link::path_of(&dir, guid).ok_or(io::ErrorKind::InvalidInput)?;
    let access = Access::new(FILE_ACCESS)?;
    let file = unsafe {
        let handle = CreateFileW(
            &HSTRING::from(path.as_os_str()),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            Some(&access.attributes()),
            OPEN_ALWAYS,
            FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        );
        File::from_raw_handle(handle.map_err(os)?.0)
    };
    access.apply(&path)?;
    Link::prepare(&file, flow)
}

/// Forgets the file of a device given back to Windows. An open stream may still use it.
pub fn forget(guid: &str) {
    if let Some(path) = rustudio_link::path_of(&rustudio_link::folder(), guid) {
        let _ = std::fs::remove_file(path);
    }
}

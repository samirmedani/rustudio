//! Memory-mapped file. Only the service creates it; the agent, the interface and the audio engine
//! of Windows can read it and write to it, but cannot replace it.

use crate::layout::Shared;
use rustudio_dsp::Flow;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, UnmapViewOfFile, VirtualLock,
};

/// Permissions of the file: full for Windows and the administrators, read and write for the audio
/// engine (LocalService) and the person in front of the screen.
pub const FILE_ACCESS: &str = "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x12019f;;;LS)(A;;0x12019f;;;IU)";

/// Folder of the shared files. Users cannot create files in it.
pub fn folder() -> PathBuf {
    let base =
        std::env::var_os("ProgramData").map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    base.join("Rustudio").join("devices")
}

/// File of a device, from its Windows identifier.
pub fn path_of(folder: &Path, guid: &str) -> Option<PathBuf> {
    crate::is_guid(guid)
        .then(|| folder.join(format!("{}.{}", guid.to_ascii_lowercase(), crate::layout::PROTOCOL)))
}

pub struct Link {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

// The view lives as long as the object, and all its data is atomic.
unsafe impl Send for Link {}
unsafe impl Sync for Link {}

impl Link {
    /// Prepares a file that already exists, or repairs a damaged one. Keeps the settings of a valid
    /// file.
    pub fn prepare(file: &File, flow: Flow) -> io::Result<Self> {
        if file.metadata()?.len() != size_of::<Shared>() as u64 {
            file.set_len(size_of::<Shared>() as u64)?;
        }
        let link = Self::view(file)?;
        if link.flow() != Some(flow) {
            link.initialize(flow);
        }
        Ok(link)
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        if file.metadata()?.len() != size_of::<Shared>() as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let link = Self::view(&file)?;
        link.flow().map(|_| ()).ok_or(io::ErrorKind::InvalidData)?;
        Ok(link)
    }

    fn view(file: &File) -> io::Result<Self> {
        unsafe {
            let section = CreateFileMappingW(HANDLE(file.as_raw_handle()), None, PAGE_READWRITE, 0, 0, None)?;
            let view = MapViewOfFile(section, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size_of::<Shared>());
            let error = io::Error::last_os_error();
            // The view keeps the section and the file open.
            let _ = CloseHandle(section);
            if view.Value.is_null() { Err(error) } else { Ok(Self { view }) }
        }
    }

    /// Loads the whole area into memory, so that the audio thread never waits for the disk.
    pub fn resident(&self) {
        let base = self.view.Value.cast::<u8>();
        for page in (0..size_of::<Shared>()).step_by(4096) {
            unsafe { base.add(page).read_volatile() };
        }
        // Only the settings and the measurements are locked. A refusal by Windows does no harm.
        let _ = unsafe { VirtualLock(self.view.Value, 4096) };
    }
}

impl std::ops::Deref for Link {
    type Target = Shared;
    fn deref(&self) -> &Shared {
        unsafe { &*self.view.Value.cast() }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = unsafe { UnmapViewOfFile(self.view) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_dsp::{OutputParams, VoiceParams};

    #[test]
    fn two_openings_share_the_same_settings_and_they_stay() {
        let dir = std::env::temp_dir().join(format!("rustudio-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = path_of(&dir, "{E9F27E25-7491-481D-B936-BBA6E916CA24}").unwrap();
        assert!(Link::open(&path).is_err());
        let new =
            || OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path).unwrap();
        let p = VoiceParams { on: true, output: 2., ..VoiceParams::default() };
        {
            let a = Link::prepare(&new(), Flow::Input).unwrap();
            let b = Link::open(&path).unwrap();
            b.resident();
            a.publish(&p);
            assert_eq!(b.changed::<VoiceParams>(&mut None), Some(p));
        }
        let again = Link::prepare(&new(), Flow::Input).unwrap();
        assert_eq!(again.changed::<VoiceParams>(&mut None), Some(p), "the settings survive the closing");
        drop(again);
        let other = Link::prepare(&new(), Flow::Output).unwrap();
        assert_eq!(other.flow(), Some(Flow::Output));
        assert!(other.changed::<OutputParams>(&mut None).is_none(), "nothing is left from the microphone");
        drop(other);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

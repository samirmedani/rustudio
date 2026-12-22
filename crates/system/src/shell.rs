//! The Windows shell: links, icons, shortcuts and known folders.

use crate::{os, wide};
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IPersistFile};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Interface, PCWSTR, w};

/// Opens a page or a folder with the program the person uses for it.
pub fn open(target: &str) -> io::Result<()> {
    let result = unsafe {
        ShellExecuteW(
            None::<HWND>,
            w!("open"),
            PCWSTR(wide(target).as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Windows answers with a number above 32 when it worked.
    if result.0 as usize > 32 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Folders that are not in the same place on every computer.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// Of the person, wherever Windows or OneDrive keeps it.
    Documents,
    ProgramFiles,
    ProgramData,
    Windows,
}

/// Asks Windows itself, and not the environment, which any program of the person can change.
pub fn place(place: Place) -> PathBuf {
    let (id, usual) = match place {
        Place::Documents => (&FOLDERID_Documents, r"C:\Users\Public\Documents"),
        Place::ProgramFiles => (&FOLDERID_ProgramFilesX64, r"C:\Program Files"),
        Place::ProgramData => (&FOLDERID_ProgramData, r"C:\ProgramData"),
        Place::Windows => (&FOLDERID_Windows, r"C:\Windows"),
    };
    let found = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().and_then(|path| {
        let text = unsafe { path.to_string() };
        unsafe { CoTaskMemFree(Some(path.as_ptr().cast())) };
        text.ok()
    });
    PathBuf::from(found.unwrap_or_else(|| usual.to_owned()))
}

/// Square picture, blue-green-red-alpha, with its colours already multiplied by alpha.
pub struct Image {
    pub size: u32,
    pub pixels: Vec<u8>,
}

/// Icon of a program or of any file, close to the wanted size. COM must be ready on this thread.
pub fn icon(path: &Path, size: u32) -> Option<Image> {
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let side = size as i32;
        let bitmap =
            item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let image = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        image
    }
}

unsafe fn pixels(bitmap: HBITMAP) -> Option<Image> {
    let mut info = BITMAP::default();
    if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast())) == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth as u32, info.bmHeight.unsigned_abs());
    if width != height || width == 0 || width > 1_024 {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let screen = GetDC(None);
    let lines =
        GetDIBits(screen, bitmap, 0, height, Some(pixels.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    if lines == 0 {
        return None;
    }
    // Old icons have no transparency at all: they are opaque.
    if pixels.iter().skip(3).step_by(4).all(|a| *a == 0) {
        pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    Some(Image { size: width, pixels })
}

/// Creates or replaces a shortcut. COM must be ready on this thread.
pub fn shortcut(link: &Path, target: &Path, arguments: &str, description: &str) -> io::Result<()> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).map_err(os)?;
        shell.SetPath(PCWSTR(wide(target).as_ptr())).map_err(os)?;
        shell.SetArguments(PCWSTR(wide(arguments).as_ptr())).map_err(os)?;
        shell.SetDescription(PCWSTR(wide(description).as_ptr())).map_err(os)?;
        if let Some(folder) = target.parent() {
            shell.SetWorkingDirectory(PCWSTR(wide(folder).as_ptr())).map_err(os)?;
        }
        let file: IPersistFile = shell.cast().map_err(os)?;
        file.Save(PCWSTR(wide(link).as_ptr()), true).map_err(os)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_folder_exists() {
        for name in [Place::Documents, Place::ProgramFiles, Place::ProgramData, Place::Windows] {
            assert!(place(name).is_dir(), "{name:?}");
        }
        assert!(place(Place::Windows).join("explorer.exe").is_file());
    }

    #[test]
    fn a_program_shows_its_icon() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let icon = icon(Path::new(r"C:\Windows\explorer.exe"), 32).unwrap();
        assert_eq!(icon.pixels.len(), (icon.size * icon.size * 4) as usize);
        assert!(
            icon.pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 0)
                && icon.pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 255)
        );
        assert!(super::icon(Path::new(r"C:\nothing.exe"), 32).is_none());
    }
}

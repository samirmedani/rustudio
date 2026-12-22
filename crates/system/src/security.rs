//! Permissions, written in the text form Windows documents (SDDL).

use crate::{os, wide};
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// Permissions ready to be given to Windows.
pub struct Access(PSECURITY_DESCRIPTOR);

// The descriptor is never changed once made.
unsafe impl Send for Access {}
unsafe impl Sync for Access {}

impl Access {
    pub fn new(sddl: &str) -> io::Result<Self> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(os)?;
        }
        Ok(Self(sd))
    }

    /// Valid as long as this object lives.
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }

    pub fn raw(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }

    /// Gives a file or folder this owner and these permissions. The owner matters as much: whoever
    /// made a folder could otherwise change its permissions again.
    pub fn apply(&self, path: &Path) -> io::Result<()> {
        let path = wide(path);
        let what =
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        unsafe { SetFileSecurityW(PCWSTR(path.as_ptr()), what, self.0).ok().map_err(os)? };
        Ok(())
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn token() -> io::Result<HANDLE> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(os)? };
    Ok(token)
}

/// Identifier of the account running this program: « S-1-5-21-… ».
pub fn user_sid() -> io::Result<String> {
    unsafe {
        let token = token()?;
        // Large enough for the longest identifier.
        let mut buffer = [0u64; 16];
        let mut size = 0;
        let result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        result.map_err(os)?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text).map_err(os)?;
        let sid = String::from_utf16_lossy(text.as_wide());
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(sid)
    }
}

/// True when this program has administrator rights.
pub fn is_elevated() -> bool {
    unsafe {
        let Ok(token) = token() else { return false };
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        let known = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        known.is_ok() && elevation.TokenIsElevated != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_has_an_identifier() {
        let sid = user_sid().unwrap();
        assert!(sid.starts_with("S-1-5-"), "{sid}");
        assert!(Access::new(&format!("D:P(A;;GA;;;{sid})")).is_ok());
        assert!(Access::new("nonsense").is_err());
    }
}

//! Backup and restore rights, limited to the current thread and to the time of one operation. They
//! allow writing in the keys of a driver without changing their owner.

use std::io;
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, SetLastError, WIN32_ERROR};
use windows::Win32::Security::*;
use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

pub struct Restore(());

impl Restore {
    pub fn acquire() -> io::Result<Self> {
        unsafe {
            ImpersonateSelf(SecurityImpersonation)?;
            let guard = Self(());
            let mut token = HANDLE::default();
            OpenThreadToken(GetCurrentThread(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, true, &mut token)?;
            let result = [SE_BACKUP_NAME, SE_RESTORE_NAME].iter().try_for_each(|name| {
                let mut wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
                wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
                LookupPrivilegeValueW(None, *name, &mut wanted.Privileges[0].Luid)?;
                SetLastError(WIN32_ERROR(0));
                AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None)?;
                // Windows reports a success even when the right is missing.
                GetLastError().ok()
            });
            let _ = CloseHandle(token);
            result.map(|()| guard).map_err(rustudio_system::os)
        }
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = unsafe { RevertToSelf() };
    }
}

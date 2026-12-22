//! Small COM tools.

use windows::Win32::System::Com::*;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// COM for the current thread, shared with the other threads of the program, as long as the object
/// lives.
pub struct Com(bool);

impl Com {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Text allocated by COM, given back to Windows once read.
pub(crate) fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    unsafe {
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

pub(crate) fn raw(text: &HSTRING) -> PCWSTR {
    PCWSTR(text.as_ptr())
}

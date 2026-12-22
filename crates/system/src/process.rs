//! Programs: where they come from, what they are called, how to start and stop them.

use crate::{os, wide};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Security::{
    DuplicateTokenEx, SECURITY_ATTRIBUTES, SecurityIdentification, TOKEN_ALL_ACCESS, TokenPrimary,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSGetActiveConsoleSessionId, WTSQueryUserToken,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::core::{PCWSTR, PWSTR, w};

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> io::Result<OwnedHandle> {
    unsafe { OpenProcess(access, false, pid) }
        .map(|h| unsafe { OwnedHandle::from_raw_handle(h.0) })
        .map_err(os)
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// File a running program was started from.
pub fn path_of(pid: u32) -> Option<PathBuf> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let mut buffer = vec![0u16; 32_768];
    let mut size = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(raw(&process), PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size)
            .ok()?;
    }
    Some(OsString::from_wide(&buffer[..size as usize]).into())
}

/// Every running program and the one that started it.
fn all() -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let list = OwnedHandle::from_raw_handle(list.0);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(raw(&list), &mut entry).is_ok();
        while more {
            found.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(raw(&list), &mut entry).is_ok();
        }
    }
    found
}

/// Programs that led to this one, the closest first.
pub fn parents(pid: u32) -> Vec<u32> {
    let all = all();
    let mut chain = vec![pid];
    while let Some((_, parent)) = all.iter().find(|(p, _)| Some(p) == chain.last())
        && *parent != 0
        && !chain.contains(parent)
    {
        chain.push(*parent);
    }
    chain.split_off(1)
}

/// Running programs whose file is directly in `folder`.
pub fn running_from(folder: &Path) -> Vec<(u32, PathBuf)> {
    let wanted = real(folder);
    let programs = all().into_iter().filter_map(|(pid, _)| Some((pid, path_of(pid)?)));
    programs.filter(|(_, path)| path.parent().is_some_and(|p| real(p) == wanted)).collect()
}

/// Path without links, in lower case since Windows ignores the case.
fn real(path: &Path) -> String {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().to_lowercase()
}

/// Same file or folder.
pub fn same(a: &Path, b: &Path) -> bool {
    real(a) == real(b)
}

/// Waits for the end of a program. False when it still runs after `limit`.
pub fn wait(pid: u32, limit: Duration) -> bool {
    let Ok(process) = open(pid, PROCESS_SYNCHRONIZE) else { return true };
    unsafe { WaitForSingleObject(raw(&process), limit.as_millis() as u32) == WAIT_OBJECT_0 }
}

/// Waits for the end of a program, however long it takes.
pub fn wait_end(pid: u32) {
    match open(pid, PROCESS_SYNCHRONIZE) {
        Ok(process) => {
            unsafe { WaitForSingleObject(raw(&process), INFINITE) };
        }
        // Games protected against cheating do not let others wait for them.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            while all().iter().any(|(p, _)| *p == pid) {
                std::thread::sleep(Duration::from_secs(3));
            }
        }
        Err(_) => {}
    }
}

/// Waits until a program that has just been started shows its window and has nothing else to do.
pub fn wait_until_ready(program: &Child, limit: Duration) {
    unsafe { WaitForInputIdle(HANDLE(program.as_raw_handle()), limit.as_millis() as u32) };
}

pub fn stop(pid: u32) -> io::Result<()> {
    let process = open(pid, PROCESS_TERMINATE | PROCESS_SYNCHRONIZE)?;
    unsafe {
        TerminateProcess(raw(&process), 0).map_err(os)?;
        WaitForSingleObject(raw(&process), 5_000);
    }
    Ok(())
}

/// Session of the desktop a program belongs to.
pub fn session(pid: u32) -> u32 {
    let mut session = 0;
    let _ = unsafe { ProcessIdToSessionId(pid, &mut session) };
    session
}

/// Session in front of the screen, or `None` when nobody is logged in.
pub fn console_session() -> Option<u32> {
    Some(unsafe { WTSGetActiveConsoleSessionId() }).filter(|s| *s != u32::MAX)
}

/// Name a program gives itself, such as « Google Chrome » for `chrome.exe`.
pub fn description(path: &Path) -> Option<String> {
    let file = wide(path);
    let file = PCWSTR(file.as_ptr());
    unsafe {
        let size = GetFileVersionInfoSizeW(file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |name: &str| -> Option<(*const u16, usize)> {
            let (mut value, mut length) = (std::ptr::null_mut(), 0);
            let found =
                VerQueryValueW(data.as_ptr().cast(), PCWSTR(wide(name).as_ptr()), &mut value, &mut length);
            (found.as_bool() && !value.is_null() && length > 0).then_some((value.cast(), length as usize))
        };
        let (language, _) = query(r"\VarFileInfo\Translation")?;
        let (language, page) = (language.read_unaligned(), language.add(1).read_unaligned());
        ["FileDescription", "ProductName"].into_iter().find_map(|field| {
            let (text, length) = query(&format!(r"\StringFileInfo\{language:04x}{page:04x}\{field}"))?;
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            let text = text.trim_end_matches('\0').trim();
            (!text.is_empty()).then(|| text.to_owned())
        })
    }
}

/// Asks Windows for administrator rights, runs a program without a window and gives its result.
/// The person may refuse: the error is then `PermissionDenied`.
pub fn run_elevated(program: &Path, arguments: &str) -> io::Result<u32> {
    let (file, arguments) = (wide(program), wide(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: 0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            let refused = e.code() == ERROR_CANCELLED.to_hresult();
            return Err(if refused { io::ErrorKind::PermissionDenied.into() } else { os(e) });
        }
        let process = OwnedHandle::from_raw_handle(info.hProcess.0);
        WaitForSingleObject(raw(&process), INFINITE);
        let mut code = 0;
        GetExitCodeProcess(raw(&process), &mut code).map_err(os)?;
        Ok(code)
    }
}

/// Starts a program for the person in front of the screen, with their ordinary rights. For the
/// service, which runs in another account.
pub fn start_for_user(session: u32, program: &Path, arguments: &str) -> io::Result<u32> {
    unsafe {
        let (mut user, mut token) = (HANDLE::default(), HANDLE::default());
        WTSQueryUserToken(session, &mut user).map_err(os)?;
        let user = OwnedHandle::from_raw_handle(user.0);
        DuplicateTokenEx(
            raw(&user),
            TOKEN_ALL_ACCESS,
            None::<*const SECURITY_ATTRIBUTES>,
            SecurityIdentification,
            TokenPrimary,
            &mut token,
        )
        .map_err(os)?;
        let token = OwnedHandle::from_raw_handle(token.0);
        let mut environment = std::ptr::null_mut();
        CreateEnvironmentBlock(&mut environment, Some(raw(&token)), false).map_err(os)?;
        let mut line = wide(format!("\"{}\" {arguments}", program.display()));
        let folder = wide(program.parent().unwrap_or(program));
        let mut desktop = wide(r"winsta0\default");
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..Default::default()
        };
        let mut started = PROCESS_INFORMATION::default();
        let result = CreateProcessAsUserW(
            Some(raw(&token)),
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            Some(environment),
            PCWSTR(folder.as_ptr()),
            &startup,
            &mut started,
        );
        let _ = DestroyEnvironmentBlock(environment);
        result.map_err(os)?;
        drop(OwnedHandle::from_raw_handle(started.hThread.0));
        drop(OwnedHandle::from_raw_handle(started.hProcess.0));
        Ok(started.dwProcessId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_is_found() {
        let me = std::env::current_exe().unwrap();
        let pid = std::process::id();
        assert!(same(&path_of(pid).unwrap(), &me));
        assert!(running_from(me.parent().unwrap()).iter().any(|(p, _)| *p == pid));
        assert!(!wait(pid, Duration::ZERO) && wait(u32::MAX - 3, Duration::ZERO));
        wait_end(u32::MAX - 3);
        let parents = parents(pid);
        assert!(!parents.is_empty() && !parents.contains(&pid), "{parents:?}");
        assert_eq!(path_of(4), None, "the Windows kernel has no file to show");
    }

    #[test]
    fn programs_have_a_readable_name() {
        let explorer = Path::new(r"C:\Windows\explorer.exe");
        assert!(description(explorer).is_some_and(|n| n.len() > 5), "{:?}", description(explorer));
        assert_eq!(description(Path::new(r"C:\nothing.exe")), None);
    }
}

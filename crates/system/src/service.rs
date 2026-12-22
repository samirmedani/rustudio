//! Windows services: running as one, creating and starting one.

use crate::pipe::Pipe;
use crate::security::Access;
use crate::{os, wide};
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Security::DACL_SECURITY_INFORMATION;
use windows::Win32::System::Services::*;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// Closed when dropped.
struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager(access: u32) -> io::Result<Handle> {
    unsafe { OpenSCManagerW(None, None, access) }.map(Handle).map_err(os)
}

fn open(name: &str, access: u32) -> io::Result<Handle> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    unsafe { OpenServiceW(manager.0, &HSTRING::from(name), access) }.map(Handle).map_err(os)
}

fn state(service: &Handle) -> io::Result<SERVICE_STATUS_PROCESS> {
    let mut status = SERVICE_STATUS_PROCESS::default();
    let bytes = unsafe {
        std::slice::from_raw_parts_mut((&raw mut status).cast::<u8>(), size_of::<SERVICE_STATUS_PROCESS>())
    };
    let mut size = 0;
    unsafe { QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, Some(bytes), &mut size).map_err(os)? };
    Ok(status)
}

pub fn exists(name: &str) -> bool {
    open(name, SERVICE_QUERY_STATUS).is_ok()
}

/// Starts a service, or does nothing when it already runs.
pub fn start(name: &str) -> io::Result<()> {
    let service = open(name, SERVICE_START | SERVICE_QUERY_STATUS)?;
    match unsafe { StartServiceW(service.0, None) } {
        Err(e) if e.code() != ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => Err(os(e)),
        _ => Ok(()),
    }
}

/// Starts a service if needed, sends it one line through its pipe and hands over its answers until
/// one of them returns false. Fails when it stays silent longer than `patience`.
pub fn ask(
    name: &str,
    pipe: &str,
    line: &str,
    patience: Duration,
    mut answer: impl FnMut(String) -> bool,
) -> io::Result<()> {
    let mut last = io::Error::from(io::ErrorKind::NotConnected);
    // A service about to end by itself may refuse the first call.
    for _ in 0..5 {
        start(name)?;
        match Pipe::connect(pipe, Duration::from_secs(2)).and_then(|p| p.send(line).map(|()| p)) {
            Err(e) => last = e,
            Ok(connection) => {
                let connection = connection.within(patience);
                let (begun, mut heard) = (Instant::now(), false);
                for line in connection.lines(1 << 20) {
                    heard = true;
                    if !answer(line) {
                        return Ok(());
                    }
                }
                if heard || begun.elapsed() >= patience {
                    return Err(io::ErrorKind::TimedOut.into());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(last)
}

/// Stops a service and waits for its program to end: its file can then be replaced.
pub fn end(name: &str, limit: Duration) -> io::Result<()> {
    let process = stop(name, limit)?;
    if process != 0 && !crate::process::wait(process, limit) {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(())
}

/// Stops a service, then starts it again, together with those that need it.
pub fn restart(name: &str, limit: Duration) -> io::Result<()> {
    let others = dependents(name)?;
    for other in others.iter().map(String::as_str).chain([name]) {
        stop(other, limit)?;
    }
    start(name)?;
    others.iter().rev().for_each(|other| drop(start(other)));
    Ok(())
}

/// Services that run now thanks to this one, the last one started first.
fn dependents(name: &str) -> io::Result<Vec<String>> {
    let service = open(name, SERVICE_ENUMERATE_DEPENDENTS)?;
    let (mut size, mut count) = (0, 0);
    unsafe {
        let _ = EnumDependentServicesW(service.0, SERVICE_ACTIVE, None, 0, &mut size, &mut count);
        // Made of whole pointers, for the alignment of what Windows writes there.
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        let list = buffer.as_mut_ptr().cast::<ENUM_SERVICE_STATUSW>();
        EnumDependentServicesW(service.0, SERVICE_ACTIVE, Some(list), size, &mut size, &mut count)
            .map_err(os)?;
        let found = (0..count as usize).map(|i| (*list.add(i)).lpServiceName.to_string());
        Ok(found.filter_map(Result::ok).collect())
    }
}

/// Stops a service and waits until Windows says it is. Returns the process it was in.
fn stop(name: &str, limit: Duration) -> io::Result<u32> {
    let service = open(name, SERVICE_STOP | SERVICE_QUERY_STATUS)?;
    let process = state(&service)?.dwProcessId;
    let mut status = SERVICE_STATUS::default();
    if let Err(e) = unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) }
        && e.code() != ERROR_SERVICE_NOT_ACTIVE.to_hresult()
    {
        return Err(os(e));
    }
    let end = Instant::now() + limit;
    while state(&service)?.dwCurrentState != SERVICE_STOPPED {
        if Instant::now() > end {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(process)
}

/// Removes a service, or does nothing when there is none.
pub fn delete(name: &str) -> io::Result<()> {
    let service = match open(name, windows::Win32::Storage::FileSystem::DELETE.0) {
        Err(e) if e.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST.0 as i32) => return Ok(()),
        other => other?,
    };
    match unsafe { DeleteService(service.0) } {
        Err(e) if e.code() != ERROR_SERVICE_MARKED_FOR_DELETE.to_hresult() => Err(os(e)),
        _ => Ok(()),
    }
}

/// Description of a service to create or to bring up to date.
pub struct Definition<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub program: &'a Path,
    pub arguments: &'a str,
    /// Who may start it.
    pub access: &'a str,
}

/// Creates a service started on demand, in the LocalSystem account.
pub fn install(d: &Definition) -> io::Result<()> {
    let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?;
    let command = HSTRING::from(format!("\"{}\" {}", d.program.display(), d.arguments));
    let (name, title) = (HSTRING::from(d.name), HSTRING::from(d.title));
    unsafe {
        let made = CreateServiceW(
            manager.0,
            &name,
            &title,
            SERVICE_ALL_ACCESS,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_DEMAND_START,
            SERVICE_ERROR_NORMAL,
            &command,
            None,
            None,
            None,
            None,
            None,
        );
        let service = match made {
            Ok(service) => Handle(service),
            Err(e) if e.code() == ERROR_SERVICE_EXISTS.to_hresult() => {
                let service = Handle(OpenServiceW(manager.0, &name, SERVICE_ALL_ACCESS).map_err(os)?);
                ChangeServiceConfigW(
                    service.0,
                    SERVICE_WIN32_OWN_PROCESS,
                    SERVICE_DEMAND_START,
                    SERVICE_ERROR_NORMAL,
                    &command,
                    None,
                    None,
                    None,
                    None,
                    None,
                    &title,
                )
                .map_err(os)?;
                service
            }
            Err(e) => return Err(os(e)),
        };
        let mut text = wide(d.description);
        let info = SERVICE_DESCRIPTIONW { lpDescription: PWSTR(text.as_mut_ptr()) };
        ChangeServiceConfig2W(service.0, SERVICE_CONFIG_DESCRIPTION, Some((&raw const info).cast()))
            .map_err(os)?;
        let access = Access::new(d.access)?;
        SetServiceObjectSecurity(service.0, DACL_SECURITY_INFORMATION, access.raw()).map_err(os)
    }
}

/// What the running service has to do, set once by [`run`].
static WORK: OnceLock<fn(&Stop)> = OnceLock::new();
static STOPPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the service whether Windows wants it to end.
pub struct Stop(());

impl Stop {
    pub fn wanted(&self) -> bool {
        STOPPING.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Hands this program over to Windows as a service. Returns once `work` is done, or fails at once
/// when the program was not started by Windows.
pub fn run(work: fn(&Stop)) -> io::Result<()> {
    let _ = WORK.set(work);
    let mut name = [0u16; 1];
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(name.as_mut_ptr()), lpServiceProc: Some(main) },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()).map_err(os) }
}

unsafe extern "system" fn control(
    code: u32,
    _: u32,
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) -> u32 {
    match code {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            STOPPING.store(true, std::sync::atomic::Ordering::Relaxed);
            NO_ERROR.0
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
        _ => ERROR_CALL_NOT_IMPLEMENTED.0,
    }
}

unsafe extern "system" fn main(_: u32, _: *mut PWSTR) {
    let Ok(handle) = RegisterServiceCtrlHandlerExW(PCWSTR([0u16].as_ptr()), Some(control), None) else {
        return;
    };
    let report = |state: SERVICE_STATUS_CURRENT_STATE| {
        let running = state == SERVICE_RUNNING;
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: if running { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN } else { 0 },
            ..Default::default()
        };
        let _ = SetServiceStatus(handle, &status);
    };
    report(SERVICE_RUNNING);
    if let Some(work) = WORK.get() {
        work(&Stop(()));
    }
    report(SERVICE_STOPPED);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_services_are_seen() {
        assert!(exists("Audiosrv"));
        assert!(!exists("RustudioNoSuchService"));
        assert_eq!(start("RustudioNoSuchService").unwrap_err().raw_os_error(), Some(1060));
        assert!(delete("RustudioNoSuchService").is_ok(), "nothing to do");
        assert!(run(|_| {}).is_err(), "not started by Windows");
        // The service of sound itself needs others: they know it.
        assert!(dependents("AudioEndpointBuilder").unwrap().iter().any(|s| s == "Audiosrv"));
        assert!(dependents("RustudioNoSuchService").is_err());
    }
}

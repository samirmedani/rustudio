//! Named pipes between the programs of Rustudio. A pipe can be read by one thread while another
//! writes to it, which ordinary file handles do not allow: every operation is overlapped, then
//! waited for.

use crate::os;
use crate::security::Access;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::HSTRING;

const BUFFER: u32 = 64 << 10;

/// One end of a connection.
pub struct Pipe {
    handle: OwnedHandle,
    /// Longest wait for something to read, in milliseconds.
    patience: u32,
}

/// Accepts connections under a name. Only one program can own it at a time.
pub struct Listener {
    name: HSTRING,
    access: Access,
    next: Pipe,
}

fn full(name: &str) -> HSTRING {
    HSTRING::from(format!(r"\\.\pipe\{name}"))
}

/// Starts an operation, then waits for its end, or for `limit` milliseconds.
fn wait(
    handle: HANDLE,
    limit: u32,
    start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
) -> io::Result<usize> {
    unsafe {
        let event = OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None).map_err(os)?.0);
        let mut operation = OVERLAPPED { hEvent: HANDLE(event.as_raw_handle()), ..Default::default() };
        if let Err(e) = start(&mut operation)
            && e.code() != ERROR_IO_PENDING.to_hresult()
        {
            return Err(os(e));
        }
        let late = WaitForSingleObject(operation.hEvent, limit) != WAIT_OBJECT_0;
        if late {
            let _ = CancelIoEx(handle, Some(&operation));
        }
        let mut done = 0;
        // Also waits for the end of a cancelled operation: Windows still uses its memory until then.
        match GetOverlappedResult(handle, &operation, &mut done, true) {
            Ok(()) => Ok(done as usize),
            Err(_) if late => Err(io::ErrorKind::TimedOut.into()),
            Err(e) => Err(os(e)),
        }
    }
}

const FOREVER: u32 = u32::MAX;

impl Pipe {
    fn new(raw: HANDLE) -> Self {
        Self { handle: unsafe { OwnedHandle::from_raw_handle(raw.0) }, patience: FOREVER }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    /// Gives up when the other side stays silent longer than `limit`.
    pub fn within(self, limit: Duration) -> Self {
        Self { patience: limit.as_millis().min(u128::from(FOREVER - 1)) as u32, ..self }
    }

    /// Connects to a listener, waiting for it at most `limit`.
    pub fn connect(name: &str, limit: Duration) -> io::Result<Self> {
        let name = full(name);
        let end = Instant::now() + limit;
        loop {
            // The other side may know who we are, but not act in our name.
            let opened = unsafe {
                CreateFileW(
                    &name,
                    (FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    None,
                )
            };
            match opened {
                Ok(handle) => return Ok(Self::new(handle)),
                Err(e) => {
                    let busy = e.code() == ERROR_PIPE_BUSY.to_hresult();
                    let absent = e.code() == ERROR_FILE_NOT_FOUND.to_hresult();
                    if !(busy || absent) || Instant::now() >= end {
                        return Err(os(e));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }

    /// Ends every pending operation, on both sides.
    pub fn close(&self) {
        unsafe {
            let _ = CancelIoEx(self.handle(), None);
            let _ = DisconnectNamedPipe(self.handle());
        }
    }

    /// Reads one line of text, or `None` once the other side is gone. Refuses more than `max` bytes.
    pub fn lines(&self, max: usize) -> impl Iterator<Item = String> {
        let mut reader = BufReader::with_capacity(BUFFER as usize, self);
        std::iter::from_fn(move || {
            let mut line = Vec::new();
            let n = (&mut reader).take(max as u64).read_until(b'\n', &mut line).ok()?;
            if n == 0 || line.pop() != Some(b'\n') {
                return None;
            }
            String::from_utf8(line).ok()
        })
    }

    pub fn send(&self, line: &str) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        (&mut &*self).write_all(&bytes)
    }
}

impl Read for &Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let handle = self.handle();
        let result =
            wait(handle, self.patience, |o| unsafe { ReadFile(handle, Some(buffer), None, Some(o)) });
        match result {
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE.0 as i32) => Ok(0),
            other => other,
        }
    }
}

impl Write for &Pipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let handle = self.handle();
        // A reader that has stopped reading must not hold the writer for ever.
        wait(handle, 5_000, |o| unsafe { WriteFile(handle, Some(buffer), None, Some(o)) })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Listener {
    /// Takes the name. Fails if another program already has it.
    pub fn bind(name: &str, sddl: &str) -> io::Result<Self> {
        let (name, access) = (full(name), Access::new(sddl)?);
        let next = Self::instance(&name, &access, true)?;
        Ok(Self { name, access, next })
    }

    fn instance(name: &HSTRING, access: &Access, first: bool) -> io::Result<Pipe> {
        let once = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
        let handle = unsafe {
            CreateNamedPipeW(
                name,
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | once,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                Some(&access.attributes()),
            )
        };
        if handle.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe::new(handle))
    }

    /// Waits for the next connection, or for `limit`. `None` means nobody came.
    pub fn accept(&mut self, limit: Option<Duration>) -> io::Result<Option<Pipe>> {
        let handle = self.next.handle();
        let ms = limit.map_or(FOREVER, |d| d.as_millis().min(u128::from(FOREVER - 1)) as u32);
        let arrived = wait(handle, ms, |o| match unsafe { ConnectNamedPipe(handle, Some(o)) } {
            // Somebody connected between two calls.
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => {
                unsafe { windows::Win32::System::Threading::SetEvent((*o).hEvent)? };
                Ok(())
            }
            other => other,
        });
        match arrived {
            Err(e) if e.kind() == io::ErrorKind::TimedOut => return Ok(None),
            // Come and gone already.
            Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA.0 as i32) => {}
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        // The name always has an instance waiting, so that nobody can take it over.
        let next = Self::instance(&self.name, &self.access, false)?;
        Ok(Some(std::mem::replace(&mut self.next, next)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const ANYONE: &str = "D:P(A;;GA;;;WD)";

    fn name(test: &str) -> String {
        format!("rustudio-test-{test}-{}", std::process::id())
    }

    #[test]
    fn both_sides_talk_at_the_same_time() {
        let name = name("duplex");
        let mut listener = Listener::bind(&name, ANYONE).unwrap();
        assert!(Listener::bind(&name, ANYONE).is_err(), "the name is taken");
        let client = std::thread::spawn({
            let name = name.clone();
            move || {
                let pipe = Arc::new(Pipe::connect(&name, Duration::from_secs(2)).unwrap());
                let reading = std::thread::spawn({
                    let pipe = pipe.clone();
                    move || pipe.lines(1 << 20).take(200).collect::<Vec<_>>()
                });
                // The reader is already waiting: writing must still go through.
                std::thread::sleep(Duration::from_millis(50));
                for i in 0..200 {
                    pipe.send(&format!("question {i}")).unwrap();
                }
                reading.join().unwrap()
            }
        });
        let pipe = listener.accept(None).unwrap().unwrap();
        for (i, line) in pipe.lines(1 << 20).take(200).enumerate() {
            assert_eq!(line, format!("question {i}"));
            pipe.send(&format!("answer {i} {}", "x".repeat(3_000))).unwrap();
        }
        let answers = client.join().unwrap();
        assert!(answers[199].starts_with("answer 199 ") && answers[199].len() > 3_000);
    }

    #[test]
    fn nobody_waits_for_ever() {
        let name = name("limits");
        assert!(Pipe::connect(&name, Duration::ZERO).is_err());
        let mut listener = Listener::bind(&name, ANYONE).unwrap();
        assert!(listener.accept(Some(Duration::from_millis(30))).unwrap().is_none());
        let client = Pipe::connect(&name, Duration::ZERO).unwrap();
        let server = listener.accept(Some(Duration::from_secs(1))).unwrap().unwrap();
        drop(client);
        assert_eq!(server.lines(100).next(), None);
        let _silent = Pipe::connect(&name, Duration::ZERO).unwrap();
        let server = listener.accept(Some(Duration::from_secs(1))).unwrap().unwrap();
        assert_eq!(server.within(Duration::from_millis(30)).lines(100).next(), None);
    }

    #[test]
    fn a_line_without_end_is_refused() {
        let name = name("long");
        let mut listener = Listener::bind(&name, ANYONE).unwrap();
        let client = Pipe::connect(&name, Duration::ZERO).unwrap();
        let server = listener.accept(None).unwrap().unwrap();
        client.send(&"y".repeat(300)).unwrap();
        assert_eq!(server.lines(100).next(), None);
    }

    #[test]
    fn closing_wakes_a_waiting_reader() {
        let name = name("close");
        let mut listener = Listener::bind(&name, ANYONE).unwrap();
        let _client = Pipe::connect(&name, Duration::ZERO).unwrap();
        let server = Arc::new(listener.accept(None).unwrap().unwrap());
        let reading = std::thread::spawn({
            let server = server.clone();
            move || server.lines(100).next()
        });
        std::thread::sleep(Duration::from_millis(50));
        server.close();
        assert_eq!(reading.join().unwrap(), None);
    }
}

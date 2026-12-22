//! Downloads through WinHTTP: the certificates and the proxy are those of Windows. Every address,
//! redirections included, goes through the caller's filter before anything is sent to it.

use crate::os;
use std::io::{self, Write};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Closed when dropped.
struct Handle(*mut std::ffi::c_void);

impl Handle {
    fn new(raw: *mut std::ffi::c_void) -> io::Result<Self> {
        if raw.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn number(request: &Handle, what: u32) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            what | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut value).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .ok()?;
    }
    Some(value)
}

fn header(request: &Handle, what: u32) -> Option<String> {
    let mut buffer = vec![0u16; 4_096];
    let mut size = (buffer.len() * 2) as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            what,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr().cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..size as usize / 2]))
}

fn refused(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Downloads `url` into `out`, at most `max` bytes. `trusted` decides which addresses may be
/// contacted, `progress` receives the bytes read so far. Returns the size.
pub fn get(
    url: &str,
    max: u64,
    trusted: fn(&str) -> bool,
    out: &mut dyn Write,
    progress: &mut dyn FnMut(u64),
) -> io::Result<u64> {
    let mut url = url.to_owned();
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Rustudio"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 20_000, 30_000).map_err(os)?;
        for _ in 0..6 {
            if !trusted(&url) {
                return Err(refused(format!("address refused: {url}")));
            }
            let rest = url.strip_prefix("https://").ok_or_else(|| refused(url.clone()))?;
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            let connection =
                Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
            let request = Handle::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &HSTRING::from(if path.is_empty() { "/" } else { path }),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            // Redirections are followed here, after a check.
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).map_err(os)?;
            let accept: Vec<u16> =
                "Accept: application/vnd.github+json, application/octet-stream\r\n".encode_utf16().collect();
            WinHttpSendRequest(request.0, Some(&accept), None, 0, 0, 0).map_err(os)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(os)?;
            match number(&request, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) {
                200 => return read(&request, max, out, progress),
                301 | 302 | 303 | 307 | 308 => {
                    url = header(&request, WINHTTP_QUERY_LOCATION)
                        .ok_or_else(|| io::Error::other("redirection without address"))?;
                }
                404 => return Err(io::ErrorKind::NotFound.into()),
                status => return Err(io::Error::other(format!("HTTP {status}"))),
            }
        }
    }
    Err(io::Error::other("too many redirections"))
}

unsafe fn read(
    request: &Handle,
    max: u64,
    out: &mut dyn Write,
    progress: &mut dyn FnMut(u64),
) -> io::Result<u64> {
    let expected = number(request, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
    let too_long = || io::Error::new(io::ErrorKind::InvalidData, "larger than expected");
    if expected.is_some_and(|n| n > max) {
        return Err(too_long());
    }
    let mut buffer = vec![0u8; 64 << 10];
    let mut total = 0u64;
    loop {
        let mut n = 0;
        WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut n).map_err(os)?;
        if n == 0 {
            break;
        }
        total += u64::from(n);
        if total > max {
            return Err(too_long());
        }
        out.write_all(&buffer[..n as usize])?;
        progress(total);
    }
    if expected.is_some_and(|n| n != total) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(total)
}

/// Small answer kept in memory.
pub fn text(url: &str, max: usize, trusted: fn(&str) -> bool) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    get(url, max as u64, trusted, &mut out, &mut |_| {})?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untrusted_address_is_never_contacted() {
        let error = text("https://example.invalid/", 10, |_| false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    /// Needs a connection: run with `--ignored`.
    #[test]
    #[ignore]
    fn github_answers_and_limits_hold() {
        let github =
            |url: &str| url.starts_with("https://api.github.com/") || url.starts_with("https://github.com/");
        let url = "https://api.github.com/repos/samirmedani/rustudio/releases/latest";
        let answer = text(url, 1 << 20, github).unwrap();
        assert!(answer.starts_with(b"{"));
        assert_eq!(text(url, 10, github).unwrap_err().kind(), io::ErrorKind::InvalidData);
        // GitHub sends downloads to another host: it has to be accepted too.
        let file = "https://github.com/samirmedani/rustudio/releases/latest/download/Rustudio.sha256";
        assert_eq!(text(file, 1 << 20, github).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        let assets = |url: &str| {
            url.starts_with("https://github.com/")
                || url.starts_with("https://release-assets.githubusercontent.com/")
        };
        assert!(text(file, 1 << 20, assets).unwrap().len() >= 64);
    }
}

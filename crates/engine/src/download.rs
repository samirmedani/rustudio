//! Fetches a published version of Rustudio. Nothing is installed from here, and nothing leaves this
//! module unless its size and its digest are the published ones.

use crate::files::Manifest;
use crate::payload::digest;
use rustudio_core::archive;
use rustudio_core::protocol::Failure;
use rustudio_core::release::{self, MAX_ANSWER, MAX_ARCHIVE, Release, Version, is_trusted};
use rustudio_system::{http, log};
use std::io;
use std::path::{Path, PathBuf};
use std::{fs, str};

fn network(e: io::Error) -> Failure {
    match e.kind() {
        io::ErrorKind::NotFound => Failure::NotPublished,
        io::ErrorKind::StorageFull => Failure::NoSpace,
        io::ErrorKind::InvalidData | io::ErrorKind::PermissionDenied => Failure::Altered,
        // The person has given up.
        io::ErrorKind::ConnectionAborted => Failure::Other(String::new()),
        _ => {
            log!("download: {e}");
            Failure::Network
        }
    }
}

/// Digest the archive must have. GitHub computes one, the release contains another: both have to
/// agree when both are there.
fn expected(release: &Release) -> Result<String, Failure> {
    let written = match &release.digest {
        Some(url) => {
            let text = http::text(url, 4_096, is_trusted).map_err(network)?;
            Some(str::from_utf8(&text).ok().and_then(release::sha256).ok_or(Failure::Altered)?)
        }
        None => None,
    };
    agree(release.sha256.clone(), written)
}

fn agree(a: Option<String>, b: Option<String>) -> Result<String, Failure> {
    match (a, b) {
        (Some(a), Some(b)) if a != b => Err(Failure::Altered),
        (Some(a), _) | (None, Some(a)) => Ok(a),
        (None, None) => Err(Failure::NotPublished),
    }
}

/// Downloads a version into `work`, checks it and unpacks it. `progress` receives the part already
/// there and may refuse to go on. Returns the folder of the new version.
pub fn fetch(version: &str, work: &Path, progress: &mut dyn FnMut(f32) -> bool) -> Result<PathBuf, Failure> {
    let wanted: Version = version.parse().map_err(|()| Failure::NotPublished)?;
    // An older version could bring a corrected flaw back.
    if wanted < Version::current() {
        return Err(Failure::NotPublished);
    }
    let answer = http::text(&release::tag_url(&wanted), MAX_ANSWER, is_trusted).map_err(network)?;
    let release = release::parse(&answer).filter(|r| r.version == version).ok_or(Failure::NotPublished)?;
    let expected = expected(&release)?;

    if work.exists() {
        fs::remove_dir_all(work)?;
    }
    let new = work.join("new");
    fs::create_dir_all(&new)?;
    let file = work.join(release::ARCHIVE);
    let mut out = Guarded { file: fs::File::create(&file)?, done: 0, size: release.size, progress };
    let read =
        http::get(&release.archive, MAX_ARCHIVE, is_trusted, &mut out, &mut |_| {}).map_err(network)?;
    drop(out);
    let bytes = fs::read(&file)?;
    if read != release.size || bytes.len() as u64 != release.size || digest(&bytes) != expected {
        return Err(Failure::Altered);
    }
    archive::unpack(io::Cursor::new(bytes), &new, 3 * MAX_ARCHIVE).map_err(|e| match e.kind() {
        io::ErrorKind::InvalidData => Failure::Altered,
        _ => e.into(),
    })?;
    let _ = fs::remove_file(file);
    let manifest = Manifest::read(&new).map_err(|_| Failure::Altered)?;
    if manifest.version != version {
        return Err(Failure::Altered);
    }
    manifest.check(&new)?;
    Ok(new)
}

/// File that stops the download when the person gives up.
struct Guarded<'a> {
    file: fs::File,
    done: u64,
    size: u64,
    progress: &'a mut dyn FnMut(f32) -> bool,
}

impl io::Write for Guarded<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.file.write(bytes)?;
        self.done += n as u64;
        if (self.progress)((self.done as f32 / self.size as f32).min(1.)) {
            Ok(n)
        } else {
            // `Interrupted` would make the standard library try again.
            Err(io::ErrorKind::ConnectionAborted.into())
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_digests_must_agree() {
        let (a, b) = (Some("a".to_owned()), Some("b".to_owned()));
        assert_eq!(agree(a.clone(), a.clone()), Ok("a".into()));
        assert_eq!(agree(None, b.clone()), Ok("b".into()));
        assert_eq!(agree(a.clone(), None), Ok("a".into()));
        assert_eq!(agree(a, b), Err(Failure::Altered));
        assert_eq!(agree(None, None), Err(Failure::NotPublished));
    }

    #[test]
    fn an_older_version_is_refused_before_any_connection() {
        let never = std::env::temp_dir().join("rustudio-never");
        for version in ["6.12.0", "0.0.1", "nonsense"] {
            assert_eq!(fetch(version, &never, &mut |_| true), Err(Failure::NotPublished));
        }
        assert!(!never.exists());
    }
}

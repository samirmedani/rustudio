//! Zip archives: updates, the setup program and the backups of a person. They only hold files at
//! their root.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// A plain file name: nothing that could lead to another folder.
pub fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b' '))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Unpacks an archive into an existing folder. Refuses names with a path, names given twice and
/// more than `limit` bytes in all.
pub fn unpack(archive: impl Read + Seek, folder: &Path, limit: u64) -> io::Result<Vec<String>> {
    let mut archive = ZipArchive::new(archive).map_err(|_| invalid("not an archive"))?;
    let (mut names, mut known, mut left) = (Vec::new(), HashSet::new(), limit);
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|_| invalid("damaged archive"))?;
        let name = file.name().map_err(|_| invalid("damaged archive"))?.into_owned();
        // Windows makes no difference between « a » and « A ».
        if !is_plain(&name) || !known.insert(name.to_lowercase()) {
            return Err(invalid("name refused"));
        }
        let mut out = File::create(folder.join(&name))?;
        // The size announced by the archive is not to be trusted.
        let copied = io::copy(&mut (&mut file).take(left + 1), &mut out)?;
        left = left.checked_sub(copied).ok_or_else(|| invalid("archive too large"))?;
        names.push(name);
    }
    Ok(names)
}

/// Packs files into a new archive, under the given names.
pub fn pack<'a>(out: impl Write + Seek, files: impl Iterator<Item = (&'a str, &'a Path)>) -> io::Result<()> {
    let mut zip = ZipWriter::new(out);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, path) in files {
        zip.start_file(name, options)?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    zip.finish()?.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustudio-archive-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn archive(files: &[(&str, &[u8])]) -> io::Cursor<Vec<u8>> {
        let mut zip = ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap()
    }

    #[test]
    fn files_make_the_round_trip() {
        let (from, to) = (folder("from"), folder("to"));
        fs::write(from.join("a.txt"), "hello").unwrap();
        fs::write(from.join("b.bin"), vec![7u8; 100_000]).unwrap();
        let paths = [("a.txt", from.join("a.txt")), ("b.bin", from.join("b.bin"))];
        let file = File::create(from.join("all.zip")).unwrap();
        pack(file, paths.iter().map(|(n, p)| (*n, p.as_path()))).unwrap();
        // A setup program is an archive glued behind a program.
        let mut glued = b"MZ program".to_vec();
        glued.extend(fs::read(from.join("all.zip")).unwrap());
        assert_eq!(unpack(io::Cursor::new(glued), &to, 200_000).unwrap(), ["a.txt", "b.bin"]);
        assert_eq!(fs::read_to_string(to.join("a.txt")).unwrap(), "hello");
        assert_eq!(fs::read(to.join("b.bin")).unwrap(), vec![7u8; 100_000]);
        fs::remove_dir_all(from).unwrap();
        fs::remove_dir_all(to).unwrap();
    }

    #[test]
    fn dangerous_archives_are_refused() {
        let dir = folder("refused");
        for bad in ["../a", "/a", r"..\a", "a/b", "c:a", ""] {
            assert!(unpack(archive(&[(bad, b"x")]), &dir, 100).is_err(), "{bad:?}");
        }
        assert!(unpack(archive(&[("a", b"x"), ("A", b"y")]), &dir, 100).is_err(), "twice");
        assert!(unpack(archive(&[("a", &[0; 60]), ("b", &[0; 60])]), &dir, 100).is_err(), "too large");
        assert!(unpack(io::Cursor::new(b"not a zip".to_vec()), &dir, 100).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_plain_names_are_accepted() {
        for good in ["Rustudio.exe", "rustudio_apo.dll", "THIRD-PARTY-NOTICES.txt"] {
            assert!(is_plain(good), "{good}");
        }
        for bad in ["", "..", "a/b", r"a\b", "c:x", ".hidden", "a.exe.", "nul\0", "é"] {
            assert!(!is_plain(bad), "{bad:?}");
        }
    }
}

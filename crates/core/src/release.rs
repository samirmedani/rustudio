//! Published versions of Rustudio, as described by GitHub.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// The only place Rustudio ever updates from.
pub const REPOSITORY: &str = "samirmedani/rustudio";
pub const ARCHIVE: &str = "Rustudio.zip";
pub const DIGEST: &str = "Rustudio.sha256";
/// Larger answers and archives are refused.
pub const MAX_ANSWER: usize = 4 << 20;
pub const MAX_ARCHIVE: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub numbers: [u32; 3],
    /// « beta.2 » in « 7.1.0-beta.2 ». Such a version comes before the final one.
    pub stage: Option<String>,
}

impl Version {
    /// Version of the running program.
    pub fn current() -> Self {
        env!("CARGO_PKG_VERSION").parse().expect("the workspace has a valid version")
    }
}

impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let (numbers, stage) = text.split_once('-').map_or((text, None), |(n, s)| (n, Some(s)));
        let mut parts = numbers.split('.');
        let mut next = || {
            let part = parts.next().filter(|p| p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()));
            part.and_then(|p| p.parse().ok()).ok_or(())
        };
        let numbers = [next()?, next()?, next()?];
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.');
        match (parts.next(), stage) {
            (None, None) => Ok(Self { numbers, stage: None }),
            (None, Some(s)) if !s.is_empty() && plain(s) => Ok(Self { numbers, stage: Some(s.to_owned()) }),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.numbers;
        write!(f, "{a}.{b}.{c}")?;
        self.stage.as_ref().map_or(Ok(()), |s| write!(f, "-{s}"))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| match (&self.stage, &other.stage) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A published version that can be installed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub archive: String,
    pub size: u64,
    /// SHA-256 of the archive: given by GitHub, and written in the release by its own file.
    pub sha256: Option<String>,
    pub digest: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

pub fn latest_url() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases/latest")
}

pub fn tag_url(version: &Version) -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases/tags/v{version}")
}

/// True for the addresses GitHub serves releases from, over HTTPS only.
pub fn is_trusted(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    ["api.github.com", "github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"]
        .contains(&host)
}

/// SHA-256 written at the start of a digest file, or after « sha256: ».
pub fn sha256(text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let text = text.strip_prefix("sha256:").unwrap_or(text);
    let hash = text.split(|c: char| c.is_whitespace() || c == '*').next().unwrap_or_default();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
}

/// Reads GitHub's answer. Drafts, previews and incomplete releases are not offered.
pub fn parse(json: &[u8]) -> Option<Release> {
    let answer: Answer = serde_json::from_slice(json).ok()?;
    let version: Version = answer.tag_name.strip_prefix('v')?.parse().ok()?;
    if answer.draft || answer.prerelease || version.stage.is_some() {
        return None;
    }
    let folder = format!("https://github.com/{REPOSITORY}/releases/download/v{version}/");
    let find = |name: &str| {
        answer.assets.iter().find(|a| a.name == name && a.browser_download_url == format!("{folder}{name}"))
    };
    let archive = find(ARCHIVE)?;
    let release = Release {
        page: format!("https://github.com/{REPOSITORY}/releases/tag/v{version}"),
        version: version.to_string(),
        notes: answer.body.unwrap_or_default().chars().take(20_000).collect(),
        archive: archive.browser_download_url.clone(),
        size: archive.size,
        sha256: archive.digest.as_deref().and_then(sha256),
        digest: find(DIGEST).map(|a| a.browser_download_url.clone()),
    };
    let complete = release.sha256.is_some() || release.digest.is_some();
    (complete && (1..=MAX_ARCHIVE).contains(&release.size)).then_some(release)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        text.parse().unwrap()
    }

    #[test]
    fn versions_are_ordered() {
        let order = ["6.12.0", "7.0.0-beta.1", "7.0.0-beta.2", "7.0.0", "7.0.1", "7.10.0", "10.0.0"];
        for pair in order.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{pair:?}");
        }
        assert_eq!(v("v7.0.0").to_string(), "7.0.0");
        for bad in ["", "7", "7.0", "7.0.0.0", "7.0.x", "7.0.0-", "-1.0.0", "7.0.0-a/b", "7.0.99999999999"] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
    }

    fn answer(tag: &str, extra: &str, folder: &str) -> String {
        let hash = "a".repeat(64);
        format!(
            r#"{{"tag_name":"{tag}","body":"Notes"{extra},"assets":[
                {{"name":"Rustudio.zip","size":9000000,"digest":"sha256:{hash}",
                  "browser_download_url":"https://github.com/{folder}/Rustudio.zip"}}]}}"#
        )
    }

    #[test]
    fn a_complete_release_is_read() {
        let folder = "samirmedani/rustudio/releases/download/v7.1.0";
        let r = parse(answer("v7.1.0", "", folder).as_bytes()).unwrap();
        assert_eq!((r.version.as_str(), r.size, r.notes.as_str()), ("7.1.0", 9_000_000, "Notes"));
        assert_eq!(r.sha256.unwrap(), "a".repeat(64));
    }

    #[test]
    fn anything_else_is_refused() {
        let good = "samirmedani/rustudio/releases/download/v7.1.0";
        for (tag, extra, folder) in [
            ("7.1.0", "", good),
            ("v7.1", "", good),
            ("v7.1.0-beta.1", "", good),
            ("v7.1.0", r#","draft":true"#, good),
            ("v7.1.0", r#","prerelease":true"#, good),
            ("v7.1.0", "", "someone/else/releases/download/v7.1.0"),
            ("v7.2.0", "", good),
        ] {
            assert!(parse(answer(tag, extra, folder).as_bytes()).is_none(), "{tag} {extra} {folder}");
        }
        assert!(parse(b"{}").is_none() && parse(b"not json").is_none());
    }

    #[test]
    fn only_github_is_trusted() {
        assert!(is_trusted("https://github.com/samirmedani/rustudio/releases/download/v7.1.0/Rustudio.zip"));
        assert!(is_trusted("https://release-assets.githubusercontent.com/x?y"));
        for bad in [
            "http://github.com/x",
            "https://github.com.evil.example/x",
            "https://github.com@evil.example/x",
            "https://evil.example/github.com",
            "ftp://github.com/x",
            "",
        ] {
            assert!(!is_trusted(bad), "{bad}");
        }
    }

    #[test]
    fn digests_are_read_in_every_usual_form() {
        let hash = "0123456789abcdef".repeat(4);
        for text in [
            hash.clone(),
            format!("{hash}  Rustudio.zip\r\n"),
            format!("sha256:{hash}"),
            format!("\u{feff}{} *x", hash.to_uppercase()),
        ] {
            assert_eq!(sha256(&text).as_ref(), Some(&hash), "{text}");
        }
        assert!(sha256("abc").is_none() && sha256(&"g".repeat(64)).is_none());
    }
}

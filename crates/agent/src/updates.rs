//! Looks for a new version on GitHub. Nothing is downloaded until the person asks for it.

use rustudio_core::protocol::{Failure, Update};
use rustudio_core::release::{self, MAX_ANSWER, Version};
use rustudio_system::http;
use serde_json::from_slice;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

pub fn look() -> Update {
    match http::text(&release::latest_url(), MAX_ANSWER, release::is_trusted) {
        Err(e) => {
            rustudio_system::log!("update: {e}");
            Update::Failed(Failure::Network)
        }
        Ok(answer) => match release::parse(&answer) {
            Some(release) if release.version.parse().is_ok_and(|v: Version| v > Version::current()) => {
                Update::Available(Box::new(release))
            }
            _ => Update::Current,
        },
    }
}

/// How the installer that has just started this program again failed, if it did.
pub fn failure(folder: &Path) -> Option<Failure> {
    let report: serde_json::Value =
        from_slice(&std::fs::read(folder.join("Logs").join("update.json")).ok()?).ok()?;
    let time = UNIX_EPOCH + Duration::from_secs(report["time"].as_u64()?);
    let recent = time.elapsed().map_or(true, |age| age < Duration::from_secs(180));
    recent.then(|| serde_json::from_value(report["failure"].clone()).ok()).flatten()
}

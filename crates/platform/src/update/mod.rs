//! Checks GitHub for a new version and installs it when the user asks for it.

mod apply;
mod http;
mod release;

use std::io;

use soundwheel_core::version::{CURRENT, is_newer};

pub use apply::{clean_up, install, is_installed_build};
pub use release::{Asset, Release};

const REPOSITORY: &str = "Nitoeus/SoundWheel";
/// Larger answers are not a release description.
const MAX_ANSWER: usize = 4 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckResult {
    UpToDate,
    Available(Release),
}

/// Asks GitHub for the latest release. Blocks.
pub fn check() -> io::Result<CheckResult> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let answer = match http::get(&url, MAX_ANSWER, |_| {}) {
        // Nothing was published yet.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(CheckResult::UpToDate),
        answer => answer?,
    };
    let release = release::parse(&answer)?;
    let newer = is_newer(CURRENT, &release.version);
    Ok(if newer {
        CheckResult::Available(release)
    } else {
        CheckResult::UpToDate
    })
}

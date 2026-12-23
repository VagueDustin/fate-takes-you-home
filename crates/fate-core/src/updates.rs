// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Whether there is a newer version, and what is new in it.
//!
//! Only decisions are here. Asking GitHub, checking the installer and running it are the
//! application's, through `fate-win`.

pub mod notes;
mod version;

use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use notes::Note;
pub use version::Version;

/// Where the releases are listed, newest first. Not "the latest release": that is the last one
/// published, which need not be the newest version.
pub const RELEASES: &str =
    "https://api.github.com/repos/VagueDustin/fate-takes-you-home/releases?per_page=30";

/// Every release, for reading in a browser.
pub const RELEASES_PAGE: &str = "https://github.com/VagueDustin/fate-takes-you-home/releases";

/// The two ends of an installer's name, with its version between them. The versions before 1.0.0 look
/// for the same ending, so it can never change.
const INSTALLER: (&str, &str) = ("FateTakesYouHome-", "-win-x64.msi");

/// Larger than any installer will be. A release that says more is not believed.
const LARGEST: u64 = 512 * 1024 * 1024;

/// How long a check is good for.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How long the app has been running before it asks, so that starting is not made slower and the
/// network has had time to come up.
const SETTLE: Duration = Duration::from_secs(30);

/// A release with an installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version its installer holds.
    pub version: Version,
    /// What is new in it, as Markdown.
    pub body: String,
    /// Its own page.
    pub page: String,
    /// What to download.
    pub installer: Installer,
}

/// An installer, and how to tell that it is the one the release promised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    /// Its file name.
    pub name: String,
    /// Where it is.
    pub url: String,
    /// Its length in bytes.
    pub size: u64,
    /// Its SHA-256.
    pub sha256: [u8; 32],
}

impl Release {
    /// What is new, without the part of the page that explains how to install it.
    #[must_use]
    pub fn notes(&self) -> Vec<Note> {
        notes::without_section(notes::read(&self.body), "Install")
    }
}

#[derive(Deserialize)]
struct ListedRelease {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    assets: Vec<Value>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

/// The newest release worth offering to somebody on `current`, out of GitHub's list of them.
///
/// `None` when there is nothing newer: what is installed is never replaced by the same version or
/// an older one, and a version still in development is not offered to anybody.
///
/// # Errors
///
/// When it is not a list of releases at all. One release that makes no sense is only passed over.
pub fn offered(json: &str, current: &Version) -> Result<Option<Release>, serde_json::Error> {
    let listed: Vec<Value> = serde_json::from_str(json)?;
    Ok(listed
        .into_iter()
        .filter_map(|release| serde_json::from_value(release).ok())
        .filter(|release: &ListedRelease| !release.draft && !release.prerelease)
        .filter_map(read_release)
        .filter(|release| release.version > *current)
        .max_by(|one, other| one.version.cmp(&other.version)))
}

fn read_release(listed: ListedRelease) -> Option<Release> {
    let (version, installer) = listed
        .assets
        .into_iter()
        .filter_map(|asset| serde_json::from_value(asset).ok())
        .find_map(read_asset)?;
    let page = Some(listed.html_url).filter(|page| is_under(page, RELEASES_PAGE));
    Some(Release {
        version,
        body: listed.body.unwrap_or_default(),
        page: page.unwrap_or_else(|| RELEASES_PAGE.to_owned()),
        installer,
    })
}

/// The installer in an asset, unless it is something else or cannot be checked once it is here.
fn read_asset(asset: Asset) -> Option<(Version, Installer)> {
    let version = asset
        .name
        .strip_prefix(INSTALLER.0)?
        .strip_suffix(INSTALLER.1)
        .and_then(Version::parse)
        .filter(|version| !version.is_early())?;
    if asset.state.is_some_and(|state| state != "uploaded") {
        return None;
    }
    let sha256 = asset.digest.as_deref().and_then(read_digest);
    let trusted =
        is_under(&asset.browser_download_url, RELEASES_PAGE) && (1..=LARGEST).contains(&asset.size);
    let Some(sha256) = sha256.filter(|_| trusted) else {
        log::warn!("{} cannot be checked, so it is not offered.", asset.name);
        return None;
    };
    Some((
        version,
        Installer {
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
            sha256,
        },
    ))
}

/// Whether an address is a page below another, and not merely spelled to look like one.
fn is_under(address: &str, page: &str) -> bool {
    address.strip_prefix(page).is_some_and(|rest| {
        rest.starts_with('/')
            && !rest.contains("..")
            && rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/-_.%+".contains(c))
    })
}

fn read_digest(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?.as_bytes();
    let mut bytes = [0; 32];
    if hex.len() != 2 * bytes.len() {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(hex.as_chunks::<2>().0) {
        let digit = |at: usize| char::from(pair[at]).to_digit(16);
        *byte = u8::try_from(16 * digit(0)? + digit(1)?).ok()?;
    }
    Some(bytes)
}

/// How long to wait before asking again, given when GitHub last answered.
#[must_use]
pub fn next_check(last: Option<SystemTime>, now: SystemTime) -> Duration {
    // An answer from the future means that the clock has been put right since.
    last.and_then(|last| now.duration_since(last).ok())
        .map_or(SETTLE, |since| DAY.saturating_sub(since).max(SETTLE))
}

/// Whether what `last` found is still good, so that starting the app does not ask again.
#[must_use]
pub fn is_fresh(last: SystemTime, now: SystemTime) -> bool {
    now.duration_since(last).is_ok_and(|since| since < DAY)
}

/// Whether this is the first run since an update.
///
/// Not after a first install, when everything is new, nor after going back to an older version.
#[must_use]
pub fn is_updated(last_run: Option<&str>, current: &Version) -> bool {
    last_run
        .and_then(Version::parse)
        .is_some_and(|last| last < *current)
}

/// What a changelog says about a version, if it says anything.
#[must_use]
pub fn changes(changelog: &str, version: &Version) -> Vec<Note> {
    let is_heading = |line: &str| line.starts_with("## ");
    let is_this = |line: &str| {
        line.strip_prefix("## [")
            .and_then(|rest| rest.split_once(']'))
            .and_then(|(name, _)| Version::parse(name))
            .is_some_and(|name| name == version.finished())
    };
    let section: Vec<&str> = changelog
        .lines()
        .skip_while(|line| !is_this(line))
        .skip(1)
        .take_while(|line| !is_heading(line))
        // The links at the foot of the file.
        .filter(|line| !line.starts_with('[') || !line.contains("]: "))
        .collect();
    notes::read(&section.join("\n"))
}

#[cfg(test)]
mod tests;

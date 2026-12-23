// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Asking GitHub and downloading from it. All of this blocks, on a thread that may.

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use fate_core::updates::{RELEASES, Release};
use fate_win::installer::{self, CheckError, Checked};
use fate_win::web::{self, WebError};

/// All that GitHub is told about who is asking.
const AGENT: &str = concat!("FateTakesYouHome-Rust/", env!("CARGO_PKG_VERSION"));

/// More than thirty releases with all their notes have ever come to.
const LONGEST_LIST: usize = 8 * 1024 * 1024;

/// What Windows says about a file that another program has open.
const IN_USE: i32 = 32;

/// How often such a file is tried again, and how long is waited in between. Whatever scans new
/// files is done with this one well within the two seconds.
const TRIES: usize = 9;
const BETWEEN_TRIES: Duration = Duration::from_millis(250);

/// Why there is no update after all.
#[derive(Debug)]
pub(crate) enum Trouble {
    /// GitHub could not be asked, or stopped answering.
    Web(WebError),
    /// The file could not be put on the disk, or read from it again.
    Disk(io::Error),
    /// It is not an installer to be run.
    Refused(CheckError),
}

impl Trouble {
    /// What happened, in a few words.
    pub(super) fn title(&self) -> &'static str {
        match self {
            Self::Web(WebError::NotSaved(_)) | Self::Disk(_) => "The update could not be saved",
            Self::Web(_) => "The download did not finish",
            Self::Refused(CheckError::OwnSignature(_)) => "This copy cannot update itself",
            Self::Refused(_) => "The update was not safe to install",
        }
    }

    /// What to do about it.
    pub(super) fn advice(&self) -> String {
        match self {
            // What GitHub says to a network that has asked too often.
            Self::Web(WebError::Refused(403 | 429)) => {
                "It is turning this network away for now. Try again in an hour.".to_owned()
            }
            Self::Web(WebError::Refused(status)) => {
                format!("It answered with error {status}. Try again later.")
            }
            Self::Web(WebError::NotSaved(error)) | Self::Disk(error) => {
                format!("Nothing was changed. Windows said: {error}")
            }
            Self::Web(_) => {
                "Nothing was changed. Check your internet connection, then try again.".to_owned()
            }
            Self::Refused(CheckError::OwnSignature(_)) => {
                "Windows does not accept its signature, so it cannot tell whether an update is mine. Nothing was changed. Open the release page and install the new version from there."
                    .to_owned()
            }
            Self::Refused(_) => {
                "What arrived is not what the release describes, so it was deleted and nothing was changed. Try again, and if it happens twice please report it."
                    .to_owned()
            }
        }
    }
}

impl From<CheckError> for Trouble {
    fn from(error: CheckError) -> Self {
        match error {
            // Says nothing about what is in the file.
            CheckError::Unreadable(error) => Self::Disk(error),
            other => Self::Refused(other),
        }
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Web(error) => error.fmt(f),
            Self::Disk(error) => error.fmt(f),
            Self::Refused(error) => error.fmt(f),
        }
    }
}

/// The list of releases, as GitHub gives it.
pub(super) fn releases() -> Result<String, Trouble> {
    let answer = web::fetch(RELEASES, AGENT, "application/vnd.github+json", LONGEST_LIST)
        .map_err(Trouble::Web)?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

/// Downloads a release's installer into `folder` and makes sure it is the right one. Whatever goes
/// wrong, nothing is left behind.
pub(super) fn installer(
    release: &Release,
    folder: &Path,
    turn: u32,
    stop: &AtomicBool,
    progress: impl Fn(u64),
) -> Result<Checked, Trouble> {
    // Named by us and not by the release, whose idea of a name could lead anywhere on the disk.
    // The turn keeps it apart from a download that was cancelled and has not noticed yet.
    let part = folder.join(format!("{}.{turn}.part", release.version));
    let whole = folder.join(format!("FateTakesYouHome-{}-win-x64.msi", release.version));
    let result = save(release, folder, &part, stop, progress).and_then(|()| {
        while_in_use(|| fs::rename(&part, &whole).map_err(Trouble::Disk))?;
        let running = std::env::current_exe().map_err(Trouble::Disk)?;
        while_in_use(|| {
            Ok(installer::check(
                &whole,
                &release.installer.sha256,
                &running,
            )?)
        })
    });
    if result.is_err() {
        for left in [&part, &whole] {
            if let Err(error) = fs::remove_file(left)
                && error.kind() != io::ErrorKind::NotFound
            {
                log::warn!("What was downloaded is still there: {error}");
            }
        }
    }
    result
}

/// Tries again while another program has the file open, as one that looks through every new file
/// does for a moment.
fn while_in_use<T>(mut attempt: impl FnMut() -> Result<T, Trouble>) -> Result<T, Trouble> {
    for _ in 1..TRIES {
        match attempt() {
            Err(Trouble::Disk(error)) if error.raw_os_error() == Some(IN_USE) => {
                thread::sleep(BETWEEN_TRIES);
            }
            result => return result,
        }
    }
    attempt()
}

fn save(
    release: &Release,
    folder: &Path,
    part: &Path,
    stop: &AtomicBool,
    progress: impl Fn(u64),
) -> Result<(), Trouble> {
    fs::create_dir_all(folder).map_err(Trouble::Disk)?;
    let mut file = File::create(part).map_err(Trouble::Disk)?;
    let size = release.installer.size;
    let mut said = 0;
    web::download(&release.installer.url, AGENT, size, &mut file, &mut |got| {
        // Half a per cent at a time is as smooth as the bar can show.
        if got == size || got - said > size / 200 {
            said = got;
            progress(got);
        }
        if stop.load(Ordering::Relaxed) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .map_err(Trouble::Web)?;
    file.sync_all().map_err(Trouble::Disk)
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;

    use super::*;

    /// Of the three letters `abc`, from the standard itself.
    const ABC: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];

    fn check(path: &Path) -> Result<Checked, Trouble> {
        let running = std::env::current_exe().map_err(Trouble::Disk)?;
        while_in_use(|| Ok(installer::check(path, &ABC, &running)?))
    }

    #[test]
    fn a_file_that_is_in_use_is_waited_for_and_never_called_unsafe() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("update.msi");
        fs::write(&path, "abc").unwrap();
        let open = || OpenOptions::new().append(true).open(&path).unwrap();

        let scanner = open();
        let trouble = check(&path).unwrap_err();
        assert!(matches!(&trouble, Trouble::Disk(error) if error.raw_os_error() == Some(IN_USE)));
        assert_eq!(trouble.title(), "The update could not be saved");
        assert!(!trouble.advice().contains("deleted"));

        let done = thread::spawn(move || {
            thread::sleep(BETWEEN_TRIES);
            drop(scanner);
        });
        assert!(check(&path).is_ok());
        done.join().unwrap();

        // The wrong file is refused at once, whoever has it open.
        fs::write(&path, "abd").unwrap();
        assert!(matches!(
            check(&path),
            Err(Trouble::Refused(CheckError::WrongFile))
        ));
    }

    #[test]
    fn a_copy_that_cannot_judge_an_update_does_not_blame_the_update() {
        let trouble = Trouble::from(CheckError::OwnSignature("not trusted".to_owned()));
        assert_eq!(trouble.title(), "This copy cannot update itself");
        assert!(trouble.advice().contains("release page"));
    }
}

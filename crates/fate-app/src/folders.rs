// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Every path the app reads or writes. Nothing is written beside the executable, which an
//! ordinary account may not be allowed to do.

use std::path::{Path, PathBuf};

use fate_win::AppIdentity;

const COMPANY: &str = "VagueDustin Enterprises";

/// The name on every window.
pub(crate) const PRODUCT: &str = "Fate Takes You Home";

/// What it registers itself with Windows as. This, the folders and the name of the program are the
/// ones it had before version 1.0.0, when it was a .NET app. An update from there finds its settings
/// and its startup entry where they were, and the two can never run side by side.
const KEY: &str = "FateTakesYouHome";

/// What the installer calls the program. The updater before 1.0.0 starts this one again.
const INSTALLED: &str = "FateTakesYouHome.exe";

/// Where things are kept.
#[derive(Debug, Clone)]
pub(crate) struct Folders {
    /// Settings and themes.
    pub(crate) data: PathBuf,
    /// The log.
    pub(crate) logs: PathBuf,
}

impl Folders {
    /// The usual places for this Windows account.
    pub(crate) fn usual() -> Option<Self> {
        let roaming = PathBuf::from(std::env::var_os("APPDATA")?).join(COMPANY);
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(COMPANY);
        Some(Self {
            data: roaming.join(PRODUCT),
            logs: local.join(PRODUCT).join("Logs"),
        })
    }

    /// Everything inside one folder, for a demo that should leave nothing behind.
    pub(crate) fn within(folder: &Path) -> Self {
        Self {
            data: folder.to_owned(),
            logs: folder.join("Logs"),
        }
    }

    pub(crate) fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    pub(crate) fn themes(&self) -> PathBuf {
        self.data.join("Themes")
    }

    pub(crate) fn log(&self) -> PathBuf {
        self.logs.join("fate.log")
    }

    /// Where an installer is downloaded to, and what GitHub last said about the releases.
    pub(crate) fn updates(&self) -> PathBuf {
        self.logs.with_file_name("Updates")
    }
}

/// Where the log is, for saying so. A demo's goes with the rest of it.
pub(crate) fn log(demo: bool) -> Option<PathBuf> {
    Folders::usual()
        .filter(|_| !demo)
        .map(|folders| folders.log())
}

/// Where the installer puts the program unless it is told otherwise.
pub(crate) fn installed() -> Option<PathBuf> {
    let programs = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"))?;
    Some(
        PathBuf::from(programs)
            .join(COMPANY)
            .join(PRODUCT)
            .join(INSTALLED),
    )
}

/// How the app names itself to Windows. A demo is somebody else again, so it can run beside
/// the real thing.
pub(crate) fn identity(demo: bool) -> AppIdentity {
    if demo {
        AppIdentity::new(format!("{KEY}.Demo"), format!("{PRODUCT} (demo)"))
    } else {
        AppIdentity::new(KEY, PRODUCT)
    }
}

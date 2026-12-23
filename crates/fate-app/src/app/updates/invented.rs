// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The release the invented house is offered. It goes through the same reading as a real one, and
//! leads nowhere.

/// GitHub's answer, if there were a version after this one.
pub(super) fn releases() -> String {
    let minor: u32 = env!("CARGO_PKG_VERSION_MINOR").parse().unwrap_or_default();
    let version = format!("{}.{}.0", env!("CARGO_PKG_VERSION_MAJOR"), minor + 1);
    // Debug writes the notes' quotes and line ends the way JSON does.
    format!(
        r#"[{{
            "html_url": "https://github.com/VagueDustin/fate-takes-you-home/releases",
            "body": {NOTES:?},
            "assets": [{{
                "name": "FateTakesYouHome-{version}-win-x64.msi",
                "browser_download_url": "https://github.com/VagueDustin/fate-takes-you-home/releases/none.msi",
                "size": 24600000,
                "digest": "sha256:{}"
            }}]
        }}]"#,
        "0".repeat(64)
    )
}

const NOTES: &str = "\
The evening release. The house winds itself down, and the panel keeps up with it. This version is \
invented, like the house.

### Added

- **An evening view.** After dusk the Home page puts the lamps, the curtains and the front gate \
first. The [guide](https://github.com/VagueDustin/fate-takes-you-home) says how it decides.
- **Lanterns in groups.** Press and hold one to bring its neighbours along:
  1. Hold a lantern until it glows.
  2. Press the others.
- Themes can set `flyout.radius` for the tray panel.

### Fixed

- The gramophone no longer shows *Paused* for a moment between two records.

## Install

Nothing to see here: this part is about installing, so the app leaves it out.
";

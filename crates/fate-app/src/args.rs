// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the command line asked for.

#[cfg(feature = "shots")]
use std::path::PathBuf;

use fate_win::single_instance::LaunchIntent;

/// A launch, as asked for.
#[derive(Debug, Default)]
pub(crate) struct Args {
    /// What to open.
    pub(crate) intent: LaunchIntent,
    /// Runs on an invented house, with settings that last only as long as the run.
    pub(crate) demo: bool,
    /// Saves a picture of every page to this folder and exits. Implies `demo`.
    #[cfg(feature = "shots")]
    pub(crate) shots: Option<PathBuf>,
    /// The theme to use instead of the saved one, for this run only.
    pub(crate) theme: Option<String>,
}

impl Args {
    /// Reads the command line, ignoring anything unknown so that an old shortcut still opens the app.
    pub(crate) fn parse(args: impl Iterator<Item = String>) -> Self {
        let args: Vec<String> = args.collect();
        let mut parsed = Self {
            intent: LaunchIntent::from_args(&args),
            ..Self::default()
        };
        let mut rest = args.into_iter();
        while let Some(arg) = rest.next() {
            match arg.as_str() {
                "--demo" => parsed.demo = true,
                "--theme" => parsed.theme = rest.next(),
                #[cfg(feature = "shots")]
                "--shots" => {
                    parsed.shots = rest.next().map(PathBuf::from);
                    parsed.demo = true;
                }
                _ => {}
            }
        }
        parsed
    }
}

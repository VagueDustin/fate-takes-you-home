// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Starting with Windows, through the per-user `Run` key.
//!
//! The `Run` key needs no elevation, so the switch works from inside the application, and it shows
//! up in Task Manager's Startup tab, where people expect to find it and can turn it off.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_registry::{CURRENT_USER, Type};

use crate::AppIdentity;
use crate::single_instance::TRAY_ARGUMENT;

/// Where the registration lives, under `HKEY_CURRENT_USER`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartKeys {
    /// The key whose values Windows runs at sign-in.
    pub run: String,
    /// The key where Windows records which of them somebody has switched off.
    pub approved: String,
}

impl Default for AutostartKeys {
    fn default() -> Self {
        Self {
            run: r"Software\Microsoft\Windows\CurrentVersion\Run".to_owned(),
            approved: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                .to_owned(),
        }
    }
}

/// Why starting with Windows could not be changed.
#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    /// The entry is there, but Windows ignores it until somebody switches it back on.
    #[error("Windows has this app switched off in the Startup apps list. Turn it back on there.")]
    SwitchedOffInWindows,
    /// The registry refused.
    #[error("Could not change the autostart registration.")]
    Registry(#[from] windows::core::Error),
}

/// The "start with Windows" registration for one application.
#[derive(Debug, Clone)]
pub struct Autostart {
    value_name: String,
    executable: PathBuf,
    keys: AutostartKeys,
}

impl Autostart {
    /// The registration that launches `executable`, normally [`std::env::current_exe`].
    #[must_use]
    pub fn new(identity: &AppIdentity, executable: PathBuf) -> Self {
        Self::with_keys(identity, executable, AutostartKeys::default())
    }

    /// The same, somewhere other than the keys Windows reads.
    #[must_use]
    pub fn with_keys(identity: &AppIdentity, executable: PathBuf, keys: AutostartKeys) -> Self {
        Self {
            value_name: identity.key.clone(),
            executable,
            keys,
        }
    }

    /// Whether the application starts with Windows: registered, and not switched off by Windows.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.registered().is_some() && !self.is_switched_off()
    }

    /// Adds or removes the registration.
    ///
    /// # Errors
    ///
    /// When the registry refuses, or when Windows is ignoring the entry that was written.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), AutostartError> {
        let run = CURRENT_USER.create(&self.keys.run)?;

        if !enabled {
            return match run.remove_value(&self.value_name) {
                Err(error) if error.code() != ERROR_FILE_NOT_FOUND.to_hresult() => {
                    Err(error.into())
                }
                _ => {
                    log::info!("Removed the start-with-Windows registration.");
                    Ok(())
                }
            };
        }

        run.set_string(&self.value_name, command_line_for(&self.executable))?;

        if self.is_switched_off() {
            log::warn!(
                "The autostart entry was written, but Windows has this app disabled in the \
                 Startup apps list. It must be re-enabled from Task Manager or Settings."
            );
            return Err(AutostartError::SwitchedOffInWindows);
        }

        log::info!(
            "Registered to start with Windows: {}",
            self.executable.display()
        );
        Ok(())
    }

    /// Points the entry at this copy when the copy it names is gone, and leaves it alone otherwise.
    ///
    /// Without this, deleting the copy that registered itself and carrying on with another leaves
    /// an entry for nothing, and the application silently stops starting.
    pub fn repair_if_stale(&self) {
        let Some(registered) = self.registered() else {
            return;
        };

        if !should_repair(&registered, &self.executable, Path::is_file) {
            return;
        }

        let written = CURRENT_USER
            .create(&self.keys.run)
            .and_then(|run| run.set_string(&self.value_name, command_line_for(&self.executable)));

        match written {
            Ok(()) => log::info!(
                "Autostart named a copy of the app that no longer exists ({registered}); \
                 updated it to {}.",
                self.executable.display()
            ),
            Err(error) => log::warn!("Could not repair the autostart registration: {error}"),
        }
    }

    fn registered(&self) -> Option<String> {
        CURRENT_USER
            .open(&self.keys.run)
            .and_then(|run| run.get_string(&self.value_name))
            .ok()
    }

    /// The first byte carries the state, odd meaning off. The rest is a timestamp.
    fn is_switched_off(&self) -> bool {
        CURRENT_USER
            .open(&self.keys.approved)
            .and_then(|approved| approved.get_value(&self.value_name))
            .is_ok_and(|state| {
                state.ty() == Type::Bytes && state.first().is_some_and(|state| state & 1 == 1)
            })
    }
}

/// The command line that launches `executable` at sign-in.
///
/// Quoted because install paths contain spaces. [`should_repair`] reads the path back out of this
/// form, so the two have to agree.
#[must_use]
pub fn command_line_for(executable: &Path) -> String {
    format!("\"{}\" {TRAY_ARGUMENT}", executable.display())
}

/// Whether an entry should be rewritten to launch `executable`: only when the copy it names is gone.
///
/// Naming a different copy is not enough. This runs on every launch, and a debug build or a
/// portable copy would take the entry from the installed application, which would then quietly stop
/// starting with Windows. An entry that is not in our form, or whose path is not absolute, is left
/// alone too: whoever wrote it knows more about it than this does.
#[must_use]
pub fn should_repair(
    registered: &str,
    executable: &Path,
    exists: impl FnOnce(&Path) -> bool,
) -> bool {
    let target = registered
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
        .map(|(target, _)| Path::new(target))
        .filter(|target| target.is_absolute());

    target.is_some_and(|target| !is_same_path(target, executable) && !exists(target))
}

fn is_same_path(left: &Path, right: &Path) -> bool {
    let folded = |path: &Path| path.to_string_lossy().to_uppercase();
    folded(left) == folded(right)
}

#[cfg(test)]
mod tests;

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One copy per signed-in user, and a way for a second launch to wake the first.
//!
//! Two copies would mean two icons, two sets of notifications and two owners of one settings file.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, HWND_BROADCAST, PostMessageW, RegisterWindowMessageW,
};
use windows::core::HSTRING;

use crate::AppIdentity;

/// Opens the tray panel instead of the window. Meant for a shortcut.
pub const PANEL_ARGUMENT: &str = "--panel";

/// Stays in the tray instead of opening anything. What Windows starts the application with.
pub const TRAY_ARGUMENT: &str = "--tray";

/// What a launch is asking for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LaunchIntent {
    /// Open the full window. What a bare launch means.
    #[default]
    Window,
    /// Open the tray panel.
    Panel,
    /// Only be running.
    Tray,
}

impl LaunchIntent {
    /// Reads the intent from the command line, ignoring anything it does not know.
    #[must_use]
    pub fn from_args(args: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        args.into_iter().fold(Self::Window, |intent, argument| {
            let argument = argument.as_ref();

            if argument.eq_ignore_ascii_case(PANEL_ARGUMENT) {
                Self::Panel
            } else if argument.eq_ignore_ascii_case(TRAY_ARGUMENT) && intent != Self::Panel {
                Self::Tray
            } else {
                intent
            }
        })
    }

    const fn to_wire(self) -> usize {
        match self {
            Self::Window => 0,
            Self::Panel => 1,
            Self::Tray => 2,
        }
    }

    /// An unknown value can only come from a later version of the application, and opening the
    /// window is the safe reading of "somebody launched me again".
    pub(crate) const fn from_wire(value: usize) -> Self {
        match value {
            1 => Self::Panel,
            2 => Self::Tray,
            _ => Self::Window,
        }
    }
}

/// Whether this process is the one that should run.
#[derive(Debug)]
pub enum Claim {
    /// It is. Keep the guard for as long as the application runs.
    First(InstanceGuard),
    /// Another copy already runs: [`signal`] it and exit.
    AlreadyRunning,
}

/// Holds the instance slot until dropped.
#[derive(Debug)]
pub struct InstanceGuard(Option<HANDLE>);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: the handle came from `CreateMutexW` and is closed only here.
            if let Err(error) = unsafe { CloseHandle(handle) } {
                log::debug!("Could not close the instance mutex: {error}");
            }
        }
    }
}

/// Claims the instance slot.
#[must_use]
pub fn claim(identity: &AppIdentity) -> Claim {
    let name = HSTRING::from(identity.mutex_name());

    // Only the name's existence is used, so nothing ever owns the mutex. That spares releasing it
    // from the thread that took it, which nobody can promise during an abrupt shutdown.
    // SAFETY: the name outlives the call. The last error is read before anything can change it.
    let (created, already_existed) = unsafe {
        let created = CreateMutexW(None, false, &name);
        (created, GetLastError() == ERROR_ALREADY_EXISTS)
    };

    match created {
        Ok(handle) if already_existed => {
            drop(InstanceGuard(Some(handle)));
            Claim::AlreadyRunning
        }
        Ok(handle) => Claim::First(InstanceGuard(Some(handle))),
        // It exists but belongs to a copy running as administrator.
        Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => Claim::AlreadyRunning,
        Err(error) => {
            // Running twice is a nuisance; refusing to run at all would be worse.
            log::warn!("Could not check for another running copy: {error}");
            Claim::First(InstanceGuard(None))
        }
    }
}

/// Tells the running copy what this launch was asking for. Call it just before exiting.
pub fn signal(identity: &AppIdentity, intent: LaunchIntent) {
    let message = activation_message(identity);
    if message == 0 {
        return;
    }

    // This process was just launched by the user, so it may take the foreground and the running
    // copy may not. Passing that on is what lets the other window come to the front.
    // SAFETY: takes a plain number.
    if let Err(error) = unsafe { AllowSetForegroundWindow(ASFW_ANY) } {
        log::debug!("Could not hand over the foreground: {error}");
    }

    // SAFETY: a registered message carrying plain numbers. Other applications ignore it.
    let posted = unsafe {
        PostMessageW(
            Some(HWND_BROADCAST),
            message,
            WPARAM(intent.to_wire()),
            LPARAM(0),
        )
    };

    if let Err(error) = posted {
        log::warn!("Could not reach the copy that is already running: {error}");
    }
}

/// The message a second launch sends. Zero when Windows would not register it, and never sent then.
pub(crate) fn activation_message(identity: &AppIdentity) -> u32 {
    // SAFETY: the string outlives the call.
    unsafe { RegisterWindowMessageW(&HSTRING::from(identity.activation_message())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_finds_the_first_until_it_lets_go() {
        let identity =
            AppIdentity::new(format!("Test.Cellar.{}", std::process::id()), "Long Table");

        let Claim::First(guard) = claim(&identity) else {
            panic!("nothing else can hold this name");
        };
        assert!(matches!(claim(&identity), Claim::AlreadyRunning));

        drop(guard);
        assert!(matches!(claim(&identity), Claim::First(_)));
    }

    #[test]
    fn the_command_line_says_what_a_launch_is_for() {
        let intent = |args: &[&str]| LaunchIntent::from_args(args);

        assert_eq!(intent(&[]), LaunchIntent::Window);
        assert_eq!(intent(&["--PANEL"]), LaunchIntent::Panel);
        assert_eq!(intent(&["--tray", "--other"]), LaunchIntent::Tray);
        assert_eq!(intent(&["--panel", "--tray"]), LaunchIntent::Panel);
    }

    #[test]
    fn an_intent_from_a_later_version_opens_the_window() {
        for intent in [
            LaunchIntent::Window,
            LaunchIntent::Panel,
            LaunchIntent::Tray,
        ] {
            assert_eq!(LaunchIntent::from_wire(intent.to_wire()), intent);
        }
        assert_eq!(LaunchIntent::from_wire(99), LaunchIntent::Window);
    }
}

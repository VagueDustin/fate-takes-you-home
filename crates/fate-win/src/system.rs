// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the user has asked Windows for, and opening things in other applications.

use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;

use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW, SPI_GETCLIENTAREAANIMATION,
    SPI_GETKEYBOARDDELAY, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_ACTION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING, PCWSTR};
use windows_registry::CURRENT_USER;

use crate::Rgb;

/// Why something could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// Only web addresses are handed to the browser; anything else could run a program.
    #[error("'{0}' is not a web address.")]
    NotAWebAddress(String),
    /// Windows could not open it.
    #[error("Could not open '{target}'.")]
    Failed {
        /// What was asked for.
        target: String,
        /// Why not.
        source: windows::core::Error,
    },
}

/// Says that something went wrong when there is no window of ours left to say it in. Returns once
/// it has been read.
pub fn show_error(title: &str, body: &str) {
    // SAFETY: both strings outlive the call, and no owner window is named.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(body),
            &HSTRING::from(title),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// Whether the user has asked Windows to stop animating things.
///
/// The Windows counterpart of `prefers-reduced-motion`. Every animation here is decorative, so
/// nothing is lost by honouring it.
#[must_use]
pub fn reduced_motion() -> bool {
    // When Windows cannot say, animation is assumed wanted rather than silently switched off.
    system_parameter::<BOOL>(SPI_GETCLIENTAREAANIMATION).is_some_and(|enabled| !enabled.as_bool())
}

/// How long a key is held before it starts to repeat, as set in Windows.
///
/// A held shortcut that waits this long starts repeating exactly when a held letter would.
#[must_use]
pub fn keyboard_repeat_delay() -> Duration {
    // From 0, about a quarter of a second, to 3, about a second.
    let setting = system_parameter::<u32>(SPI_GETKEYBOARDDELAY).unwrap_or(1);
    Duration::from_millis(250 * (u64::from(setting.min(3)) + 1))
}

fn system_parameter<T: Default>(which: SYSTEM_PARAMETERS_INFO_ACTION) -> Option<T> {
    let mut value = T::default();

    // SAFETY: both callers ask for a parameter Windows writes as exactly a `T`.
    unsafe {
        SystemParametersInfoW(
            which,
            0,
            Some((&raw mut value).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()
    .map(|()| value)
}

/// Whether applications are asked to be dark. Light when Windows does not say, as on older builds.
#[must_use]
pub fn is_dark_mode() -> bool {
    CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("AppsUseLightTheme"))
        .is_ok_and(|light| light == 0)
}

/// The accent colour chosen in Windows.
#[must_use]
pub fn accent_colour() -> Option<Rgb> {
    CURRENT_USER
        .open(r"Software\Microsoft\Windows\DWM")
        .and_then(|key| key.get_u32("AccentColor"))
        .map(from_abgr)
        .ok()
        .or_else(colourisation)
}

/// The window frame colour, which follows the accent and exists where the accent is not recorded.
fn colourisation() -> Option<Rgb> {
    let (mut argb, mut opaque) = (0, BOOL::default());

    // SAFETY: both out parameters are live for the call.
    unsafe { DwmGetColorizationColor(&raw mut argb, &raw mut opaque) }.ok()?;

    let [_, r, g, b] = argb.to_be_bytes();
    Some(Rgb { r, g, b })
}

const fn from_abgr(value: u32) -> Rgb {
    let [r, g, b, _] = value.to_le_bytes();
    Rgb { r, g, b }
}

/// Opens a file or folder in whatever the user opens it with.
///
/// # Errors
///
/// When there is nothing there or Windows cannot open it.
pub fn open_path(path: &Path) -> Result<(), OpenError> {
    shell_open(&HSTRING::from(path.as_os_str()))
}

/// Opens a web address in the default browser.
///
/// # Errors
///
/// When it is not an `http` or `https` address, or Windows cannot open it.
pub fn open_url(url: &str) -> Result<(), OpenError> {
    if !is_web_address(url) {
        return Err(OpenError::NotAWebAddress(url.to_owned()));
    }

    shell_open(&HSTRING::from(url))
}

/// Opens the Startup apps page of Windows Settings, where a switched-off entry is turned back on.
///
/// # Errors
///
/// When Windows cannot open it.
pub fn open_startup_settings() -> Result<(), OpenError> {
    shell_open(&HSTRING::from("ms-settings:startupapps"))
}

fn is_web_address(url: &str) -> bool {
    let host = url.split_once("://").and_then(|(scheme, rest)| {
        let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
        web.then_some(rest)
    });

    host.is_some_and(|host| !host.is_empty() && !host.starts_with(['/', '\\']))
        && !url.contains(|c: char| c.is_whitespace() || c.is_control())
}

fn shell_open(target: &HSTRING) -> Result<(), OpenError> {
    // Shell extensions expect a single-threaded COM apartment, and the caller's thread may already
    // have joined the other kind, so the call gets a thread of its own.
    let result = std::thread::scope(|scope| scope.spawn(|| shell_execute(target)).join());

    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(source)) => Err(OpenError::Failed {
            target: target.to_string_lossy(),
            source,
        }),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

fn shell_execute(target: &HSTRING) -> windows::core::Result<()> {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Finish before returning, because the thread is about to end, and leave the error to us.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    // SAFETY: `target` outlives the call, the size field is set, and COM is left as it was found.
    unsafe {
        let apartment = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = ShellExecuteExW(&raw mut info);

        if apartment.is_ok() {
            CoUninitialize();
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_handed_to_the_browser() {
        assert!(is_web_address("https://example.invalid/great-hall?x=1"));
        assert!(is_web_address("HTTP://192.0.2.1:8123"));

        for refused in [
            "",
            "https://",
            "https:///etc",
            "file:///C:/Windows/notepad.exe",
            "ms-settings:display",
            r"C:\Windows\notepad.exe",
            "notepad https://example.invalid",
            "https://example.invalid/ --flag",
        ] {
            assert!(!is_web_address(refused), "{refused}");
            assert!(matches!(
                open_url(refused),
                Err(OpenError::NotAWebAddress(_))
            ));
        }
    }

    #[test]
    fn a_missing_file_is_an_error_and_not_a_dialog() {
        let missing = std::env::temp_dir().join("long-table-does-not-exist");

        assert!(matches!(open_path(&missing), Err(OpenError::Failed { .. })));
    }

    #[test]
    fn the_accent_is_read_in_windows_own_byte_order() {
        let gold = from_abgr(0xFF37_A5D4);

        assert_eq!(
            gold,
            Rgb {
                r: 0xD4,
                g: 0xA5,
                b: 0x37
            }
        );
    }

    #[test]
    fn the_repeat_delay_is_one_windows_offers() {
        assert!((250..=1000).contains(&keyboard_repeat_delay().as_millis()));
    }
}

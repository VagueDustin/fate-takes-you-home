// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The native menu behind a right click on the icon.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetSystemMetrics, HMENU, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, PostMessageW, SM_MENUDROPALIGNMENT, SetForegroundWindow,
    SetMenuDefaultItem, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, w};

use crate::window::windows_build;

/// One line of the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// Something to choose.
    Command {
        /// Comes back in [`ShellEvent::MenuCommand`](super::ShellEvent::MenuCommand).
        id: u32,
        /// The text, shown exactly as given.
        label: String,
        /// Whether it can be chosen.
        enabled: bool,
        /// Whether it carries a tick.
        checked: bool,
        /// Whether it is drawn bold, as the thing the icon does on its own.
        default: bool,
    },
    /// A dividing line.
    Separator,
}

impl MenuItem {
    /// An ordinary item.
    #[must_use]
    pub fn command(id: u32, label: impl Into<String>) -> Self {
        Self::Command {
            id,
            label: label.into(),
            enabled: true,
            checked: false,
            default: false,
        }
    }

    /// The item drawn bold.
    #[must_use]
    pub fn default_command(id: u32, label: impl Into<String>) -> Self {
        Self::Command {
            id,
            label: label.into(),
            enabled: true,
            checked: false,
            default: true,
        }
    }
}

/// A menu handle, destroyed when dropped.
struct Popup(HMENU);

impl Popup {
    /// Windows identifies an item by its position plus one, because it reports a menu dismissed
    /// without a choice as item zero and the caller's own ids may include that.
    fn build(items: &[MenuItem]) -> windows::core::Result<Self> {
        // SAFETY: the handle is owned by the value returned. Each label outlives its call, and
        // Windows copies it.
        unsafe {
            let popup = Self(CreatePopupMenu()?);

            for (item, position) in items.iter().zip(1_u32..) {
                let MenuItem::Command {
                    label,
                    enabled,
                    checked,
                    default,
                    ..
                } = item
                else {
                    AppendMenuW(popup.0, MF_SEPARATOR, 0, PCWSTR::null())?;
                    continue;
                };

                let mut flags = MF_STRING;
                if !enabled {
                    flags |= MF_GRAYED;
                }
                if *checked {
                    flags |= MF_CHECKED;
                }

                // A single ampersand would underline the next letter instead of being shown.
                let label = HSTRING::from(label.replace('&', "&&"));
                AppendMenuW(popup.0, flags, position as usize, &label)?;

                if *default {
                    SetMenuDefaultItem(popup.0, position, 0)?;
                }
            }

            Ok(popup)
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: made by `build` and destroyed only here.
        if let Err(error) = unsafe { DestroyMenu(self.0) } {
            log::debug!("Could not destroy the tray menu: {error}");
        }
    }
}

/// Shows the menu and waits for a choice, pumping messages meanwhile. Returns the chosen id.
pub(super) fn show(owner: HWND, items: &[MenuItem], at: POINT) -> Option<u32> {
    let popup = Popup::build(items)
        .inspect_err(|error| log::error!("Could not build the tray menu: {error}"))
        .ok()?;

    // SAFETY: the owner is the calling thread's window, and the menu outlives the call.
    let chosen = unsafe {
        // Windows closes a menu on a click elsewhere only while its owner has the foreground.
        let _ = SetForegroundWindow(owner);

        let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) == 0 {
            TPM_LEFTALIGN
        } else {
            TPM_RIGHTALIGN
        };
        let flags = side | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD;
        let chosen = TrackPopupMenuEx(popup.0, flags.0, at.x, at.y, owner, None);

        // Without another message afterwards the next menu can close as soon as it opens.
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        chosen
    };

    let index = usize::try_from(chosen.0).ok()?.checked_sub(1)?;
    match items.get(index)? {
        MenuItem::Command { id, .. } => Some(*id),
        MenuItem::Separator => None,
    }
}

/// Lets this process's native menus be dark when Windows is, and picks up a change of theme.
///
/// Undocumented, but what Explorer and every dark Win32 application use since Windows 10 1903. If
/// it ever goes, the menu is merely light.
pub(super) fn follow_dark_mode() {
    const WINDOWS_10_1903: u32 = 18362;
    const ALLOW_DARK: i32 = 1;
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;

    // Before that the same export took something else.
    if windows_build() < WINDOWS_10_1903 {
        return;
    }

    // SAFETY: a system library that is never unloaded, looked up by numbers whose functions have
    // had these signatures since the build checked above.
    unsafe {
        let Ok(theme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return;
        };
        let set_mode = GetProcAddress(theme, PCSTR(SET_PREFERRED_APP_MODE as *const u8));
        let flush = GetProcAddress(theme, PCSTR(FLUSH_MENU_THEMES as *const u8));

        if let (Some(set_mode), Some(flush)) = (set_mode, flush) {
            let set_mode = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(i32) -> i32,
            >(set_mode);

            set_mode(ALLOW_DARK);
            flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMenuItemCount, GetMenuItemID, GetMenuStringW, MF_BYPOSITION,
    };

    use super::*;

    #[test]
    fn the_menu_holds_what_it_was_given_word_for_word() {
        let items = [
            MenuItem::default_command(0, "Open"),
            MenuItem::Separator,
            MenuItem::command(7, "Cellar & Library"),
        ];
        let popup = Popup::build(&items).unwrap();
        let mut label = [0; 32];

        unsafe {
            let length = GetMenuStringW(popup.0, 2, Some(&mut label), MF_BYPOSITION);

            assert_eq!(GetMenuItemCount(Some(popup.0)), 3);
            assert_eq!(GetMenuItemID(popup.0, 0), 1);
            assert_eq!(
                String::from_utf16_lossy(&label[..length as usize]),
                "Cellar && Library"
            );
        }
    }
}

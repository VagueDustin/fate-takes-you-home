// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The notification-area icon, driven directly through `Shell_NotifyIcon`.
//!
//! Registered by number rather than by GUID. Windows ties a GUID to the executable's path, so
//! moving the application would make its icon never appear again.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME,
    NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFY_ICON_DATA_FLAGS,
    NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0,
    NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, WM_APP};

use crate::Rect;
use crate::icon::{Icon, TrayIconImages};
use crate::placement;

use super::link::Link;

/// What Explorer sends about the icon.
pub(super) const WM_TRAY: u32 = WM_APP + 0x21;

/// Ours is the only icon this window has.
const ICON_ID: u32 = 1;

pub(super) struct TrayIcon {
    link: Arc<Link>,
    images: RefCell<TrayIconImages>,
    icon: RefCell<Option<Icon>>,
    tooltip: RefCell<String>,
    /// Whether Explorer agreed to report clicks with their position on screen.
    reports_position: Cell<bool>,
}

impl TrayIcon {
    pub(super) const fn new(link: Arc<Link>, images: TrayIconImages, tooltip: String) -> Self {
        Self {
            link,
            images: RefCell::new(images),
            icon: RefCell::new(None),
            tooltip: RefCell::new(tooltip),
            reports_position: Cell::new(false),
        }
    }

    /// Adds the icon, or updates it if it is there already.
    pub(super) fn show(&self) {
        // Kept until Explorer has the replacement, so that it never draws a destroyed icon.
        let replacement = self.images.borrow().icon_for(taskbar_dpi());
        let _previous = self.adopt(replacement);

        if self.icon.borrow().is_none() {
            self.remove();
        } else if self.link.is_icon_added() {
            self.modify();
        } else {
            self.add();
        }
    }

    /// Takes on a new icon and returns the one it replaces.
    ///
    /// One that Windows would not build leaves the old one standing: a stale picture still opens
    /// the panel, and no icon at all leaves the application out of reach.
    fn adopt(&self, replacement: Option<windows::core::Result<Icon>>) -> Option<Icon> {
        match replacement {
            Some(Ok(icon)) => self.icon.replace(Some(icon)),
            Some(Err(error)) => {
                log::error!("Windows refused to build the tray icon: {error}");
                None
            }
            None => self.icon.take(),
        }
    }

    pub(super) fn set_images(&self, images: TrayIconImages) {
        self.images.replace(images);
        self.show();
    }

    pub(super) fn set_tooltip(&self, tooltip: String) {
        if *self.tooltip.borrow() != tooltip {
            self.tooltip.replace(tooltip);
            self.modify();
        }
    }

    /// Adds the icon to a notification area that has just come up. Explorer takes every icon with
    /// it when it restarts, and announces itself when it is back.
    ///
    /// This is also the retry for an icon that could not be added at sign-in.
    pub(super) fn on_taskbar_created(&self) {
        log::info!("The taskbar was created; adding the tray icon.");
        self.link.set_icon_added(false);
        self.show();
    }

    pub(super) fn notify(&self, title: &str, body: &str) {
        if !self.link.is_icon_added() {
            return;
        }

        let mut data = self.data(NIF_INFO);
        copy_text(&mut data.szInfoTitle, title);
        copy_text(&mut data.szInfo, body);

        // It only ever reports something that did not happen, to somebody already looking for the
        // result, so a sound would add nothing but noise.
        data.dwInfoFlags = NIIF_WARNING | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;

        if !send(NIM_MODIFY, &data) {
            log::warn!("Could not show a notification from the tray icon.");
        }
    }

    pub(super) fn remove(&self) {
        if self.link.is_icon_added() {
            send(NIM_DELETE, &self.data(NOTIFY_ICON_DATA_FLAGS(0)));
            self.link.set_icon_added(false);
        }
    }

    /// Where a click reported with this `WPARAM` was.
    pub(super) fn click_position(&self, packed: WPARAM) -> POINT {
        if self.reports_position.get() {
            return unpack_position(packed);
        }

        let mut position = POINT::default();
        // SAFETY: the out parameter is live. On failure it stays at the origin.
        if let Err(error) = unsafe { GetCursorPos(&raw mut position) } {
            log::debug!("Could not read the pointer's position: {error}");
        }
        position
    }

    fn add(&self) {
        let data = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);

        // Adding also fails when the taskbar was only rebuilt, as after a change of scaling, and
        // the icon is still there. Updating it is what works then.
        if !send(NIM_ADD, &data) && !send(NIM_MODIFY, &data) {
            log::warn!(
                "Could not add the tray icon. The notification area may not be ready yet; it will \
                 be added when it announces itself."
            );
            return;
        }

        self.link.set_icon_added(true);

        let mut version = self.data(NOTIFY_ICON_DATA_FLAGS(0));
        version.Anonymous = NOTIFYICONDATAW_0 {
            uVersion: NOTIFYICON_VERSION_4,
        };
        let accepted = send(NIM_SETVERSION, &version);
        self.reports_position.set(accepted);

        if !accepted {
            log::warn!("Tray icon is running in legacy mode; placement may be less precise.");
        }
    }

    fn modify(&self) {
        if self.link.is_icon_added() {
            send(NIM_MODIFY, &self.data(NIF_ICON | NIF_TIP | NIF_SHOWTIP));
        }
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.link.hwnd(),
            uID: ICON_ID,
            uFlags: flags,
            uCallbackMessage: WM_TRAY,
            hIcon: self
                .icon
                .borrow()
                .as_ref()
                .map(Icon::handle)
                .unwrap_or_default(),
            ..Default::default()
        };
        copy_text(&mut data.szTip, &self.tooltip.borrow());
        data
    }
}

/// Hands a request to Explorer. Messages sent to this thread are let in meanwhile, so nothing may
/// be borrowed across it.
fn send(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    // SAFETY: the structure is live, its size field is set and its strings are terminated.
    unsafe { Shell_NotifyIconW(message, data) }.as_bool()
}

/// The icon's rectangle, from any thread. For an icon hidden in the overflow area this is the
/// overflow button's, which still points at the right corner.
pub(super) fn icon_rect(hwnd: HWND) -> Option<Rect> {
    let _pixels = crate::dpi::PhysicalPixels::enter();
    let identifier = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    };

    // SAFETY: the identifier is live and its size field is set.
    unsafe { Shell_NotifyIconGetRect(&raw const identifier) }
        .ok()
        .map(Rect::from)
        .filter(|rect| !rect.is_empty())
}

/// The scaling of the display the taskbar is on, which is where the icon is drawn.
fn taskbar_dpi() -> u32 {
    placement::monitor_for(placement::taskbar().bounds).dpi
}

/// Two signed 16-bit coordinates: a display left of or above the primary has negative ones.
fn unpack_position(packed: WPARAM) -> POINT {
    let signed = |word: usize| i32::from(word as u16 as i16);

    POINT {
        x: signed(packed.0),
        y: signed(packed.0 >> 16),
    }
}

/// Copies as much text as fits before the terminator, never half a character.
fn copy_text(target: &mut [u16], text: &str) {
    let mut free = target.len().saturating_sub(1);
    let mut written = 0;
    let mut units = [0; 2];

    for character in text.chars() {
        let units = character.encode_utf16(&mut units);
        if units.len() > free {
            break;
        }

        target[written..written + units.len()].copy_from_slice(units);
        written += units.len();
        free -= units.len();
    }

    target[written..].fill(0);
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_FAIL;

    use super::*;
    use crate::icon::IconImage;

    #[test]
    fn an_icon_windows_will_not_build_leaves_the_old_one_in_place() {
        let link = Arc::new(Link::new(HWND::default()));
        let tray = TrayIcon::new(link, TrayIconImages::none(), String::new());
        let drawing = IconImage::new(16, vec![0; 16 * 16 * 4]).unwrap();
        let current = || tray.icon.borrow().as_ref().map(Icon::handle);

        assert!(
            tray.adopt(TrayIconImages::new(vec![drawing]).icon_for(96))
                .is_none()
        );
        let first = current();
        assert!(first.is_some());

        assert!(tray.adopt(Some(Err(E_FAIL.into()))).is_none());
        assert_eq!(current(), first);

        assert!(tray.adopt(TrayIconImages::none().icon_for(96)).is_some());
        assert_eq!(current(), None);
    }

    #[test]
    fn a_click_on_a_display_left_of_the_primary_has_negative_coordinates() {
        let position = unpack_position(WPARAM(0x0410_FF9C));

        assert_eq!((position.x, position.y), (-100, 1040));
    }

    #[test]
    fn long_text_is_cut_without_splitting_a_character() {
        let mut target = [0xFFFF; 5];
        copy_text(&mut target, "abc\u{1F3E0}");
        assert_eq!(target, [97, 98, 99, 0, 0]);

        copy_text(&mut target, "Library");
        assert_eq!(target, [76, 105, 98, 114, 0]);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Noticing a mouse press anywhere outside the panel.
//!
//! Every shell flyout goes away on the press, wherever it lands, and a low-level mouse hook is how
//! they do it. The hook exists only while a panel is open.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetWindowRect, HHOOK, IsWindowVisible, MSLLHOOKSTRUCT, PostMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};
use windows::core::PCWSTR;

use crate::Rect;

/// Posted to the owner when a press lands outside. Its `WPARAM` says which watch it belongs to.
pub(super) const WM_CLICKED_AWAY: u32 = WM_APP + 2;

/// A window whose presses are not presses outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchedWindow {
    /// The window, as an `HWND`.
    pub hwnd: isize,
    /// The empty border its shadow is drawn in, in physical pixels. It looks like whatever is
    /// behind it, so a press there is outside.
    pub shadow: i32,
}

impl WatchedWindow {
    /// Whether a point is on the visible part of the window, given the window's rectangle.
    const fn covers(self, bounds: Rect, at: POINT) -> bool {
        bounds.inflated(-self.shadow).contains(at.x, at.y)
    }
}

thread_local! {
    /// The hook procedure is given no context of its own, but always runs on the thread that
    /// installed it.
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

struct Watch {
    hook: HHOOK,
    owner: HWND,
    number: usize,
    windows: Vec<WatchedWindow>,
    icon: Option<Rect>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the hook was installed by `start`, on this thread, and is removed only here.
        if let Err(error) = unsafe { UnhookWindowsHookEx(self.hook) } {
            log::warn!("Could not remove the mouse hook: {error}");
        }
    }
}

/// Starts watching, replacing any earlier watch. Presses on the windows or the icon do not count.
pub(super) fn start(owner: HWND, number: usize, windows: Vec<WatchedWindow>, icon: Option<Rect>) {
    stop();

    // SAFETY: the procedure lives as long as the process, and a low-level hook needs only the
    // module it is in.
    let hook = unsafe {
        GetModuleHandleW(PCWSTR::null()).and_then(|module| {
            SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), Some(module.into()), 0)
        })
    };

    match hook {
        Ok(hook) => WATCH.set(Some(Watch {
            hook,
            owner,
            number,
            windows,
            icon,
        })),
        Err(error) => log::warn!("Could not watch for clicks outside the panel: {error}"),
    }
}

/// Stops watching.
pub(super) fn stop() {
    drop(WATCH.take());
}

/// Whether a report belongs to the watch running now, rather than one stopped since.
pub(super) fn is_current(number: usize) -> bool {
    WATCH.with_borrow(|watch| watch.as_ref().is_some_and(|watch| watch.number == number))
}

/// Delays every mouse event on the machine, so it only compares numbers and posts a message.
unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let pressed = matches!(
        message.0 as u32,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    );

    if code >= 0 && pressed {
        // SAFETY: with a code of zero or more, Windows passes this structure for the call.
        let at = unsafe { (*(data.0 as *const MSLLHOOKSTRUCT)).pt };

        WATCH.with(|watch| {
            if let Ok(watch) = watch.try_borrow()
                && let Some(watch) = watch.as_ref()
                && !watch.is_inside(at)
            {
                // SAFETY: carries a plain number to a window of this thread.
                let _ = unsafe {
                    PostMessageW(
                        Some(watch.owner),
                        WM_CLICKED_AWAY,
                        WPARAM(watch.number),
                        LPARAM(0),
                    )
                };
            }
        });
    }

    // SAFETY: passes on exactly what was received, as every hook must.
    unsafe { CallNextHookEx(None, code, message, data) }
}

impl Watch {
    /// The windows are measured at the press, since a panel grows and shrinks with its content.
    fn is_inside(&self, at: POINT) -> bool {
        self.icon.is_some_and(|icon| icon.contains(at.x, at.y))
            || self.windows.iter().any(|window| {
                let hwnd = HWND(window.hwnd as *mut _);
                let mut bounds = RECT::default();

                // SAFETY: a stale handle makes either call fail, and `bounds` is live.
                let visible = unsafe {
                    IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &raw mut bounds).is_ok()
                };

                visible && window.covers(bounds.into(), at)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_the_shadow_is_outside_the_panel() {
        let bounds = Rect::new(100, 100, 424, 456);
        let framed = WatchedWindow {
            hwnd: 0,
            shadow: 28,
        };
        let plain = WatchedWindow { hwnd: 0, shadow: 0 };
        let at = |x, y| POINT { x, y };

        assert!(framed.covers(bounds, at(128, 128)));
        assert!(!framed.covers(bounds, at(127, 300)));
        assert!(!framed.covers(bounds, at(300, 528)));
        assert!(plain.covers(bounds, at(100, 100)));
    }
}

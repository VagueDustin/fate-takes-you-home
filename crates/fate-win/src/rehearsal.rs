// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pressing keys in one of our own windows, to try a recorder without a hand on the keyboard.
//!
//! Nothing here reaches another program or the real keyboard: the messages go to the window named,
//! and the modifiers are held only as far as this thread can tell.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, SetKeyboardState, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, WM_KEYDOWN, WM_KEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1,
};

use crate::hotkeys::Modifiers;

/// Holds exactly these modifiers until told otherwise.
pub fn hold(modifiers: Modifiers) {
    let mut keys = [0_u8; 256];
    for (held, both) in [
        (modifiers.ctrl, [VK_CONTROL, VK_LCONTROL]),
        (modifiers.alt, [VK_MENU, VK_LMENU]),
        (modifiers.shift, [VK_SHIFT, VK_LSHIFT]),
        (modifiers.win, [VK_LWIN, VK_LWIN]),
    ] {
        if held {
            for key in both {
                keys[usize::from(key.0)] = 0x80;
            }
        }
    }
    // SAFETY: the array is the size asked for and outlives the call.
    if let Err(error) = unsafe { SetKeyboardState(&keys) } {
        log::warn!("The modifiers could not be held: {error}");
    }
}

/// Presses a key in a window of this thread and lets go of it.
pub fn press(hwnd: isize, virtual_key: u16) {
    // SAFETY: takes and returns plain numbers.
    let code = unsafe { MapVirtualKeyW(u32::from(virtual_key), MAPVK_VK_TO_VSC_EX) };
    let extended = u32::from(code & 0xFF00 == 0xE000);
    let down = 1 | (code & 0xFF) << 16 | extended << 24;
    let up = down | 0b11 << 30;
    for (message, what) in [(WM_KEYDOWN, down), (WM_KEYUP, up)] {
        // SAFETY: posts plain numbers to one of our own windows.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                message,
                WPARAM(usize::from(virtual_key)),
                LPARAM(what as isize),
            )
        };
        if let Err(error) = posted {
            log::warn!("The key could not be pressed: {error}");
        }
    }
}

/// Presses the back button of a mouse in a window of this thread, at its top left corner.
pub fn press_back(hwnd: isize) {
    for message in [WM_XBUTTONDOWN, WM_XBUTTONUP] {
        // SAFETY: posts plain numbers to one of our own windows.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                message,
                WPARAM(usize::from(XBUTTON1) << 16),
                LPARAM(0),
            )
        };
        if let Err(error) = posted {
            log::warn!("The button could not be pressed: {error}");
        }
    }
}

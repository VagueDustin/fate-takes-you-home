// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the keyboard is doing, for a window that is recording a shortcut.
//!
//! A UI toolkit reports the character a key types, and that is the wrong question here: on many
//! layouts Ctrl, Alt and a letter type another character, and the number pad types the same digits
//! as the row above the letters. A registration is made of virtual keys, so those are what is read.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, VIRTUAL_KEY, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_NUMLOCK, VK_RWIN, VK_SHIFT,
};

use super::Modifiers;

/// The number pad's digits and decimal point, by scan code. Without NumLock they are other keys, and
/// Windows' own table knows only those.
const PAD: [(u32, u16); 11] = [
    (0x47, 0x67),
    (0x48, 0x68),
    (0x49, 0x69),
    (0x4B, 0x64),
    (0x4C, 0x65),
    (0x4D, 0x66),
    (0x4F, 0x61),
    (0x50, 0x62),
    (0x51, 0x63),
    (0x52, 0x60),
    (0x53, 0x6E),
];

impl Modifiers {
    /// The ones held as of the last key press this thread was told about.
    #[must_use]
    pub fn held() -> Self {
        Self {
            ctrl: is_down(VK_CONTROL),
            alt: is_down(VK_MENU),
            shift: is_down(VK_SHIFT),
            win: is_down(VK_LWIN) || is_down(VK_RWIN),
        }
    }

    /// Their names, in the order a shortcut is written.
    #[must_use]
    pub fn labels(self) -> Vec<&'static str> {
        [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect()
    }
}

/// The virtual key behind a scan code, extended ones being prefixed with `0xE0`, on the keyboard
/// layout in use. `None` for one that Windows has no key for.
#[must_use]
pub fn virtual_key(scancode: u32) -> Option<u16> {
    if is_toggled(VK_NUMLOCK)
        && !is_down(VK_SHIFT)
        && let Some(&(_, key)) = PAD.iter().find(|&&(code, _)| code == scancode)
    {
        return Some(key);
    }
    // SAFETY: both take and return plain numbers. Thread 0 is this one.
    let key = unsafe { MapVirtualKeyExW(scancode, MAPVK_VSC_TO_VK_EX, Some(GetKeyboardLayout(0))) };
    u16::try_from(key).ok().filter(|&key| key != 0)
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    state(key) < 0
}

fn is_toggled(key: VIRTUAL_KEY) -> bool {
    state(key) & 1 != 0
}

fn state(key: VIRTUAL_KEY) -> i16 {
    // SAFETY: takes and returns plain numbers.
    unsafe { GetKeyState(i32::from(key.0)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_codes_become_the_keys_a_registration_is_made_of() {
        // Neither a layout nor NumLock moves these.
        for (scancode, key) in [
            (0x3B, 0x70),
            (0xE048, 0x26),
            (0xE01C, 0x0D),
            (0x1D, 0xA2),
            (0x01, 0x1B),
        ] {
            assert_eq!(virtual_key(scancode), Some(key), "{scancode:#X}");
        }
        assert_eq!(virtual_key(0), None);
    }

    #[test]
    fn modifiers_are_named_in_the_order_a_shortcut_is_written() {
        let all = Modifiers {
            ctrl: true,
            alt: true,
            shift: true,
            win: true,
        };
        assert_eq!(all.labels(), ["Ctrl", "Alt", "Shift", "Win"]);
        assert!(Modifiers::default().labels().is_empty());
    }
}

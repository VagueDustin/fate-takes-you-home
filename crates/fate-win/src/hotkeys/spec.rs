// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One combination of keys.

use std::fmt;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

use super::keys;

/// The modifier keys of a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    /// Either Ctrl key.
    pub ctrl: bool,
    /// Either Alt key.
    pub alt: bool,
    /// Either Shift key.
    pub shift: bool,
    /// Either Windows key.
    pub win: bool,
}

/// A combination that can be registered system-wide: modifiers plus one key.
///
/// Holding one is proof it is usable. A combination that would swallow ordinary typing in every
/// other application, such as a bare letter or Shift with one, cannot be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeySpec {
    modifiers: Modifiers,
    key: u16,
}

impl HotkeySpec {
    /// A combination of modifiers and a Win32 virtual key, or `None` when it is not usable.
    #[must_use]
    pub fn new(modifiers: Modifiers, virtual_key: u16) -> Option<Self> {
        let held = modifiers.ctrl || modifiers.alt || modifiers.win;

        (keys::name(virtual_key).is_some() && (held || keys::is_function_key(virtual_key)))
            .then_some(Self {
                modifiers,
                key: virtual_key,
            })
    }

    /// Reads "Ctrl+Alt+H" style text. `None` for anything unusable.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::default();
        let mut key = None;

        for part in text
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.to_ascii_uppercase().as_str() {
                "CTRL" | "CONTROL" => modifiers.ctrl = true,
                "ALT" => modifiers.alt = true,
                "SHIFT" => modifiers.shift = true,
                "WIN" | "WINDOWS" => modifiers.win = true,
                _ => key = keys::parse(part),
            }
        }

        Self::new(modifiers, key?)
    }

    /// The modifiers.
    #[must_use]
    pub const fn modifiers(self) -> Modifiers {
        self.modifiers
    }

    /// The Win32 virtual key.
    #[must_use]
    pub const fn virtual_key(self) -> u16 {
        self.key
    }

    /// Each key as it is labelled, modifiers first.
    #[must_use]
    pub fn labels(self) -> Vec<String> {
        let modifiers = self.modifiers.labels().into_iter().map(str::to_owned);
        modifiers.chain([keys::label(self.key)]).collect()
    }

    /// The combination as somebody reads it off their keyboard: "Ctrl+Page Down" where the
    /// settings have "Ctrl+Next".
    #[must_use]
    pub fn label(self) -> String {
        super::label(self.modifiers, self.key)
    }

    /// Without repeat, so holding the combination fires once.
    pub(crate) fn native_modifiers(self) -> HOT_KEY_MODIFIERS {
        [
            (self.modifiers.alt, MOD_ALT),
            (self.modifiers.ctrl, MOD_CONTROL),
            (self.modifiers.shift, MOD_SHIFT),
            (self.modifiers.win, MOD_WIN),
        ]
        .into_iter()
        .filter(|&(held, _)| held)
        .fold(MOD_NOREPEAT, |all, (_, modifier)| all | modifier)
    }

    /// Whether every key of the combination is down right now, whichever window has focus.
    pub(crate) fn is_down(self) -> bool {
        is_key_down(self.key)
            && (!self.modifiers.ctrl || is_key_down(VK_CONTROL.0))
            && (!self.modifiers.alt || is_key_down(VK_MENU.0))
            && (!self.modifiers.shift || is_key_down(VK_SHIFT.0))
            && (!self.modifiers.win || is_key_down(VK_LWIN.0) || is_key_down(VK_RWIN.0))
    }
}

fn is_key_down(key: u16) -> bool {
    // SAFETY: takes and returns plain numbers. The top bit, the sign, is set while a key is held.
    let state = unsafe { GetAsyncKeyState(i32::from(key)) };
    state < 0
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.modifiers.ctrl, "Ctrl+"),
            (self.modifiers.alt, "Alt+"),
            (self.modifiers.shift, "Shift+"),
            (self.modifiers.win, "Win+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }

        f.write_str(&keys::name(self.key).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    };

    #[test]
    fn gestures_parse() {
        let ctrl = Modifiers { ctrl: true, ..NONE };

        for (text, modifiers, key) in [
            ("Ctrl+Alt+H", Modifiers { alt: true, ..ctrl }, 0x48),
            (
                "ctrl + shift + 5",
                Modifiers {
                    shift: true,
                    ..ctrl
                },
                0x35,
            ),
            ("Win+F", Modifiers { win: true, ..NONE }, 0x46),
            ("F9", NONE, 0x78),
        ] {
            let spec = HotkeySpec::parse(text).unwrap();
            assert_eq!((spec.modifiers(), spec.virtual_key()), (modifiers, key));
        }
    }

    #[test]
    fn gestures_that_would_eat_ordinary_typing_are_refused() {
        for text in ["H", "Shift+H", "", "Ctrl+", "Ctrl+Nonsense", "Ctrl+LeftAlt"] {
            assert_eq!(HotkeySpec::parse(text), None, "{text}");
        }
    }

    #[test]
    fn gestures_round_trip_through_their_text_form() {
        for text in [
            "Ctrl+Alt+7",
            "Ctrl+Alt+Shift+Win+Next",
            "Shift+F13",
            "Alt+Oem3",
        ] {
            assert_eq!(HotkeySpec::parse(text).unwrap().to_string(), text);
        }
    }

    #[test]
    fn a_combination_is_shown_as_the_keys_are_labelled() {
        for (text, label) in [
            ("Ctrl+Alt+L", "Ctrl+Alt+L"),
            ("Ctrl+Alt+Next", "Ctrl+Alt+Page Down"),
            ("Alt+NumPad7", "Alt+Num 7"),
            ("Ctrl+MediaNextTrack", "Ctrl+Media Next Track"),
            ("Shift+F13", "Shift+F13"),
        ] {
            assert_eq!(HotkeySpec::parse(text).unwrap().label(), label);
        }
        assert_eq!(
            HotkeySpec::parse("Ctrl+Back").unwrap().labels(),
            ["Ctrl", "Backspace"]
        );
    }

    #[test]
    fn holding_a_combination_never_repeats_it() {
        let native = HotkeySpec::parse("Ctrl+Win+H").unwrap().native_modifiers();

        assert_eq!(native, MOD_NOREPEAT | MOD_CONTROL | MOD_WIN);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A key combination as text, spelled the way existing settings files spell it.

use std::fmt;

/// Virtual-key code, the name that is written, and another name for it that is also read.
///
/// The names are the ones .NET gives its keys, since that is what wrote the files. Modifiers are
/// not here: on their own they are half a combination.
#[rustfmt::skip]
const KEYS: &[(u8, &str, &str)] = &[
    (3, "Cancel", ""),
    (8, "Back", ""),
    (9, "Tab", ""),
    (12, "Clear", ""),
    (13, "Return", "Enter"),
    (19, "Pause", ""),
    (20, "Capital", "CapsLock"),
    (27, "Escape", ""),
    (32, "Space", ""),
    (33, "PageUp", "Prior"),
    (34, "Next", "PageDown"),
    (35, "End", ""),
    (36, "Home", ""),
    (37, "Left", ""),
    (38, "Up", ""),
    (39, "Right", ""),
    (40, "Down", ""),
    (41, "Select", ""),
    (42, "Print", ""),
    (43, "Execute", ""),
    (44, "Snapshot", "PrintScreen"),
    (45, "Insert", ""),
    (46, "Delete", ""),
    (47, "Help", ""),
    (48, "0", "D0"),
    (49, "1", "D1"),
    (50, "2", "D2"),
    (51, "3", "D3"),
    (52, "4", "D4"),
    (53, "5", "D5"),
    (54, "6", "D6"),
    (55, "7", "D7"),
    (56, "8", "D8"),
    (57, "9", "D9"),
    (65, "A", ""),
    (66, "B", ""),
    (67, "C", ""),
    (68, "D", ""),
    (69, "E", ""),
    (70, "F", ""),
    (71, "G", ""),
    (72, "H", ""),
    (73, "I", ""),
    (74, "J", ""),
    (75, "K", ""),
    (76, "L", ""),
    (77, "M", ""),
    (78, "N", ""),
    (79, "O", ""),
    (80, "P", ""),
    (81, "Q", ""),
    (82, "R", ""),
    (83, "S", ""),
    (84, "T", ""),
    (85, "U", ""),
    (86, "V", ""),
    (87, "W", ""),
    (88, "X", ""),
    (89, "Y", ""),
    (90, "Z", ""),
    (93, "Apps", ""),
    (95, "Sleep", ""),
    (96, "NumPad0", ""),
    (97, "NumPad1", ""),
    (98, "NumPad2", ""),
    (99, "NumPad3", ""),
    (100, "NumPad4", ""),
    (101, "NumPad5", ""),
    (102, "NumPad6", ""),
    (103, "NumPad7", ""),
    (104, "NumPad8", ""),
    (105, "NumPad9", ""),
    (106, "Multiply", ""),
    (107, "Add", ""),
    (108, "Separator", ""),
    (109, "Subtract", ""),
    (110, "Decimal", ""),
    (111, "Divide", ""),
    (112, "F1", ""),
    (113, "F2", ""),
    (114, "F3", ""),
    (115, "F4", ""),
    (116, "F5", ""),
    (117, "F6", ""),
    (118, "F7", ""),
    (119, "F8", ""),
    (120, "F9", ""),
    (121, "F10", ""),
    (122, "F11", ""),
    (123, "F12", ""),
    (124, "F13", ""),
    (125, "F14", ""),
    (126, "F15", ""),
    (127, "F16", ""),
    (128, "F17", ""),
    (129, "F18", ""),
    (130, "F19", ""),
    (131, "F20", ""),
    (132, "F21", ""),
    (133, "F22", ""),
    (134, "F23", ""),
    (135, "F24", ""),
    (144, "NumLock", ""),
    (145, "Scroll", ""),
    (166, "BrowserBack", ""),
    (167, "BrowserForward", ""),
    (168, "BrowserRefresh", ""),
    (169, "BrowserStop", ""),
    (170, "BrowserSearch", ""),
    (171, "BrowserFavorites", ""),
    (172, "BrowserHome", ""),
    (173, "VolumeMute", ""),
    (174, "VolumeDown", ""),
    (175, "VolumeUp", ""),
    (176, "MediaNextTrack", ""),
    (177, "MediaPreviousTrack", ""),
    (178, "MediaStop", ""),
    (179, "MediaPlayPause", ""),
    (180, "LaunchMail", ""),
    (181, "SelectMedia", ""),
    (182, "LaunchApplication1", ""),
    (183, "LaunchApplication2", ""),
    (186, "Oem1", "OemSemicolon"),
    (187, "OemPlus", ""),
    (188, "OemComma", ""),
    (189, "OemMinus", ""),
    (190, "OemPeriod", ""),
    (191, "OemQuestion", "Oem2"),
    (192, "Oem3", "OemTilde"),
    (193, "AbntC1", ""),
    (194, "AbntC2", ""),
    (219, "OemOpenBrackets", "Oem4"),
    (220, "Oem5", "OemPipe"),
    (221, "Oem6", "OemCloseBrackets"),
    (222, "OemQuotes", "Oem7"),
    (223, "Oem8", ""),
    (226, "OemBackslash", "Oem102"),
];

/// One key other than a modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(u8);

impl Key {
    /// The key with this name, whatever its case.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        KEYS.iter()
            .find(|(_, written, alias)| {
                name.eq_ignore_ascii_case(written)
                    || (!alias.is_empty() && name.eq_ignore_ascii_case(alias))
            })
            .map(|&(code, ..)| Self(code))
    }

    /// The key with this Windows virtual-key code, as a recorder hears it. `None` for modifiers
    /// and codes no keyboard sends.
    #[must_use]
    pub fn from_virtual_key(code: u16) -> Option<Self> {
        KEYS.iter()
            .find(|&&(known, ..)| u16::from(known) == code)
            .map(|&(code, ..)| Self(code))
    }

    /// The Windows virtual-key code.
    #[must_use]
    pub fn virtual_key(self) -> u16 {
        self.0.into()
    }

    /// The name the settings file has for it.
    #[must_use]
    pub fn name(self) -> &'static str {
        KEYS.iter()
            .find(|&&(code, ..)| code == self.0)
            .map_or("", |&(_, name, _)| name)
    }

    const fn is_function(self) -> bool {
        matches!(self.0, 112..=135)
    }
}

/// Modifiers and one key, which together make a system-wide shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    /// Control.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// The Windows key.
    pub win: bool,
    /// The key itself.
    pub key: Key,
}

impl KeyChord {
    /// Reads `Ctrl+Alt+H`. `None` for anything unusable.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
        let mut key = None;
        for part in text
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "win" | "windows" => win = true,
                name => key = Key::from_name(name),
            }
        }
        let chord = Self {
            ctrl,
            alt,
            shift,
            win,
            key: key?,
        };
        chord.is_usable().then_some(chord)
    }

    /// Whether it can be registered: a letter with no modifier, or only Shift, would eat ordinary
    /// typing in every application.
    #[must_use]
    pub const fn is_usable(&self) -> bool {
        self.ctrl || self.alt || self.win || self.key.is_function()
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.win, "Win+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }
        f.write_str(self.key.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewritten(text: &str) -> Option<String> {
        KeyChord::parse(text).map(|chord| chord.to_string())
    }

    #[test]
    fn a_combination_is_written_in_one_order_however_it_was_typed() {
        assert_eq!(
            rewritten("win + SHIFT+alt+ctrl+h").as_deref(),
            Some("Ctrl+Alt+Shift+Win+H")
        );
        assert_eq!(
            rewritten("control+Windows+D7").as_deref(),
            Some("Ctrl+Win+7")
        );
        assert_eq!(rewritten("Alt+1").as_deref(), Some("Alt+1"));
        assert_eq!(rewritten("Shift+F13").as_deref(), Some("Shift+F13"));
    }

    #[test]
    fn a_combination_that_would_eat_typing_is_refused() {
        for text in [
            "",
            "H",
            "Shift+H",
            "Ctrl+",
            "Ctrl+Alt",
            "not a shortcut",
            "Ctrl+Nope",
        ] {
            assert_eq!(KeyChord::parse(text), None, "{text}");
        }
    }

    #[test]
    fn both_names_a_key_goes_by_are_read() {
        for (one, other) in [
            ("PageDown", "Next"),
            ("Enter", "Return"),
            ("OemTilde", "Oem3"),
            ("PrintScreen", "Snapshot"),
        ] {
            assert_eq!(Key::from_name(one), Key::from_name(other));
        }
        assert_eq!(Key::from_name(""), None);
    }

    #[test]
    fn every_key_survives_being_written_and_read() {
        for &(code, name, _) in KEYS {
            let key = Key::from_virtual_key(code.into()).unwrap();
            assert_eq!((key.name(), key.virtual_key()), (name, code.into()));
            assert_eq!(Key::from_name(name), Some(key));
        }
        // Control and the left Windows key.
        assert_eq!(Key::from_virtual_key(17), None);
        assert_eq!(Key::from_virtual_key(91), None);
    }
}

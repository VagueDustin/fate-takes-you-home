// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The names of keys, as the settings file spells them.
//!
//! The spelling is .NET's, because that is what every stored shortcut uses. Where several names
//! mean one key, the first listed is the one .NET writes, so a settings file moves between the two
//! versions of the application without a shortcut changing.
//!
//! Modifier keys are left out on purpose: none of them can be the key of a shortcut.

use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

const F1: u16 = 0x70;
const F24: u16 = 0x87;
const NUM_PAD_0: u16 = 0x60;

#[rustfmt::skip]
const NAMED: &[(u16, &str)] = &[
    (0x03, "Cancel"), (0x08, "Back"), (0x09, "Tab"), (0x0C, "Clear"),
    (0x0D, "Return"), (0x0D, "Enter"), (0x13, "Pause"),
    (0x14, "Capital"), (0x14, "CapsLock"),
    (0x15, "KanaMode"), (0x15, "HangulMode"), (0x17, "JunjaMode"), (0x18, "FinalMode"),
    (0x19, "HanjaMode"), (0x19, "KanjiMode"), (0x1B, "Escape"),
    (0x1C, "ImeConvert"), (0x1D, "ImeNonConvert"), (0x1E, "ImeAccept"), (0x1F, "ImeModeChange"),
    (0x20, "Space"), (0x21, "PageUp"), (0x21, "Prior"), (0x22, "Next"), (0x22, "PageDown"),
    (0x23, "End"), (0x24, "Home"), (0x25, "Left"), (0x26, "Up"), (0x27, "Right"), (0x28, "Down"),
    (0x29, "Select"), (0x2A, "Print"), (0x2B, "Execute"),
    (0x2C, "Snapshot"), (0x2C, "PrintScreen"), (0x2D, "Insert"), (0x2E, "Delete"), (0x2F, "Help"),
    (0x5D, "Apps"), (0x5F, "Sleep"),
    (0x6A, "Multiply"), (0x6B, "Add"), (0x6C, "Separator"), (0x6D, "Subtract"),
    (0x6E, "Decimal"), (0x6F, "Divide"), (0x90, "NumLock"), (0x91, "Scroll"),
    (0xA6, "BrowserBack"), (0xA7, "BrowserForward"), (0xA8, "BrowserRefresh"),
    (0xA9, "BrowserStop"), (0xAA, "BrowserSearch"), (0xAB, "BrowserFavorites"),
    (0xAC, "BrowserHome"), (0xAD, "VolumeMute"), (0xAE, "VolumeDown"), (0xAF, "VolumeUp"),
    (0xB0, "MediaNextTrack"), (0xB1, "MediaPreviousTrack"), (0xB2, "MediaStop"),
    (0xB3, "MediaPlayPause"), (0xB4, "LaunchMail"), (0xB5, "SelectMedia"),
    (0xB6, "LaunchApplication1"), (0xB7, "LaunchApplication2"),
    (0xBA, "Oem1"), (0xBA, "OemSemicolon"), (0xBB, "OemPlus"), (0xBC, "OemComma"),
    (0xBD, "OemMinus"), (0xBE, "OemPeriod"), (0xBF, "OemQuestion"), (0xBF, "Oem2"),
    (0xC0, "Oem3"), (0xC0, "OemTilde"), (0xC1, "AbntC1"), (0xC2, "AbntC2"),
    (0xDB, "OemOpenBrackets"), (0xDB, "Oem4"), (0xDC, "Oem5"), (0xDC, "OemPipe"),
    (0xDD, "Oem6"), (0xDD, "OemCloseBrackets"), (0xDE, "OemQuotes"), (0xDE, "Oem7"),
    (0xDF, "Oem8"), (0xE2, "OemBackslash"), (0xE2, "Oem102"),
    (0xF0, "OemAttn"), (0xF0, "DbeAlphanumeric"), (0xF1, "OemFinish"), (0xF1, "DbeKatakana"),
    (0xF2, "OemCopy"), (0xF2, "DbeHiragana"), (0xF3, "DbeSbcsChar"), (0xF3, "OemAuto"),
    (0xF4, "OemEnlw"), (0xF4, "DbeDbcsChar"), (0xF5, "OemBackTab"), (0xF5, "DbeRoman"),
    (0xF6, "DbeNoRoman"), (0xF6, "Attn"),
    (0xF7, "DbeEnterWordRegisterMode"), (0xF7, "CrSel"),
    (0xF8, "DbeEnterImeConfigureMode"), (0xF8, "ExSel"),
    (0xF9, "EraseEof"), (0xF9, "DbeFlushString"), (0xFA, "Play"), (0xFA, "DbeCodeInput"),
    (0xFB, "DbeNoCodeInput"), (0xFB, "Zoom"), (0xFC, "NoName"), (0xFC, "DbeDetermineString"),
    (0xFD, "Pa1"), (0xFD, "DbeEnterDialogConversionMode"), (0xFE, "OemClear"),
];

/// Whether a key does nothing on its own as far as typing goes, so it needs no modifier.
pub(super) const fn is_function_key(key: u16) -> bool {
    F1 <= key && key <= F24
}

/// The virtual key a name stands for, whatever its case.
pub(super) fn parse(name: &str) -> Option<u16> {
    let upper = name.to_ascii_uppercase();

    match upper.as_bytes() {
        [key @ (b'0'..=b'9' | b'A'..=b'Z')] => return Some(u16::from(*key)),
        // What the .NET enumeration calls the digits.
        [b'D', digit @ b'0'..=b'9'] => return Some(u16::from(*digit)),
        _ => {}
    }

    if let Some(digit) = upper.strip_prefix("NUMPAD") {
        let digit = digit.parse().ok().filter(|digit: &u16| *digit <= 9)?;
        return Some(NUM_PAD_0 + digit);
    }

    if let Some(number) = upper.strip_prefix('F').and_then(|rest| rest.parse().ok()) {
        return (1..=24_u16).contains(&number).then(|| F1 + number - 1);
    }

    NAMED
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name))
        .map(|&(key, _)| key)
}

/// The name a key is written with, or `None` for a key that cannot be a shortcut's.
pub(super) fn name(key: u16) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(u32::from(key)).map(String::from),
        NUM_PAD_0..=0x69 => Some(format!("NumPad{}", key - NUM_PAD_0)),
        F1..=F24 => Some(format!("F{}", key - F1 + 1)),
        _ => NAMED
            .iter()
            .find(|&&(known, _)| known == key)
            .map(|&(_, name)| name.to_owned()),
    }
}

/// What is printed on the key, near enough, for showing and never for storing.
pub(super) fn label(key: u16) -> String {
    let known = match key {
        0x08 => "Backspace",
        0x0D => "Enter",
        0x14 => "Caps Lock",
        0x1B => "Esc",
        0x22 => "Page Down",
        0x2C => "Print Screen",
        0x5D => "Menu",
        0x6A => "Num *",
        0x6B => "Num +",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        0x91 => "Scroll Lock",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    if (NUM_PAD_0..=0x69).contains(&key) {
        return format!("Num {}", key - NUM_PAD_0);
    }
    // Punctuation is named for where it is on an American keyboard, and moves on others.
    if matches!(key, 0xBA..=0xC2 | 0xDB..=0xDF | 0xE2)
        && let Some(printed) = printed(key)
    {
        return printed.to_string();
    }
    spaced(&name(key).unwrap_or_default())
}

/// The character a key types on the layout in use.
fn printed(key: u16) -> Option<char> {
    // SAFETY: takes and returns plain numbers.
    let typed = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_CHAR) };
    // The top bit marks an accent that waits for the next letter.
    char::from_u32(typed & 0x7FFF_FFFF).filter(|c| !c.is_control() && !c.is_whitespace())
}

/// "BrowserBack" as two words.
fn spaced(name: &str) -> String {
    let mut words = String::with_capacity(name.len() + 4);
    let mut before = ' ';
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && before.is_ascii_lowercase() {
            words.push(' ');
        }
        words.push(letter);
        before = letter;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_with_a_name_reads_back_as_itself() {
        let named = (0..=0xFF).filter_map(|key| Some((key, name(key)?)));

        for (key, name) in named {
            assert_eq!(parse(&name), Some(key), "{name}");
        }
    }

    #[test]
    fn every_name_net_accepted_is_still_accepted() {
        for &(key, name) in NAMED {
            assert_eq!(parse(name), Some(key), "{name}");
        }
        assert_eq!(parse("D5"), Some(0x35));
        assert_eq!(parse("numpad7"), Some(0x67));
    }

    #[test]
    fn every_key_that_can_be_stored_has_something_to_show() {
        for key in (0..=0xFF).filter(|&key| name(key).is_some()) {
            assert!(!label(key).trim().is_empty(), "{key:#X}");
        }
    }

    #[test]
    fn modifiers_and_nonsense_are_not_keys() {
        for name in [
            "LeftCtrl", "RWin", "Shift", "F0", "F25", "NumPad10", "12", "",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
    }
}

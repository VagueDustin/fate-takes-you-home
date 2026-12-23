// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a press means to a box that records a shortcut.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_A, VK_BACK, VK_C, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F4, VK_F12, VK_HOME,
    VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RIGHT,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_S, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_V, VK_X, VK_Y, VK_Z,
};

use super::{HotkeySpec, Modifiers, keys};

/// What a shortcut box should do with a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// Leave the key to the window: Tab moves on, so nobody is ever trapped in the box.
    PassThrough,
    /// Stop recording and leave the shortcut as it was.
    Cancel,
    /// Forget the shortcut.
    Clear,
    /// Keep waiting: a modifier on its way to a combination.
    Waiting,
    /// Keep waiting, and say why this one will not do.
    Refused(Refusal),
    /// This is the new shortcut.
    Accepted(HotkeySpec),
}

/// Why a combination cannot be a shortcut. Each names the combination, as its keys are labelled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// Taken from every other program, it would leave a hole in the keyboard.
    #[error("Add Ctrl or Alt. {0} on its own has to keep working everywhere else.")]
    Bare(String),
    /// Copying, pasting and moving about in text.
    #[error("{0} is for editing in other programs. Add Alt, or choose another.")]
    Editing(String),
    /// Windows acts on it before or instead of any program.
    #[error("Windows uses {0} itself. Choose another.")]
    Windows(String),
    /// A key without a name, which the settings could not keep.
    #[error("That key cannot be part of a shortcut. Choose another.")]
    Unknown,
}

/// Interprets a key press in a shortcut box.
///
/// While such a box is recording, call [`HotkeySet::suspend`](super::HotkeySet::suspend): Windows
/// gives a registered combination to its owner and never to the box.
#[must_use]
pub fn record(modifiers: Modifiers, virtual_key: u16) -> Recorded {
    let Modifiers { ctrl, alt, win, .. } = modifiers;
    let alone = !(ctrl || alt || win);
    if is_modifier(virtual_key) {
        return Recorded::Waiting;
    }
    if virtual_key == VK_TAB.0 && alone {
        return Recorded::PassThrough;
    }
    // With any modifier too: Windows has each of those for itself.
    if virtual_key == VK_ESCAPE.0 {
        return Recorded::Cancel;
    }
    if [VK_BACK.0, VK_DELETE.0].contains(&virtual_key) && alone {
        return Recorded::Clear;
    }
    if keys::name(virtual_key).is_none() {
        return Recorded::Refused(Refusal::Unknown);
    }

    let label = || super::label(modifiers, virtual_key);
    if belongs_to_windows(modifiers, virtual_key) {
        return Recorded::Refused(Refusal::Windows(label()));
    }
    if edits(modifiers, virtual_key) {
        return Recorded::Refused(Refusal::Editing(label()));
    }
    HotkeySpec::new(modifiers, virtual_key).map_or_else(
        || Recorded::Refused(Refusal::Bare(label())),
        Recorded::Accepted,
    )
}

/// Whether a key is one of the modifiers, by either of its names.
#[must_use]
pub fn is_modifier(virtual_key: u16) -> bool {
    [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ]
    .iter()
    .any(|key| key.0 == virtual_key)
}

/// The ones registering would not give up as taken, though they are. Win with a second modifier is
/// left to be tried, because Windows does refuse those it uses.
fn belongs_to_windows(modifiers: Modifiers, key: u16) -> bool {
    let Modifiers {
        ctrl,
        alt,
        shift,
        win,
    } = modifiers;
    (win && !ctrl && !alt && !shift)
        || (alt && !ctrl && !win && [VK_TAB.0, VK_SPACE.0, VK_F4.0].contains(&key))
        || (ctrl && alt && key == VK_DELETE.0)
        // Kept for debuggers, by the documentation of the call that would register it.
        || (!ctrl && !alt && !win && key == VK_F12.0)
}

/// Ctrl and one key that means the same in every program there is.
fn edits(modifiers: Modifiers, key: u16) -> bool {
    let Modifiers {
        ctrl,
        alt,
        shift,
        win,
    } = modifiers;
    let letters = [VK_A, VK_C, VK_S, VK_V, VK_X, VK_Y, VK_Z];
    let caret = [
        VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_BACK, VK_DELETE, VK_INSERT, VK_TAB,
    ];
    ctrl && !alt
        && !win
        && (caret.iter().any(|one| one.0 == key)
            || (!shift && letters.iter().any(|one| one.0 == key)))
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
    const CTRL: Modifiers = Modifiers { ctrl: true, ..NONE };
    const ALT: Modifiers = Modifiers { alt: true, ..NONE };
    const WIN: Modifiers = Modifiers { win: true, ..NONE };

    fn refusal(modifiers: Modifiers, key: u16) -> String {
        match record(modifiers, key) {
            Recorded::Refused(refusal) => refusal.to_string(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn tab_is_never_swallowed_and_escape_changes_nothing() {
        let shift = Modifiers {
            shift: true,
            ..NONE
        };
        assert_eq!(record(NONE, 0x09), Recorded::PassThrough);
        assert_eq!(record(shift, 0x09), Recorded::PassThrough);
        assert_eq!(record(NONE, 0x1B), Recorded::Cancel);
        assert_eq!(record(CTRL, 0x1B), Recorded::Cancel);
    }

    #[test]
    fn backspace_and_delete_on_their_own_forget_the_shortcut() {
        assert_eq!(record(NONE, 0x08), Recorded::Clear);
        assert_eq!(record(NONE, 0x2E), Recorded::Clear);
        assert_eq!(
            record(Modifiers { alt: true, ..CTRL }, 0x08),
            Recorded::Accepted(HotkeySpec::parse("Ctrl+Alt+Back").unwrap())
        );
    }

    #[test]
    fn a_modifier_alone_is_a_combination_in_progress() {
        assert_eq!(record(CTRL, 0xA2), Recorded::Waiting);
        assert_eq!(record(CTRL, 0x11), Recorded::Waiting);
        assert_eq!(record(WIN, 0x5B), Recorded::Waiting);
    }

    #[test]
    fn what_typing_needs_is_refused_and_the_reason_says_what_to_add() {
        assert_eq!(
            refusal(NONE, 0x48),
            "Add Ctrl or Alt. H on its own has to keep working everywhere else."
        );
        assert_eq!(
            refusal(CTRL, 0x43),
            "Ctrl+C is for editing in other programs. Add Alt, or choose another."
        );
        assert_eq!(
            refusal(CTRL, 0x25),
            "Ctrl+Left is for editing in other programs. Add Alt, or choose another."
        );
    }

    #[test]
    fn what_windows_keeps_for_itself_is_refused() {
        for (modifiers, key, name) in [
            (WIN, 0x45, "Win+E"),
            (ALT, 0x73, "Alt+F4"),
            (ALT, 0x20, "Alt+Space"),
            (NONE, 0x7B, "F12"),
        ] {
            assert_eq!(
                refusal(modifiers, key),
                format!("Windows uses {name} itself. Choose another.")
            );
        }
    }

    #[test]
    fn a_key_the_settings_have_no_name_for_is_refused() {
        assert_eq!(record(CTRL, 0xFF), Recorded::Refused(Refusal::Unknown));
    }

    #[test]
    fn anything_else_that_can_be_registered_is_taken() {
        for (modifiers, key, text) in [
            (CTRL, 0x48, "Ctrl+H"),
            (Modifiers { alt: true, ..CTRL }, 0x4C, "Ctrl+Alt+L"),
            (Modifiers { win: true, ..ALT }, 0x4C, "Alt+Win+L"),
            (NONE, 0x78, "F9"),
        ] {
            assert_eq!(
                record(modifiers, key),
                Recorded::Accepted(HotkeySpec::parse(text).unwrap())
            );
        }
    }
}

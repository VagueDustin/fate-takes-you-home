// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Every shortcut in one list, and which of them ask for the same keys.

use std::collections::{BTreeMap, HashMap};

use super::KeyChord;
use crate::named::named_enum;
use crate::settings::AppSettings;

/// Marks a registration as a device shortcut's.
pub const DEVICE_PREFIX: &str = "device:";

named_enum! {
    /// The application's own shortcuts.
    pub enum AppShortcut {
        /// Open or close the tray panel.
        OpenPanel,
        /// Open the full window.
        OpenWindow,
        /// Turn every light off.
        AllLightsOff,
        /// Run the default pin.
        RunDefaultPin,
    }
}

impl AppShortcut {
    /// How it is named on the shortcuts page and in messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenPanel => "Open the tray panel",
            Self::OpenWindow => "Open the full window",
            Self::AllLightsOff => "Turn off all lights",
            Self::RunDefaultPin => "Run the default pin",
        }
    }

    /// The line under it.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::OpenPanel => {
                "Beside the tray icon, as if you had clicked it. Press again to close it."
            }
            Self::OpenWindow => "Brings this window up, or to the front.",
            Self::AllLightsOff => "The leaving-the-house key.",
            Self::RunDefaultPin => "Whichever pin you have marked as the default one.",
        }
    }
}

/// One shortcut to register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    /// An [`AppShortcut`]'s name, or a device shortcut's id after [`DEVICE_PREFIX`].
    pub key: String,
    /// The keys, when it has any that make sense.
    pub chord: Option<KeyChord>,
    /// What it does, for the message when two of them collide.
    pub name: String,
}

/// Every shortcut in the settings.
///
/// The application's own go first, so that they keep a combination a device shortcut also asks
/// for.
#[must_use]
pub fn registrations(
    settings: &AppSettings,
    name_of: impl Fn(&str) -> String,
) -> Vec<Registration> {
    let own = AppShortcut::ALL.iter().map(|shortcut| Registration {
        key: shortcut.name().to_owned(),
        chord: settings
            .shortcuts
            .get(shortcut.name())
            .and_then(Option::as_deref)
            .and_then(KeyChord::parse),
        name: shortcut.label().to_owned(),
    });
    let devices = settings
        .device_shortcuts
        .iter()
        .map(|shortcut| Registration {
            key: shortcut.hotkey_key(),
            chord: shortcut.gesture.as_deref().and_then(KeyChord::parse),
            name: shortcut.describe(&name_of),
        });
    own.chain(devices).collect()
}

/// A message for each shortcut whose keys an earlier one in the list already has.
///
/// Windows would refuse the second registration too, but its only complaint is "in use", which
/// sends people looking for another application to blame.
#[must_use]
pub fn conflicts(registrations: &[Registration]) -> BTreeMap<String, String> {
    let mut owners: HashMap<KeyChord, &str> = HashMap::new();
    let mut conflicts = BTreeMap::new();
    for registration in registrations {
        let Some(chord) = registration.chord else {
            continue;
        };
        if let Some(owner) = owners.get(&chord) {
            conflicts.insert(
                registration.key.clone(),
                format!("{chord} is already the shortcut for {owner}."),
            );
        } else {
            owners.insert(chord, &registration.name);
        }
    }
    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::DeviceShortcut;

    fn device(id: &str, gesture: Option<&str>, label: Option<&str>) -> DeviceShortcut {
        DeviceShortcut {
            id: id.to_owned(),
            gesture: gesture.map(str::to_owned),
            label: label.map(str::to_owned),
            entity_ids: vec!["light.library".to_owned()],
            ..DeviceShortcut::default()
        }
    }

    fn clashes(own: Option<&str>, devices: Vec<DeviceShortcut>) -> BTreeMap<String, String> {
        let settings = AppSettings {
            shortcuts: [("AllLightsOff".to_owned(), own.map(str::to_owned))].into(),
            device_shortcuts: devices,
            ..AppSettings::default()
        };
        conflicts(&registrations(&settings, |_| "Library".to_owned()))
    }

    #[test]
    fn the_second_shortcut_on_a_combination_is_told_which_one_has_it() {
        let found = clashes(
            Some("Ctrl+Alt+L"),
            vec![device("a", Some("Ctrl+Alt+L"), None)],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(
            found["device:a"],
            "Ctrl+Alt+L is already the shortcut for Turn off all lights."
        );
    }

    #[test]
    fn combinations_are_compared_as_keys_not_as_text() {
        let found = clashes(
            None,
            vec![
                device("a", Some("Ctrl+Alt+L"), Some("Feast")),
                device("b", Some("alt + ctrl + l"), None),
            ],
        );
        assert_eq!(
            found["device:b"],
            "Ctrl+Alt+L is already the shortcut for Feast."
        );
    }

    #[test]
    fn shortcuts_without_keys_never_clash() {
        let found = clashes(
            None,
            vec![
                device("a", None, None),
                device("b", None, None),
                device("c", Some("not a shortcut"), None),
            ],
        );
        assert!(found.is_empty());
    }
}

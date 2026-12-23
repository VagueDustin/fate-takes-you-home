// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! System-wide shortcuts: their keys, what they act on, and what a press sends.

mod action;
mod chord;
mod hold;
mod registry;
mod sentence;

use std::collections::HashSet;
use std::hash::{BuildHasher as _, Hasher as _, RandomState};

use fate_ha::{EntityState, ServiceCall};
use serde::Serialize;
use thiserror::Error;

pub use action::{DeviceAction, is_targetable, plan};
pub use chord::{Key, KeyChord};
pub use hold::{HoldRepeat, STEP_INTERVAL};
pub use registry::{AppShortcut, DEVICE_PREFIX, Registration, conflicts, registrations};

use crate::settings::{Choice, Fields};

/// A key combination, an action, and the entities it acts on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceShortcut {
    /// Stable identity, so that a press finds its shortcut whatever the order of the list.
    pub id: String,
    /// What the user calls it. `None` describes it by what it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `Ctrl+Alt+L` text, or `None` while it has no keys.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gesture: Option<String>,
    /// What it does.
    pub action: DeviceAction,
    /// What it does it to.
    pub entity_ids: Vec<String>,
    /// The percentage, for actions that take one. `None` is the action's default.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "whole_when_it_can_be"
    )]
    pub value: Option<f64>,
}

impl Default for DeviceShortcut {
    fn default() -> Self {
        Self {
            id: new_id(),
            label: None,
            gesture: None,
            action: DeviceAction::default(),
            entity_ids: Vec::new(),
            value: None,
        }
    }
}

/// Why a press did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ShortcutProblem {
    /// A shortcut is saved as soon as it is added, so this is an ordinary half-made one.
    #[error("It has no devices yet. Choose some on the Shortcuts page.")]
    NoDevices,
    /// Every device is missing, unavailable, or unable to take the action.
    #[error("None of its devices can do that right now.")]
    NothingToDo,
}

impl DeviceShortcut {
    /// What its keys are registered under.
    #[must_use]
    pub fn hotkey_key(&self) -> String {
        format!("{DEVICE_PREFIX}{}", self.id)
    }

    /// How messages and screen readers refer to it: its name, or what it does.
    #[must_use]
    pub fn describe(&self, name_of: impl Fn(&str) -> String) -> String {
        self.label
            .clone()
            .unwrap_or_else(|| self.describe_action(name_of))
    }

    /// What it does, in words: "Toggle Long Table", "Brightness up 3 devices".
    #[must_use]
    pub fn describe_action(&self, name_of: impl Fn(&str) -> String) -> String {
        self.targets(name_of).map_or_else(
            || "Unfinished shortcut".to_owned(),
            |targets| format!("{} {targets}", self.action.label()),
        )
    }

    /// Its devices in a few words. `None` when it has none.
    fn targets(&self, name_of: impl Fn(&str) -> String) -> Option<String> {
        match self.entity_ids.as_slice() {
            [] => None,
            [one] => Some(name_of(one)),
            [one, two] => Some(format!("{} and {}", name_of(one), name_of(two))),
            many => Some(format!("{} devices", many.len())),
        }
    }

    /// The percentage it uses, for actions that take one.
    #[must_use]
    pub fn effective_value(&self) -> f64 {
        self.value.unwrap_or_else(|| self.action.default_value())
    }

    /// Changes the action, and starts from its default percentage.
    ///
    /// A step of 10 and a level of 10 mean very different things, so one carried across would be
    /// a surprise.
    pub fn set_action(&mut self, action: DeviceAction) {
        if action != self.action {
            self.action = action;
            self.value = None;
        }
    }

    /// What a press sends, given the house as it is now.
    ///
    /// A device that has since been removed is skipped rather than failing the rest.
    ///
    /// # Errors
    ///
    /// When there is nothing to send.
    pub fn plan<'a>(
        &self,
        find: impl Fn(&str) -> Option<&'a EntityState>,
    ) -> Result<Vec<ServiceCall>, ShortcutProblem> {
        if self.entity_ids.is_empty() {
            return Err(ShortcutProblem::NoDevices);
        }
        let targets = self.entity_ids.iter().filter_map(|id| find(id));
        let calls = plan(self.action, targets, self.value);
        if calls.is_empty() {
            Err(ShortcutProblem::NothingToDo)
        } else {
            Ok(calls)
        }
    }

    /// What the editor says under it: how many devices the action skips, and a word about locks
    /// wherever a shortcut would otherwise be expected to open one.
    #[must_use]
    pub fn note<'a>(&self, find: impl Fn(&str) -> Option<&'a EntityState>) -> Option<String> {
        let total = self.entity_ids.len();
        let skipped = self
            .entity_ids
            .iter()
            .filter(|id| self.action.skips(id, find(id)))
            .count();

        let label = self.action.label();
        let skips = match skipped {
            0 => None,
            1 if total == 1 => Some(format!("{label} does nothing to this device.")),
            all if all == total => Some(format!("{label} does nothing to any of these devices.")),
            some => Some(format!("{label} skips {some} of these {total} devices.")),
        };

        // A toggle locks an unlocked door and leaves a locked one alone, which nothing about the
        // word would lead anybody to expect. A door on its own is asked about instead.
        let opens = matches!(self.action, DeviceAction::TurnOn | DeviceAction::Toggle)
            && self.only_door().is_none();
        let locks =
            (opens && self.entity_ids.iter().any(|id| id.starts_with("lock."))).then(|| {
                "Doors are left locked: only a shortcut for one door alone can unlock it."
                    .to_owned()
            });

        let notes: Vec<String> = skips.into_iter().chain(locks).collect();
        (!notes.is_empty()).then(|| notes.join(" "))
    }

    /// Reads one from the settings file.
    pub(crate) fn from_fields(fields: &mut Fields<'_>) -> Self {
        let gesture = fields.text("gesture");
        // An action this version does not know is not guessed at. A system-wide key that quietly
        // did something else would be worse than one that does nothing, so the shortcut keeps
        // its name and devices and gives up its keys until somebody picks an action.
        let (action, gesture) = match fields.choice("action") {
            Choice::Known(action) => (action, gesture),
            Choice::Missing => (DeviceAction::default(), gesture),
            Choice::Unrecognised => (DeviceAction::default(), None),
        };
        Self {
            id: fields.text("id").unwrap_or_default(),
            label: fields.text("label"),
            gesture,
            action,
            entity_ids: fields.texts("entityIds"),
            value: fields.number("value"),
        }
    }
}

/// Repairs a list that somebody may have edited by hand.
///
/// A shortcut with no devices is kept: that is what a newly added one looks like.
pub(crate) fn normalise(shortcuts: &mut [DeviceShortcut]) {
    let mut ids = HashSet::new();
    for shortcut in shortcuts {
        // A duplicated id would make one shortcut's keys fire the other's action.
        while shortcut.id.trim().is_empty() || !ids.insert(shortcut.id.clone()) {
            shortcut.id = new_id();
        }

        shortcut.label = shortcut
            .label
            .take()
            .map(|label| label.trim().to_owned())
            .filter(|label| !label.is_empty());

        let mut seen = HashSet::new();
        shortcut.entity_ids = std::mem::take(&mut shortcut.entity_ids)
            .into_iter()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty() && seen.insert(id.to_ascii_lowercase()))
            .collect();

        shortcut.value = shortcut
            .value
            .filter(|value| value.is_finite())
            .map(|value| shortcut.action.clamp_value(value));
    }
}

/// 128 random bits as text, the shape the ids in existing files have. Unique, not secret.
fn new_id() -> String {
    let random = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", random(), random())
}

#[expect(clippy::ref_option, reason = "the signature serde calls")]
fn whole_when_it_can_be<S: serde::Serializer>(
    value: &Option<f64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.map(crate::numbers::json_number).serialize(serializer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(id: &str) -> String {
        match id {
            "light.long_table" => "Long Table",
            _ => "Library",
        }
        .to_owned()
    }

    fn on(entity_ids: &[&str]) -> DeviceShortcut {
        DeviceShortcut {
            entity_ids: entity_ids.iter().map(|&id| id.to_owned()).collect(),
            ..DeviceShortcut::default()
        }
    }

    #[test]
    fn a_hand_edited_list_is_repaired() {
        let mut list = [
            DeviceShortcut {
                id: "same".to_owned(),
                ..on(&["light.a", " ", "LIGHT.A", " light.b "])
            },
            DeviceShortcut {
                id: "same".to_owned(),
                value: Some(f64::NAN),
                ..on(&[])
            },
            DeviceShortcut {
                id: String::new(),
                action: DeviceAction::BrightnessUp,
                value: Some(400.0),
                ..on(&[])
            },
        ];
        normalise(&mut list);

        let ids: HashSet<&str> = list.iter().map(|shortcut| shortcut.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|id| *id == "same" || id.len() == 32));
        assert_eq!(list[0].entity_ids, ["light.a", "light.b"]);
        assert_eq!(list[1].value, None);
        assert_eq!(list[2].value, Some(100.0));
    }

    #[test]
    fn a_blank_name_is_no_name() {
        for (given, kept) in [
            ("", None),
            ("   ", None),
            ("  Great Hall ", Some("Great Hall")),
        ] {
            let mut list = [DeviceShortcut {
                label: Some(given.to_owned()),
                ..DeviceShortcut::default()
            }];
            normalise(&mut list);
            assert_eq!(list[0].label.as_deref(), kept);
        }
    }

    #[test]
    fn descriptions_name_up_to_two_devices() {
        assert_eq!(
            on(&["light.long_table"]).describe(name),
            "Toggle Long Table"
        );
        let two = DeviceShortcut {
            action: DeviceAction::TurnOff,
            ..on(&["light.long_table", "light.library"])
        };
        assert_eq!(two.describe(name), "Turn off Long Table and Library");
        let three = DeviceShortcut {
            action: DeviceAction::Pause,
            ..on(&["a.a", "b.b", "c.c"])
        };
        assert_eq!(three.describe(name), "Pause 3 devices");
        assert_eq!(on(&[]).describe(name), "Unfinished shortcut");
    }

    #[test]
    fn a_named_shortcut_is_called_by_its_name() {
        let named = DeviceShortcut {
            label: Some("Feast".to_owned()),
            ..on(&["light.long_table"])
        };
        assert_eq!(named.describe(name), "Feast");
        assert_eq!(named.describe_action(name), "Toggle Long Table");
    }

    #[test]
    fn a_new_action_starts_from_its_own_default() {
        let mut shortcut = DeviceShortcut {
            action: DeviceAction::BrightnessUp,
            value: Some(15.0),
            ..on(&[])
        };
        shortcut.set_action(DeviceAction::BrightnessUp);
        assert_eq!(shortcut.value, Some(15.0));
        shortcut.set_action(DeviceAction::SetBrightness);
        assert!((shortcut.effective_value() - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_door_among_other_devices_says_it_will_only_ever_be_locked() {
        let mut group = on(&["lock.cellar", "light.library"]);
        let warning = "Doors are left locked: only a shortcut for one door alone can unlock it.";
        assert_eq!(group.note(|_| None).as_deref(), Some(warning));
        group.action = DeviceAction::TurnOff;
        assert_eq!(group.note(|_| None), None);
        // Its sentence already says that it asks.
        assert_eq!(on(&["lock.cellar"]).note(|_| None), None);
    }

    #[test]
    fn the_note_counts_what_is_skipped() {
        let mut shortcut = DeviceShortcut {
            action: DeviceAction::BrightnessUp,
            ..on(&["light.long_table", "switch.kettle"])
        };
        let note = || shortcut.note(|_| None);
        assert_eq!(
            note().as_deref(),
            Some("Brightness up skips 1 of these 2 devices.")
        );
        shortcut.entity_ids.remove(0);
        assert_eq!(
            shortcut.note(|_| None).as_deref(),
            Some("Brightness up does nothing to this device.")
        );
    }

    #[test]
    fn a_press_that_can_do_nothing_says_why() {
        assert_eq!(on(&[]).plan(|_| None), Err(ShortcutProblem::NoDevices));
        assert_eq!(
            on(&["light.gone"]).plan(|_| None),
            Err(ShortcutProblem::NothingToDo)
        );
    }
}

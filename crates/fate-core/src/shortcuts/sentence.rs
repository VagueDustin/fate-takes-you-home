// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a device shortcut does, as a sentence.

use fate_ha::domains;

use super::{DeviceAction, DeviceShortcut};
use crate::control::domain_of;

/// How one kind of device is said to go on and off.
struct Verbs {
    on: &'static str,
    off: &'static str,
    /// The words after the device's name: "Turns the lamp on", but "Opens the curtains".
    on_after: &'static str,
    off_after: &'static str,
}

const SWITCHED: Verbs = Verbs {
    on: "Turns",
    off: "Turns",
    on_after: " on",
    off_after: " off",
};
const OPENED: Verbs = Verbs {
    on: "Opens",
    off: "Closes",
    on_after: "",
    off_after: "",
};

impl DeviceShortcut {
    /// What a press does, in a plain sentence.
    #[must_use]
    pub fn sentence(&self, name_of: impl Fn(&str) -> String) -> String {
        let Some(it) = self.targets(name_of) else {
            return "Does nothing until you choose a device.".to_owned();
        };
        let one = self.entity_ids.len() == 1;
        let percent = self.effective_value();
        let hold = "Hold the keys to keep going.";
        match self.action {
            DeviceAction::Toggle => self.toggles(&it, one),
            DeviceAction::TurnOn if self.all(domains::is_momentary) => format!("Runs {it}."),
            DeviceAction::TurnOn => {
                let verbs = self.verbs();
                format!("{} {it}{}.", verbs.on, verbs.on_after)
            }
            DeviceAction::TurnOff if self.all(is_lock) => format!("Locks {it}."),
            DeviceAction::TurnOff => {
                let verbs = self.verbs();
                format!("{} {it}{}.", verbs.off, verbs.off_after)
            }
            DeviceAction::BrightnessUp => format!("Makes {it} {percent}% brighter. {hold}"),
            DeviceAction::BrightnessDown => format!("Makes {it} {percent}% dimmer. {hold}"),
            DeviceAction::SetBrightness if percent <= 0.0 => format!("Turns {it} off."),
            DeviceAction::SetBrightness => format!("Sets {it} to {percent}% brightness."),
            DeviceAction::PlayPause => format!("Plays or pauses {it}."),
            DeviceAction::Pause => format!("Pauses {it}."),
            DeviceAction::NextTrack => format!("Skips {it} to the next track."),
            DeviceAction::PreviousTrack => format!("Takes {it} back a track."),
            DeviceAction::VolumeUp => format!("Turns up {it}. {hold}"),
            DeviceAction::VolumeDown => format!("Turns down {it}. {hold}"),
            DeviceAction::ToggleMute => {
                let them = if one { "it" } else { "them" };
                format!("Mutes {it}, or unmutes {them}.")
            }
        }
    }

    fn toggles(&self, it: &str, one: bool) -> String {
        if self.all(domains::is_momentary) {
            return format!("Runs {it}.");
        }
        if self.all(is_lock) {
            return if one {
                format!("Locks {it}. If it is locked, asks before unlocking it.")
            } else {
                format!("Locks {it}.")
            };
        }
        let opens = self.all(is_opened);
        match (opens, one) {
            (false, true) => format!("Turns {it} off when it is on, and on when it is off."),
            (false, false) => format!("Turns {it} off if any is on, and on if none is."),
            (true, true) => format!("Closes {it} when open, and opens it when closed."),
            (true, false) => format!("Closes {it} if any is open, and opens them if none is."),
        }
    }

    fn verbs(&self) -> &'static Verbs {
        if self.all(is_opened) {
            &OPENED
        } else {
            &SWITCHED
        }
    }

    fn all(&self, kind: impl Fn(&str) -> bool) -> bool {
        self.entity_ids.iter().all(|id| kind(domain_of(id)))
    }

    /// The one door this shortcut is about, when that is all it is about.
    ///
    /// Pressed while the door is locked, such a shortcut could only mean unlocking it. That is asked
    /// about first, as it is for the door's own tile. With other devices beside it nothing is
    /// asked, and the door is only ever locked: see [`plan`](super::plan).
    #[must_use]
    pub fn only_door(&self) -> Option<&str> {
        match self.entity_ids.as_slice() {
            [door] if self.action == DeviceAction::Toggle && is_lock(domain_of(door)) => Some(door),
            _ => None,
        }
    }
}

fn is_lock(domain: &str) -> bool {
    domain == domains::LOCK
}

fn is_opened(domain: &str) -> bool {
    domain == domains::COVER || domain == domains::VALVE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(action: DeviceAction, entity_ids: &[&str]) -> String {
        shortcut(action, entity_ids).sentence(|id| {
            match id {
                "light.long_table" => "Long Table",
                "light.library" => "Library",
                "scene.feast" => "Feast",
                "cover.curtains" => "Curtains",
                "lock.gate" => "Front Gate",
                _ => "Gramophone",
            }
            .to_owned()
        })
    }

    fn shortcut(action: DeviceAction, entity_ids: &[&str]) -> DeviceShortcut {
        DeviceShortcut {
            action,
            entity_ids: entity_ids.iter().map(|&id| id.to_owned()).collect(),
            ..DeviceShortcut::default()
        }
    }

    #[test]
    fn a_toggle_says_which_way_it_will_go() {
        for (ids, sentence) in [
            (
                &["light.long_table"][..],
                "Turns Long Table off when it is on, and on when it is off.",
            ),
            (
                &["light.long_table", "light.library"],
                "Turns Long Table and Library off if any is on, and on if none is.",
            ),
            (
                &["light.a", "light.b", "light.c"],
                "Turns 3 devices off if any is on, and on if none is.",
            ),
            (&["scene.feast"], "Runs Feast."),
            (
                &["cover.curtains"],
                "Closes Curtains when open, and opens it when closed.",
            ),
            (
                &["lock.gate"],
                "Locks Front Gate. If it is locked, asks before unlocking it.",
            ),
        ] {
            assert_eq!(said(DeviceAction::Toggle, ids), sentence);
        }
    }

    #[test]
    fn every_other_action_says_what_it_does() {
        for (action, ids, sentence) in [
            (DeviceAction::TurnOn, "scene.feast", "Runs Feast."),
            (DeviceAction::TurnOn, "cover.curtains", "Opens Curtains."),
            (DeviceAction::TurnOff, "lock.gate", "Locks Front Gate."),
            (
                DeviceAction::BrightnessDown,
                "light.library",
                "Makes Library 10% dimmer. Hold the keys to keep going.",
            ),
            (
                DeviceAction::SetBrightness,
                "light.library",
                "Sets Library to 50% brightness.",
            ),
            (
                DeviceAction::ToggleMute,
                "media_player.gramophone",
                "Mutes Gramophone, or unmutes it.",
            ),
        ] {
            assert_eq!(said(action, &[ids]), sentence);
        }
        let off = DeviceShortcut {
            value: Some(0.0),
            ..shortcut(DeviceAction::SetBrightness, &["light.library"])
        };
        assert_eq!(off.sentence(|_| "Library".to_owned()), "Turns Library off.");
    }

    #[test]
    fn a_half_made_shortcut_says_what_is_missing() {
        assert_eq!(
            said(DeviceAction::PlayPause, &[]),
            "Does nothing until you choose a device."
        );
    }

    #[test]
    fn only_a_toggle_on_a_single_door_can_ask_to_unlock_it() {
        let door = shortcut(DeviceAction::Toggle, &["lock.gate"]);
        assert_eq!(door.only_door(), Some("lock.gate"));
        for other in [
            shortcut(DeviceAction::TurnOff, &["lock.gate"]),
            shortcut(DeviceAction::TurnOn, &["lock.gate"]),
            shortcut(DeviceAction::Toggle, &["lock.gate", "light.library"]),
            shortcut(DeviceAction::Toggle, &["light.library"]),
        ] {
            assert_eq!(other.only_door(), None);
        }
    }
}

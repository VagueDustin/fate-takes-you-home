// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Changing pins: their order, their names, the default one, and which of them ask first.

use super::{AppSettings, PinnedEntity, TrayAction};

impl AppSettings {
    fn pin_mut(&mut self, entity_id: &str) -> Option<&mut PinnedEntity> {
        self.pinned
            .iter_mut()
            .find(|pin| pin.entity_id.eq_ignore_ascii_case(entity_id))
    }

    /// Gives a pin a name of the user's own. One that is empty or only spaces goes back to the
    /// server's.
    pub fn set_pin_label(&mut self, entity_id: &str, label: &str) {
        let label = label.trim();
        if let Some(pin) = self.pin_mut(entity_id) {
            pin.label = (!label.is_empty()).then(|| label.to_owned());
        }
    }

    /// Whether the user wants to be asked before anything is sent to a device, pinned or not.
    #[must_use]
    pub fn asks_first(&self, entity_id: &str) -> bool {
        self.pin(entity_id).map_or_else(
            || {
                self.ask_first
                    .iter()
                    .any(|id| id.eq_ignore_ascii_case(entity_id))
            },
            |pin| pin.confirm_before_running,
        )
    }

    /// Makes a device ask first, or stops it asking.
    pub fn set_asks_first(&mut self, entity_id: &str, asks: bool) {
        if let Some(pin) = self.pin_mut(entity_id) {
            pin.confirm_before_running = asks;
            return;
        }
        self.ask_first
            .retain(|id| !id.eq_ignore_ascii_case(entity_id));
        if asks {
            self.ask_first.push(entity_id.to_owned());
        }
    }

    /// Makes a pin the default action, in place of whichever was, or stops it being that.
    pub fn set_default_pin(&mut self, entity_id: &str, is_default: bool) {
        if self.pin(entity_id).is_none() {
            return;
        }
        for pin in &mut self.pinned {
            if pin.entity_id.eq_ignore_ascii_case(entity_id) {
                pin.is_default_action = is_default;
            } else if is_default {
                pin.is_default_action = false;
            }
        }
    }

    /// Puts the pins in this order. Any that it leaves out were pinned since it was drawn up, and
    /// go last.
    pub fn order_pins<S: AsRef<str>>(&mut self, order: &[S]) {
        self.pinned.sort_by_key(|pin| {
            order
                .iter()
                .position(|id| pin.entity_id.eq_ignore_ascii_case(id.as_ref()))
                .unwrap_or(usize::MAX)
        });
    }

    /// Puts back a pin that was taken away, as it was and where it was. It is the default action
    /// again only if nothing else has become that since, and asks first if the device still did.
    pub fn restore_pin(&mut self, mut pin: PinnedEntity, at: usize) {
        if self.pin(&pin.entity_id).is_some() {
            return;
        }
        pin.confirm_before_running = self.asks_first(&pin.entity_id);
        self.set_asks_first(&pin.entity_id, false);
        pin.is_default_action &= self.default_pin().is_none();
        self.pinned.insert(at.min(self.pinned.len()), pin);
    }

    /// What makes the default pin run, in a sentence.
    #[must_use]
    pub fn default_pin_hint(&self) -> &'static str {
        let runs = |action| action == TrayAction::RunDefaultAction;
        match (
            runs(self.tray_double_click_action),
            runs(self.tray_middle_click_action),
        ) {
            (true, true) => "A double-click or middle-click on the tray icon runs it.",
            (true, false) => "A double-click on the tray icon runs it.",
            (false, true) => "A middle-click on the tray icon runs it.",
            (false, false) => "No click on the tray icon runs it yet. Choose one in Settings.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(ids: &[&str]) -> AppSettings {
        let mut settings = AppSettings::default();
        for id in ids {
            settings.set_pinned(id, true);
        }
        settings
    }

    fn order(settings: &AppSettings) -> Vec<&str> {
        settings
            .pinned
            .iter()
            .map(|pin| pin.entity_id.as_str())
            .collect()
    }

    #[test]
    fn an_empty_label_means_the_servers_own_name() {
        let mut settings = pinned(&["light.a"]);
        settings.set_pin_label("LIGHT.A", "  Long Table ");
        assert_eq!(settings.pin_label("light.a"), Some("Long Table"));
        settings.set_pin_label("light.a", "   ");
        assert_eq!(settings.pinned[0].label, None);
        settings.set_pin_label("light.unknown", "Nobody");
        assert_eq!(settings.pinned.len(), 1);
    }

    #[test]
    fn a_new_default_pin_takes_over_from_the_old_one() {
        let mut settings = pinned(&["light.a", "scene.b"]);
        settings.set_default_pin("light.a", true);
        settings.set_default_pin("scene.b", true);
        assert_eq!(settings.default_pin().unwrap().entity_id, "scene.b");
        assert!(!settings.pinned[0].is_default_action);

        // Something that is not pinned cannot take it, and clearing one leaves the other.
        settings.set_default_pin("light.unknown", true);
        settings.set_default_pin("light.a", false);
        assert_eq!(settings.default_pin().unwrap().entity_id, "scene.b");
        settings.set_default_pin("scene.b", false);
        assert_eq!(settings.default_pin(), None);
    }

    #[test]
    fn a_new_order_keeps_everything_about_each_pin_and_loses_none() {
        let mut settings = pinned(&["light.a", "light.b", "light.c", "light.new"]);
        settings.set_pin_label("light.b", "Bee");
        settings.set_asks_first("light.b", true);
        settings.order_pins(&["light.c", "LIGHT.B", "light.gone", "light.a"]);
        assert_eq!(
            order(&settings),
            ["light.c", "light.b", "light.a", "light.new"]
        );
        assert_eq!(settings.pinned[1].label.as_deref(), Some("Bee"));
        assert!(settings.pinned[1].confirm_before_running);
    }

    #[test]
    fn a_pin_put_back_is_as_it_was_and_where_it_was() {
        let mut settings = pinned(&["light.a", "light.b", "light.c"]);
        settings.set_pin_label("light.b", "Bee");
        settings.set_default_pin("light.b", true);
        let taken = settings.pinned[1].clone();

        settings.set_pinned("light.b", false);
        settings.restore_pin(taken.clone(), 1);
        assert_eq!(settings.pinned[1], taken);
        settings.restore_pin(taken.clone(), 0);
        assert_eq!(settings.pinned.len(), 3);

        settings.set_pinned("light.b", false);
        settings.set_default_pin("light.c", true);
        settings.restore_pin(taken, 99);
        assert_eq!(order(&settings), ["light.a", "light.c", "light.b"]);
        assert_eq!(settings.default_pin().unwrap().entity_id, "light.c");
    }

    #[test]
    fn a_device_goes_on_asking_whether_or_not_it_is_pinned() {
        let mut settings = pinned(&["cover.gate"]);
        settings.set_asks_first("cover.gate", true);
        assert!(settings.ask_first.is_empty(), "the pin says so");
        let pin = settings.pinned[0].clone();

        settings.set_pinned("cover.gate", false);
        assert!(settings.asks_first("COVER.gate"));
        let again = AppSettings::from_json(&settings.to_json().unwrap()).unwrap();
        assert!(again.asks_first("cover.gate"));

        settings.set_pinned("cover.gate", true);
        assert!(settings.pinned[0].confirm_before_running);
        assert!(settings.ask_first.is_empty());

        // Turned off while it had no pin, it stays off when the old pin comes back.
        settings.set_pinned("cover.gate", false);
        settings.set_asks_first("cover.gate", false);
        settings.restore_pin(pin, 0);
        assert!(!settings.asks_first("cover.gate"));

        // One that never had a pin can ask as well.
        settings.set_asks_first("light.a", true);
        settings.set_asks_first("light.a", true);
        assert_eq!(settings.ask_first, ["light.a"]);
    }

    #[test]
    fn a_file_that_says_it_twice_is_put_right_without_forgetting_either() {
        let settings = AppSettings::from_json(
            r#"{ "pinned": [{ "entityId": "cover.gate" }, { "entityId": "light.a" }],
                 "askFirst": ["Cover.Gate", "lock.b", " ", "LOCK.B"] }"#,
        )
        .unwrap();
        assert!(settings.pinned[0].confirm_before_running);
        assert!(!settings.pinned[1].confirm_before_running);
        assert_eq!(settings.ask_first.len(), 1);
        assert!(settings.asks_first("lock.b") && settings.asks_first("cover.gate"));
    }

    #[test]
    fn the_hint_names_the_click_that_runs_the_default_pin() {
        let mut settings = AppSettings::default();
        assert!(settings.default_pin_hint().starts_with("A middle-click"));
        settings.tray_middle_click_action = TrayAction::None;
        assert!(settings.default_pin_hint().contains("Settings"));
    }

    #[test]
    fn everything_about_a_pin_survives_the_file() {
        let mut settings = pinned(&["light.a", "light.b"]);
        settings.set_pin_label("light.a", "Aye");
        settings.set_asks_first("light.a", true);
        settings.set_default_pin("light.a", true);
        settings.order_pins(&["light.b", "light.a"]);
        let again = AppSettings::from_json(&settings.to_json().unwrap()).unwrap();
        assert_eq!(again, settings);
    }
}

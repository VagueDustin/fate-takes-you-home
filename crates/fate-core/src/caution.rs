// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What has to be asked about before it is sent, and the words to ask it in.
//!
//! Both are worked out from the calls themselves, so that a question cannot say one thing and a yes
//! do another, wherever in the app it began.

use fate_ha::{ServiceCall, domains, humanise};
use serde_json::Value;

/// Why something is asked about first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caution {
    /// It unlocks a door, which always asks.
    Unlocks,
    /// It is for a device the user has set to ask.
    AskedFor,
}

/// Why these calls have to be asked about, if they do. `asks` is whether the user has set a device
/// to ask first.
///
/// Every order to such a device counts, whether it came from a button, a slider or a key, but for
/// one. Stop is what somebody presses when a gate is closing on the car, and a question in the way
/// of that would be the greater danger.
#[must_use]
pub fn caution(calls: &[ServiceCall], asks: impl Fn(&str) -> bool) -> Option<Caution> {
    if calls
        .iter()
        .any(|call| call.domain == domains::LOCK && call.service == "unlock")
    {
        return Some(Caution::Unlocks);
    }
    calls
        .iter()
        .filter(|call| !matches!(call.service.as_str(), "stop_cover" | "stop_valve"))
        .flat_map(|call| &call.entity_ids)
        .any(|id| asks(id))
        .then_some(Caution::AskedFor)
}

/// What a call does to `name`, as an order: "Open Courtyard Gate", "Set Long Table to 40%
/// brightness".
#[must_use]
pub fn in_words(call: &ServiceCall, name: &str) -> String {
    let number = |key: &str| call.data.get(key).and_then(Value::as_f64);
    let choice = |key: &str| {
        let text = call.data.get(key).and_then(Value::as_str)?;
        Some(format!("Set {name} to {}", humanise(text)))
    };
    let simple = |verb: &str| Some(format!("{verb} {name}"));

    let words = match call.service.as_str() {
        "unlock" => simple("Unlock"),
        "lock" => simple("Lock"),
        "open_cover" | "open_valve" => simple("Open"),
        "close_cover" | "close_valve" => simple("Close"),
        "stop_cover" | "stop_valve" => simple("Stop"),
        "set_cover_position" | "set_valve_position" => number("position").map(|at| {
            if at <= 0.0 {
                format!("Close {name}")
            } else if at >= 100.0 {
                format!("Open {name}")
            } else {
                format!("Move {name} to {at}% open")
            }
        }),
        "press" => simple("Press"),
        "trigger" => simple("Run"),
        "turn_on" => match call.domain.as_str() {
            domains::SCENE => simple("Set the scene"),
            domains::SCRIPT => simple("Run"),
            _ => lit(call, name).or_else(|| simple("Turn on")),
        },
        "turn_off" if call.domain == domains::SCRIPT => simple("Stop"),
        "turn_off" => simple("Turn off"),
        "set_percentage" => number("percentage").map(|to| format!("Set {name} to {to}%")),
        "set_preset_mode" => choice("preset_mode"),
        "set_hvac_mode" => choice("hvac_mode"),
        "set_fan_mode" => choice("fan_mode"),
        "select_option" => choice("option"),
        "select_source" => choice("source"),
        "set_value" => number("value").map(|to| format!("Set {name} to {to}")),
        "set_temperature" => number("temperature")
            .map(|to| format!("Set {name} to {to}°"))
            .or_else(|| {
                let (low, high) = (number("target_temp_low")?, number("target_temp_high")?);
                Some(format!("Set {name} to between {low}° and {high}°"))
            }),
        "volume_set" => number("volume_level")
            .map(|to| format!("Set the volume of {name} to {:.0}%", to * 100.0)),
        "volume_up" => simple("Turn up"),
        "volume_down" => simple("Turn down"),
        "volume_mute" => {
            let mutes = call.data.get("is_volume_muted").and_then(Value::as_bool);
            simple(if mutes == Some(false) {
                "Unmute"
            } else {
                "Mute"
            })
        }
        "media_play_pause" => simple("Play or pause"),
        "media_pause" | "pause" => simple("Pause"),
        "media_next_track" => Some(format!("Skip {name} to the next track")),
        "media_previous_track" => Some(format!("Take {name} back a track")),
        "start" => simple("Start"),
        "return_to_base" => Some(format!("Send {name} back to its dock")),
        "locate" => Some(format!("Make {name} say where it is")),
        _ => None,
    };
    words.unwrap_or_else(|| format!("Change {name}"))
}

/// What turning a light on does besides, when that is what it is about.
fn lit(call: &ServiceCall, name: &str) -> Option<String> {
    let number = |key: &str| call.data.get(key).and_then(Value::as_f64);
    if let Some(to) = number("brightness_pct") {
        return Some(format!("Set {name} to {to}% brightness"));
    }
    if let Some(by) = number("brightness_step_pct") {
        let way = if by < 0.0 { "dimmer" } else { "brighter" };
        return Some(format!("Make {name} {}% {way}", by.abs()));
    }
    if let Some(to) = number("color_temp_kelvin") {
        return Some(format!("Set {name} to {to} K"));
    }
    call.data
        .contains_key("rgb_color")
        .then(|| format!("Change the colour of {name}"))
}

#[cfg(test)]
mod tests {
    use fate_ha::EntityState;
    use serde_json::json;

    use super::*;
    use crate::control;
    use crate::shortcuts::{DeviceAction, plan};

    const GATE: &str = "cover.courtyard_gate";

    fn asks(id: &str) -> bool {
        id == GATE
    }

    fn entity(id: &str, state: &str, attributes: Value) -> EntityState {
        serde_json::from_value(json!({ "entity_id": id, "state": state, "attributes": attributes }))
            .unwrap()
    }

    #[test]
    fn everything_sent_to_a_device_that_asks_is_asked_about_but_stop() {
        let gate = [
            control::turn_on(GATE),
            control::turn_off(GATE).unwrap(),
            control::set_cover_position(GATE, 40.0),
        ];
        for call in gate {
            assert_eq!(
                caution(std::slice::from_ref(&call), asks),
                Some(Caution::AskedFor),
                "{call:?}"
            );
        }
        assert_eq!(caution(&[control::stop(GATE).unwrap()], asks), None);
        assert_eq!(caution(&[control::turn_on("light.a")], asks), None);
        assert_eq!(caution(&[], |_| true), None);
    }

    #[test]
    fn one_device_that_asks_is_enough_in_a_crowd() {
        let house = [
            entity("light.a", "on", json!({})),
            entity(GATE, "open", json!({ "supported_features": 3 })),
        ];
        let calls = plan(DeviceAction::TurnOff, &house, None);
        assert_eq!(calls.len(), 2);
        assert_eq!(caution(&calls, asks), Some(Caution::AskedFor));
    }

    #[test]
    fn unlocking_asks_whatever_the_settings_say_and_locking_does_not() {
        let door = "lock.front_gate";
        let never = |_: &str| false;
        assert_eq!(
            caution(&[control::unlock(door)], never),
            Some(Caution::Unlocks)
        );
        assert_eq!(caution(&[control::lock(door)], never), None);
        // Set to ask as well, it still says the graver of the two.
        assert_eq!(
            caution(&[control::unlock(door)], |_| true),
            Some(Caution::Unlocks)
        );
    }

    #[test]
    fn a_question_names_the_direction_and_the_amount() {
        let words = [
            (control::turn_on(GATE), "Open It"),
            (control::turn_off(GATE).unwrap(), "Close It"),
            (control::set_cover_position(GATE, 0.0), "Close It"),
            (
                control::set_cover_position(GATE, 40.0),
                "Move It to 40% open",
            ),
            (control::turn_on("switch.a"), "Turn on It"),
            (control::turn_off("switch.a").unwrap(), "Turn off It"),
            (control::turn_on("scene.a"), "Set the scene It"),
            (control::trigger_automation("automation.a", true), "Run It"),
            (
                control::set_brightness_percent("light.a", 30.0),
                "Set It to 30% brightness",
            ),
            (
                control::set_brightness_percent("light.a", 0.0),
                "Turn off It",
            ),
            (
                control::set_rgb("light.a", [1, 2, 3]),
                "Change the colour of It",
            ),
            (
                control::set_temperature("climate.a", 20.5),
                "Set It to 20.5°",
            ),
            (
                control::set_temperature_range("climate.a", 19.0, 23.0),
                "Set It to between 19° and 23°",
            ),
            (
                control::set_hvac_mode("climate.a", "heat_cool"),
                "Set It to Heat Cool",
            ),
            (
                control::set_volume("media_player.a", 40.0),
                "Set the volume of It to 40%",
            ),
            (control::set_muted("media_player.a", false), "Unmute It"),
            (ServiceCall::new("siren", "wail").on("siren.a"), "Change It"),
        ];
        for (call, expected) in words {
            assert_eq!(in_words(&call, "It"), expected);
        }
        let lamp = entity("light.a", "on", json!({}));
        let dimmer = plan(DeviceAction::BrightnessDown, [&lamp], Some(15.0));
        assert_eq!(in_words(&dimmer[0], "It"), "Make It 15% dimmer");
    }
}

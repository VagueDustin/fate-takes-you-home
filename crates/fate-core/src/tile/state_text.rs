// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! An entity's state as a person would say it: "On · 45%", "21.5 °C".

use fate_ha::{EntityState, domains, humanise, parse_finite};

use crate::numbers::{format_reading, one_decimal, percent, whole};

/// The line under a tile's name. `is_on` may be a guess that the state has not caught up with.
pub(super) fn state_text(entity: &EntityState, is_on: bool) -> String {
    let raw = entity.state.as_str();
    if entity.is_unavailable() {
        let word = if raw == "unknown" {
            "Unknown"
        } else {
            "Unavailable"
        };
        return word.to_owned();
    }

    let word = match entity.domain() {
        domains::LIGHT => return light(entity, is_on),
        domains::COVER | domains::VALVE => return positional(entity),
        domains::CLIMATE => return climate(entity),
        domains::FAN => return fan(entity, is_on),
        domains::MEDIA_PLAYER => return media(entity),
        domains::SENSOR | domains::NUMBER | domains::INPUT_NUMBER => return measurement(entity),
        domains::SELECT | domains::INPUT_SELECT | domains::PERSON | domains::DEVICE_TRACKER => {
            return humanise(raw);
        }
        domains::BINARY_SENSOR => binary(entity),
        domains::LOCK => either(is_on, "Unlocked", "Locked"),
        domains::AUTOMATION => either(raw == "on", "Enabled", "Disabled"),
        domains::SCENE => "Scene",
        domains::SCRIPT => either(raw == "on", "Running", "Ready"),
        domains::BUTTON | domains::INPUT_BUTTON => "Press",
        _ if is_on => "On",
        // The state is still "on" here when a tap has only just asked for off.
        _ if entity.is_on() => "Off",
        _ => return humanise(raw),
    };
    word.to_owned()
}

const fn either(condition: bool, yes: &'static str, no: &'static str) -> &'static str {
    if condition { yes } else { no }
}

fn light(entity: &EntityState, is_on: bool) -> String {
    if !is_on {
        return "Off".to_owned();
    }
    match entity.attr_f64("brightness") {
        None => "On".to_owned(),
        Some(brightness) => format!("On · {}%", percent(brightness / 255.0 * 100.0)),
    }
}

fn positional(entity: &EntityState) -> String {
    let word = humanise(&entity.state);
    match entity.attr_f64("current_position") {
        None => word,
        Some(position) => format!("{word} · {}%", whole(position)),
    }
}

fn climate(entity: &EntityState) -> String {
    let mode = humanise(&entity.state);
    // Thermostats only sometimes report their unit. The degree sign alone is safer than guessing
    // between C and F.
    let degrees = |value: f64| match unit(entity) {
        Some(unit) => format!("{} {unit}", one_decimal(value)),
        None => format!("{}°", one_decimal(value)),
    };
    match (
        entity.attr_f64("current_temperature"),
        entity.attr_f64("temperature"),
    ) {
        (None, None) => mode,
        (Some(now), Some(target)) => format!("{mode} · {} → {}", degrees(now), degrees(target)),
        (Some(only), None) | (None, Some(only)) => format!("{mode} · {}", degrees(only)),
    }
}

fn fan(entity: &EntityState, is_on: bool) -> String {
    if !is_on {
        return "Off".to_owned();
    }
    if let Some(preset) = filled(entity, "preset_mode") {
        return format!("On · {preset}");
    }
    match entity.attr_f64("percentage") {
        None => "On".to_owned(),
        Some(speed) => format!("On · {}%", whole(speed)),
    }
}

fn media(entity: &EntityState) -> String {
    let status = humanise(&entity.state);
    match (
        filled(entity, "media_title"),
        filled(entity, "media_artist"),
    ) {
        (None, _) => status,
        (Some(title), None) => format!("{status} · {title}"),
        (Some(title), Some(artist)) => format!("{status} · {title} by {artist}"),
    }
}

fn measurement(entity: &EntityState) -> String {
    match parse_finite(&entity.state) {
        None => humanise(&entity.state),
        Some(value) => format_reading(value, unit(entity).as_deref()),
    }
}

fn binary(entity: &EntityState) -> &'static str {
    let on = entity.state == "on";
    let class = entity.attr("device_class").and_then(|class| class.as_str());
    let (yes, no) = match class.unwrap_or_default() {
        "motion" | "occupancy" | "presence" | "smoke" | "gas" | "carbon_monoxide" => {
            ("Detected", "Clear")
        }
        "door" | "window" | "opening" | "garage_door" => ("Open", "Closed"),
        "moisture" => ("Wet", "Dry"),
        "problem" => ("Problem", "OK"),
        "connectivity" => ("Connected", "Disconnected"),
        "battery" => ("Low", "OK"),
        _ => ("On", "Off"),
    };
    either(on, yes, no)
}

fn unit(entity: &EntityState) -> Option<String> {
    filled(entity, "unit_of_measurement")
}

fn filled(entity: &EntityState, name: &str) -> Option<String> {
    entity.attr_string(name).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn text(id: &str, state: &str, attributes: Value) -> String {
        let entity: EntityState = serde_json::from_value(
            json!({ "entity_id": id, "state": state, "attributes": attributes }),
        )
        .unwrap();
        state_text(&entity, entity.is_on())
    }

    #[test]
    fn each_kind_of_thing_says_what_it_is_doing() {
        for (id, state, attributes, expected) in [
            ("light.a", "on", json!({ "brightness": 115 }), "On · 45%"),
            ("light.a", "on", json!({}), "On"),
            ("light.a", "off", json!({ "brightness": 115 }), "Off"),
            (
                "cover.a",
                "open",
                json!({ "current_position": 62.5 }),
                "Open · 63%",
            ),
            ("cover.a", "closing", json!({}), "Closing"),
            ("lock.a", "unlocked", json!({}), "Unlocked"),
            ("lock.a", "jammed", json!({}), "Locked"),
            ("scene.a", "unknown", json!({}), "Scene"),
            ("script.a", "off", json!({}), "Ready"),
            ("automation.a", "on", json!({}), "Enabled"),
            ("button.a", "unknown", json!({}), "Press"),
            ("select.a", "movie_night", json!({}), "Movie Night"),
            ("person.a", "not_home", json!({}), "Not Home"),
            ("switch.a", "off", json!({}), "Off"),
            ("vacuum.a", "returning", json!({}), "Returning"),
            ("light.a", "unknown", json!({}), "Unknown"),
            ("light.a", "unavailable", json!({}), "Unavailable"),
        ] {
            assert_eq!(text(id, state, attributes), expected, "{id} {state}");
        }
    }

    #[test]
    fn a_thermostat_says_where_it_is_and_where_it_is_going() {
        let say = |attributes| text("climate.a", "heat_cool", attributes);
        assert_eq!(
            say(json!({ "current_temperature": 19.5, "temperature": 21 })),
            "Heat Cool · 19.5° → 21°"
        );
        assert_eq!(
            say(json!({ "temperature": 70, "unit_of_measurement": "°F" })),
            "Heat Cool · 70 °F"
        );
        assert_eq!(say(json!({})), "Heat Cool");
    }

    #[test]
    fn a_fan_says_its_preset_before_its_speed() {
        let say = |attributes| text("fan.a", "on", attributes);
        assert_eq!(
            say(json!({ "percentage": 33, "preset_mode": "Breeze" })),
            "On · Breeze"
        );
        assert_eq!(
            say(json!({ "percentage": 33, "preset_mode": "" })),
            "On · 33%"
        );
        assert_eq!(say(json!({})), "On");
    }

    #[test]
    fn a_player_says_what_is_playing_and_by_whom() {
        let say = |attributes| text("media_player.a", "playing", attributes);
        assert_eq!(
            say(json!({ "media_title": "Dusk", "media_artist": "The Hall" })),
            "Playing · Dusk by The Hall"
        );
        assert_eq!(say(json!({ "media_title": "Dusk" })), "Playing · Dusk");
        assert_eq!(say(json!({ "media_artist": "The Hall" })), "Playing");
    }

    #[test]
    fn a_measurement_is_rounded_and_given_its_unit() {
        let unit = json!({ "unit_of_measurement": "°C" });
        assert_eq!(text("sensor.a", "21.46", unit), "21.5 °C");
        assert_eq!(text("sensor.a", "1013.25", json!({})), "1013");
        assert_eq!(text("sensor.a", "heavy_rain", json!({})), "Heavy Rain");
        assert_eq!(text("input_number.a", "4.0", json!({})), "4");
    }

    #[test]
    fn a_binary_sensor_says_what_on_means_for_its_class() {
        for (class, on, off) in [
            ("motion", "Detected", "Clear"),
            ("window", "Open", "Closed"),
            ("moisture", "Wet", "Dry"),
            ("battery", "Low", "OK"),
            ("connectivity", "Connected", "Disconnected"),
            ("problem", "Problem", "OK"),
            ("cold", "On", "Off"),
        ] {
            let say = |state| text("binary_sensor.a", state, json!({ "device_class": class }));
            assert_eq!((say("on").as_str(), say("off").as_str()), (on, off));
        }
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use fate_ha::domains::{cover, media_player, vacuum};
use serde_json::{Value, json};

use super::*;

fn actions(id: &str, state: &str, attributes: Value) -> Vec<TileAction> {
    let entity = serde_json::from_value(
        json!({ "entity_id": id, "state": state, "attributes": attributes }),
    )
    .unwrap();
    secondary(&entity)
}

fn find<'a>(actions: &'a [TileAction], id: &str) -> &'a TileAction {
    actions
        .iter()
        .find(|action| action.id == id)
        .unwrap_or_else(|| panic!("no {id} in {actions:?}"))
}

fn enabled(actions: &[TileAction]) -> Vec<&str> {
    actions
        .iter()
        .filter(|action| action.enabled)
        .map(|action| action.id.as_str())
        .collect()
}

#[test]
fn a_player_offers_only_what_it_supports() {
    let features = media_player::PAUSE | media_player::NEXT_TRACK | media_player::VOLUME_MUTE;
    let playing = actions(
        "media_player.great_hall",
        "playing",
        json!({ "supported_features": features, "is_volume_muted": true }),
    );
    let labels: Vec<&str> = playing.iter().map(|action| action.label.as_str()).collect();
    assert_eq!(labels, ["Pause", "Next track", "Unmute"]);
    let unmute = find(&playing, "mute").call().unwrap();
    assert_eq!(unmute.data["is_volume_muted"], json!(false));
}

#[test]
fn a_cover_cannot_be_opened_further_than_open() {
    let all = json!(cover::OPEN | cover::CLOSE | cover::STOP);
    let open = actions("cover.a", "open", json!({ "supported_features": all }));
    assert_eq!(enabled(&open), ["stop", "close"]);

    let part_way = json!({ "supported_features": all, "current_position": 40 });
    let part_way = actions("cover.a", "open", part_way);
    assert_eq!(enabled(&part_way), ["open", "stop", "close"]);

    let guess = json!({ "supported_features": all, "assumed_state": true });
    assert_eq!(enabled(&actions("cover.a", "open", guess)).len(), 3);

    let valve = actions("valve.a", "closed", json!({ "supported_features": 3 }));
    assert_eq!(enabled(&valve), ["open"]);
    assert_eq!(find(&valve, "open").call().unwrap().service, "open_valve");
    assert_eq!(find(&valve, "close").call(), None);
}

#[test]
fn a_thermostat_moves_by_its_own_step_and_stops_at_its_limits() {
    let at = |attributes: Value| {
        let actions = actions("climate.a", "heat", attributes);
        ["cooler", "warmer"].map(|id| {
            find(&actions, id)
                .call()
                .map(|call| call.data["temperature"].clone())
        })
    };
    let base = |target: f64, step: Value| {
        json!({
            "supported_features": 1, "temperature": target, "target_temp_step": step,
            "min_temp": 7, "max_temp": 22,
        })
    };
    assert_eq!(
        at(base(21.5, json!(0.1))),
        [Some(json!(21.4)), Some(json!(21.6))]
    );
    assert_eq!(
        at(base(21.5, Value::Null)),
        [Some(json!(21)), Some(json!(22))]
    );
    assert_eq!(at(base(22.0, json!(1))), [Some(json!(21)), None]);
    // Less than a step from the limit goes to the limit.
    assert_eq!(at(base(21.5, json!(2)))[1], Some(json!(22)));
    // Seventy degrees can only be Fahrenheit, where half a degree is nothing.
    let hot = json!({ "supported_features": 1, "temperature": 70 });
    assert_eq!(at(hot), [Some(json!(69)), Some(json!(71))]);
}

#[test]
fn a_band_moves_as_one() {
    let actions = actions(
        "climate.a",
        "heat_cool",
        json!({
            "supported_features": 3, "temperature": null,
            "target_temp_low": 19, "target_temp_high": 24, "max_temp": 24.5,
            "hvac_modes": ["off", "heat_cool"],
        }),
    );
    let warmer = find(&actions, "warmer").call().unwrap();
    assert_eq!(warmer.data["target_temp_low"], json!(19.5));
    assert_eq!(warmer.data["target_temp_high"], json!(24.5));

    let mode = find(&actions, "mode:heat_cool");
    assert_eq!((mode.label.as_str(), mode.active), ("Heat Cool", true));
    let off = find(&actions, "mode:off").call().unwrap();
    assert_eq!(off.data["hvac_mode"], json!("off"));
}

#[test]
fn a_light_offers_white_and_colour_only_if_it_has_them() {
    let both = actions(
        "light.a",
        "on",
        json!({
            "supported_color_modes": ["color_temp", "hs"], "color_mode": "hs",
            "min_color_temp_kelvin": 2200, "max_color_temp_kelvin": 5000,
            "rgb_color": [255, 180, 90],
        }),
    );
    let white = find(&both, "colour_temp");
    assert_eq!(white.call(), None);
    let sent = |kelvin| white.call_with_number(kelvin).unwrap().data["color_temp_kelvin"].clone();
    assert_eq!(sent(3000.4), json!(3000));
    assert_eq!(sent(9000.0), json!(5000));

    let colour = find(&both, "rgb");
    assert!(colour.active);
    assert_eq!(
        colour.input,
        ActionInput::Rgb {
            current: Some([255, 180, 90])
        }
    );
    let call = colour.call_with_rgb([1, 2, 3]).unwrap();
    assert_eq!(call.data["rgb_color"], json!([1, 2, 3]));
    assert_eq!(colour.call_with_number(1.0), None);

    let plain = json!({ "supported_color_modes": ["brightness"] });
    assert!(actions("light.a", "on", plain).is_empty());
}

#[test]
fn an_older_servers_mireds_are_turned_the_right_way_round() {
    let old = actions(
        "light.a",
        "on",
        json!({ "supported_color_modes": ["color_temp"], "min_mireds": 153, "max_mireds": 500 }),
    );
    let ActionInput::Number(range) = &find(&old, "colour_temp").input else {
        panic!("not a range");
    };
    assert!((range.min - 2000.0).abs() < 0.5);
    assert!((range.max - 6536.0).abs() < 0.5);
}

#[test]
fn a_number_is_held_to_its_steps() {
    let attributes = json!({ "min": 0.5, "max": 3, "step": 0.1 });
    let number = actions("input_number.a", "1.5", attributes);
    let set = |value| {
        number[0]
            .call_with_number(value)
            .map(|call| call.data["value"].clone())
    };
    assert_eq!(set(1.72), Some(json!(1.7)));
    assert_eq!(set(99.0), Some(json!(3)));
    assert_eq!(set(f64::NAN), None);
    assert!(actions("number.a", "1", json!({ "min": 5, "max": 5 })).is_empty());
}

#[test]
fn options_keep_the_users_own_words() {
    let select = actions(
        "input_select.a",
        "Dusk",
        json!({ "options": ["Dusk", "deep_night"] }),
    );
    assert_eq!(select[1].label, "Deep Night");
    assert!(select[0].active && !select[1].active);
    let call = select[1].call().unwrap();
    assert_eq!(
        (call.domain.as_str(), &call.data["option"]),
        ("input_select", &json!("deep_night"))
    );
}

#[test]
fn a_fan_offers_its_presets() {
    let fan = json!({
        "supported_features": 8, "preset_modes": ["auto", "sleep"], "preset_mode": "sleep",
    });
    let fan = actions("fan.a", "on", fan);
    assert!(!find(&fan, "preset:auto").active);
    assert!(find(&fan, "preset:sleep").active);
}

#[test]
fn unlocking_asks_first_and_locking_does_not() {
    let locked = actions("lock.cellar", "locked", json!({}));
    assert_eq!(enabled(&locked), ["unlock"]);
    assert!(find(&locked, "unlock").needs_confirmation);
    assert!(!find(&locked, "lock").needs_confirmation);
    assert_eq!(
        enabled(&actions("lock.cellar", "jammed", json!({}))).len(),
        2
    );
}

#[test]
fn a_vacuum_is_offered_what_makes_sense_where_it_is() {
    let all = vacuum::START | vacuum::PAUSE | vacuum::RETURN_HOME | vacuum::LOCATE;
    let at = |state| actions("vacuum.a", state, json!({ "supported_features": all }));
    assert_eq!(enabled(&at("docked")), ["start", "locate"]);
    assert_eq!(enabled(&at("cleaning")), ["pause", "dock", "locate"]);
    assert_eq!(enabled(&at("returning")), ["start", "pause", "locate"]);
}

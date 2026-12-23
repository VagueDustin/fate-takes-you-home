// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};

use super::Refusal;
use crate::house::House;

fn call(
    house: &mut House,
    service: &str,
    entity_ids: &[&str],
    data: &Value,
) -> Result<Vec<Value>, Refusal> {
    let (domain, service) = service.split_once('.').expect("domain.service");
    let data = data.as_object().cloned().unwrap_or_default();
    house.call(domain, service, entity_ids, &data)
}

/// Calls a service on one entity and returns that entity afterwards.
fn after(house: &mut House, service: &str, entity_id: &str, data: Value) -> Value {
    call(house, service, &[entity_id], &data).expect("a service the house accepts");
    house.state(entity_id).expect("the entity")
}

#[test]
fn a_light_takes_a_percentage_and_remembers_it_while_off() {
    let house = &mut House::invented();
    let lamp = "light.chandelier";

    let on = after(
        house,
        "light.turn_on",
        lamp,
        json!({ "brightness_pct": 40 }),
    );
    assert_eq!(on["state"], "on");
    assert_eq!(on["attributes"]["brightness"], 102);

    let off = after(house, "light.turn_off", lamp, json!({}));
    assert_eq!(off["state"], "off");
    assert_eq!(off["attributes"]["brightness"], Value::Null);

    let again = after(house, "light.toggle", lamp, json!({}));
    assert_eq!(again["attributes"]["brightness"], 102);

    let dark = after(house, "light.turn_on", lamp, json!({ "brightness_pct": 0 }));
    assert_eq!(dark["state"], "off");
}

#[test]
fn a_light_only_takes_what_its_colour_modes_allow() {
    let house = &mut House::invented();
    let everything = json!({ "brightness_pct": 50, "rgb_color": [1, 2, 3] });

    let bulb = after(
        house,
        "light.turn_on",
        "light.cellar_bulb",
        everything.clone(),
    );
    assert_eq!(bulb["state"], "on");
    assert_eq!(bulb["attributes"].get("brightness"), None);
    assert_eq!(bulb["attributes"].get("rgb_color"), None);

    let shelves = after(house, "light.turn_on", "light.shelves", everything);
    assert_eq!(shelves["attributes"]["rgb_color"], json!([1, 2, 3]));

    let lamp = "light.reading_lamp";
    let warm = after(
        house,
        "light.turn_on",
        lamp,
        json!({ "color_temp_kelvin": 900 }),
    );
    assert_eq!(warm["attributes"]["color_mode"], "color_temp");
    assert_eq!(warm["attributes"]["color_temp_kelvin"], 2000);
}

#[test]
fn every_light_goes_off_at_once() {
    let house = &mut House::invented();
    let changes = call(house, "light.turn_off", &["all"], &json!({})).expect("accepted");
    // Only what changed is reported, and nothing but lights was touched.
    assert_eq!(changes.len(), 4);
    let states = house.states();
    let is_light = |entity: &&Value| {
        entity["entity_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("light."))
    };
    assert!(
        states
            .iter()
            .filter(is_light)
            .all(|light| light["state"] == "off")
    );
    assert_eq!(
        house.state("fan.library_ceiling").expect("the fan")["state"],
        "on"
    );
}

#[test]
fn a_homeassistant_service_reaches_every_kind_of_target() {
    let house = &mut House::invented();
    let targets = [
        "light.chandelier",
        "switch.kettle",
        "cover.tall_curtains",
        "sensor.moon_phase",
    ];
    let changes = call(house, "homeassistant.toggle", &targets, &json!({})).expect("accepted");
    assert_eq!(changes.len(), 3);
    assert_eq!(
        house.state("switch.kettle").expect("the kettle")["state"],
        "on"
    );
    assert_eq!(
        house.state("cover.tall_curtains").expect("curtains")["state"],
        "closed"
    );
}

#[test]
fn a_cover_with_a_position_keeps_it_in_step() {
    let house = &mut House::invented();
    let curtains = "cover.tall_curtains";
    let part = after(
        house,
        "cover.set_cover_position",
        curtains,
        json!({ "position": 30 }),
    );
    assert_eq!(
        (&part["state"], &part["attributes"]["current_position"]),
        (&json!("open"), &json!(30))
    );
    let shut = after(house, "cover.close_cover", curtains, json!({}));
    assert_eq!(
        (&shut["state"], &shut["attributes"]["current_position"]),
        (&json!("closed"), &json!(0))
    );
    let gate = after(house, "cover.open_cover", "cover.courtyard_gate", json!({}));
    assert_eq!(gate["state"], "open");
    assert_eq!(gate["attributes"].get("current_position"), None);
}

#[test]
fn heating_follows_its_target_and_its_mode() {
    let house = &mut House::invented();
    let hall = "climate.great_hall";
    let cool = after(
        house,
        "climate.set_temperature",
        hall,
        json!({ "temperature": 17.5 }),
    );
    assert_eq!(cool["attributes"]["temperature"], 17.5);
    assert_eq!(cool["attributes"]["hvac_action"], "idle");
    let off = after(
        house,
        "climate.set_hvac_mode",
        hall,
        json!({ "hvac_mode": "off" }),
    );
    assert_eq!(
        (&off["state"], &off["attributes"]["hvac_action"]),
        (&json!("off"), &json!("off"))
    );

    let refused = call(
        house,
        "climate.set_temperature",
        &[hall],
        &json!({ "temperature": 90 }),
    );
    assert!(refused.is_err_and(|refusal| refusal.message.contains("7 to 30")));
    let refused = call(
        house,
        "climate.set_hvac_mode",
        &[hall],
        &json!({ "hvac_mode": "cool" }),
    );
    assert!(refused.is_err());
}

#[test]
fn a_player_changes_records_and_volume() {
    let house = &mut House::invented();
    let player = "media_player.gramophone";
    let paused = after(house, "media_player.media_play_pause", player, json!({}));
    assert_eq!(paused["state"], "paused");
    let next = after(house, "media_player.media_next_track", player, json!({}));
    assert_eq!(next["attributes"]["media_title"], "Candles at Midnight");
    let back = after(
        house,
        "media_player.media_previous_track",
        player,
        json!({}),
    );
    assert_eq!(back["attributes"]["media_title"], "The Long Winter Reel");
    let loud = after(
        house,
        "media_player.volume_set",
        player,
        json!({ "volume_level": 0.8 }),
    );
    assert_eq!(loud["attributes"]["volume_level"], 0.8);

    let radio = "media_player.kitchen_radio";
    let off = house.state(radio).expect("the radio");
    assert_eq!(off["attributes"].get("media_title"), None);
    let on = after(house, "media_player.media_play", radio, json!({}));
    assert_eq!(on["attributes"]["media_title"], "Rain on the Dome");
}

#[test]
fn fans_locks_and_vacuums_do_as_they_are_told() {
    let house = &mut House::invented();
    let fan = "fan.library_ceiling";
    let slow = after(
        house,
        "fan.set_percentage",
        fan,
        json!({ "percentage": 33 }),
    );
    assert_eq!(slow["attributes"]["percentage"], 33);
    let still = after(house, "fan.set_percentage", fan, json!({ "percentage": 0 }));
    assert_eq!(still["state"], "off");
    let breeze = after(
        house,
        "fan.set_preset_mode",
        fan,
        json!({ "preset_mode": "Breeze" }),
    );
    assert_eq!(
        (&breeze["state"], &breeze["attributes"]["preset_mode"]),
        (&json!("on"), &json!("Breeze"))
    );

    let gate = after(house, "lock.unlock", "lock.front_gate", json!({}));
    assert_eq!(gate["state"], "unlocked");
    let broom = after(house, "vacuum.start", "vacuum.broom", json!({}));
    assert_eq!(broom["state"], "cleaning");
}

#[test]
fn numbers_and_choices_stay_within_their_limits() {
    let house = &mut House::invented();
    let speed = "number.star_projector_speed";
    let set = after(house, "number.set_value", speed, json!({ "value": 40 }));
    assert_eq!(set["state"], "40");
    let refused = call(
        house,
        "number.set_value",
        &[speed],
        &json!({ "value": 140 }),
    );
    assert!(refused.is_err_and(|refusal| refusal.message.contains("outside valid range 0 - 100")));
    let minutes = "input_number.fountain_minutes";
    assert_eq!(
        after(house, "input_number.increment", minutes, json!({}))["state"],
        "25.0"
    );

    let mode = "input_select.house_mode";
    let feast = after(
        house,
        "input_select.select_option",
        mode,
        json!({ "option": "Feast" }),
    );
    assert_eq!(feast["state"], "Feast");
    assert_eq!(
        after(house, "input_select.select_last", mode, json!({}))["state"],
        "Night"
    );
    assert_eq!(
        after(house, "input_select.select_next", mode, json!({}))["state"],
        "Home"
    );
    let refused = call(
        house,
        "input_select.select_option",
        &[mode],
        &json!({ "option": "Siege" }),
    );
    assert!(refused.is_err());
}

#[test]
fn a_scene_changes_several_lights_and_says_when() {
    let house = &mut House::invented();
    let changes = call(house, "scene.turn_on", &["scene.feast"], &json!({})).expect("accepted");
    let changed: Vec<_> = changes
        .iter()
        .map(|entity| entity["entity_id"].as_str())
        .collect();
    assert_eq!(changed[0], Some("scene.feast"));
    for light in ["light.long_table", "light.chandelier", "light.lanterns"] {
        assert!(changed.contains(&Some(light)));
        assert_eq!(house.state(light).expect("a light")["state"], "on");
    }
}

#[test]
fn a_script_is_also_a_service_and_an_automation_can_be_run_by_hand() {
    let house = &mut House::invented();
    call(house, "lock.unlock", &["lock.front_gate"], &json!({})).expect("accepted");
    call(house, "script.close_up", &[], &json!({})).expect("accepted");
    assert_eq!(
        house.state("lock.front_gate").expect("the gate")["state"],
        "locked"
    );
    assert_eq!(
        house.state("media_player.gramophone").expect("music")["state"],
        "off"
    );

    let trigger = json!({ "skip_condition": true });
    let dusk = after(
        house,
        "automation.trigger",
        "automation.dusk_lanterns",
        trigger,
    );
    assert_eq!(dusk["state"], "on");
    assert_eq!(
        house.state("light.lanterns").expect("lanterns")["state"],
        "on"
    );
}

#[test]
fn an_unavailable_entity_does_nothing_and_an_unknown_service_is_refused() {
    let house = &mut House::invented();
    let changes = call(house, "fan.turn_on", &["fan.cellar"], &json!({})).expect("accepted");
    assert!(changes.is_empty());
    let refused = call(house, "light.juggle", &["light.long_table"], &json!({}));
    assert_eq!(
        refused,
        Err(Refusal {
            code: "service_not_found",
            message: "Service light.juggle not found.".to_owned(),
        })
    );
}

#[test]
fn a_refused_call_changes_nothing_it_does_not_report() {
    let house = &mut House::invented();
    let before = house.states();
    // Fourteen degrees suits the hall and is too cold for the library.
    let both = ["climate.great_hall", "climate.library"];
    let refused = call(
        house,
        "climate.set_temperature",
        &both,
        &json!({ "temperature": 14 }),
    );
    assert!(refused.is_err());
    assert_eq!(house.states(), before);

    // One half of the request is fine and the other is not.
    let mixed = json!({ "temperature": 18, "hvac_mode": "cool" });
    assert!(call(house, "climate.set_temperature", &both[..1], &mixed).is_err());
    assert_eq!(house.states(), before);
}

#[test]
fn brightness_rounds_as_home_assistant_rounds_it() {
    let house = &mut House::invented();
    for (percent, expected) in [(10, 26), (30, 76), (50, 128), (70, 178), (100, 255)] {
        let lamp = after(
            house,
            "light.turn_on",
            "light.chandelier",
            json!({ "brightness_pct": percent }),
        );
        assert_eq!(lamp["attributes"]["brightness"], expected, "{percent}%");
    }
}

#[test]
fn a_number_keeps_every_place_it_was_given() {
    let house = &mut House::empty().with_state(&json!({
        "entity_id": "number.dial", "state": "0.2", "attributes": { "step": 0.1, "max": 10 },
    }));
    let dial = "number.dial";
    let up = after(house, "number.increment", dial, json!({}));
    assert_eq!(up["state"], "0.3");
    let set = after(house, "number.set_value", dial, json!({ "value": 2.25 }));
    assert_eq!(set["state"], "2.25");
    let up = after(house, "number.increment", dial, json!({}));
    assert_eq!(up["state"], "2.35");
    let set = after(house, "number.set_value", dial, json!({ "value": 3 }));
    assert_eq!(set["state"], "3.0");
}

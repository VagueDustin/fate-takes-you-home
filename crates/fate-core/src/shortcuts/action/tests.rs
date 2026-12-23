// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use fate_ha::domains::{cover, media_player as media, vacuum};
use serde_json::{Value, json};

use super::*;
use DeviceAction as Action;

fn entity(id: &str, state: &str, attributes: Value) -> EntityState {
    serde_json::from_value(json!({ "entity_id": id, "state": state, "attributes": attributes }))
        .unwrap()
}

fn plain(id: &str, state: &str) -> EntityState {
    entity(id, state, json!({}))
}

fn featured(id: &str, state: &str, features: i64) -> EntityState {
    entity(id, state, json!({ "supported_features": features }))
}

fn lamp(id: &str, state: &str) -> EntityState {
    entity(
        id,
        state,
        json!({ "supported_color_modes": ["brightness"] }),
    )
}

fn player(id: &str, state: &str, muted: Option<bool>) -> EntityState {
    entity(
        id,
        state,
        json!({ "supported_features": media::VOLUME_MUTE, "is_volume_muted": muted }),
    )
}

/// Each planned call as `domain.service`, with what it acts on.
fn sent(action: Action, targets: &[EntityState]) -> Vec<(String, Vec<String>)> {
    plan(action, targets, None)
        .into_iter()
        .map(|call| (format!("{}.{}", call.domain, call.service), call.entity_ids))
        .collect()
}

fn services(action: Action, targets: &[EntityState]) -> Vec<String> {
    sent(action, targets)
        .into_iter()
        .map(|call| call.0)
        .collect()
}

fn data(action: Action, target: EntityState, value: Option<f64>, name: &str) -> Value {
    plan(action, [&target], value)[0].data[name].clone()
}

#[test]
fn a_group_that_is_partly_on_toggles_all_off() {
    let calls = sent(
        Action::Toggle,
        &[lamp("light.a", "on"), lamp("light.b", "off")],
    );
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "homeassistant.turn_off");
    assert_eq!(calls[0].1, ["light.a", "light.b"]);
}

#[test]
fn a_group_that_is_all_off_toggles_all_on() {
    let calls = sent(
        Action::Toggle,
        &[lamp("light.a", "off"), plain("switch.kettle", "off")],
    );
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "homeassistant.turn_on");
    assert_eq!(calls[0].1.len(), 2);
}

#[test]
fn mixed_domains_send_one_call_per_service() {
    let calls = sent(
        Action::TurnOn,
        &[
            lamp("light.a", "off"),
            featured("cover.library", "closed", cover::OPEN | cover::CLOSE),
            plain("switch.kettle", "off"),
        ],
    );
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].1, ["light.a", "switch.kettle"]);
    assert_eq!(calls[1].0, "cover.open_cover");
}

#[test]
fn a_shortcut_never_unlocks_a_door() {
    assert!(services(Action::TurnOn, &[plain("lock.cellar", "locked")]).is_empty());
    assert!(services(Action::Toggle, &[plain("lock.cellar", "locked")]).is_empty());
    let on = services(
        Action::Toggle,
        &[lamp("light.a", "off"), plain("lock.cellar", "locked")],
    );
    assert_eq!(on, ["homeassistant.turn_on"]);
}

#[test]
fn a_shortcut_can_lock_a_door_on_the_way_out() {
    let calls = services(
        Action::Toggle,
        &[lamp("light.a", "on"), plain("lock.cellar", "unlocked")],
    );
    assert!(calls.contains(&"lock.lock".to_owned()));
}

#[test]
fn a_scene_plays_no_part_in_deciding_which_way_a_group_toggles() {
    let scene = plain("scene.feast", "2026-01-01T00:00:00+00:00");
    let on = services(Action::Toggle, &[scene.clone(), lamp("light.a", "off")]);
    assert_eq!(on, ["scene.turn_on", "homeassistant.turn_on"]);
    let off = services(Action::Toggle, &[scene, lamp("light.a", "on")]);
    assert_eq!(off, ["homeassistant.turn_off"]);
}

#[test]
fn unavailable_targets_are_left_out() {
    let calls = sent(
        Action::TurnOff,
        &[lamp("light.a", "on"), lamp("light.b", "unavailable")],
    );
    assert_eq!(calls[0].1, ["light.a"]);
}

#[test]
fn a_shortcut_fires_a_scene_that_has_never_run() {
    let calls = services(
        Action::TurnOn,
        &[
            plain("scene.feast", "unknown"),
            plain("button.bell", "unknown"),
        ],
    );
    assert_eq!(calls, ["scene.turn_on", "button.press"]);
}

#[test]
fn nothing_is_sent_when_no_target_can_take_the_action() {
    assert!(services(Action::Pause, &[lamp("light.a", "on")]).is_empty());
    assert!(services(Action::Toggle, &[]).is_empty());
}

#[test]
fn a_target_listed_twice_is_sent_once() {
    let calls = sent(
        Action::TurnOn,
        &[lamp("light.a", "off"), lamp("LIGHT.a", "off")],
    );
    assert_eq!(calls[0].1, ["light.a"]);
}

#[test]
fn brightness_steps_are_sent_as_steps() {
    let step = "brightness_step_pct";
    let up = data(
        Action::BrightnessUp,
        lamp("light.a", "on"),
        Some(15.0),
        step,
    );
    let down = data(Action::BrightnessDown, lamp("light.a", "on"), None, step);
    assert_eq!((up, down), (json!(15), json!(-10)));
}

#[test]
fn brightness_skips_things_that_cannot_dim() {
    let calls = sent(
        Action::BrightnessUp,
        &[
            lamp("light.a", "on"),
            plain("light.says_nothing", "on"),
            entity(
                "light.b",
                "on",
                json!({ "supported_color_modes": ["onoff"] }),
            ),
            plain("switch.kettle", "on"),
        ],
    );
    assert_eq!(calls[0].1, ["light.a", "light.says_nothing"]);
}

#[test]
fn setting_brightness_to_zero_turns_the_lights_off() {
    let light = lamp("light.a", "on");
    assert_eq!(
        plan(Action::SetBrightness, [&light], Some(0.0))[0].service,
        "turn_off"
    );
    assert_eq!(
        data(Action::SetBrightness, light, None, "brightness_pct"),
        json!(50)
    );
}

#[test]
fn percentages_are_held_to_what_the_action_can_use() {
    for (action, given, expected) in [
        (Action::BrightnessUp, 0.0, 1.0),
        (Action::BrightnessUp, 250.0, 100.0),
        (Action::SetBrightness, 0.0, 0.0),
        (Action::SetBrightness, -5.0, 0.0),
        (Action::SetBrightness, 42.5, 43.0),
    ] {
        assert_eq!(action.clamp_value(given), expected);
    }
}

#[test]
fn media_actions_skip_players_without_the_feature() {
    let calls = sent(
        Action::Pause,
        &[
            featured("media_player.great_hall", "playing", media::PAUSE),
            featured("media_player.radio", "playing", media::VOLUME_SET),
        ],
    );
    assert_eq!(calls[0].0, "media_player.media_pause");
    assert_eq!(calls[0].1, ["media_player.great_hall"]);
}

#[test]
fn a_paused_player_is_still_on_as_far_as_a_toggle_is_concerned() {
    let powered = media::TURN_ON | media::TURN_OFF;
    let paused = featured("media_player.great_hall", "paused", powered);
    assert_eq!(
        services(Action::Toggle, &[paused]),
        ["homeassistant.turn_off"]
    );
}

#[test]
fn mute_toggles_as_a_group() {
    let muted = |players: &[EntityState]| {
        plan(Action::ToggleMute, players, None)[0].data["is_volume_muted"].clone()
    };
    let quiet = player("media_player.a", "playing", Some(true));
    let audible = player("media_player.b", "playing", Some(false));
    assert_eq!(muted(&[quiet.clone(), audible]), json!(true));
    assert_eq!(muted(std::slice::from_ref(&quiet)), json!(false));

    // One that is off says nothing either way, and does not stop the group unmuting.
    let off = player("media_player.c", "off", None);
    assert_eq!(muted(&[quiet, off.clone()]), json!(false));
    assert_eq!(muted(&[off]), json!(true));
}

#[test]
fn thermostats_and_fans_that_cannot_switch_are_left_out() {
    let fan_only_on = featured("fan.library", "on", 32);
    let calls = sent(
        Action::TurnOff,
        &[
            lamp("light.a", "on"),
            featured("climate.great_hall", "heat", 1),
            featured("climate.library", "heat", 256 | 128),
            fan_only_on.clone(),
        ],
    );
    assert_eq!(calls[0].1, ["light.a", "climate.library"]);
    assert!(services(Action::Toggle, &[fan_only_on]).is_empty());
}

#[test]
fn a_blind_that_only_tilts_does_not_hold_the_others_open() {
    let calls = sent(
        Action::TurnOff,
        &[
            featured("cover.library", "open", cover::OPEN | cover::CLOSE),
            featured("cover.tilts", "open", 16 | 32),
        ],
    );
    assert_eq!(calls[0].1, ["cover.library"]);
}

#[test]
fn things_that_cannot_go_the_way_asked_are_left_out() {
    for (id, features, action) in [
        ("siren.cellar", 1, Action::TurnOff),
        ("valve.garden", 1, Action::TurnOff),
        ("vacuum.downstairs", vacuum::RETURN_HOME, Action::TurnOn),
        ("cover.skylight", cover::CLOSE, Action::Toggle),
    ] {
        assert!(
            services(action, &[featured(id, "off", features)]).is_empty(),
            "{id}"
        );
    }
}

#[test]
fn the_editor_strikes_through_a_light_that_cannot_dim() {
    let switch_only = entity(
        "light.b",
        "off",
        json!({ "supported_color_modes": ["onoff"] }),
    );
    assert!(Action::BrightnessUp.skips("light.b", Some(&switch_only)));
    assert!(!Action::BrightnessUp.skips("light.a", Some(&lamp("light.a", "off"))));
}

#[test]
fn until_home_assistant_has_said_the_editor_goes_by_the_kind_of_device() {
    assert!(!Action::BrightnessUp.skips("light.b", None));
    assert!(Action::BrightnessUp.skips("switch.kettle", None));
}

#[test]
fn only_steps_repeat_while_held() {
    let steps: Vec<_> = Action::ALL
        .iter()
        .filter(|action| action.is_step())
        .collect();
    assert_eq!(
        steps,
        [
            &Action::BrightnessUp,
            &Action::BrightnessDown,
            &Action::VolumeUp,
            &Action::VolumeDown
        ]
    );
}

#[test]
fn sensors_are_not_worth_offering() {
    assert!(is_targetable("lock"));
    assert!(is_targetable("button"));
    assert!(!is_targetable("sensor"));
    assert!(!is_targetable("select"));
}

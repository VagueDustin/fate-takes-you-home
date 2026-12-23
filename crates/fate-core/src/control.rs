// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a person wants ("turn this on", "set it to 40%") as the service call for that entity.
//!
//! Most domains answer `homeassistant.turn_on`, but the interesting ones do not: activating a
//! scene, running a script and firing an automation are three services with three meanings.

use fate_ha::{EntityState, ServiceCall, domains};
use serde_json::Value;

use crate::numbers::{json_number, percent};

/// A service by name, before it has anything to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Service {
    pub(crate) domain: &'static str,
    pub(crate) name: &'static str,
}

impl Service {
    const fn new(domain: &'static str, name: &'static str) -> Self {
        Self { domain, name }
    }

    pub(crate) fn call(self) -> ServiceCall {
        ServiceCall::new(self.domain, self.name)
    }
}

/// Any-domain services, which Home Assistant routes to the entity's own.
const GENERIC: &str = "homeassistant";

/// The part of an id before the dot, or all of it when there is none.
pub(crate) fn domain_of(entity_id: &str) -> &str {
    entity_id
        .split_once('.')
        .map_or(entity_id, |(domain, _)| domain)
}

/// The service that means "on" in a domain.
pub(crate) fn turn_on_service(domain: &str) -> Service {
    match domain {
        domains::SCENE => Service::new(domains::SCENE, "turn_on"),
        domains::SCRIPT => Service::new(domains::SCRIPT, "turn_on"),
        domains::BUTTON => Service::new(domains::BUTTON, "press"),
        domains::INPUT_BUTTON => Service::new(domains::INPUT_BUTTON, "press"),
        domains::COVER => Service::new(domains::COVER, "open_cover"),
        domains::VALVE => Service::new(domains::VALVE, "open_valve"),
        domains::LOCK => Service::new(domains::LOCK, "unlock"),
        domains::VACUUM => Service::new(domains::VACUUM, "start"),
        _ => Service::new(GENERIC, "turn_on"),
    }
}

/// The service that means "off" in a domain. Things that are only ever fired have none.
pub(crate) fn turn_off_service(domain: &str) -> Option<Service> {
    if domains::is_momentary(domain) {
        return None;
    }
    Some(match domain {
        domains::SCRIPT => Service::new(domains::SCRIPT, "turn_off"),
        domains::COVER => Service::new(domains::COVER, "close_cover"),
        domains::VALVE => Service::new(domains::VALVE, "close_valve"),
        domains::LOCK => Service::new(domains::LOCK, "lock"),
        domains::VACUUM => Service::new(domains::VACUUM, "return_to_base"),
        _ => Service::new(GENERIC, "turn_off"),
    })
}

/// Turns an entity on, whatever "on" means for it.
#[must_use]
pub fn turn_on(entity_id: &str) -> ServiceCall {
    turn_on_service(domain_of(entity_id)).call().on(entity_id)
}

/// Turns an entity off. `None` for scenes and buttons, which have no off.
#[must_use]
pub fn turn_off(entity_id: &str) -> Option<ServiceCall> {
    turn_off_service(domain_of(entity_id)).map(|service| service.call().on(entity_id))
}

/// Whether a tap would turn an entity off rather than on.
///
/// Not quite what is drawn as on. A player that is paused or buffering is silent and still switched
/// on, and Home Assistant's own toggle turns it off. An idle one it turns on.
pub(crate) fn is_switched_on(entity: &EntityState) -> bool {
    let is_silent = matches!(entity.state.as_str(), "paused" | "buffering");
    entity.is_on() || entity.domain() == domains::MEDIA_PLAYER && is_silent
}

/// Flips an entity.
#[must_use]
pub fn toggle(entity: &EntityState) -> ServiceCall {
    toggle_from(entity, entity.is_on())
}

/// Flips an entity that is known to be on or off.
///
/// Home Assistant is left to work out which way to go, except in the domains where the two
/// directions are different services.
pub(crate) fn toggle_from(entity: &EntityState, is_on: bool) -> ServiceCall {
    let domain = entity.domain();
    let two_services = matches!(
        domain,
        domains::COVER | domains::VALVE | domains::LOCK | domains::VACUUM
    );
    let service = match turn_off_service(domain) {
        None => turn_on_service(domain),
        Some(off) if two_services && is_on => off,
        Some(_) if two_services => turn_on_service(domain),
        Some(_) => Service::new(GENERIC, "toggle"),
    };
    service.call().on(&entity.entity_id)
}

/// Whether a tap means anything in a domain.
///
/// Numbers and selects are set to something, not switched: Home Assistant has no toggle for them.
pub(crate) fn has_primary_action(domain: &str) -> bool {
    !domains::is_read_only(domain)
        && !matches!(
            domain,
            domains::NUMBER | domains::INPUT_NUMBER | domains::SELECT | domains::INPUT_SELECT
        )
}

/// What a tap on the entity does. `None` for one that only reports, or cannot be used now.
#[must_use]
pub fn primary_action(entity: &EntityState) -> Option<ServiceCall> {
    primary_action_from(entity, entity.is_on())
}

pub(crate) fn primary_action_from(entity: &EntityState, is_on: bool) -> Option<ServiceCall> {
    let domain = entity.domain();
    if entity.is_unavailable() || !has_primary_action(domain) {
        return None;
    }
    Some(match domain {
        domains::AUTOMATION => trigger_automation(&entity.entity_id, true),
        domains::SCRIPT => turn_on(&entity.entity_id),
        _ => toggle_from(entity, is_on),
    })
}

/// The same, but saying outright which way it goes. A toggle left to Home Assistant goes the other
/// way when the device has changed on the way there, and somebody may have agreed to this one.
pub(crate) fn primary_action_outright(entity: &EntityState, is_on: bool) -> Option<ServiceCall> {
    let call = primary_action_from(entity, is_on)?;
    if call.service != "toggle" {
        return Some(call);
    }
    if is_on {
        turn_off(&entity.entity_id)
    } else {
        Some(turn_on(&entity.entity_id))
    }
}

/// Whether a tap would unlock a door, which is worth asking about first.
#[must_use]
pub fn unlocks(entity: &EntityState) -> bool {
    entity.domain() == domains::LOCK && !entity.is_on()
}

/// Turns off every light in the house, including any this app has not heard of.
#[must_use]
pub fn all_lights_off() -> ServiceCall {
    ServiceCall::new(domains::LIGHT, "turn_off").on("all")
}

fn call(domain: &str, service: &str, entity_id: &str) -> ServiceCall {
    ServiceCall::new(domain, service).on(entity_id)
}

/// Sets a light's brightness. 0 turns it off, as Home Assistant expects.
#[must_use]
pub fn set_brightness_percent(entity_id: &str, value: f64) -> ServiceCall {
    match percent(value) {
        0 => call(domains::LIGHT, "turn_off", entity_id),
        level => call(domains::LIGHT, "turn_on", entity_id).with("brightness_pct", level),
    }
}

/// Sets a light's white point, in kelvin.
#[must_use]
pub fn set_colour_temp(entity_id: &str, kelvin: u32) -> ServiceCall {
    call(domains::LIGHT, "turn_on", entity_id).with("color_temp_kelvin", kelvin)
}

/// Sets a light's colour.
#[must_use]
pub fn set_rgb(entity_id: &str, rgb: [u8; 3]) -> ServiceCall {
    call(domains::LIGHT, "turn_on", entity_id).with("rgb_color", rgb.to_vec())
}

/// Starts one of a light's named effects.
#[must_use]
pub fn set_light_effect(entity_id: &str, effect: &str) -> ServiceCall {
    call(domains::LIGHT, "turn_on", entity_id).with("effect", effect)
}

/// Runs an automation's actions now.
///
/// Skipping its conditions is Home Assistant's own default, and almost always what somebody
/// pressing a button by hand means.
#[must_use]
pub fn trigger_automation(entity_id: &str, skip_condition: bool) -> ServiceCall {
    call(domains::AUTOMATION, "trigger", entity_id).with("skip_condition", skip_condition)
}

/// Enables or disables an automation without running it.
#[must_use]
pub fn set_automation_enabled(entity_id: &str, enabled: bool) -> ServiceCall {
    let service = if enabled { "turn_on" } else { "turn_off" };
    call(domains::AUTOMATION, service, entity_id)
}

/// Activates a scene, fading over some seconds if given.
#[must_use]
pub fn activate_scene(entity_id: &str, transition_seconds: Option<f64>) -> ServiceCall {
    let scene = call(domains::SCENE, "turn_on", entity_id);
    match transition_seconds {
        Some(seconds) => scene.with("transition", json_number(seconds)),
        None => scene,
    }
}

/// Moves a cover to a percentage open.
#[must_use]
pub fn set_cover_position(entity_id: &str, value: f64) -> ServiceCall {
    call(domains::COVER, "set_cover_position", entity_id).with("position", percent(value))
}

/// Tilts a cover's slats to a percentage.
#[must_use]
pub fn set_cover_tilt(entity_id: &str, value: f64) -> ServiceCall {
    call(domains::COVER, "set_cover_tilt_position", entity_id).with("tilt_position", percent(value))
}

/// Stops a cover or valve where it is. `None` for anything else.
#[must_use]
pub fn stop(entity_id: &str) -> Option<ServiceCall> {
    match domain_of(entity_id) {
        domains::COVER => Some(call(domains::COVER, "stop_cover", entity_id)),
        domains::VALVE => Some(call(domains::VALVE, "stop_valve", entity_id)),
        _ => None,
    }
}

/// Moves a valve to a percentage open.
#[must_use]
pub fn set_valve_position(entity_id: &str, value: f64) -> ServiceCall {
    call(domains::VALVE, "set_valve_position", entity_id).with("position", percent(value))
}

/// Sets a thermostat's target.
#[must_use]
pub fn set_temperature(entity_id: &str, temperature: f64) -> ServiceCall {
    call(domains::CLIMATE, "set_temperature", entity_id)
        .with("temperature", json_number(temperature))
}

/// Sets the band a thermostat keeps to, whichever way round the ends are given.
#[must_use]
pub fn set_temperature_range(entity_id: &str, one: f64, other: f64) -> ServiceCall {
    call(domains::CLIMATE, "set_temperature", entity_id)
        .with("target_temp_low", json_number(one.min(other)))
        .with("target_temp_high", json_number(one.max(other)))
}

/// Sets what a thermostat is doing: `heat`, `cool`, `off`.
#[must_use]
pub fn set_hvac_mode(entity_id: &str, mode: &str) -> ServiceCall {
    call(domains::CLIMATE, "set_hvac_mode", entity_id).with("hvac_mode", mode)
}

/// Sets a thermostat's fan.
#[must_use]
pub fn set_climate_fan_mode(entity_id: &str, mode: &str) -> ServiceCall {
    call(domains::CLIMATE, "set_fan_mode", entity_id).with("fan_mode", mode)
}

/// Sets a thermostat's preset.
#[must_use]
pub fn set_climate_preset(entity_id: &str, preset: &str) -> ServiceCall {
    call(domains::CLIMATE, "set_preset_mode", entity_id).with("preset_mode", preset)
}

/// Sets a fan's speed.
#[must_use]
pub fn set_fan_percent(entity_id: &str, value: f64) -> ServiceCall {
    call(domains::FAN, "set_percentage", entity_id).with("percentage", percent(value))
}

/// Makes a fan sweep, or stop sweeping.
#[must_use]
pub fn set_fan_oscillating(entity_id: &str, oscillating: bool) -> ServiceCall {
    call(domains::FAN, "oscillate", entity_id).with("oscillating", oscillating)
}

/// Sets a fan's preset.
#[must_use]
pub fn set_fan_preset(entity_id: &str, preset: &str) -> ServiceCall {
    call(domains::FAN, "set_preset_mode", entity_id).with("preset_mode", preset)
}

/// Locks a door.
#[must_use]
pub fn lock(entity_id: &str) -> ServiceCall {
    call(domains::LOCK, "lock", entity_id)
}

/// Unlocks a door. Ask first.
#[must_use]
pub fn unlock(entity_id: &str) -> ServiceCall {
    call(domains::LOCK, "unlock", entity_id)
}

/// Plays, or pauses, a media player.
#[must_use]
pub fn play_pause(entity_id: &str) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "media_play_pause", entity_id)
}

/// Skips to the next track.
#[must_use]
pub fn next_track(entity_id: &str) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "media_next_track", entity_id)
}

/// Goes back to the previous track.
#[must_use]
pub fn previous_track(entity_id: &str) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "media_previous_track", entity_id)
}

/// Sets the volume, 0-100. The service itself takes 0.0 to 1.0.
#[must_use]
pub fn set_volume(entity_id: &str, value: f64) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "volume_set", entity_id)
        .with("volume_level", json_number(value.clamp(0.0, 100.0) / 100.0))
}

/// Mutes or unmutes a media player.
#[must_use]
pub fn set_muted(entity_id: &str, muted: bool) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "volume_mute", entity_id).with("is_volume_muted", muted)
}

/// Picks a media player's source.
#[must_use]
pub fn select_source(entity_id: &str, source: &str) -> ServiceCall {
    call(domains::MEDIA_PLAYER, "select_source", entity_id).with("source", source)
}

/// Sets a number or text helper, in whichever domain it lives.
#[must_use]
pub fn set_value(entity_id: &str, value: impl Into<Value>) -> ServiceCall {
    call(domain_of(entity_id), "set_value", entity_id).with("value", value)
}

/// Sets a number helper.
#[must_use]
pub fn set_number(entity_id: &str, value: f64) -> ServiceCall {
    set_value(entity_id, json_number(value))
}

/// Picks one of a select's options.
#[must_use]
pub fn select_option(entity_id: &str, option: &str) -> ServiceCall {
    call(domain_of(entity_id), "select_option", entity_id).with("option", option)
}

/// Starts a vacuum, or carries on after a pause.
#[must_use]
pub fn start_vacuum(entity_id: &str) -> ServiceCall {
    call(domains::VACUUM, "start", entity_id)
}

/// Pauses a vacuum.
#[must_use]
pub fn pause_vacuum(entity_id: &str) -> ServiceCall {
    call(domains::VACUUM, "pause", entity_id)
}

/// Sends a vacuum home.
#[must_use]
pub fn dock_vacuum(entity_id: &str) -> ServiceCall {
    call(domains::VACUUM, "return_to_base", entity_id)
}

/// Makes a vacuum say where it is.
#[must_use]
pub fn locate_vacuum(entity_id: &str) -> ServiceCall {
    call(domains::VACUUM, "locate", entity_id)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entity(id: &str, state: &str) -> EntityState {
        EntityState {
            entity_id: id.to_owned(),
            state: state.to_owned(),
            ..EntityState::default()
        }
    }

    fn name(call: &ServiceCall) -> String {
        format!("{}.{}", call.domain, call.service)
    }

    #[test]
    fn on_and_off_mean_what_they_mean_in_each_domain() {
        for (id, on, off) in [
            (
                "light.a",
                "homeassistant.turn_on",
                Some("homeassistant.turn_off"),
            ),
            ("scene.a", "scene.turn_on", None),
            ("script.a", "script.turn_on", Some("script.turn_off")),
            ("button.a", "button.press", None),
            ("input_button.a", "input_button.press", None),
            ("cover.a", "cover.open_cover", Some("cover.close_cover")),
            ("valve.a", "valve.open_valve", Some("valve.close_valve")),
            ("lock.a", "lock.unlock", Some("lock.lock")),
            ("vacuum.a", "vacuum.start", Some("vacuum.return_to_base")),
        ] {
            assert_eq!(name(&turn_on(id)), on);
            assert_eq!(turn_off(id).as_ref().map(name).as_deref(), off);
            assert_eq!(turn_on(id).entity_ids, [id]);
        }
    }

    #[test]
    fn a_toggle_picks_its_direction_only_where_the_directions_are_different_services() {
        for (id, state, expected) in [
            ("light.a", "on", "homeassistant.toggle"),
            ("lock.a", "unlocked", "lock.lock"),
            ("lock.a", "locked", "lock.unlock"),
            ("cover.a", "open", "cover.close_cover"),
            ("vacuum.a", "docked", "vacuum.start"),
            ("scene.a", "unknown", "scene.turn_on"),
        ] {
            assert_eq!(name(&toggle(&entity(id, state))), expected);
        }
    }

    #[test]
    fn a_tap_runs_an_automation_or_script_rather_than_switching_it() {
        let run = primary_action(&entity("automation.a", "on")).unwrap();
        assert_eq!(name(&run), "automation.trigger");
        assert_eq!(run.data["skip_condition"], json!(true));
        let script = primary_action(&entity("script.a", "on")).unwrap();
        assert_eq!(name(&script), "script.turn_on");
    }

    #[test]
    fn a_tap_on_something_that_only_reports_or_is_away_does_nothing() {
        assert_eq!(primary_action(&entity("sensor.a", "21")), None);
        assert_eq!(primary_action(&entity("select.a", "dusk")), None);
        assert_eq!(primary_action(&entity("light.a", "unavailable")), None);
        assert!(primary_action(&entity("button.a", "unknown")).is_some());
    }

    #[test]
    fn only_opening_a_door_is_worth_asking_about() {
        assert!(unlocks(&entity("lock.cellar", "locked")));
        assert!(!unlocks(&entity("lock.cellar", "unlocked")));
        assert!(!unlocks(&entity("light.cellar", "off")));
    }

    #[test]
    fn levels_are_whole_percentages_and_no_brightness_is_off() {
        let data = |call: ServiceCall, key: &str| call.data[key].clone();
        assert_eq!(
            data(set_brightness_percent("light.a", 42.5), "brightness_pct"),
            json!(43)
        );
        assert_eq!(
            name(&set_brightness_percent("light.a", 0.4)),
            "light.turn_off"
        );
        assert_eq!(
            data(set_cover_position("cover.a", 140.0), "position"),
            json!(100)
        );
        assert_eq!(
            data(set_fan_percent("fan.a", 33.3), "percentage"),
            json!(33)
        );
        assert_eq!(
            data(set_volume("media_player.a", 45.0), "volume_level"),
            json!(0.45)
        );
        assert_eq!(
            data(set_rgb("light.a", [1, 2, 3]), "rgb_color"),
            json!([1, 2, 3])
        );
    }

    #[test]
    fn a_band_of_temperatures_goes_out_the_right_way_round() {
        let call = set_temperature_range("climate.a", 24.0, 19.5);
        assert_eq!(call.data["target_temp_low"], json!(19.5));
        assert_eq!(call.data["target_temp_high"], json!(24));
    }

    #[test]
    fn helpers_are_set_in_their_own_domain() {
        assert_eq!(
            name(&set_number("input_number.a", 4.0)),
            "input_number.set_value"
        );
        assert_eq!(
            name(&select_option("select.a", "Dusk")),
            "select.select_option"
        );
        assert_eq!(set_number("number.a", 4.0).data["value"], json!(4));
    }

    #[test]
    fn all_lights_off_reaches_lights_the_app_has_not_heard_of() {
        let call = all_lights_off();
        assert_eq!(name(&call), "light.turn_off");
        assert_eq!(call.to_command()["target"]["entity_id"], json!("all"));
    }

    #[test]
    fn stopping_is_only_for_things_that_travel() {
        assert_eq!(name(&stop("cover.a").unwrap()), "cover.stop_cover");
        assert_eq!(name(&stop("valve.a").unwrap()), "valve.stop_valve");
        assert_eq!(stop("fan.a"), None);
    }
}

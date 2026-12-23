// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fans.

use serde_json::Value;

use super::{Data, Outcome, number, resolve_toggle, text, whole};
use crate::entity::Entity;

pub(super) fn perform(fan: &mut Entity, service: &str, data: &Data) -> Outcome {
    let now = fan.number("percentage").unwrap_or(0.0);
    let step = fan.number("percentage_step").unwrap_or(1.0);

    match resolve_toggle(service, fan.state == "on") {
        "turn_on" => match text(data, "preset_mode") {
            Some(mode) => set_preset(fan, mode),
            None => {
                let speed =
                    number(data, "percentage").unwrap_or(if now > 0.0 { now } else { 100.0 });
                set_speed(fan, speed);
            }
        },
        "turn_off" => set_speed(fan, 0.0),
        "set_percentage" => {
            if let Some(speed) = number(data, "percentage") {
                set_speed(fan, speed);
            }
        }
        "increase_speed" => set_speed(fan, now + step),
        "decrease_speed" => set_speed(fan, now - step),
        "set_preset_mode" => {
            if let Some(mode) = text(data, "preset_mode") {
                set_preset(fan, mode);
            }
        }
        "oscillate" => copy(fan, data, "oscillating"),
        "set_direction" => copy(fan, data, "direction"),
        _ => return Outcome::Unknown,
    }
    Outcome::Done
}

fn set_speed(fan: &mut Entity, speed: f64) {
    let speed = speed.round().clamp(0.0, 100.0);
    fan.set("percentage", whole(speed));
    if fan.attributes.contains_key("preset_mode") {
        fan.set("preset_mode", Value::Null);
    }
    fan.state = if speed > 0.0 { "on" } else { "off" }.to_owned();
}

fn set_preset(fan: &mut Entity, mode: &str) {
    if fan.list("preset_modes").contains(&mode) {
        fan.set("preset_mode", mode);
        fan.state = "on".to_owned();
    }
}

fn copy(fan: &mut Entity, data: &Data, name: &str) {
    if let Some(value) = data.get(name) {
        fan.set(name, value.clone());
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Lights.

use serde_json::{Value, json};

use super::{Data, Outcome, number, resolve_toggle, text, whole};
use crate::entity::Entity;

const WHILE_ON: [&str; 5] = [
    "brightness",
    "color_mode",
    "color_temp_kelvin",
    "rgb_color",
    "effect",
];

pub(super) fn perform(light: &mut Entity, service: &str, data: &Data) -> Outcome {
    match resolve_toggle(service, light.state == "on") {
        "turn_on" => turn_on(light, data),
        "turn_off" => turn_off(light),
        _ => return Outcome::Unknown,
    }
    Outcome::Done
}

fn turn_on(light: &mut Entity, data: &Data) {
    light.bring_back();
    light.state = "on".to_owned();

    let modes = light.list("supported_color_modes");
    let has_warmth = modes.contains(&"color_temp");
    let has_colour = modes
        .iter()
        .any(|mode| matches!(*mode, "rgb" | "hs" | "xy"));
    let dimmable = modes.iter().any(|mode| *mode != "onoff");

    if dimmable {
        let now = light.number("brightness").unwrap_or(255.0);
        let wanted = number(data, "brightness")
            .or_else(|| number(data, "brightness_pct").map(|percent| 255.0 * percent / 100.0))
            .or_else(|| number(data, "brightness_step").map(|step| now + step))
            .or_else(|| number(data, "brightness_step_pct").map(|step| now + step * 2.55))
            .unwrap_or(now)
            // As Python rounds, so that half way comes out where Home Assistant puts it.
            .round_ties_even()
            .clamp(0.0, 255.0);
        if wanted == 0.0 {
            // Off, and it comes back at the level it had rather than at nothing.
            turn_off(light);
            return;
        }
        light.set("brightness", whole(wanted));
    }

    if let Some(kelvin) = number(data, "color_temp_kelvin").filter(|_| has_warmth) {
        let coolest = light.number("max_color_temp_kelvin").unwrap_or(6500.0);
        let warmest = light.number("min_color_temp_kelvin").unwrap_or(2000.0);
        light.set("color_mode", "color_temp");
        light.set("color_temp_kelvin", whole(kelvin.min(coolest).max(warmest)));
        light.set("effect", Value::Null);
        show_warmth(light);
    } else if let Some(colour) = data.get("rgb_color").filter(|_| has_colour) {
        light.set("color_mode", "rgb");
        light.set("color_temp_kelvin", Value::Null);
        light.set("rgb_color", colour.clone());
    }

    if let Some(effect) = text(data, "effect")
        && light.list("effect_list").contains(&effect)
    {
        light.set("effect", effect);
    }
}

pub(super) fn turn_off(light: &mut Entity) {
    let shown: Vec<&str> = WHILE_ON
        .into_iter()
        .filter(|name| light.attributes.contains_key(*name))
        .collect();
    light.put_away(&shown);
    // Home Assistant leaves the names behind, with nothing in them.
    for name in shown {
        light.set(name, Value::Null);
    }
    light.state = "off".to_owned();
}

/// Gives a light in white mode the `rgb_color` Home Assistant would work out for it.
pub(super) fn show_warmth(light: &mut Entity) {
    if light.text("color_mode") != Some("color_temp") {
        return;
    }
    let Some(kelvin) = light.number("color_temp_kelvin") else {
        return;
    };
    let share = ((kelvin - 2000.0) / 4500.0).clamp(0.0, 1.0);
    let channel = |warm: f64, cool: f64| whole(warm + (cool - warm) * share);
    light.set(
        "rgb_color",
        json!([255, channel(137.0, 254.0), channel(14.0, 250.0)]),
    );
}

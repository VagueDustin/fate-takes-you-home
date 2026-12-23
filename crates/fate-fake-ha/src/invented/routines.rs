// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Scenes, scripts and automations, and what each of them does.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::Furnishing;
use super::Place::{House as Nowhere, Room};
use crate::house::Step;

impl Furnishing {
    pub(super) fn routines(&mut self) {
        let last_run = self.ago(1300);
        self.add(
            "scene.feast",
            &last_run,
            "Feast",
            Room("great_hall"),
            json!({}),
        );
        self.add(
            "scene.reading_hour",
            "unknown",
            "Reading Hour",
            Room("library"),
            json!({}),
        );
        self.add(
            "scene.stargazing",
            "unknown",
            "Stargazing",
            Room("observatory"),
            json!({}),
        );
        let last_night = self.ago(610);
        self.add(
            "script.close_up",
            "off",
            "Close Up for the Night",
            Nowhere,
            json!({
                "last_triggered": last_night, "mode": "single", "current": 0,
            }),
        );
        self.add(
            "automation.dusk_lanterns",
            "on",
            "Dusk Lanterns",
            Nowhere,
            json!({
                "id": "dusk_lanterns", "last_triggered": last_run, "mode": "single", "current": 0,
            }),
        );
        self.add(
            "automation.frost_watch",
            "off",
            "Frost Watch",
            Nowhere,
            json!({
                "id": "frost_watch", "last_triggered": null, "mode": "single", "current": 0,
            }),
        );
    }
}

/// What each of them does when it is run.
pub(super) fn steps() -> HashMap<String, Vec<Step>> {
    let step = |domain, service, entity_id, data: Value| Step {
        domain,
        service,
        entity_id,
        data: match data {
            Value::Object(data) => data,
            _ => Map::new(),
        },
    };
    let on = |entity_id, data| step("light", "turn_on", entity_id, data);
    let off = |entity_id| step("light", "turn_off", entity_id, json!({}));

    let named = [
        (
            "scene.feast",
            vec![
                on(
                    "light.long_table",
                    json!({ "brightness_pct": 100, "color_temp_kelvin": 2700 }),
                ),
                on("light.chandelier", json!({ "brightness_pct": 80 })),
                on("light.lanterns", json!({ "brightness_pct": 100 })),
            ],
        ),
        (
            "scene.reading_hour",
            vec![
                on(
                    "light.reading_lamp",
                    json!({ "brightness_pct": 70, "color_temp_kelvin": 2700 }),
                ),
                on(
                    "light.shelves",
                    json!({ "brightness_pct": 25, "rgb_color": [255, 147, 64] }),
                ),
                step(
                    "cover",
                    "set_cover_position",
                    "cover.tall_curtains",
                    json!({ "position": 20 }),
                ),
            ],
        ),
        (
            "scene.stargazing",
            vec![
                off("light.reading_lamp"),
                off("light.shelves"),
                on(
                    "light.star_ceiling",
                    json!({ "brightness_pct": 30, "effect": "Slow Drift" }),
                ),
                step("cover", "open_cover", "cover.dome_shutter", json!({})),
            ],
        ),
        (
            "script.close_up",
            vec![
                step("lock", "lock", "lock.front_gate", json!({})),
                step("cover", "close_cover", "cover.courtyard_gate", json!({})),
                step("cover", "close_cover", "cover.tall_curtains", json!({})),
                step(
                    "media_player",
                    "turn_off",
                    "media_player.gramophone",
                    json!({}),
                ),
                off("light.long_table"),
                off("light.chandelier"),
                off("light.counter"),
            ],
        ),
        (
            "automation.dusk_lanterns",
            vec![on("light.lanterns", json!({ "brightness_pct": 60 }))],
        ),
        (
            "automation.frost_watch",
            vec![step("valve", "close_valve", "valve.fountain", json!({}))],
        ),
    ];
    named
        .into_iter()
        .map(|(id, steps)| (id.to_owned(), steps))
        .collect()
}

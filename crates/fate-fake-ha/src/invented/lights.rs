// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The lights.

use serde_json::json;

use super::Furnishing;
use super::Place::{Device, Room};

impl Furnishing {
    pub(super) fn lights(&mut self) {
        self.add(
            "light.long_table",
            "on",
            "Long Table",
            Room("great_hall"),
            json!({
                "brightness": 204, "color_mode": "color_temp", "color_temp_kelvin": 2700,
                "supported_color_modes": ["color_temp"], "supported_features": 32,
                "min_color_temp_kelvin": 2200, "max_color_temp_kelvin": 6500,
            }),
        );
        self.add(
            "light.chandelier",
            "off",
            "Chandelier",
            Room("great_hall"),
            json!({
                "brightness": 255, "color_mode": "brightness",
                "supported_color_modes": ["brightness"], "supported_features": 32,
            }),
        );
        self.add(
            "light.counter",
            "on",
            "Counter",
            Room("kitchen"),
            json!({
                "brightness": 255, "color_mode": "color_temp", "color_temp_kelvin": 4000,
                "supported_color_modes": ["color_temp"], "supported_features": 0,
                "min_color_temp_kelvin": 2700, "max_color_temp_kelvin": 6500,
            }),
        );
        self.add(
            "light.reading_lamp",
            "on",
            "Reading Lamp",
            Room("library"),
            json!({
                "brightness": 143, "color_mode": "color_temp", "color_temp_kelvin": 2400,
                "supported_color_modes": ["color_temp", "rgb"], "supported_features": 32,
                "min_color_temp_kelvin": 2000, "max_color_temp_kelvin": 6500,
            }),
        );
        self.add(
            "light.shelves",
            "on",
            "Shelves",
            Room("library"),
            json!({
                "brightness": 120, "color_mode": "rgb", "rgb_color": [255, 147, 64],
                "supported_color_modes": ["rgb"], "supported_features": 32,
            }),
        );
        self.add(
            "light.star_ceiling",
            "off",
            "Star Ceiling",
            Device("star_projector"),
            json!({
                "brightness": 90, "color_mode": "rgb", "rgb_color": [92, 107, 255],
                "supported_color_modes": ["rgb"], "supported_features": 36,
                "effect": "Slow Drift", "effect_list": ["Slow Drift", "Meteor Shower", "Aurora"],
            }),
        );
        self.add(
            "light.lanterns",
            "off",
            "Lanterns",
            Room("courtyard"),
            json!({
                "brightness": 180, "color_mode": "brightness",
                "supported_color_modes": ["brightness"], "supported_features": 0,
            }),
        );
        self.add(
            "light.cellar_bulb",
            "off",
            "Cellar Bulb",
            Room("cellar"),
            json!({
                "color_mode": "onoff", "supported_color_modes": ["onoff"], "supported_features": 0,
            }),
        );
    }
}

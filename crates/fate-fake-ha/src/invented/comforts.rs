// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Heating, music, air and the rest of what makes it liveable.

use serde_json::json;

use super::Furnishing;
use super::Place::{Device, Room};

impl Furnishing {
    pub(super) fn comforts(&mut self) {
        self.add(
            "climate.great_hall",
            "heat",
            "Great Hall Heating",
            Device("hall_thermostat"),
            json!({
                "current_temperature": 19.4, "temperature": 21.0, "hvac_action": "heating",
                "hvac_modes": ["off", "heat", "auto"], "min_temp": 7, "max_temp": 30,
                "target_temp_step": 0.5, "preset_mode": "none",
                "preset_modes": ["none", "eco", "away"], "supported_features": 401,
            }),
        );
        self.add(
            "climate.library",
            "off",
            "Library Air",
            Room("library"),
            json!({
                "current_temperature": 20.6, "temperature": 22.0, "hvac_action": "off",
                "hvac_modes": ["off", "heat", "cool", "heat_cool", "dry", "fan_only"],
                "min_temp": 16, "max_temp": 30, "target_temp_step": 1,
                "fan_mode": "low", "fan_modes": ["low", "medium", "high"],
                "supported_features": 393,
            }),
        );
        let position_read = self.ago(1);
        self.add(
            "media_player.gramophone",
            "playing",
            "Gramophone",
            Room("great_hall"),
            json!({
                "volume_level": 0.35, "is_volume_muted": false,
                "media_title": "The Long Winter Reel", "media_artist": "The Cellar Band",
                "media_duration": 214, "media_position": 61,
                "media_position_updated_at": position_read, "media_content_type": "music",
                "source": "Vinyl", "source_list": ["Vinyl", "Radio", "Phone"],
                "supported_features": 23999,
            }),
        );
        self.add(
            "media_player.kitchen_radio",
            "off",
            "Kitchen Radio",
            Room("kitchen"),
            json!({
                "volume_level": 0.2, "is_volume_muted": false,
                "media_title": "Rain on the Dome", "media_artist": "Orla and the Lanterns",
                "supported_features": 21949,
            }),
        );
        self.add(
            "fan.library_ceiling",
            "on",
            "Ceiling Fan",
            Room("library"),
            json!({
                "percentage": 66, "percentage_step": 33.333_333_333_333_336,
                "preset_mode": null, "preset_modes": ["Breeze", "Sleep"],
                "oscillating": false, "direction": "forward", "supported_features": 63,
            }),
        );
        self.add(
            "fan.cellar",
            "unavailable",
            "Cellar Fan",
            Room("cellar"),
            json!({
                "supported_features": 1, "restored": true,
            }),
        );
        self.add(
            "humidifier.library",
            "on",
            "Library Humidifier",
            Room("library"),
            json!({
                "humidity": 45, "current_humidity": 41, "min_humidity": 30, "max_humidity": 60,
                "mode": "normal", "available_modes": ["normal", "quiet"], "action": "humidifying",
                "device_class": "humidifier", "supported_features": 1,
            }),
        );
        self.add(
            "water_heater.boiler",
            "eco",
            "Boiler",
            Room("cellar"),
            json!({
                "current_temperature": 48, "temperature": 55, "min_temp": 40, "max_temp": 65,
                "operation_mode": "eco", "operation_list": ["off", "eco", "performance"],
                "supported_features": 11,
            }),
        );
        self.add(
            "vacuum.broom",
            "docked",
            "Broom",
            Room("great_hall"),
            json!({
                "fan_speed": "Gentle", "fan_speed_list": ["Gentle", "Brisk"],
                "supported_features": 12860,
            }),
        );
        self.add(
            "camera.courtyard",
            "idle",
            "Courtyard Camera",
            Room("courtyard"),
            json!({
                "supported_features": 0,
            }),
        );
    }
}

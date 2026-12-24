// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Switches, covers, locks, numbers and choices.

use serde_json::json;

use super::Place::{Device, House as Nowhere, Moved, Room};
use super::{Furnishing, Note};

impl Furnishing {
    pub(super) fn controls(&mut self) {
        self.add(
            "switch.kettle",
            "off",
            "Kettle",
            Room("kitchen"),
            json!({
                "device_class": "outlet",
            }),
        );
        self.add_noted(
            "switch.cellar_relay",
            "on",
            "Cellar Relay",
            Device("cellar_probe"),
            json!({}),
            Note::Hidden,
        );
        self.add(
            "input_boolean.guests_staying",
            "off",
            "Guests Staying",
            Nowhere,
            json!({
                "editable": true, "icon": "mdi:account-group",
            }),
        );
        self.add(
            "cover.tall_curtains",
            "open",
            "Tall Curtains",
            Room("library"),
            json!({
                "current_position": 70, "device_class": "curtain", "supported_features": 15,
            }),
        );
        self.add(
            "cover.courtyard_gate",
            "closed",
            "Courtyard Gate",
            Room("courtyard"),
            json!({
                "device_class": "gate", "supported_features": 11,
            }),
        );
        self.add(
            "cover.dome_shutter",
            "closed",
            "Dome Shutter",
            Room("observatory"),
            json!({
                "current_position": 0, "device_class": "shutter", "supported_features": 15,
            }),
        );
        self.add(
            "lock.front_gate",
            "locked",
            "Front Gate",
            Moved("great_hall", "gate_lock"),
            json!({ "supported_features": 0 }),
        );
        self.add(
            "valve.fountain",
            "open",
            "Fountain",
            Room("courtyard"),
            json!({
                "current_position": 60, "device_class": "water", "supported_features": 15,
            }),
        );
        self.add(
            "siren.cellar_alarm",
            "off",
            "Cellar Alarm",
            Room("cellar"),
            json!({
                "supported_features": 3,
            }),
        );
        self.add_noted(
            "number.star_projector_speed",
            "25",
            "Star Projector Speed",
            Device("star_projector"),
            json!({
                "min": 0, "max": 100, "step": 5, "mode": "slider", "unit_of_measurement": "%",
            }),
            Note::Config,
        );
        self.add(
            "number.weather_station_sensitivity",
            "50",
            "Observatory Weather Station Rain Sensitivity",
            Room("observatory"),
            json!({
                "min": 0, "max": 100, "step": 5, "mode": "slider", "unit_of_measurement": "%",
            }),
        );
        self.add(
            "input_number.fountain_minutes",
            "20.0",
            "Fountain Minutes",
            Room("courtyard"),
            json!({
                "min": 5.0, "max": 60.0, "step": 5.0, "mode": "slider", "editable": true,
                "unit_of_measurement": "min",
            }),
        );
        self.add(
            "select.dome_tracking",
            "Follow the Moon",
            "Dome Tracking",
            Room("observatory"),
            json!({ "options": ["Parked", "Follow the Moon", "Follow the Sun"] }),
        );
        self.add(
            "input_select.house_mode",
            "Home",
            "House Mode",
            Nowhere,
            json!({
                "options": ["Home", "Away", "Feast", "Night"], "editable": true,
            }),
        );
        self.add(
            "button.recalibrate_dome",
            "unknown",
            "Recalibrate Dome",
            Room("observatory"),
            json!({}),
        );
        let rung = self.ago(190);
        self.add(
            "input_button.dinner_bell",
            &rung,
            "Dinner Bell",
            Room("great_hall"),
            json!({
                "icon": "mdi:bell", "editable": true,
            }),
        );
    }
}

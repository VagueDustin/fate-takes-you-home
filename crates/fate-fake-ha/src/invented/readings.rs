// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Sensors, and the things that only report.

use serde_json::json;

use super::Place::{Device, House as Nowhere, Room};
use super::{Furnishing, Note};

impl Furnishing {
    pub(super) fn readings(&mut self) {
        let measured = |class: &str, unit: &str| {
            json!({
                "device_class": class, "unit_of_measurement": unit, "state_class": "measurement",
            })
        };
        self.add(
            "sensor.cellar_temperature",
            "11.4",
            "Cellar Temperature",
            Device("cellar_probe"),
            measured("temperature", "°C"),
        );
        self.add(
            "sensor.cellar_humidity",
            "72",
            "Cellar Humidity",
            Device("cellar_probe"),
            measured("humidity", "%"),
        );
        self.add(
            "sensor.courtyard_temperature",
            "6.8",
            "Courtyard Temperature",
            Device("weather_mast"),
            measured("temperature", "°C"),
        );
        self.add(
            "sensor.courtyard_daylight",
            "840",
            "Courtyard Daylight",
            Device("weather_mast"),
            measured("illuminance", "lx"),
        );
        self.add(
            "sensor.kitchen_power",
            "312",
            "Kitchen Power",
            Room("kitchen"),
            measured("power", "W"),
        );
        // Real houses name things at length, and alike until the last word.
        self.add(
            "sensor.weather_station_gust",
            "9.3",
            "Observatory Weather Station Wind Gust Speed",
            Room("observatory"),
            measured("wind_speed", "m/s"),
        );
        self.add(
            "sensor.weather_station_bearing",
            "214",
            "Observatory Weather Station Wind Gust Bearing Averaged Over the Last Ten Minutes",
            Room("observatory"),
            measured("wind_direction", "°"),
        );
        self.add(
            "sensor.library_air",
            "640",
            "Library Air Quality",
            Room("library"),
            measured("carbon_dioxide", "ppm"),
        );
        self.add(
            "sensor.house_energy",
            "812.5",
            "House Energy",
            Nowhere,
            json!({
                "device_class": "energy", "unit_of_measurement": "kWh",
                "state_class": "total_increasing",
            }),
        );
        self.add(
            "sensor.moon_phase",
            "waning_gibbous",
            "Moon",
            Room("observatory"),
            json!({
                "device_class": "enum",
            }),
        );
        self.add_noted(
            "sensor.gate_lock_battery",
            "38",
            "Gate Lock Battery",
            Device("gate_lock"),
            measured("battery", "%"),
            Note::Diagnostic,
        );
        self.add_noted(
            "sensor.hall_thermostat_signal",
            "-61",
            "Hall Thermostat Signal",
            Device("hall_thermostat"),
            measured("signal_strength", "dBm"),
            Note::Diagnostic,
        );

        let sensing = |class: &str| json!({ "device_class": class });
        self.add(
            "binary_sensor.cellar_door",
            "off",
            "Cellar Door",
            Room("cellar"),
            sensing("door"),
        );
        self.add(
            "binary_sensor.great_hall_motion",
            "on",
            "Great Hall Motion",
            Room("great_hall"),
            sensing("motion"),
        );
        self.add(
            "binary_sensor.library_window",
            "on",
            "Library Window",
            Room("library"),
            sensing("window"),
        );
        self.add(
            "binary_sensor.kitchen_leak",
            "off",
            "Kitchen Leak",
            Room("kitchen"),
            sensing("moisture"),
        );
        self.add_noted(
            "binary_sensor.weather_mast_online",
            "on",
            "Weather Mast Online",
            Device("weather_mast"),
            sensing("connectivity"),
            Note::Diagnostic,
        );

        self.add(
            "person.the_keeper",
            "home",
            "The Keeper",
            Nowhere,
            json!({ "id": "keeper" }),
        );
        self.add(
            "device_tracker.keepers_lantern",
            "home",
            "Keeper's Lantern",
            Nowhere,
            json!({
                "source_type": "router",
            }),
        );
        self.add(
            "todo.pantry_list",
            "4",
            "Pantry List",
            Room("kitchen"),
            json!({
                "supported_features": 15,
            }),
        );
        self.add_noted(
            "update.star_projector",
            "on",
            "Star Projector Firmware",
            Device("star_projector"),
            json!({
                "installed_version": "2.1.0", "latest_version": "2.2.0", "in_progress": false,
                "device_class": "firmware", "supported_features": 5,
            }),
            Note::Config,
        );
    }
}

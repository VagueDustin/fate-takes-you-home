// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The domains this app knows, and the feature flags each one advertises.

#![allow(
    missing_docs,
    reason = "each constant is Home Assistant's own name for the thing"
)]

pub const AUTOMATION: &str = "automation";
pub const BINARY_SENSOR: &str = "binary_sensor";
pub const BUTTON: &str = "button";
pub const CAMERA: &str = "camera";
pub const CLIMATE: &str = "climate";
pub const COVER: &str = "cover";
pub const DEVICE_TRACKER: &str = "device_tracker";
pub const FAN: &str = "fan";
pub const HUMIDIFIER: &str = "humidifier";
pub const INPUT_BOOLEAN: &str = "input_boolean";
pub const INPUT_BUTTON: &str = "input_button";
pub const INPUT_NUMBER: &str = "input_number";
pub const INPUT_SELECT: &str = "input_select";
pub const LIGHT: &str = "light";
pub const LOCK: &str = "lock";
pub const MEDIA_PLAYER: &str = "media_player";
pub const NUMBER: &str = "number";
pub const PERSON: &str = "person";
pub const SCENE: &str = "scene";
pub const SCRIPT: &str = "script";
pub const SELECT: &str = "select";
pub const SENSOR: &str = "sensor";
pub const SIREN: &str = "siren";
pub const SWITCH: &str = "switch";
pub const TODO: &str = "todo";
pub const UPDATE: &str = "update";
pub const VACUUM: &str = "vacuum";
pub const VALVE: &str = "valve";
pub const WATER_HEATER: &str = "water_heater";

/// Domains that only report. Their tiles show a state and do nothing when tapped.
#[must_use]
pub fn is_read_only(domain: &str) -> bool {
    matches!(
        domain,
        SENSOR | BINARY_SENSOR | PERSON | DEVICE_TRACKER | CAMERA | UPDATE | TODO
    )
}

/// Domains with no lasting state: they are fired, not switched.
#[must_use]
pub fn is_momentary(domain: &str) -> bool {
    matches!(domain, SCENE | BUTTON | INPUT_BUTTON)
}

/// Domains the app shows at all.
#[must_use]
pub fn is_supported(domain: &str) -> bool {
    is_read_only(domain)
        || is_momentary(domain)
        || matches!(
            domain,
            LIGHT
                | SWITCH
                | INPUT_BOOLEAN
                | SCRIPT
                | AUTOMATION
                | COVER
                | CLIMATE
                | FAN
                | LOCK
                | MEDIA_PLAYER
                | NUMBER
                | INPUT_NUMBER
                | SELECT
                | INPUT_SELECT
                | SIREN
                | VALVE
                | HUMIDIFIER
                | VACUUM
                | WATER_HEATER
        )
}

/// `supported_features` bits for lights.
pub mod light {
    pub const EFFECT: i64 = 4;
    pub const FLASH: i64 = 8;
    pub const TRANSITION: i64 = 32;
}

/// `supported_features` bits for covers.
pub mod cover {
    pub const OPEN: i64 = 1;
    pub const CLOSE: i64 = 2;
    pub const SET_POSITION: i64 = 4;
    pub const STOP: i64 = 8;
    pub const SET_TILT_POSITION: i64 = 128;
}

/// `supported_features` bits for valves.
pub mod valve {
    pub const SET_POSITION: i64 = 4;
    pub const STOP: i64 = 8;
}

/// `supported_features` bits for climate devices.
pub mod climate {
    pub const TARGET_TEMPERATURE: i64 = 1;
    pub const TARGET_TEMPERATURE_RANGE: i64 = 2;
    pub const FAN_MODE: i64 = 8;
    pub const PRESET_MODE: i64 = 16;
}

/// `supported_features` bits for fans.
pub mod fan {
    pub const SET_SPEED: i64 = 1;
    pub const OSCILLATE: i64 = 2;
    pub const DIRECTION: i64 = 4;
    pub const PRESET_MODE: i64 = 8;
}

/// `supported_features` bits for media players.
pub mod media_player {
    pub const PAUSE: i64 = 1;
    pub const SEEK: i64 = 2;
    pub const VOLUME_SET: i64 = 4;
    pub const VOLUME_MUTE: i64 = 8;
    pub const PREVIOUS_TRACK: i64 = 16;
    pub const NEXT_TRACK: i64 = 32;
    pub const TURN_ON: i64 = 128;
    pub const TURN_OFF: i64 = 256;
    pub const VOLUME_STEP: i64 = 1024;
    pub const SELECT_SOURCE: i64 = 2048;
    pub const PLAY: i64 = 16384;
}

/// `supported_features` bits for vacuums.
pub mod vacuum {
    pub const PAUSE: i64 = 4;
    pub const STOP: i64 = 8;
    pub const RETURN_HOME: i64 = 16;
    pub const LOCATE: i64 = 512;
    pub const START: i64 = 8192;
}

/// Whether a light in this colour mode can be dimmed.
#[must_use]
pub fn mode_has_brightness(mode: &str) -> bool {
    !matches!(mode, "onoff" | "unknown" | "")
}

/// Whether a light in this colour mode can show any colour.
#[must_use]
pub fn mode_is_colour(mode: &str) -> bool {
    matches!(mode, "hs" | "xy" | "rgb" | "rgbw" | "rgbww")
}

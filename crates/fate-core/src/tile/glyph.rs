// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Which icon an entity gets.

use fate_ha::{EntityState, domains};

/// The icons there are, one for each drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// A bulb.
    Light,
    /// A rocker switch.
    Switch,
    /// A socket.
    Outlet,
    /// A four-point star.
    Scene,
    /// A document with a play mark.
    Script,
    /// A loop with a spark inside.
    Automation,
    /// A blind with slats.
    Blinds,
    /// A garage door.
    Garage,
    /// A door.
    Door,
    /// A window.
    Window,
    /// A thermostat dial.
    Climate,
    /// Blades around a hub.
    Fan,
    /// A padlock.
    Lock,
    /// A speaker.
    Speaker,
    /// A television.
    Television,
    /// A robot vacuum from above.
    Vacuum,
    /// A drop of water.
    Humidity,
    /// The engineering symbol for a valve.
    Valve,
    /// A siren.
    Siren,
    /// A camera.
    Camera,
    /// A person.
    Person,
    /// A push button.
    Button,
    /// A hash.
    Number,
    /// A dropdown.
    Select,
    /// A text field.
    Text,
    /// A thermometer.
    Thermometer,
    /// A bolt.
    Power,
    /// A battery.
    Battery,
    /// A dial with a needle.
    Gauge,
    /// A figure walking.
    Motion,
    /// An arrow coming down.
    Update,
    /// A ring with a centre point.
    Dot,
    /// A plain rounded square, so an unknown kind still looks deliberate.
    Generic,
}

impl Glyph {
    /// Every one of them, in the order above.
    pub const ALL: [Self; 33] = [
        Self::Light,
        Self::Switch,
        Self::Outlet,
        Self::Scene,
        Self::Script,
        Self::Automation,
        Self::Blinds,
        Self::Garage,
        Self::Door,
        Self::Window,
        Self::Climate,
        Self::Fan,
        Self::Lock,
        Self::Speaker,
        Self::Television,
        Self::Vacuum,
        Self::Humidity,
        Self::Valve,
        Self::Siren,
        Self::Camera,
        Self::Person,
        Self::Button,
        Self::Number,
        Self::Select,
        Self::Text,
        Self::Thermometer,
        Self::Power,
        Self::Battery,
        Self::Gauge,
        Self::Motion,
        Self::Update,
        Self::Dot,
        Self::Generic,
    ];
}

impl Glyph {
    /// The icon for an entity.
    #[must_use]
    pub fn for_entity(state: &EntityState) -> Self {
        let class = state.attr("device_class").and_then(|class| class.as_str());
        Self::for_domain(state.domain(), class)
    }

    /// The icon for a kind of entity.
    #[must_use]
    pub fn for_domain(domain: &str, device_class: Option<&str>) -> Self {
        let class = device_class.unwrap_or_default();
        match domain {
            domains::LIGHT => Self::Light,
            domains::SWITCH if class == "outlet" => Self::Outlet,
            domains::SWITCH | domains::INPUT_BOOLEAN => Self::Switch,
            domains::SCENE => Self::Scene,
            domains::SCRIPT => Self::Script,
            domains::AUTOMATION => Self::Automation,
            domains::COVER => match class {
                "garage" => Self::Garage,
                "door" | "gate" => Self::Door,
                "window" => Self::Window,
                _ => Self::Blinds,
            },
            domains::CLIMATE | domains::WATER_HEATER => Self::Climate,
            domains::FAN => Self::Fan,
            domains::LOCK => Self::Lock,
            domains::MEDIA_PLAYER if class == "tv" => Self::Television,
            domains::MEDIA_PLAYER => Self::Speaker,
            domains::VACUUM => Self::Vacuum,
            domains::HUMIDIFIER => Self::Humidity,
            domains::VALVE => Self::Valve,
            domains::SIREN => Self::Siren,
            domains::CAMERA => Self::Camera,
            domains::PERSON | domains::DEVICE_TRACKER => Self::Person,
            domains::BUTTON | domains::INPUT_BUTTON => Self::Button,
            domains::NUMBER | domains::INPUT_NUMBER => Self::Number,
            domains::SELECT | domains::INPUT_SELECT => Self::Select,
            "text" | "input_text" => Self::Text,
            domains::SENSOR => match class {
                "temperature" => Self::Thermometer,
                "humidity" => Self::Humidity,
                "power" | "energy" | "current" | "voltage" => Self::Power,
                "illuminance" => Self::Light,
                "battery" => Self::Battery,
                _ => Self::Gauge,
            },
            domains::BINARY_SENSOR => match class {
                "motion" | "occupancy" | "presence" => Self::Motion,
                "door" | "garage_door" => Self::Door,
                "window" | "opening" => Self::Window,
                "moisture" => Self::Humidity,
                "smoke" | "gas" | "carbon_monoxide" => Self::Siren,
                "battery" => Self::Battery,
                _ => Self::Dot,
            },
            domains::UPDATE => Self::Update,
            _ => Self::Generic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_class_picks_the_icon_within_a_kind() {
        for (domain, class, glyph) in [
            ("switch", None, Glyph::Switch),
            ("switch", Some("outlet"), Glyph::Outlet),
            ("cover", Some("gate"), Glyph::Door),
            ("cover", Some("curtain"), Glyph::Blinds),
            ("media_player", Some("tv"), Glyph::Television),
            ("sensor", Some("illuminance"), Glyph::Light),
            ("sensor", Some("pressure"), Glyph::Gauge),
            ("binary_sensor", Some("smoke"), Glyph::Siren),
            ("binary_sensor", None, Glyph::Dot),
            ("input_text", None, Glyph::Text),
            ("not_a_domain", None, Glyph::Generic),
        ] {
            assert_eq!(
                Glyph::for_domain(domain, class),
                glyph,
                "{domain} {class:?}"
            );
        }
    }
}

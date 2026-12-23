// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What Home Assistant says about one entity, and how to read it.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domains;

/// One entity's state, as Home Assistant reports it.
///
/// Attributes stay as raw JSON because their shape depends on the integration; the `attr_*`
/// readers turn a missing or oddly typed attribute into `None` rather than an error, since one
/// integration's bug should cost one line of text and not the tile.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EntityState {
    /// The full id, for example `light.long_table`.
    #[serde(default)]
    pub entity_id: String,
    /// The raw state string, for example `on`, `21.5` or `unavailable`.
    #[serde(default)]
    pub state: String,
    /// Everything else, keyed by attribute name.
    #[serde(default)]
    pub attributes: Map<String, Value>,
    /// When the state string last changed.
    #[serde(default, deserialize_with = "lenient_timestamp")]
    pub last_changed: Option<Timestamp>,
    /// When the state or any attribute last changed.
    #[serde(default, deserialize_with = "lenient_timestamp")]
    pub last_updated: Option<Timestamp>,
}

impl EntityState {
    /// The part before the dot, or an empty string when there is no dot.
    #[must_use]
    pub fn domain(&self) -> &str {
        self.entity_id
            .split_once('.')
            .map_or("", |(domain, _)| domain)
    }

    /// The part after the dot, or the whole id when there is no dot.
    #[must_use]
    pub fn object_id(&self) -> &str {
        self.entity_id
            .split_once('.')
            .map_or(self.entity_id.as_str(), |(_, object)| object)
    }

    /// The name to show: the server's own, or one made from the id.
    #[must_use]
    pub fn friendly_name(&self) -> String {
        self.attr_string("friendly_name")
            .unwrap_or_else(|| humanise(self.object_id()))
    }

    /// Whether the device cannot be used right now.
    ///
    /// `unknown` is the resting state of a scene or button that has never been pressed, so for
    /// those it does not count.
    #[must_use]
    pub fn is_unavailable(&self) -> bool {
        match self.state.as_str() {
            "unavailable" | "" => true,
            "unknown" => !domains::is_momentary(self.domain()),
            _ => false,
        }
    }

    /// Whether the entity is in its active state, whatever that is called in its domain.
    #[must_use]
    pub fn is_on(&self) -> bool {
        matches!(
            self.state.as_str(),
            "on" | "open"
                | "opening"
                | "home"
                | "playing"
                | "cleaning"
                | "active"
                | "unlocked"
                | "heat"
                | "cool"
                | "heat_cool"
                | "auto"
                | "dry"
                | "fan_only"
        )
    }

    /// Whether every bit of `flag` is set in `supported_features`.
    #[must_use]
    pub fn supports(&self, flag: i64) -> bool {
        self.attr_i64("supported_features").unwrap_or(0) & flag == flag
    }

    /// The raw attribute.
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&Value> {
        self.attributes.get(name)
    }

    /// The attribute as text. Numbers and booleans are written out; anything else is `None`.
    #[must_use]
    pub fn attr_string(&self, name: &str) -> Option<String> {
        match self.attr(name)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(flag) => Some(flag.to_string()),
            _ => None,
        }
    }

    /// The attribute as a number, accepting a number written as text.
    #[must_use]
    pub fn attr_f64(&self, name: &str) -> Option<f64> {
        match self.attr(name)? {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => parse_finite(text),
            _ => None,
        }
    }

    /// The attribute rounded to a whole number, halves away from zero.
    #[must_use]
    pub fn attr_i64(&self, name: &str) -> Option<i64> {
        #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
        self.attr_f64(name).map(|value| value.round() as i64)
    }

    /// The attribute as a boolean, accepting `true` and `false` written as text.
    #[must_use]
    pub fn attr_bool(&self, name: &str) -> Option<bool> {
        match self.attr(name)? {
            Value::Bool(flag) => Some(*flag),
            Value::String(text) if text.eq_ignore_ascii_case("true") => Some(true),
            Value::String(text) if text.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        }
    }

    /// The strings in a list attribute. Empty when it is missing or not a list.
    #[must_use]
    pub fn attr_strings(&self, name: &str) -> Vec<String> {
        match self.attr(name) {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The first three channels of a colour attribute.
    #[must_use]
    pub fn attr_rgb(&self, name: &str) -> Option<[u8; 3]> {
        let Some(Value::Array(items)) = self.attr(name) else {
            return None;
        };
        let mut channels = [0_u8; 3];
        for (index, channel) in channels.iter_mut().enumerate() {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to a byte first"
            )]
            {
                *channel = items.get(index)?.as_f64()?.clamp(0.0, 255.0) as u8;
            }
        }
        Some(channels)
    }
}

/// One reading in a numeric entity's history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryPoint {
    /// When the reading was taken.
    pub time: Timestamp,
    /// The reading.
    pub value: f64,
}

/// Turns `living_room_lamp` into `Living Room Lamp`.
#[must_use]
pub fn humanise(object_id: &str) -> String {
    let mut text = String::with_capacity(object_id.len());
    for word in object_id.split('_').filter(|word| !word.is_empty()) {
        if !text.is_empty() {
            text.push(' ');
        }
        let mut letters = word.chars();
        if let Some(first) = letters.next() {
            text.extend(first.to_uppercase());
            text.push_str(letters.as_str());
        }
    }
    text
}

/// Parses a reading, refusing the `nan` and `inf` that Rust would otherwise accept.
///
/// Home Assistant writes numbers with a dot whatever the locale, so this never consults one.
#[must_use]
pub fn parse_finite(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// A timestamp nobody can read is worth losing; the entity that carried it is not.
fn lenient_timestamp<'de, D>(deserializer: D) -> Result<Option<Timestamp>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    Ok(raw
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entity(value: Value) -> EntityState {
        serde_json::from_value(value).expect("a well-formed entity")
    }

    #[test]
    fn an_entity_without_a_name_gets_one_from_its_id() {
        let state = entity(json!({ "entity_id": "light.long__table", "state": "on" }));
        assert_eq!(state.domain(), "light");
        assert_eq!(state.friendly_name(), "Long Table");
    }

    #[test]
    fn an_unpressed_scene_is_not_unavailable() {
        let scene = entity(json!({ "entity_id": "scene.dusk", "state": "unknown" }));
        let light = entity(json!({ "entity_id": "light.dusk", "state": "unknown" }));
        assert!(!scene.is_unavailable());
        assert!(light.is_unavailable());
    }

    #[test]
    fn an_unreadable_timestamp_does_not_lose_the_entity() {
        let state = entity(json!({
            "entity_id": "light.a", "state": "on",
            "last_changed": "yesterday", "last_updated": "2026-01-02T03:04:05.678901+00:00",
        }));
        assert!(state.last_changed.is_none());
        assert!(state.last_updated.is_some());
    }

    #[test]
    fn attributes_of_the_wrong_type_read_as_missing() {
        let state = entity(json!({
            "entity_id": "light.a", "state": "on",
            "attributes": {
                "brightness": "127.5", "rgb_color": [300, -4, 12.9], "short": [1, 2],
                "friendly_name": { "nested": true }, "temperature": "nan",
            },
        }));
        assert_eq!(state.attr_i64("brightness"), Some(128));
        assert_eq!(state.attr_rgb("rgb_color"), Some([255, 0, 12]));
        assert_eq!(state.attr_rgb("short"), None);
        assert_eq!(state.attr_f64("temperature"), None);
        assert_eq!(state.friendly_name(), "A");
    }

    #[test]
    fn a_feature_needs_every_bit_of_its_flag() {
        let state = entity(json!({
            "entity_id": "cover.a", "state": "open", "attributes": { "supported_features": 5 },
        }));
        assert!(state.supports(4));
        assert!(!state.supports(6));
    }
}

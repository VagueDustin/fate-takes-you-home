// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One invented thing in the house.

use jiff::Timestamp;
use serde_json::{Map, Value, json};

/// An entity's state, and what it would go back to if it were switched on again.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entity {
    pub id: String,
    pub state: String,
    pub attributes: Map<String, Value>,
    pub last_changed: Timestamp,
    pub last_updated: Timestamp,
    /// Attributes that only exist while it is on, kept for the next time it is.
    put_away: Map<String, Value>,
}

impl Entity {
    pub fn new(id: &str, state: &str, attributes: Map<String, Value>, since: Timestamp) -> Self {
        Self {
            id: id.to_owned(),
            state: state.to_owned(),
            attributes,
            last_changed: since,
            last_updated: since,
            put_away: Map::new(),
        }
    }

    /// Reads an entity in Home Assistant's own shape, filling in what is missing.
    pub fn from_json(entity: &Value) -> Self {
        let text = |key: &str| entity[key].as_str().unwrap_or_default();
        let time = |key: &str| text(key).parse().ok();
        let attributes = entity["attributes"].as_object().cloned();
        let last_updated = time("last_updated").unwrap_or_else(Timestamp::now);

        let mut read = Self::new(
            text("entity_id"),
            text("state"),
            attributes.unwrap_or_default(),
            last_updated,
        );
        read.last_changed = time("last_changed").unwrap_or(last_updated);
        read
    }

    pub fn to_json(&self) -> Value {
        json!({
            "entity_id": self.id,
            "state": self.state,
            "attributes": self.attributes,
            "last_changed": self.last_changed.to_string(),
            "last_updated": self.last_updated.to_string(),
            "context": { "id": "invented", "parent_id": null, "user_id": null },
        })
    }

    pub fn domain(&self) -> &str {
        self.id.split_once('.').map_or("", |(domain, _)| domain)
    }

    pub fn is_unavailable(&self) -> bool {
        self.state == "unavailable"
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.attributes.get(name)?.as_f64()
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.attributes.get(name)?.as_str()
    }

    /// The strings in a list attribute.
    pub fn list(&self, name: &str) -> Vec<&str> {
        match self.attributes.get(name) {
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }

    pub fn set(&mut self, name: &str, value: impl Into<Value>) {
        self.attributes.insert(name.to_owned(), value.into());
    }

    /// Puts away the attributes that go with being on.
    pub fn put_away(&mut self, names: &[&str]) {
        for &name in names {
            if let Some(value) = self.attributes.remove(name)
                && !value.is_null()
            {
                self.put_away.insert(name.to_owned(), value);
            }
        }
    }

    /// Brings back whatever was put away.
    pub fn bring_back(&mut self) {
        self.attributes.append(&mut self.put_away);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A service call as a plain value.

use serde_json::{Map, Value, json};

/// Something to ask Home Assistant to do.
///
/// Building one sends nothing. Keeping "what to ask for" apart from "ask" is what lets the whole
/// mapping from a tap to a service be tested without a server.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceCall {
    /// The service's domain, for example `light`.
    pub domain: String,
    /// The service, for example `turn_on`.
    pub service: String,
    /// The entities to act on. Empty sends no target at all.
    pub entity_ids: Vec<String>,
    /// The service's own parameters.
    pub data: Map<String, Value>,
}

impl ServiceCall {
    /// A call to `domain.service` with no target and no data.
    #[must_use]
    pub fn new(domain: impl Into<String>, service: impl Into<String>) -> Self {
        Self {
            domain: domain.into(),
            service: service.into(),
            entity_ids: Vec::new(),
            data: Map::new(),
        }
    }

    /// Adds an entity to act on.
    #[must_use]
    pub fn on(mut self, entity_id: impl Into<String>) -> Self {
        self.entity_ids.push(entity_id.into());
        self
    }

    /// Adds several entities to act on.
    #[must_use]
    pub fn on_all<I, S>(mut self, entity_ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.entity_ids
            .extend(entity_ids.into_iter().map(Into::into));
        self
    }

    /// Sets one parameter.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.data.insert(name.to_owned(), value.into());
        self
    }

    /// The WebSocket command, without its `id`.
    ///
    /// One entity is sent as a string and several as a list, as Home Assistant's own frontend
    /// does.
    #[must_use]
    pub fn to_command(&self) -> Value {
        let mut command = json!({
            "type": "call_service",
            "domain": self.domain,
            "service": self.service,
        });
        match self.entity_ids.as_slice() {
            [] => {}
            [one] => command["target"] = json!({ "entity_id": one }),
            many => command["target"] = json!({ "entity_id": many }),
        }
        if !self.data.is_empty() {
            command["service_data"] = Value::Object(self.data.clone());
        }
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_leaves_out_what_it_does_not_have() {
        assert_eq!(
            ServiceCall::new("scene", "reload").to_command(),
            json!({ "type": "call_service", "domain": "scene", "service": "reload" })
        );
    }

    #[test]
    fn one_entity_is_a_string_and_several_are_a_list() {
        let one = ServiceCall::new("light", "turn_on")
            .on("light.a")
            .with("brightness_pct", 40);
        assert_eq!(one.to_command()["target"]["entity_id"], json!("light.a"));
        assert_eq!(
            one.to_command()["service_data"]["brightness_pct"],
            json!(40)
        );

        let two = ServiceCall::new("light", "turn_off").on_all(["light.a", "light.b"]);
        assert_eq!(
            two.to_command()["target"]["entity_id"],
            json!(["light.a", "light.b"])
        );
    }
}

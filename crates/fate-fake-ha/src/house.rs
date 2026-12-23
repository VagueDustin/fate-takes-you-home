// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The house behind the server: its rooms, what is in them, and what they did earlier.

use std::collections::{BTreeMap, HashMap};

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use crate::entity::Entity;
use crate::history;

/// An invented house. Never put a real entity, room or reading in here.
///
/// Rooms and registry entries are plain JSON, in the shape Home Assistant sends them, because
/// that is all anything here does with them.
#[derive(Debug, Clone)]
pub struct House {
    pub(crate) name: String,
    pub(crate) entities: BTreeMap<String, Entity>,
    pub(crate) areas: Vec<Value>,
    pub(crate) floors: Vec<Value>,
    pub(crate) devices: Vec<Value>,
    pub(crate) registry: Vec<Value>,
    /// What each scene, script and automation does when it is run.
    pub(crate) routines: HashMap<String, Vec<Step>>,
}

/// One service call inside a scene, script or automation.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    pub domain: &'static str,
    pub service: &'static str,
    pub entity_id: &'static str,
    pub data: Map<String, Value>,
}

impl House {
    /// A house with nothing in it, for a test to furnish.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            name: "Test House".to_owned(),
            entities: BTreeMap::new(),
            areas: Vec::new(),
            floors: Vec::new(),
            devices: Vec::new(),
            registry: Vec::new(),
            routines: HashMap::new(),
        }
    }

    /// Six rooms on two floors, with something in every domain the app supports.
    #[must_use]
    pub fn invented() -> Self {
        crate::invented::house()
    }

    /// Adds an entity, given as Home Assistant would describe it.
    #[must_use]
    pub fn with_state(mut self, entity: &Value) -> Self {
        self.put(entity);
        self
    }

    /// Adds a room.
    #[must_use]
    pub fn with_area(mut self, area_id: &str, name: &str) -> Self {
        self.areas.push(json!({ "area_id": area_id, "name": name }));
        self
    }

    /// Adds a registry entry, given as Home Assistant would describe it.
    #[must_use]
    pub fn with_registry_entry(mut self, entry: Value) -> Self {
        self.registry.push(entry);
        self
    }

    /// Every entity's state, as `get_states` returns it.
    #[must_use]
    pub fn states(&self) -> Vec<Value> {
        self.entities.values().map(Entity::to_json).collect()
    }

    /// One entity's state.
    #[must_use]
    pub fn state(&self, entity_id: &str) -> Option<Value> {
        self.entities.get(entity_id).map(Entity::to_json)
    }

    /// The history reply for these entities, as `history/history_during_period` returns it.
    #[must_use]
    pub fn history(&self, entity_ids: &[&str], start: Timestamp, end: Timestamp) -> Value {
        let rows = entity_ids.iter().filter_map(|id| {
            let rows = history::rows(self.entities.get(*id)?, start, end);
            (!rows.is_empty()).then(|| ((*id).to_owned(), Value::Array(rows)))
        });
        Value::Object(rows.collect())
    }

    pub(crate) fn put(&mut self, entity: &Value) {
        let entity = Entity::from_json(entity);
        self.entities.insert(entity.id.clone(), entity);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_registry_entry_is_a_real_entity_in_a_real_room() {
        let house = House::invented();
        let ids = |list: &[Value], key: &str| -> HashSet<String> {
            let ids = list.iter().filter_map(|item| item[key].as_str());
            ids.map(str::to_owned).collect()
        };
        let areas = ids(&house.areas, "area_id");
        let floors = ids(&house.floors, "floor_id");
        let devices = ids(&house.devices, "id");

        assert_eq!((areas.len(), floors.len()), (6, 2));
        for area in &house.areas {
            assert!(floors.contains(area["floor_id"].as_str().expect("a floor")));
        }
        for device in &house.devices {
            assert!(areas.contains(device["area_id"].as_str().expect("an area")));
        }
        assert_eq!(house.registry.len(), house.entities.len());
        for entry in &house.registry {
            assert!(
                house
                    .entities
                    .contains_key(entry["entity_id"].as_str().expect("an id"))
            );
            if let Some(area) = entry["area_id"].as_str() {
                assert!(areas.contains(area), "{entry}");
            }
            if let Some(device) = entry["device_id"].as_str() {
                assert!(devices.contains(device), "{entry}");
            }
        }
    }

    #[test]
    fn every_routine_belongs_to_something_and_acts_on_something() {
        let house = House::invented();
        for (id, steps) in &house.routines {
            assert!(house.entities.contains_key(id), "{id}");
            assert!(!steps.is_empty(), "{id}");
            for step in steps {
                assert!(
                    house.entities.contains_key(step.entity_id),
                    "{id}: {step:?}"
                );
            }
        }
        for (id, entity) in &house.entities {
            let runs = matches!(entity.domain(), "scene" | "script" | "automation");
            assert_eq!(runs, house.routines.contains_key(id), "{id}");
        }
    }

    #[test]
    fn an_entity_survives_the_trip_through_json() {
        let given = json!({
            "entity_id": "light.long_table",
            "state": "on",
            "attributes": { "brightness": 12 },
            "last_changed": "2026-01-02T03:04:05Z",
            "last_updated": "2026-01-02T03:05:05Z",
        });
        let kept = House::empty()
            .with_state(&given)
            .state("light.long_table")
            .expect("the light");
        for key in [
            "entity_id",
            "state",
            "attributes",
            "last_changed",
            "last_updated",
        ] {
            assert_eq!(kept[key], given[key]);
        }
    }
}

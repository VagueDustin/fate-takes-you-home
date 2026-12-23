// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The cache behind the hub: the entities, and the rooms they are in.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::model::EntityState;
use crate::registry::{Area, Device, Floor, RegistryEntry};

/// Everything known about the house. No locks and no connection, so the merging can be tested.
#[derive(Default)]
pub(super) struct House {
    entities: HashMap<String, Arc<EntityState>>,
    rooms: Rooms,
    loading: Option<Loading>,
    loads: u64,
}

/// The registries, which turn a flat list of ids into rooms.
#[derive(Default)]
pub(super) struct Rooms {
    pub areas: Vec<Area>,
    pub floors: Vec<Floor>,
    pub devices: HashMap<String, Device>,
    pub registry: HashMap<String, RegistryEntry>,
}

/// A snapshot under way.
struct Loading {
    ticket: Ticket,
    /// Entities heard about since it began. Whatever was heard is at least as new as the snapshot,
    /// or is about to be followed by something that is, so for these the snapshot is ignored.
    heard: HashSet<String>,
}

/// Names one load, so that one which has been overtaken can tell.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Ticket(u64);

impl House {
    pub fn find(&self, entity_id: &str) -> Option<Arc<EntityState>> {
        look_up(&self.entities, entity_id).cloned()
    }

    pub fn states(&self) -> Vec<Arc<EntityState>> {
        self.entities.values().cloned().collect()
    }

    pub fn areas(&self) -> &[Area] {
        &self.rooms.areas
    }

    pub fn floors(&self) -> &[Floor] {
        &self.rooms.floors
    }

    pub fn registry_entry(&self, entity_id: &str) -> Option<&RegistryEntry> {
        look_up(&self.rooms.registry, entity_id)
    }

    /// An entity's own area wins over its device's, as in Home Assistant itself. The other way
    /// round puts things in the wrong room for anybody who has overridden one.
    pub fn area_for(&self, entity_id: &str) -> Option<&Area> {
        let entry = self.registry_entry(entity_id)?;
        let area = |id: &str| self.rooms.areas.iter().find(|area| area.area_id == id);

        entry.area_id.as_deref().and_then(area).or_else(|| {
            let device = self.rooms.devices.get(entry.device_id.as_deref()?)?;
            area(device.area_id.as_deref()?)
        })
    }

    /// Takes in a change pushed by the server. No state means the entity was removed.
    pub fn record(&mut self, entity_id: &str, state: Option<Arc<EntityState>>) {
        if let Some(loading) = &mut self.loading
            && !loading.heard.contains(entity_id)
        {
            loading.heard.insert(entity_id.to_owned());
        }
        match state {
            Some(state) => {
                self.entities.insert(entity_id.to_owned(), state);
            }
            None => {
                self.entities.remove(entity_id);
            }
        }
    }

    /// Starts listening for changes that a snapshot would otherwise overwrite.
    pub fn begin_snapshot(&mut self) -> Ticket {
        self.loads += 1;
        let ticket = Ticket(self.loads);
        self.loading = Some(Loading {
            ticket,
            heard: HashSet::new(),
        });
        ticket
    }

    /// Whether this load has not been overtaken or abandoned.
    pub fn is_current(&self, ticket: Ticket) -> bool {
        self.loading
            .as_ref()
            .is_some_and(|loading| loading.ticket == ticket)
    }

    /// Replaces the entities with a snapshot, except where something newer has been heard.
    pub fn apply_states(&mut self, states: Vec<EntityState>) {
        let heard = self
            .loading
            .as_mut()
            .map(|loading| std::mem::take(&mut loading.heard))
            .unwrap_or_default();

        let mut entities: HashMap<_, _> = states
            .into_iter()
            .filter(|state| !heard.contains(&state.entity_id))
            .map(|state| (state.entity_id.clone(), Arc::new(state)))
            .collect();
        for entity_id in heard {
            // Heard about and no longer here means removed, and the snapshot must not undo that.
            if let Some(state) = self.entities.remove(&entity_id) {
                entities.insert(entity_id, state);
            }
        }
        self.entities = entities;
    }

    /// Takes in the registries, which is the last part of a snapshot.
    pub fn finish_snapshot(&mut self, rooms: Rooms) {
        self.rooms = rooms;
        self.loading = None;
    }

    pub fn abandon_snapshot(&mut self) {
        self.loading = None;
    }
}

/// Finds an entry whatever case its id was typed in. Home Assistant's own ids are all lower case,
/// but the settings file can be edited by hand.
fn look_up<'a, T>(entries: &'a HashMap<String, T>, entity_id: &str) -> Option<&'a T> {
    entries.get(entity_id).or_else(|| {
        let shouted = entity_id.bytes().any(|byte| byte.is_ascii_uppercase());
        shouted
            .then(|| entries.get(&entity_id.to_ascii_lowercase()))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(id: &str, state: &str) -> EntityState {
        EntityState {
            entity_id: id.to_owned(),
            state: state.to_owned(),
            ..EntityState::default()
        }
    }

    fn state_of(house: &House, id: &str) -> Option<String> {
        house.find(id).map(|entity| entity.state.clone())
    }

    #[test]
    fn a_change_heard_while_loading_wins_over_the_snapshot() {
        let mut house = House::default();
        house.begin_snapshot();
        house.record(
            "light.long_table",
            Some(Arc::new(entity("light.long_table", "on"))),
        );
        house.record("light.new", Some(Arc::new(entity("light.new", "on"))));
        house.record("light.gone", None);

        house.apply_states(vec![
            entity("light.long_table", "unavailable"),
            entity("light.gone", "on"),
            entity("light.other", "off"),
        ]);

        assert_eq!(state_of(&house, "light.long_table").as_deref(), Some("on"));
        assert_eq!(state_of(&house, "light.new").as_deref(), Some("on"));
        assert_eq!(state_of(&house, "light.other").as_deref(), Some("off"));
        assert_eq!(state_of(&house, "light.gone"), None);
    }

    #[test]
    fn a_snapshot_replaces_what_was_known_before_it_began() {
        let mut house = House::default();
        house.record("light.old", Some(Arc::new(entity("light.old", "on"))));
        house.record("light.kept", Some(Arc::new(entity("light.kept", "on"))));
        house.begin_snapshot();
        house.apply_states(vec![entity("light.kept", "off")]);

        assert_eq!(state_of(&house, "light.old"), None);
        assert_eq!(state_of(&house, "light.kept").as_deref(), Some("off"));
    }

    #[test]
    fn a_newer_load_overtakes_an_older_one() {
        let mut house = House::default();
        let first = house.begin_snapshot();
        let second = house.begin_snapshot();
        assert!(!house.is_current(first));
        assert!(house.is_current(second));
        house.abandon_snapshot();
        assert!(!house.is_current(second));
    }

    #[test]
    fn an_entitys_own_area_wins_over_its_devices() {
        let area = |id: &str| Area {
            area_id: id.to_owned(),
            ..Area::default()
        };
        let entry = |id: &str, device: Option<&str>, area: Option<&str>| {
            let entry = RegistryEntry {
                entity_id: id.to_owned(),
                device_id: device.map(str::to_owned),
                area_id: area.map(str::to_owned),
                ..RegistryEntry::default()
            };
            (id.to_owned(), entry)
        };
        let device = Device {
            id: "lamp".to_owned(),
            area_id: Some("cellar".to_owned()),
            ..Device::default()
        };

        let mut house = House::default();
        house.finish_snapshot(Rooms {
            areas: vec![area("library"), area("cellar")],
            floors: Vec::new(),
            devices: HashMap::from([("lamp".to_owned(), device)]),
            registry: HashMap::from([
                entry("light.moved", Some("lamp"), Some("library")),
                entry("light.inherits", Some("lamp"), None),
                entry("light.stale", Some("lamp"), Some("demolished")),
                entry("light.nowhere", None, None),
            ]),
        });

        let room = |id: &str| house.area_for(id).map(|area| area.area_id.as_str());
        assert_eq!(room("light.moved"), Some("library"));
        assert_eq!(room("light.inherits"), Some("cellar"));
        assert_eq!(room("light.stale"), Some("cellar"));
        assert_eq!(room("light.nowhere"), None);
        assert_eq!(room("light.unregistered"), None);
    }
}

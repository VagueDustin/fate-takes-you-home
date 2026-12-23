// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The invented house itself.

mod comforts;
mod controls;
mod lights;
mod readings;
mod routines;

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};

use crate::entity::Entity;
use crate::history::invented_moment;
use crate::house::House;
use crate::services::settle;

/// Where an entity's room comes from.
#[derive(Clone, Copy)]
enum Place {
    /// Assigned to the room itself.
    Room(&'static str),
    /// Inherited from a device.
    Device(&'static str),
    /// Assigned to a room other than its device's.
    Moved(&'static str, &'static str),
    /// Nowhere in particular.
    House,
}
use Place::{Device, House as Nowhere, Moved, Room};

/// What the registry says beyond the room.
#[derive(Clone, Copy, PartialEq)]
enum Note {
    None,
    Config,
    Diagnostic,
    Hidden,
}

const FLOORS: [(&str, &str, i32); 2] = [("lower", "Lower Floor", 0), ("upper", "Upper Floor", 1)];

const ROOMS: [(&str, &str, &str, &str); 6] = [
    ("great_hall", "Great Hall", "lower", "mdi:castle"),
    ("kitchen", "Kitchen", "lower", "mdi:pot-steam"),
    ("cellar", "Cellar", "lower", "mdi:barrel"),
    ("courtyard", "Courtyard", "lower", "mdi:fountain"),
    ("library", "Library", "upper", "mdi:bookshelf"),
    ("observatory", "Observatory", "upper", "mdi:telescope"),
];

const DEVICES: [(&str, &str, &str); 5] = [
    ("hall_thermostat", "Hall Thermostat", "great_hall"),
    ("gate_lock", "Gate Lock", "courtyard"),
    ("weather_mast", "Weather Mast", "courtyard"),
    ("cellar_probe", "Cellar Probe", "cellar"),
    ("star_projector", "Star Projector", "observatory"),
];

pub(crate) fn house() -> House {
    let mut furnishing = Furnishing {
        now: Timestamp::now(),
        entities: BTreeMap::new(),
        registry: Vec::new(),
    };
    furnishing.lights();
    furnishing.controls();
    furnishing.comforts();
    furnishing.routines();
    furnishing.readings();

    House {
        name: "Fernhollow".to_owned(),
        entities: furnishing.entities,
        registry: furnishing.registry,
        areas: ROOMS
            .iter()
            .map(|(id, name, floor, icon)| {
                json!({ "area_id": id, "name": name, "floor_id": floor, "icon": icon })
            })
            .collect(),
        floors: FLOORS
            .iter()
            .map(|(id, name, level)| json!({ "floor_id": id, "name": name, "level": level }))
            .collect(),
        devices: DEVICES
            .iter()
            .map(|(id, name, area)| json!({ "id": id, "name": name, "area_id": area }))
            .collect(),
        routines: routines::steps(),
    }
}

struct Furnishing {
    now: Timestamp,
    entities: BTreeMap<String, Entity>,
    registry: Vec<Value>,
}

impl Furnishing {
    fn add(&mut self, id: &str, state: &str, name: &str, place: Place, attributes: Value) {
        self.add_noted(id, state, name, place, attributes, Note::None);
    }

    fn add_noted(
        &mut self,
        id: &str,
        state: &str,
        name: &str,
        place: Place,
        attributes: Value,
        note: Note,
    ) {
        let mut attributes = match attributes {
            Value::Object(attributes) => attributes,
            _ => Map::new(),
        };
        attributes.insert("friendly_name".to_owned(), name.into());
        let mut entity = Entity::new(id, state, attributes, invented_moment(id, self.now));
        settle(&mut entity);

        let (area, device) = match place {
            Room(area) => (Some(area), None),
            Device(device) => (None, Some(device)),
            Moved(area, device) => (Some(area), Some(device)),
            Nowhere => (None, None),
        };
        let category = match note {
            Note::Config => Some("config"),
            Note::Diagnostic => Some("diagnostic"),
            Note::None | Note::Hidden => None,
        };
        self.registry.push(json!({
            "entity_id": id,
            "area_id": area,
            "device_id": device,
            "platform": "invented",
            "entity_category": category,
            "hidden_by": (note == Note::Hidden).then_some("user"),
            "disabled_by": null,
        }));
        self.entities.insert(id.to_owned(), entity);
    }

    fn ago(&self, minutes: i64) -> String {
        self.now
            .checked_sub(SignedDuration::from_mins(minutes))
            .unwrap_or(self.now)
            .to_string()
    }
}

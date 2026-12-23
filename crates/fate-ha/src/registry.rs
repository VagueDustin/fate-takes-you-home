// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The house around the entities: areas, floors, devices and the entity registry.

use serde::Deserialize;

/// A room.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Area {
    /// The registry's id.
    pub area_id: String,
    /// The name to show.
    pub name: String,
    /// A Material Design icon name, when the user picked one.
    pub icon: Option<String>,
    /// The floor it is on.
    pub floor_id: Option<String>,
}

/// A floor.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Floor {
    /// The registry's id.
    pub floor_id: String,
    /// The name to show.
    pub name: String,
    /// Ground is 0. Absent when the user never set it.
    pub level: Option<i32>,
}

/// A physical or virtual device, which entities belong to.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Device {
    /// The registry's id.
    pub id: String,
    /// The integration's name for it.
    pub name: Option<String>,
    /// The user's own name for it, which wins.
    pub name_by_user: Option<String>,
    /// The room it is in. Its entities inherit this unless they say otherwise.
    pub area_id: Option<String>,
}

/// The registry's record of one entity.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct RegistryEntry {
    /// The entity this describes.
    pub entity_id: String,
    /// The device it belongs to.
    pub device_id: Option<String>,
    /// The entity's own room, which wins over its device's.
    pub area_id: Option<String>,
    /// Who disabled it, when it is disabled.
    pub disabled_by: Option<String>,
    /// Who hid it, when it is hidden.
    pub hidden_by: Option<String>,
    /// `config` or `diagnostic` for entities that are not everyday controls.
    pub entity_category: Option<String>,
}

impl RegistryEntry {
    /// Whether the entity is hidden from Home Assistant's own dashboards.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.hidden_by.as_deref().is_some_and(|by| !by.is_empty())
    }

    /// Whether the entity is configuration or diagnostics.
    #[must_use]
    pub fn is_auxiliary(&self) -> bool {
        matches!(
            self.entity_category.as_deref(),
            Some("config" | "diagnostic")
        )
    }
}

/// The parts of the server's configuration the app shows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    /// The name the user gave their home.
    pub location_name: Option<String>,
    /// Home Assistant's version.
    pub version: Option<String>,
}

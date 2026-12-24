// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the application persists, and the shape of `settings.json`.
//!
//! The file is shared with the versions before this one, so its names and spellings are fixed.

mod pins;
mod read;
mod relaxed_json;
mod repair;

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};

pub(crate) use read::{Choice, Fields, parse};

pub use crate::layout::{WidgetKind, WidgetSpec};
use crate::named::named_enum;
pub use crate::shortcuts::DeviceShortcut;

/// The theme a fresh install starts with.
pub const DEFAULT_THEME: &str = "fate";

named_enum! {
    /// What a tray gesture does.
    pub enum TrayAction {
        /// Nothing at all.
        None,
        /// Show or hide the tray panel.
        ToggleFlyout,
        /// Open the full window.
        OpenMainWindow,
        /// Fire whichever pin is marked as the default action.
        RunDefaultAction,
    }
}

named_enum! {
    /// How entities are grouped in the browser.
    #[derive(Default)]
    pub enum EntityGrouping {
        /// By room.
        #[default]
        Area,
        /// By kind of device.
        Domain,
        /// By floor.
        Floor,
        /// One list.
        None,
    }
}

named_enum! {
    /// How big the browser's tiles are.
    #[derive(Default)]
    pub enum TileSize {
        /// As many to a row as will fit.
        #[default]
        Small,
        /// Room for a longer name.
        Medium,
        /// Room for nearly any name.
        Large,
    }
}

/// The user's font choices. `None` means "whatever the theme says".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontOverrides {
    /// For headings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// For everything else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// For ids and codes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mono: Option<String>,
}

impl FontOverrides {
    /// Whether any font is overridden.
    #[must_use]
    pub fn any(&self) -> bool {
        self.display.is_some() || self.body.is_some() || self.mono.is_some()
    }
}

/// One item pinned to the tray panel.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedEntity {
    /// The entity.
    pub entity_id: String,
    /// The user's name for it, over the server's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Fired by the "run default action" tray gesture. At most one pin has this set.
    pub is_default_action: bool,
    /// Ask before firing.
    pub confirm_before_running: bool,
}

/// Everything the application persists.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// The version of the file's schema.
    pub version: i32,
    /// Base URL of the Home Assistant instance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
    /// The access token, encrypted for the current Windows user. Never plain text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected_token: Option<String>,
    /// Accept a certificate that does not chain to a trusted root.
    pub allow_invalid_certificate: bool,
    /// The chosen theme.
    pub theme_id: String,
    /// Suppress every animation, whatever the theme asks for.
    pub disable_animations: bool,
    /// A finer motion preference. Nothing offers one yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<String>,
    /// Start with Windows.
    pub start_with_windows: bool,
    /// What double-clicking the tray icon does.
    pub tray_double_click_action: TrayAction,
    /// What middle-clicking the tray icon does.
    pub tray_middle_click_action: TrayAction,
    /// Closing the full window hides it rather than exiting.
    pub close_to_tray: bool,
    /// Keep the panel open when it loses focus.
    pub pin_flyout_open: bool,
    /// The pins, in the user's order.
    pub pinned: Vec<PinnedEntity>,
    /// The devices without a pin that are to be asked about first. For a pinned one its pin says so,
    /// as it does in the versions before this one. See [`asks_first`](Self::asks_first).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ask_first: Vec<String>,
    /// How the browser is grouped.
    pub grouping: EntityGrouping,
    /// How big the browser's tiles are.
    pub tile_size: TileSize,
    /// Show unavailable entities in the browser.
    pub show_unavailable: bool,
    /// Show configuration and diagnostic entities in the browser.
    pub show_auxiliary_entities: bool,
    /// Whether the welcome has been finished.
    pub has_completed_onboarding: bool,
    /// The version that last ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_run_version: Option<String>,
    /// Write debug-level entries to the log.
    pub verbose_logging: bool,
    /// Look for a newer version once a day.
    pub check_for_updates: bool,
    /// The application's own shortcuts: action name to `Ctrl+Alt+H` text. `None` is unset.
    pub shortcuts: BTreeMap<String, Option<String>>,
    /// Shortcuts that act on chosen devices.
    pub device_shortcuts: Vec<DeviceShortcut>,
    /// Font families chosen over the theme's.
    pub font_overrides: FontOverrides,
    /// The home screen's layout. `None` means the standard view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_widgets: Option<Vec<WidgetSpec>>,
    /// Whether the home screen opens with the headline, its counts and the turn-off button.
    pub show_home_summary: bool,
    /// The tray panel's layout. `None` means the standard pinned list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flyout_widgets: Option<Vec<WidgetSpec>>,
    /// Fields this version does not know, kept so another version's data survives a save.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: 1,
            server_url: None,
            protected_token: None,
            allow_invalid_certificate: false,
            theme_id: DEFAULT_THEME.to_owned(),
            disable_animations: false,
            motion: None,
            start_with_windows: false,
            tray_double_click_action: TrayAction::OpenMainWindow,
            tray_middle_click_action: TrayAction::RunDefaultAction,
            close_to_tray: true,
            pin_flyout_open: false,
            pinned: Vec::new(),
            ask_first: Vec::new(),
            grouping: EntityGrouping::default(),
            tile_size: TileSize::default(),
            show_unavailable: true,
            show_auxiliary_entities: false,
            has_completed_onboarding: false,
            last_run_version: None,
            verbose_logging: false,
            check_for_updates: true,
            shortcuts: BTreeMap::new(),
            device_shortcuts: Vec::new(),
            font_overrides: FontOverrides::default(),
            home_widgets: None,
            show_home_summary: false,
            flyout_widgets: None,
            other: Map::new(),
        }
    }
}

impl AppSettings {
    /// Reads the file's text, repairing whatever a hand edit or another version got wrong.
    ///
    /// # Errors
    ///
    /// When the text is not a JSON object at all.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        parse(text).map(|read| read.settings)
    }

    /// The file's text.
    ///
    /// # Errors
    ///
    /// Never in practice: every field has a JSON form.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Whether there is enough here to attempt a connection.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        [&self.server_url, &self.protected_token]
            .into_iter()
            .all(|part| part.as_ref().is_some_and(|text| !text.trim().is_empty()))
    }

    /// The encrypted token, if it may be sent to this address: only to the server it was saved
    /// with. Anything on the network can say that it is a Home Assistant, and would otherwise be
    /// given the key to the real one.
    #[must_use]
    pub fn token_for(&self, address: &str) -> Option<&str> {
        let token = self.protected_token.as_deref()?;
        let saved = self.server_url.as_deref()?;
        fate_ha::is_same_server(saved, address).then_some(token)
    }

    /// The pin for an entity.
    #[must_use]
    pub fn pin(&self, entity_id: &str) -> Option<&PinnedEntity> {
        self.pinned
            .iter()
            .find(|pin| pin.entity_id.eq_ignore_ascii_case(entity_id))
    }

    /// The name the user gave an entity's pin.
    #[must_use]
    pub fn pin_label(&self, entity_id: &str) -> Option<&str> {
        self.pin(entity_id)?
            .label
            .as_deref()
            .filter(|label| !label.is_empty())
    }

    /// The pin the "run default action" gesture fires.
    #[must_use]
    pub fn default_pin(&self) -> Option<&PinnedEntity> {
        self.pinned.iter().find(|pin| pin.is_default_action)
    }

    /// Pins an entity at the end, or unpins it. Pinning one twice changes nothing. Whether it asks
    /// first stays as it was either way: its widget may well outlive its pin.
    pub fn set_pinned(&mut self, entity_id: &str, pinned: bool) {
        if pinned == self.pin(entity_id).is_some() {
            return;
        }
        let asks = self.asks_first(entity_id);
        self.set_asks_first(entity_id, false);
        if pinned {
            self.pinned.push(PinnedEntity {
                entity_id: entity_id.to_owned(),
                ..PinnedEntity::default()
            });
        } else {
            self.pinned
                .retain(|pin| !pin.entity_id.eq_ignore_ascii_case(entity_id));
        }
        self.set_asks_first(entity_id, asks);
    }

    /// Repairs what a hand-edited, older or newer file, or a careless caller, got wrong.
    pub fn normalise(&mut self) {
        repair::normalise(self);
    }
}

#[cfg(test)]
mod tests;

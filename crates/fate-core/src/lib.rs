// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Settings, tile, layout and shortcut logic. No UI and no Windows dependency.
//!
//! Nothing here reads a clock or talks to a server: time and entity states are arguments, and a
//! decision comes back as a [`fate_ha::ServiceCall`] for somebody else to send.

mod arrangement;
pub mod browser;
pub mod caution;
pub mod control;
pub mod house;
pub mod layout;
mod named;
mod numbers;
pub mod panel;
mod picker;
pub mod settings;
mod settings_store;
pub mod shortcuts;
pub mod sparkline;
pub mod tile;
pub mod updates;
pub mod welcome;

pub use arrangement::Arrangement;
pub use numbers::format_reading;
pub use picker::{Candidate, Suggestion, suggest};
pub use settings::AppSettings;
pub use settings_store::SettingsStore;

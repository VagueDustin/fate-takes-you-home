// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Home Assistant WebSocket client and entity store. No UI and no Windows dependency.

mod client;
mod commands;
mod connection;
pub mod domains;
mod error;
mod finder;
mod hub;
mod model;
mod options;
mod registry;
mod service;
mod socket;
mod tls;
mod wire;

pub use client::{Client, ClientEvent, ConnectionState};
pub use commands::parse_numeric_history;
pub use error::HaError;
pub use finder::{Found, find_servers, knock};
pub use hub::{Hub, HubEvent, HubStatus, TestReport};
pub use model::{EntityState, HistoryPoint, humanise, parse_finite};
pub use options::{AccessToken, ClientOptions, is_same_server, looks_like_token};
pub use registry::{Area, Device, Floor, RegistryEntry, ServerConfig};
pub use service::ServiceCall;

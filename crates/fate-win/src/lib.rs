// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Win32 layer: tray icon, panel placement, hotkeys, autostart, data protection.
//!
//! The only crate allowed `unsafe`. Windows are named by their `HWND` as an `isize` and every
//! rectangle is in physical pixels, so nothing here depends on which UI toolkit draws the windows.

#![cfg(windows)]

pub mod autostart;
pub mod dialogs;
pub mod fonts;
pub mod geometry;
pub mod hotkeys;
pub mod icon;
pub mod identity;
pub mod installer;
pub mod placement;
pub mod recycle;
#[cfg(feature = "rehearsal")]
pub mod rehearsal;
pub mod secret;
pub mod shell;
pub mod single_instance;
pub mod system;
pub mod web;
pub mod window;

mod com;
mod dpi;

pub use geometry::{LogicalSize, Rect, Rgb};
pub use identity::AppIdentity;

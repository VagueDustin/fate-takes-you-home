// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! An in-process Home Assistant with an invented house, for tests and the demo mode.
//!
//! ```no_run
//! # async fn demo() -> std::io::Result<()> {
//! use fate_fake_ha::{FakeHomeAssistant, House};
//!
//! let server = FakeHomeAssistant::start(House::invented()).await?;
//! println!("{} {}", server.url(), server.token());
//! # Ok(())
//! # }
//! ```

mod entity;
mod history;
mod house;
mod invented;
mod server;
mod services;

pub use house::House;
pub use server::{FakeHomeAssistant, FakeOptions, Faults};
pub use services::Refusal;

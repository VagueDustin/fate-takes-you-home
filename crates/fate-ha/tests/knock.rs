// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Asking whether there is a Home Assistant at an address, before there is a token.

mod common;

use common::{options_for, serve, soon};
use fate_fake_ha::{FakeOptions, Faults, House};
use fate_ha::knock;

#[tokio::test]
async fn a_server_gives_its_version_to_somebody_without_a_token() {
    let server = serve(FakeOptions::new(House::empty()).version("2026.8.0")).await;
    let version = soon("an answer", knock(&options_for(&server.url(), ""))).await;
    assert_eq!(version, Ok(Some("2026.8.0".to_owned())));
    assert!(server.received().is_empty(), "nothing is sent");
}

#[tokio::test]
async fn an_address_that_does_not_greet_is_not_home_assistant() {
    let faults = Faults {
        never_greet: true,
        ..Faults::default()
    };
    let server = serve(FakeOptions::new(House::empty()).faults(faults)).await;
    let mut options = options_for(&server.url(), "");
    options.command_timeout = std::time::Duration::from_millis(100);
    let error = soon("a verdict", knock(&options)).await.unwrap_err();
    assert!(error.to_string().contains("greeting"), "{error}");
}

#[tokio::test]
async fn an_address_that_is_no_good_is_never_contacted() {
    let error = knock(&options_for("  ", "")).await.unwrap_err();
    assert_eq!(error.to_string(), "Server address is required.");
}

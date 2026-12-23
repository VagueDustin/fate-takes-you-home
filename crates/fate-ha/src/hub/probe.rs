// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Test connection button.

use std::fmt;

use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::client::{Client, ClientEvent, ConnectionState};
use crate::error::HaError;
use crate::options::ClientOptions;

/// What a successful test found. `Display` says it in a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestReport {
    /// The name the user gave their home.
    pub location_name: Option<String>,
    /// Home Assistant's version.
    pub server_version: Option<String>,
    /// The account the token belongs to.
    pub user_name: Option<String>,
    /// How many entities there are.
    pub entity_count: usize,
}

impl fmt::Display for TestReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let location = self.location_name.as_deref().unwrap_or("Home Assistant");
        write!(formatter, "Connected to {location}")?;
        if let Some(version) = &self.server_version {
            write!(formatter, " {version}")?;
        }
        write!(
            formatter,
            " as {}. {} entities available.",
            self.user_name.as_deref().unwrap_or("unknown user"),
            self.entity_count
        )
    }
}

pub(super) async fn run(options: ClientOptions, runtime: &Handle) -> Result<TestReport, HaError> {
    let problems = options.validate();
    if !problems.is_empty() {
        return Err(HaError::Connection(problems.join(" ")));
    }

    let (client, mut events) = Client::start(options, runtime);
    connected(&client, &mut events).await?;
    let user_name = client.current_user_name().await?;
    let config = client.get_config().await?;
    let states = client.get_states().await?;
    // The client goes out of scope here, which closes its connection without keeping anybody
    // waiting for the goodbye.
    Ok(TestReport {
        location_name: config.location_name,
        server_version: config.version,
        user_name,
        entity_count: states.len(),
    })
}

/// Waits for the first attempt to settle. Somebody watching a spinner wants the reason it failed,
/// not another attempt.
async fn connected(
    client: &Client,
    events: &mut UnboundedReceiver<ClientEvent>,
) -> Result<(), HaError> {
    let unexplained = || HaError::Connection("Could not connect.".to_owned());

    while let Some(event) = events.recv().await {
        let ClientEvent::Connection { state, .. } = event else {
            continue;
        };
        match state {
            ConnectionState::Connected => return Ok(()),
            ConnectionState::Failed
            | ConnectionState::Reconnecting
            | ConnectionState::Disconnected => {
                return Err(client.last_error().unwrap_or_else(unexplained));
            }
            ConnectionState::Connecting | ConnectionState::Authenticating => {}
        }
    }
    Err(unexplained())
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the integration tests share.

#![allow(dead_code, reason = "each test binary uses its own share of this")]

use std::time::Duration;

use fate_fake_ha::{FakeHomeAssistant, FakeOptions};
use fate_ha::{Client, ClientEvent, ClientOptions, ConnectionState};
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;

/// Long enough for a busy machine, short enough that a hang is a failure and not a coffee break.
const PATIENCE: Duration = Duration::from_secs(10);

/// Waits for something that is supposed to happen.
pub async fn soon<T>(what: &str, wait: impl Future<Output = T>) -> T {
    match tokio::time::timeout(PATIENCE, wait).await {
        Ok(value) => value,
        Err(_) => panic!("never happened: {what}"),
    }
}

pub async fn serve(options: impl Into<FakeOptions>) -> FakeHomeAssistant {
    FakeHomeAssistant::start(options)
        .await
        .expect("a free port on this machine")
}

/// Options with timings a test can wait for.
pub fn options(server: &FakeHomeAssistant) -> ClientOptions {
    options_for(&server.url(), server.token())
}

pub fn options_for(url: &str, token: &str) -> ClientOptions {
    ClientOptions {
        command_timeout: Duration::from_secs(5),
        ping_interval: Duration::from_millis(50),
        reconnect_min_delay: Duration::from_millis(20),
        reconnect_max_delay: Duration::from_millis(200),
        ..ClientOptions::new(url, token)
    }
}

pub fn light(entity_id: &str, state: &str) -> Value {
    json!({
        "entity_id": entity_id,
        "state": state,
        "attributes": {
            "friendly_name": "Long Table",
            "brightness": 191,
            "supported_color_modes": ["brightness"],
        },
    })
}

/// A client and what it has to say.
pub struct Listener {
    pub client: Client,
    pub events: UnboundedReceiver<ClientEvent>,
}

impl Listener {
    pub fn start(options: ClientOptions) -> Self {
        let (client, events) = Client::start(options, &Handle::current());
        Self { client, events }
    }

    /// Starts a client and waits until its subscription is live.
    pub async fn live(options: ClientOptions) -> Self {
        let mut listener = Self::start(options);
        listener.resynchronised().await;
        listener
    }

    /// Reads events until one is what the caller is looking for.
    pub async fn find<T>(
        &mut self,
        what: &str,
        mut pick: impl FnMut(ClientEvent) -> Option<T>,
    ) -> T {
        soon(what, async {
            loop {
                let event = self.events.recv().await.expect("the client is still there");
                if let Some(found) = pick(event) {
                    return found;
                }
            }
        })
        .await
    }

    pub async fn resynchronised(&mut self) {
        self.find("a live subscription", |event| {
            (event == ClientEvent::Resynchronised).then_some(())
        })
        .await;
    }

    /// Waits for a state, returning the sentence that came with it.
    pub async fn reaches(&mut self, wanted: ConnectionState) -> Option<String> {
        self.find(&format!("{wanted:?}"), |event| match event {
            ClientEvent::Connection { state, detail, .. } if state == wanted => Some(detail),
            _ => None,
        })
        .await
    }

    /// The wait announced before the next attempt.
    pub async fn next_retry(&mut self) -> Duration {
        self.find("a retry", |event| match event {
            ClientEvent::Connection { retry_in, .. } => retry_in,
            _ => None,
        })
        .await
    }

    pub async fn next_change(&mut self) -> (String, Option<fate_ha::EntityState>) {
        self.find("a state change", |event| match event {
            ClientEvent::StateChanged { entity_id, new } => Some((entity_id, new)),
            _ => None,
        })
        .await
    }
}

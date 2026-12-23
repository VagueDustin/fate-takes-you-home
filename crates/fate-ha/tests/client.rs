// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The client against a real WebSocket server speaking Home Assistant's protocol.

mod common;

use std::time::Duration;

use common::{Listener, light, options, options_for, serve, soon};
use fate_fake_ha::{FakeOptions, Faults, House};
use fate_ha::{ClientEvent, ClientOptions, ConnectionState, HaError, ServiceCall};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{Instant, sleep};

/// Long enough for several retries or pings at these tests' timings, had there been any.
const A_WHILE: Duration = Duration::from_millis(300);

fn faulty(faults: Faults) -> FakeOptions {
    FakeOptions::new(House::empty()).faults(faults)
}

// -------------------------------------------------------------------- handshake

#[tokio::test]
async fn connects_and_authenticates() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::start(options(&server));

    assert_eq!(
        listener
            .reaches(ConnectionState::Connecting)
            .await
            .as_deref(),
        Some("Contacting 127.0.0.1…")
    );
    listener.reaches(ConnectionState::Authenticating).await;
    assert_eq!(
        listener
            .reaches(ConnectionState::Connected)
            .await
            .as_deref(),
        Some("Connected to Home Assistant 2026.8.0.")
    );
    assert_eq!(listener.client.state(), ConnectionState::Connected);
    assert_eq!(
        listener.client.server_version().as_deref(),
        Some(server.version())
    );
}

#[tokio::test]
async fn waits_for_the_greeting_before_sending_the_token() {
    let server = serve(faulty(Faults {
        never_greet: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::start(ClientOptions {
        command_timeout: Duration::from_millis(100),
        ..options(&server)
    });

    listener.next_retry().await;
    assert!(server.received().is_empty());

    server.set_faults(Faults::default());
    soon("the token", server.wait_for_command("auth")).await;
    let first = &server.received()[0];
    assert_eq!(first["type"], "auth");
    assert_eq!(first["access_token"], server.token());
}

#[tokio::test]
async fn a_rejected_token_fails_without_retrying() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::start(options_for(&server.url(), "wrong-token"));

    assert_eq!(
        listener.reaches(ConnectionState::Failed).await.as_deref(),
        Some("Home Assistant rejected the access token: Invalid access token")
    );
    sleep(A_WHILE).await;
    assert_eq!(server.connection_count(), 1);
    assert_eq!(listener.client.state(), ConnectionState::Failed);
}

#[tokio::test]
async fn subscribes_to_state_changes_on_connect() {
    let server = serve(House::empty()).await;
    let _listener = Listener::start(options(&server));
    let subscribe = soon(
        "a subscription",
        server.wait_for_command("subscribe_events"),
    )
    .await;
    assert_eq!(subscribe["event_type"], "state_changed");
}

/// Answers one connection with something that is not a WebSocket.
async fn answer_with(response: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0_u8; 4096];
            let _ = stream.read(&mut request).await;
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    format!("http://{address}")
}

#[tokio::test]
async fn an_address_that_is_not_home_assistant_is_described_as_such() {
    let hub = fate_ha::Hub::new(tokio::runtime::Handle::current(), |_| {});
    let token = "t".repeat(64);
    let explain = async |response| {
        let url = answer_with(response).await;
        let outcome = soon("a verdict", hub.test_connection(options_for(&url, &token))).await;
        outcome.expect_err("not Home Assistant").to_string()
    };

    let page = explain("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi").await;
    assert!(
        page.starts_with("That address answered, but not with a WebSocket."),
        "{page}"
    );

    let stripped = explain("HTTP/1.1 101 Switching Protocols\r\n\r\n").await;
    assert!(
        stripped.starts_with("The server refused the WebSocket upgrade."),
        "{stripped}"
    );
}

// -------------------------------------------------------------------- commands

#[tokio::test]
async fn reads_and_parses_the_state_machine() {
    let house = House::empty().with_state(&light("light.long_table", "on"));
    let server = serve(house).await;
    let listener = Listener::live(options(&server)).await;

    let states = listener.client.get_states().await.expect("the states");
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].entity_id, "light.long_table");
    assert_eq!(states[0].friendly_name(), "Long Table");
    assert!(states[0].is_on());
    assert_eq!(states[0].attr_i64("brightness"), Some(191));
}

#[tokio::test]
async fn reads_the_server_configuration() {
    let server = serve(House::empty()).await;
    let listener = Listener::live(options(&server)).await;
    let config = listener
        .client
        .get_config()
        .await
        .expect("the configuration");
    assert_eq!(config.location_name.as_deref(), Some("Test House"));
    assert_eq!(config.version.as_deref(), Some("2026.8.0"));
}

#[tokio::test]
async fn sends_a_well_formed_service_call() {
    let server = serve(House::empty()).await;
    let listener = Listener::live(options(&server)).await;

    let call = ServiceCall::new("light", "turn_on")
        .on("light.long_table")
        .with("brightness_pct", 40);
    listener.client.call(&call).await.expect("accepted");

    let mut sent = soon("the call", server.wait_for_command("call_service")).await;
    assert!(sent["id"].take().is_u64());
    assert_eq!(
        sent,
        json!({
            "id": null,
            "type": "call_service",
            "domain": "light",
            "service": "turn_on",
            "target": { "entity_id": "light.long_table" },
            "service_data": { "brightness_pct": 40 },
        })
    );
}

#[tokio::test]
async fn a_refused_service_call_surfaces_the_servers_own_message() {
    let server = serve(faulty(Faults {
        refuse_service_calls_with: Some("Service light.turn_on not found.".to_owned()),
        ..Faults::default()
    }))
    .await;
    let listener = Listener::live(options(&server)).await;

    let call = ServiceCall::new("light", "turn_on").on("light.missing");
    let error = listener.client.call(&call).await.expect_err("a refusal");
    assert_eq!(error.user_message(), "Service light.turn_on not found.");
    assert_eq!(
        error.to_string(),
        "Home Assistant refused the request (service_not_found): Service light.turn_on not found."
    );
}

#[tokio::test]
async fn an_unanswered_service_call_times_out() {
    let server = serve(faulty(Faults {
        ignore_service_calls: true,
        ..Faults::default()
    }))
    .await;
    let listener = Listener::live(ClientOptions {
        command_timeout: Duration::from_millis(150),
        ..options(&server)
    })
    .await;

    let call = ServiceCall::new("light", "turn_on").on("light.long_table");
    let outcome = soon("giving up", listener.client.call(&call)).await;
    assert_eq!(outcome, Err(HaError::Timeout));
    // One hung integration is not a reason to drop the connection.
    listener.client.get_states().await.expect("still connected");
    assert_eq!(server.connection_count(), 1);
}

#[tokio::test]
async fn an_unknown_command_for_floors_degrades_to_an_empty_list() {
    let server = serve(FakeOptions::new(House::invented()).faults(Faults {
        unknown_commands: vec![
            "config/floor_registry/list".to_owned(),
            "config/area_registry/list".to_owned(),
        ],
        ..Faults::default()
    }))
    .await;
    let listener = Listener::live(options(&server)).await;
    assert_eq!(listener.client.floors().await, Ok(Vec::new()));
    // Only floors have an excuse for being unknown.
    assert!(listener.client.areas().await.is_err());

    server.set_faults(Faults::default());
    assert_eq!(listener.client.floors().await.expect("the floors").len(), 2);
}

#[tokio::test]
async fn commands_fail_cleanly_when_not_connected() {
    let server = serve(faulty(Faults {
        refuse_connections: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::start(options(&server));
    listener.next_retry().await;
    assert_eq!(
        listener.client.get_states().await,
        Err(HaError::Connection(
            "Not connected to Home Assistant.".to_owned()
        ))
    );
}

#[tokio::test]
async fn a_command_that_is_not_an_object_never_leaves() {
    let server = serve(House::empty()).await;
    let listener = Listener::live(options(&server)).await;
    let outcome = listener.client.command(json!("get_states")).await;
    assert!(matches!(outcome, Err(HaError::Command { .. })));
}

#[tokio::test]
async fn pending_commands_fail_when_the_connection_drops() {
    let server = serve(faulty(Faults {
        ignore_service_calls: true,
        ..Faults::default()
    }))
    .await;
    let listener = Listener::live(options(&server)).await;

    let call = ServiceCall::new("light", "turn_on").on("light.long_table");
    let asking = listener.client.call(&call);
    let dropping = async {
        server.wait_for_command("call_service").await;
        server.drop_connections();
    };
    let (outcome, ()) = soon("the failure", async { tokio::join!(asking, dropping) }).await;
    assert_eq!(
        outcome,
        Err(HaError::Connection(
            "The connection closed before a reply arrived.".to_owned()
        ))
    );
}

#[tokio::test]
async fn concurrent_commands_each_get_their_own_reply() {
    let house = House::empty()
        .with_state(&light("light.a", "on"))
        .with_state(&light("light.b", "off"))
        .with_area("library", "Library");
    let server = serve(house).await;
    let Listener { client, .. } = Listener::live(options(&server)).await;

    let (states, areas, config) =
        tokio::try_join!(client.get_states(), client.areas(), client.get_config())
            .expect("three answers");
    assert_eq!(states.len(), 2);
    assert_eq!(areas[0].name, "Library");
    assert_eq!(config.location_name.as_deref(), Some("Test House"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn overlapping_commands_put_their_ids_on_the_wire_in_order() {
    let server = serve(House::empty().with_state(&light("light.a", "on"))).await;
    let listener = Listener::live(options(&server)).await;

    let asking: Vec<_> = (0..40)
        .map(|_| {
            let client = listener.client.clone();
            tokio::spawn(async move { client.get_states().await })
        })
        .collect();
    for asked in asking {
        // The server refuses an id that arrives out of order, so that would show here first.
        soon("a reply", asked)
            .await
            .expect("no panic")
            .expect("a reply");
    }

    let received = server.received();
    let ids: Vec<u64> = received
        .iter()
        .filter_map(|frame| frame["id"].as_u64())
        .collect();
    assert!(ids.len() > 40);
    assert!(ids.is_sorted_by(|a, b| a < b), "{ids:?}");
}

#[tokio::test]
async fn numeric_history_comes_back_as_readings() {
    let server = serve(House::invented()).await;
    let Listener { client, .. } = Listener::live(options(&server)).await;
    let end = Timestamp::now();
    let start = end - SignedDuration::from_hours(24);

    let history = client.numeric_history("sensor.cellar_temperature", start, end);
    let points = history.await.expect("the history");
    assert!(points.len() > 100);
    assert!(points.is_sorted_by_key(|point| point.time));
    assert_eq!(points.last().map(|point| point.value), Some(11.4));

    let words = client.numeric_history("sensor.moon_phase", start, end);
    assert_eq!(words.await, Ok(Vec::new()));
}

// -------------------------------------------------------------------- events

#[tokio::test]
async fn reports_a_pushed_state_change() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;

    server.push_state(&light("light.long_table", "on"));
    let (entity_id, state) = listener.next_change().await;
    assert_eq!(entity_id, "light.long_table");
    assert_eq!(
        state.and_then(|state| state.attr_i64("brightness")),
        Some(191)
    );
}

#[tokio::test]
async fn a_null_new_state_means_the_entity_was_removed() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;
    server.remove_state("light.gone");
    assert_eq!(
        listener.next_change().await,
        ("light.gone".to_owned(), None)
    );
}

#[tokio::test]
async fn malformed_frames_are_discarded_without_losing_the_connection() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;

    for nonsense in [
        "{ not json",
        "null",
        "[1, 2]",
        r#"{ "type": "surprise" }"#,
        r#"{ "type": "result" }"#,
        r#"{ "type": "result", "id": 9999, "success": true }"#,
        r#"{ "type": "event", "event": { "event_type": "state_changed", "data": 7 } }"#,
    ] {
        server.push_raw(nonsense);
    }
    server.push_state(&light("light.long_table", "on"));

    assert_eq!(listener.next_change().await.0, "light.long_table");
    assert_eq!(server.connection_count(), 1);
}

// -------------------------------------------------------------------- resilience

#[tokio::test]
async fn reconnects_after_the_server_drops_the_connection() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;
    assert_eq!(server.connection_count(), 1);

    server.drop_connections();
    assert_eq!(
        listener
            .reaches(ConnectionState::Reconnecting)
            .await
            .as_deref(),
        Some("Retrying in 0s.")
    );
    // Everything has to be read again, because nothing during the outage was delivered.
    listener.resynchronised().await;
    assert_eq!(server.connection_count(), 2);
    listener
        .client
        .get_states()
        .await
        .expect("a working connection");
}

#[tokio::test]
async fn the_backoff_starts_again_after_a_successful_connection() {
    let server = serve(faulty(Faults {
        refuse_connections: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::start(options(&server));

    let mut waits = Vec::new();
    for _ in 0..5 {
        waits.push(listener.next_retry().await.as_millis());
    }
    assert_eq!(waits, [20, 40, 80, 160, 200]);

    server.set_faults(Faults::default());
    listener.resynchronised().await;
    server.drop_connections();
    assert_eq!(listener.next_retry().await.as_millis(), 20);
}

#[tokio::test]
async fn a_refused_subscription_still_backs_off() {
    let server = serve(faulty(Faults {
        refuse_subscriptions: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::start(options(&server));
    assert_eq!(listener.next_retry().await.as_millis(), 20);
    assert_eq!(listener.next_retry().await.as_millis(), 40);
    assert_eq!(listener.next_retry().await.as_millis(), 80);
}

#[tokio::test]
async fn a_connection_that_ends_while_open_is_closed_politely() {
    let server = serve(faulty(Faults {
        refuse_subscriptions: true,
        ..Faults::default()
    }))
    .await;
    let _listener = Listener::start(options(&server));
    soon(
        "a goodbye",
        server.wait_until(|server| server.closes_received() > 0),
    )
    .await;
}

fn pings(received: &[Value]) -> usize {
    received
        .iter()
        .filter(|frame| frame["type"] == "ping")
        .count()
}

#[tokio::test]
async fn sends_keepalive_pings_and_stays_connected() {
    let server = serve(House::empty()).await;
    let listener = Listener::live(options(&server)).await;
    soon(
        "three pings",
        server.wait_until(|server| pings(&server.received()) >= 3),
    )
    .await;
    assert_eq!(listener.client.state(), ConnectionState::Connected);
    assert_eq!(server.connection_count(), 1);
}

#[tokio::test]
async fn a_server_that_stops_answering_pings_is_given_up_on() {
    let server = serve(faulty(Faults {
        ignore_pings: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::live(ClientOptions {
        command_timeout: Duration::from_millis(100),
        ..options(&server)
    })
    .await;
    listener.reaches(ConnectionState::Reconnecting).await;
}

#[tokio::test]
async fn a_reconnect_does_not_leave_the_old_keepalive_running() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;
    for _ in 0..3 {
        // Straight after the connection comes up, which is when a drop used to be missed.
        server.drop_connections();
        listener.resynchronised().await;
    }

    let before = pings(&server.received());
    let started = Instant::now();
    sleep(Duration::from_millis(500)).await;
    let sent = pings(&server.received()) - before;
    // One keepalive cannot send more than this, and the four there used to be would.
    let most = started.elapsed().as_millis() / 50 + 1;
    assert!(
        sent >= 1 && sent as u128 <= most,
        "{sent} pings, not {most}"
    );
}

#[tokio::test]
async fn stopping_closes_the_connection_and_stays_closed() {
    let server = serve(House::empty()).await;
    let mut listener = Listener::live(options(&server)).await;

    soon("stopping", listener.client.stop()).await;
    assert_eq!(listener.client.state(), ConnectionState::Disconnected);
    listener.reaches(ConnectionState::Disconnected).await;
    assert_eq!(server.closes_received(), 1);
    assert!(listener.client.get_states().await.is_err());

    sleep(A_WHILE).await;
    assert_eq!(server.connection_count(), 1);
    soon("stopping twice", listener.client.stop()).await;
}

#[tokio::test]
async fn stopping_interrupts_a_wait_between_attempts() {
    let server = serve(faulty(Faults {
        refuse_connections: true,
        ..Faults::default()
    }))
    .await;
    let mut listener = Listener::start(ClientOptions {
        reconnect_min_delay: Duration::from_secs(60),
        ..options(&server)
    });
    assert_eq!(
        listener
            .reaches(ConnectionState::Reconnecting)
            .await
            .as_deref(),
        Some("Retrying in 1m.")
    );
    soon("stopping", listener.client.stop()).await;
}

#[tokio::test]
async fn dropping_the_last_handle_closes_the_connection() {
    let server = serve(House::empty()).await;
    let Listener { client, mut events } = Listener::live(options(&server)).await;
    drop(client);
    soon(
        "a goodbye",
        server.wait_until(|server| server.closes_received() == 1),
    )
    .await;
    // And nothing is left behind to go on talking.
    let last = soon("the end of the events", async {
        let mut last = None;
        while let Some(event) = events.recv().await {
            last = Some(event);
        }
        last
    })
    .await;
    assert!(matches!(
        last,
        Some(ClientEvent::Connection {
            state: ConnectionState::Disconnected,
            ..
        })
    ));
}

#[tokio::test]
async fn everybody_who_asks_to_stop_waits_for_the_goodbye() {
    let server = serve(House::empty()).await;
    let Listener { client, .. } = Listener::live(options(&server)).await;
    let goodbyes = async || {
        client.stop().await;
        server.closes_received()
    };
    // One of them gives up waiting at once, which should not cost the others their answer.
    tokio::select! {
        biased;
        () = client.stop() => panic!("stopped without a goodbye"),
        () = std::future::ready(()) => {}
    }
    let counts = soon("stopping", async { tokio::join!(goodbyes(), goodbyes()) }).await;
    assert_eq!(counts, (1, 1));
}

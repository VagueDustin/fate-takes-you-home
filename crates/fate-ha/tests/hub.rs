// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The app's view of Home Assistant, against the invented one.

mod common;

use std::collections::HashSet;
use std::time::Duration;

use common::{light, options, options_for, serve, soon};
use fate_fake_ha::{FakeHomeAssistant, FakeOptions, Faults, House};
use fate_ha::{
    ClientOptions, ConnectionState, HaError, Hub, HubEvent, HubStatus, ServiceCall, domains,
};
use serde_json::json;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

struct Harness {
    hub: Hub,
    events: UnboundedReceiver<HubEvent>,
}

impl Harness {
    fn new() -> Self {
        let (sender, events) = unbounded_channel();
        let hub = Hub::new(Handle::current(), move |event| {
            let _ = sender.send(event);
        });
        Self { hub, events }
    }

    /// Connects and waits for the first snapshot to land.
    async fn connected(server: &FakeHomeAssistant) -> Self {
        let mut harness = Self::new();
        harness.hub.configure(options(server));
        harness.reloaded().await;
        harness
    }

    async fn find<T>(&mut self, what: &str, mut pick: impl FnMut(HubEvent) -> Option<T>) -> T {
        soon(what, async {
            loop {
                let event = self.events.recv().await.expect("the hub is still there");
                if let Some(found) = pick(event) {
                    return found;
                }
            }
        })
        .await
    }

    async fn reloaded(&mut self) {
        self.find("a snapshot", |event| {
            (event == HubEvent::SnapshotReloaded).then_some(())
        })
        .await;
    }

    async fn status(&mut self, wanted: impl Fn(&HubStatus) -> bool) -> HubStatus {
        self.find("a status", |event| match event {
            HubEvent::Status(status) if wanted(&status) => Some(status),
            _ => None,
        })
        .await
    }

    async fn change_to(&mut self, id: &str) -> Option<String> {
        self.find(&format!("a change to {id}"), |event| match event {
            HubEvent::Entity { entity_id, state } if entity_id == id => {
                Some(state.map(|state| state.state.clone()))
            }
            _ => None,
        })
        .await
    }

    fn state_of(&self, entity_id: &str) -> Option<String> {
        self.hub.find(entity_id).map(|state| state.state.clone())
    }
}

#[tokio::test]
async fn a_state_change_during_the_snapshot_is_not_overwritten_by_it() {
    // Straight after a restart, which is exactly when entities come up: one while the states are
    // being read, one while the rooms are.
    let house = House::empty()
        .with_state(&light("light.long_table", "unavailable"))
        .with_state(&light("light.shelves", "unavailable"));
    let server = serve(FakeOptions::new(house).before_answering(|kind| match kind {
        "get_states" => vec![light("light.shelves", "on")],
        "config/area_registry/list" => vec![light("light.long_table", "on")],
        _ => Vec::new(),
    }))
    .await;

    let harness = Harness::connected(&server).await;
    assert_eq!(harness.state_of("light.long_table").as_deref(), Some("on"));
    assert_eq!(harness.state_of("light.shelves").as_deref(), Some("on"));
}

#[tokio::test]
async fn the_whole_house_is_known_once_loaded() {
    let server = serve(House::invented()).await;
    let harness = Harness::connected(&server).await;
    let hub = &harness.hub;

    let status = hub.status();
    assert_eq!(status.state, ConnectionState::Connected);
    assert_eq!(status.message, "Connected to Home Assistant 2026.8.0.");
    assert_eq!(status.location_name.as_deref(), Some("Fernhollow"));
    assert!(!status.loading);

    assert!(
        (45..70).contains(&hub.states().len()),
        "{}",
        hub.states().len()
    );
    assert_eq!((hub.areas().len(), hub.floors().len()), (6, 2));

    let room = |id: &str| hub.area_for(id).map(|area| area.name);
    assert_eq!(room("light.reading_lamp").as_deref(), Some("Library"));
    assert_eq!(room("light.star_ceiling").as_deref(), Some("Observatory"));
    assert_eq!(room("lock.front_gate").as_deref(), Some("Great Hall"));
    assert_eq!(
        room("sensor.gate_lock_battery").as_deref(),
        Some("Courtyard")
    );
    assert_eq!(room("person.the_keeper"), None);
    // Ids typed into the settings file by hand come in any case.
    assert_eq!(room("Light.Reading_Lamp").as_deref(), Some("Library"));
    assert!(hub.find("LIGHT.READING_LAMP").is_some());
    let battery = hub.registry_entry("sensor.gate_lock_battery");
    assert!(battery.is_some_and(|entry| entry.is_auxiliary()));
    let relay = hub.registry_entry("switch.cellar_relay");
    assert!(relay.is_some_and(|entry| entry.is_hidden()));
}

#[tokio::test]
async fn the_invented_house_has_something_in_every_supported_domain() {
    let server = serve(House::invented()).await;
    let harness = Harness::connected(&server).await;
    let states = harness.hub.states();
    let present: HashSet<&str> = states.iter().map(|state| state.domain()).collect();

    for state in &states {
        assert!(domains::is_supported(state.domain()), "{}", state.entity_id);
    }
    for domain in [
        domains::AUTOMATION,
        domains::BINARY_SENSOR,
        domains::BUTTON,
        domains::CAMERA,
        domains::CLIMATE,
        domains::COVER,
        domains::DEVICE_TRACKER,
        domains::FAN,
        domains::HUMIDIFIER,
        domains::INPUT_BOOLEAN,
        domains::INPUT_BUTTON,
        domains::INPUT_NUMBER,
        domains::INPUT_SELECT,
        domains::LIGHT,
        domains::LOCK,
        domains::MEDIA_PLAYER,
        domains::NUMBER,
        domains::PERSON,
        domains::SCENE,
        domains::SCRIPT,
        domains::SELECT,
        domains::SENSOR,
        domains::SIREN,
        domains::SWITCH,
        domains::TODO,
        domains::UPDATE,
        domains::VACUUM,
        domains::VALVE,
        domains::WATER_HEATER,
    ] {
        assert!(present.contains(domain), "{domain}");
    }
    assert_eq!(
        states.iter().filter(|state| state.is_unavailable()).count(),
        1
    );
}

#[tokio::test]
async fn a_service_call_changes_the_house_and_the_change_comes_back() {
    let server = serve(House::invented()).await;
    let mut harness = Harness::connected(&server).await;

    let call = ServiceCall::new("light", "turn_on")
        .on("light.chandelier")
        .with("brightness_pct", 40);
    harness.hub.execute(call).await.expect("accepted");

    assert_eq!(
        harness.change_to("light.chandelier").await.as_deref(),
        Some("on")
    );
    let chandelier = harness
        .hub
        .find("light.chandelier")
        .expect("the chandelier");
    assert_eq!(chandelier.attr_i64("brightness"), Some(102));
}

#[tokio::test]
async fn turning_every_light_off_is_one_call_to_all_of_them() {
    let server = serve(House::invented()).await;
    let mut harness = Harness::connected(&server).await;
    harness.hub.all_lights_off().await.expect("accepted");

    let call = server.wait_for_command("call_service").await;
    assert_eq!(
        (&call["domain"], &call["service"]),
        (&json!("light"), &json!("turn_off"))
    );
    assert_eq!(call["target"], json!({ "entity_id": "all" }));

    // Changes arrive in order, so once the last light's is here so are the others'.
    assert_eq!(
        harness.change_to("light.shelves").await.as_deref(),
        Some("off")
    );
    let states = harness.hub.states();
    assert!(
        states
            .iter()
            .all(|state| state.domain() != "light" || !state.is_on())
    );
}

#[tokio::test]
async fn failures_come_back_as_something_worth_showing() {
    let server = serve(FakeOptions::new(House::invented()).faults(Faults {
        refuse_service_calls_with: Some("The chandelier is asleep.".to_owned()),
        ..Faults::default()
    }))
    .await;
    let call = || ServiceCall::new("light", "turn_on").on("light.chandelier");
    let message = |outcome: Result<(), HaError>| outcome.expect_err("a failure").user_message();

    let unconfigured = Harness::new();
    assert_eq!(
        message(unconfigured.hub.execute(call()).await),
        "Not connected to Home Assistant."
    );

    let harness = Harness::connected(&server).await;
    assert_eq!(
        message(harness.hub.execute(call()).await),
        "The chandelier is asleep."
    );

    server.set_faults(Faults {
        ignore_service_calls: true,
        ..Faults::default()
    });
    let dropping = async {
        server.wait_until(|server| calls(server) == 2).await;
        server.drop_connections();
    };
    let (outcome, ()) = soon("a failure", async {
        tokio::join!(harness.hub.execute(call()), dropping)
    })
    .await;
    assert_eq!(message(outcome), "The connection dropped. Reconnecting…");
}

fn calls(server: &FakeHomeAssistant) -> usize {
    let received = server.received();
    received
        .iter()
        .filter(|frame| frame["type"] == "call_service")
        .count()
}

#[tokio::test]
async fn history_is_empty_rather_than_an_error() {
    let server = serve(House::invented()).await;
    let harness = Harness::connected(&server).await;
    let day = Duration::from_secs(86_400);

    let points = harness.hub.history("sensor.cellar_temperature", day).await;
    assert!(points.len() > 100);
    assert!(harness.hub.history("sensor.nowhere", day).await.is_empty());

    server.set_faults(Faults {
        unknown_commands: vec!["history/history_during_period".to_owned()],
        ..Faults::default()
    });
    assert!(
        harness
            .hub
            .history("sensor.cellar_temperature", day)
            .await
            .is_empty()
    );
    assert!(
        Harness::new()
            .hub
            .history("sensor.cellar_temperature", day)
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn options_that_cannot_work_are_explained_without_connecting() {
    let server = serve(House::empty()).await;
    let harness = Harness::new();
    harness.hub.configure(options_for(&server.url(), "short"));

    let status = harness.hub.status();
    assert_eq!(status.state, ConnectionState::Failed);
    assert_eq!(
        status.message,
        "That does not look like a Long-Lived Access Token. Those are much longer."
    );
    harness.hub.reconnect();
    assert_eq!(server.connection_count(), 0);
}

#[tokio::test]
async fn disconnecting_forgets_the_house() {
    let server = serve(House::invented()).await;
    let mut harness = Harness::connected(&server).await;
    harness.hub.disconnect();

    let status = harness
        .status(|status| status.state == ConnectionState::Disconnected)
        .await;
    assert!(status.message.starts_with("Not configured yet."));
    assert_eq!((status.server_version, status.location_name), (None, None));
    harness.reloaded().await;
    assert!(harness.hub.states().is_empty() && harness.hub.areas().is_empty());
    soon(
        "a goodbye",
        server.wait_until(|server| server.closes_received() == 1),
    )
    .await;
}

#[tokio::test]
async fn shutting_down_waits_for_the_goodbye() {
    let server = serve(House::empty()).await;
    let harness = Harness::connected(&server).await;
    soon("the shutdown", harness.hub.shutdown()).await;
    assert_eq!(server.closes_received(), 1);
}

#[tokio::test]
async fn dropping_the_last_hub_closes_its_connection() {
    let server = serve(House::empty()).await;
    let harness = Harness::connected(&server).await;
    drop(harness);
    soon(
        "a goodbye",
        server.wait_until(|server| server.closes_received() == 1),
    )
    .await;
}

#[tokio::test]
async fn an_outage_ends_with_the_house_read_afresh() {
    let server = serve(House::empty().with_state(&light("light.long_table", "on"))).await;
    let mut harness = Harness::connected(&server).await;

    server.drop_connections();
    // Nobody is there to hear this one.
    server.push_state(&light("light.long_table", "off"));

    harness
        .status(|status| status.state == ConnectionState::Reconnecting)
        .await;
    harness.reloaded().await;
    assert_eq!(harness.state_of("light.long_table").as_deref(), Some("off"));
}

#[tokio::test]
async fn a_snapshot_that_cannot_be_read_is_tried_again() {
    let server = serve(FakeOptions::new(House::invented()).faults(Faults {
        unknown_commands: vec!["get_states".to_owned()],
        ..Faults::default()
    }))
    .await;
    let mut harness = Harness::new();
    harness.hub.configure(options(&server));

    let status = harness
        .status(|status| status.message.contains("could not be read"))
        .await;
    assert_eq!(status.state, ConnectionState::Connected);
    assert!(!status.loading);

    server.set_faults(Faults::default());
    harness.reloaded().await;
    assert_eq!(
        harness.hub.status().message,
        "Connected to Home Assistant 2026.8.0."
    );
    assert_eq!(server.connection_count(), 1);
}

#[tokio::test]
async fn the_house_loads_without_the_registries_it_cannot_read() {
    let server = serve(FakeOptions::new(House::invented()).faults(Faults {
        unknown_commands: vec!["config/device_registry/list".to_owned()],
        ..Faults::default()
    }))
    .await;
    let harness = Harness::connected(&server).await;
    assert_eq!(harness.hub.areas().len(), 6);
    let room = |id: &str| harness.hub.area_for(id).map(|area| area.name);
    assert_eq!(room("light.reading_lamp").as_deref(), Some("Library"));
    assert_eq!(room("light.star_ceiling"), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stale_snapshot_from_a_previous_client_never_lands() {
    let old = serve(House::empty().with_state(&light("light.old_house", "on"))).await;
    let new = serve(House::empty().with_state(&light("light.new_house", "on"))).await;

    // Switched at every stage of the old connection, from before it opens to after it loads.
    for frames in 0..8 {
        let harness = Harness::new();
        let seen = old.received().len();
        harness.hub.configure(options(&old));
        soon(
            "the old house",
            old.wait_until(|old| old.received().len() >= seen + frames),
        )
        .await;
        harness.hub.configure(options(&new));

        soon("the new house", async {
            while harness.state_of("light.new_house").is_none() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await;
        old.push_state(&light("light.old_house", "off"));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(
            harness.state_of("light.old_house"),
            None,
            "after {frames} frames"
        );
        assert_eq!(harness.hub.status().state, ConnectionState::Connected);
    }
}

#[tokio::test]
async fn the_callback_may_call_back_into_the_hub() {
    let server = serve(House::invented()).await;
    let (sender, mut counts) = unbounded_channel();
    let (hand_over, handed) = std::sync::mpsc::channel::<Hub>();
    let hub = Hub::new(Handle::current(), {
        let handed = std::sync::Mutex::new((handed, None));
        move |event| {
            let mut slot = handed.lock().expect("one event at a time");
            if slot.1.is_none() {
                slot.1 = slot.0.try_recv().ok();
            }
            if let (HubEvent::SnapshotReloaded, Some(hub)) = (event, &slot.1) {
                let _ = sender.send(hub.states().len());
            }
        }
    });
    hand_over
        .send(hub.clone())
        .expect("the callback is waiting");
    hub.configure(options(&server));
    assert!(
        soon("a count from the callback", counts.recv())
            .await
            .is_some_and(|count| count > 0)
    );
}

#[tokio::test]
async fn testing_a_connection_says_what_it_found() {
    let server = serve(House::invented()).await;
    let harness = Harness::new();
    let report = soon("a report", harness.hub.test_connection(options(&server)))
        .await
        .expect("a good connection");
    let count = report.entity_count;
    assert!(count > 40);
    assert_eq!(
        report.to_string(),
        format!("Connected to Fernhollow 2026.8.0 as The Keeper. {count} entities available.")
    );
    // The hub itself has nothing to do with it.
    assert_eq!(harness.hub.status().state, ConnectionState::Disconnected);
}

#[tokio::test]
async fn testing_a_bad_connection_says_why_at_once() {
    let server = serve(House::empty()).await;
    let harness = Harness::new();
    let wrong_token = options_for(&server.url(), &"x".repeat(64));
    let rejected = soon("a verdict", harness.hub.test_connection(wrong_token)).await;
    assert!(matches!(rejected, Err(HaError::Auth(_))));

    server.set_faults(Faults {
        never_greet: true,
        ..Faults::default()
    });
    let silent = ClientOptions {
        command_timeout: Duration::from_millis(100),
        ..options(&server)
    };
    let outcome = soon("a verdict", harness.hub.test_connection(silent)).await;
    assert_eq!(
        outcome.map_err(|error| error.to_string()),
        Err("Home Assistant accepted the socket but never sent a greeting.".to_owned())
    );

    let incomplete = harness
        .hub
        .test_connection(ClientOptions::new("", ""))
        .await;
    assert_eq!(
        incomplete.map_err(|error| error.to_string()),
        Err("Server address is required. Access token is required.".to_owned())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reconnect_never_undoes_a_disconnect() {
    let server = serve(House::empty()).await;
    let mut hubs = Vec::new();
    for _ in 0..200 {
        let hub = Hub::new(Handle::current(), |_| {});
        hub.configure(options(&server));
        // Whichever goes first, a disconnected hub has nothing to reconnect.
        let together = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                together.wait();
                hub.reconnect();
            });
            together.wait();
            hub.disconnect();
        });
        hubs.push(hub);
    }
    // Long enough for one that did come back to say so.
    tokio::time::sleep(Duration::from_millis(100)).await;
    for hub in hubs {
        assert_eq!(hub.status().state, ConnectionState::Disconnected);
    }
}

#[tokio::test]
async fn the_reason_for_an_outage_is_kept_until_it_is_over() {
    let server = serve(House::empty()).await;
    let mut harness = Harness::connected(&server).await;
    assert_eq!(harness.hub.status().trouble, None);

    server.set_faults(Faults {
        refuse_connections: true,
        ..Faults::default()
    });
    server.drop_connections();
    let lost = harness
        .status(|status| status.state == ConnectionState::Reconnecting)
        .await;
    assert!(lost.trouble.is_some());
    // The next attempt says what it is doing, and still knows why it has to.
    let trying = harness
        .status(|status| status.state == ConnectionState::Connecting)
        .await;
    assert_eq!(trying.trouble, lost.trouble);

    server.set_faults(Faults::default());
    harness.reloaded().await;
    assert_eq!(harness.hub.status().trouble, None);

    let wrong_token = options_for(&server.url(), &"x".repeat(64));
    harness.hub.configure(wrong_token);
    let refused = harness
        .status(|status| status.state == ConnectionState::Failed)
        .await;
    assert_eq!(refused.trouble, Some(refused.message));
}

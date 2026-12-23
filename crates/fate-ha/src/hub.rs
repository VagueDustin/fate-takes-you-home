// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The app's view of Home Assistant: one connection, one entity cache, one place that says how it
//! is going.

mod house;
mod probe;
mod snapshot;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::client::{Client, ClientEvent, ConnectionState};
use crate::domains;
use crate::error::HaError;
use crate::model::{EntityState, HistoryPoint};
use crate::options::ClientOptions;
use crate::registry::{Area, Floor, RegistryEntry};
use crate::service::ServiceCall;
use house::House;

pub use probe::TestReport;

/// How the connection is going, for the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubStatus {
    /// Where the connection is.
    pub state: ConnectionState,
    /// A sentence worth showing.
    pub message: String,
    /// Why the connection was lost or could not be made, from then until it is there again. Unlike
    /// [`message`](Self::message) it does not change with every new attempt.
    pub trouble: Option<String>,
    /// The Home Assistant version, once signed in.
    pub server_version: Option<String>,
    /// The name the user gave their home, once read.
    pub location_name: Option<String>,
    /// Whether the whole house is being read, as it is after every connect.
    pub loading: bool,
}

/// Something the app may want to redraw for.
#[derive(Debug, Clone, PartialEq)]
pub enum HubEvent {
    /// The status changed.
    Status(HubStatus),
    /// One entity changed.
    Entity {
        /// Which one.
        entity_id: String,
        /// Its new state, or `None` when it was removed.
        state: Option<Arc<EntityState>>,
    },
    /// Everything may have changed: the house was read afresh, or forgotten.
    SnapshotReloaded,
}

/// The handle everything in the app shares. Cheap to clone; nothing on it blocks.
///
/// The cache is rebuilt in full after each reconnect rather than patched. Changes during an outage
/// were never delivered, so anything less leaves tiles that lie about somebody's house.
///
/// The async methods have to run on a Tokio runtime.
#[derive(Clone)]
pub struct Hub {
    shared: Arc<Shared>,
}

struct Shared {
    runtime: Handle,
    /// Events are queued here under the state lock and delivered by one task, so they arrive in
    /// the order things happened and the callback never runs with a lock held.
    outgoing: mpsc::UnboundedSender<HubEvent>,
    state: Mutex<State>,
}

struct State {
    /// Counts configurations. An event from an older one is from a connection being discarded.
    epoch: u64,
    client: Option<Client>,
    status: HubStatus,
    house: House,
}

impl Hub {
    /// A hub with nothing configured yet.
    ///
    /// `on_event` is called on the runtime, one event at a time.
    #[must_use]
    pub fn new(runtime: Handle, on_event: impl Fn(HubEvent) + Send + Sync + 'static) -> Self {
        let (outgoing, mut events) = mpsc::unbounded_channel();
        runtime.spawn(async move {
            while let Some(event) = events.recv().await {
                on_event(event);
            }
        });

        let state = State {
            epoch: 0,
            client: None,
            status: HubStatus {
                state: ConnectionState::Disconnected,
                message: "Not configured yet.".to_owned(),
                trouble: None,
                server_version: None,
                location_name: None,
                loading: false,
            },
            house: House::default(),
        };
        Self {
            shared: Arc::new(Shared {
                runtime,
                outgoing,
                state: Mutex::new(state),
            }),
        }
    }

    // ---------------------------------------------------------------- lifecycle

    /// Connects, or reconnects with new options. The old connection closes in the background.
    pub fn configure(&self, options: ClientOptions) {
        self.connect(self.shared.lock(), options);
    }

    fn connect(&self, mut state: MutexGuard<'_, State>, options: ClientOptions) {
        state.discard_client();

        let problems = options.validate();
        if !problems.is_empty() {
            self.shared.set_status(&mut state, |status| {
                status.state = ConnectionState::Failed;
                status.message = problems.join(" ");
                status.trouble = Some(status.message.clone());
                status.loading = false;
            });
            return;
        }

        let (client, events) = Client::start(options, &self.shared.runtime);
        state.client = Some(client);
        let pump = pump(Arc::downgrade(&self.shared), state.epoch, events);
        drop(state);
        self.shared.runtime.spawn(pump);
    }

    /// Disconnects and forgets the house.
    pub fn disconnect(&self) {
        self.forget(self.shared.lock());
    }

    fn forget(&self, mut state: MutexGuard<'_, State>) {
        state.discard_client();
        state.house = House::default();
        self.shared.set_status(&mut state, |status| {
            *status = HubStatus {
                state: ConnectionState::Disconnected,
                message: "Not configured yet. Add your server address and access token in \
                          Settings."
                    .to_owned(),
                trouble: None,
                server_version: None,
                location_name: None,
                loading: false,
            };
        });
        self.shared.emit(HubEvent::SnapshotReloaded);
    }

    /// Drops the connection and starts again at once with the same options.
    pub fn reconnect(&self) {
        // Under one lock, or a disconnect in between would be undone.
        let state = self.shared.lock();
        let options = state.client.as_ref().map(|client| client.options().clone());
        if let Some(options) = options {
            self.connect(state, options);
        }
    }

    /// Closes the connection and waits for the goodbye, for when the app is on its way out.
    pub async fn shutdown(&self) {
        let client = {
            let state = self.shared.lock();
            let client = state.client.clone();
            self.forget(state);
            client
        };
        if let Some(client) = client {
            client.stop().await;
        }
    }

    // ---------------------------------------------------------------- what is known

    /// How the connection is going.
    #[must_use]
    pub fn status(&self) -> HubStatus {
        self.shared.lock().status.clone()
    }

    /// One entity.
    #[must_use]
    pub fn find(&self, entity_id: &str) -> Option<Arc<EntityState>> {
        self.shared.lock().house.find(entity_id)
    }

    /// Every entity, in no particular order.
    #[must_use]
    pub fn states(&self) -> Vec<Arc<EntityState>> {
        self.shared.lock().house.states()
    }

    /// The room an entity is in: its own if it has one, else its device's.
    #[must_use]
    pub fn area_for(&self, entity_id: &str) -> Option<Area> {
        self.shared.lock().house.area_for(entity_id).cloned()
    }

    /// The rooms.
    #[must_use]
    pub fn areas(&self) -> Vec<Area> {
        self.shared.lock().house.areas().to_vec()
    }

    /// The floors.
    #[must_use]
    pub fn floors(&self) -> Vec<Floor> {
        self.shared.lock().house.floors().to_vec()
    }

    /// The registry's record of an entity.
    #[must_use]
    pub fn registry_entry(&self, entity_id: &str) -> Option<RegistryEntry> {
        self.shared.lock().house.registry_entry(entity_id).cloned()
    }

    // ---------------------------------------------------------------- commands

    /// Asks Home Assistant to do something. [`HaError::user_message`] is worth showing as it is.
    ///
    /// # Errors
    ///
    /// When not connected, or when the server refuses or never answers.
    pub async fn execute(&self, call: ServiceCall) -> Result<(), HaError> {
        let client = self.connected().ok_or_else(HaError::not_connected)?;
        let service = format!("{}.{}", call.domain, call.service);

        client.call(&call).await.map_err(|error| {
            log::warn!("{service} failed: {error}");
            match error {
                HaError::Connection(_) => {
                    HaError::Connection("The connection dropped. Reconnecting…".to_owned())
                }
                other => other,
            }
        })
    }

    /// Turns every light off: the one whole-house action wired to buttons and hotkeys.
    ///
    /// # Errors
    ///
    /// As for [`execute`](Self::execute).
    pub async fn all_lights_off(&self) -> Result<(), HaError> {
        self.execute(ServiceCall::new(domains::LIGHT, "turn_off").on("all"))
            .await
    }

    /// One entity's readings over the last `window`, for a sparkline.
    ///
    /// Empty when disconnected, when nothing was recorded, and when the readings are not numbers:
    /// a missing sparkline is not worth interrupting anybody for.
    pub async fn history(&self, entity_id: &str, window: Duration) -> Vec<HistoryPoint> {
        let Some(client) = self.connected() else {
            return Vec::new();
        };
        let end = Timestamp::now();
        let start = SignedDuration::try_from(window)
            .ok()
            .and_then(|window| end.checked_sub(window).ok())
            .unwrap_or(Timestamp::MIN);
        client
            .numeric_history(entity_id, start, end)
            .await
            .unwrap_or_else(|error| {
                log::debug!("History for {entity_id} was unavailable: {error}");
                Vec::new()
            })
    }

    /// Tries options out on a connection of their own, leaving the hub's alone.
    ///
    /// # Errors
    ///
    /// The first thing that went wrong, without retrying.
    pub async fn test_connection(&self, options: ClientOptions) -> Result<TestReport, HaError> {
        probe::run(options, &self.shared.runtime).await
    }

    fn connected(&self) -> Option<Client> {
        let state = self.shared.lock();
        (state.status.state == ConnectionState::Connected)
            .then(|| state.client.clone())
            .flatten()
    }
}

impl State {
    /// Lets go of the client. Whatever it still has to say belongs to an older epoch.
    fn discard_client(&mut self) {
        self.epoch += 1;
        self.house.abandon_snapshot();
        if let Some(client) = self.client.take() {
            client.begin_stop();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emit(&self, event: HubEvent) {
        // Fails only when the runtime is shutting down, and then nobody is left to tell.
        let _ = self.outgoing.send(event);
    }

    /// Changes the status, announcing it when it is really different.
    fn set_status(&self, state: &mut State, change: impl FnOnce(&mut HubStatus)) {
        let before = state.status.clone();
        change(&mut state.status);
        if state.status != before {
            self.emit(HubEvent::Status(state.status.clone()));
        }
    }

    /// Takes in one client event. Returns false once the client has been replaced.
    fn receive(self: &Arc<Self>, epoch: u64, event: ClientEvent) -> bool {
        let mut state = self.lock();
        if state.epoch != epoch {
            return false;
        }
        match event {
            ClientEvent::Connection {
                state: now, detail, ..
            } => {
                let server_version = state.client.as_ref().and_then(Client::server_version);
                let reason = state.client.as_ref().and_then(Client::last_error);
                if now != ConnectionState::Connected {
                    state.house.abandon_snapshot();
                }
                self.set_status(&mut state, |status| {
                    status.state = now;
                    status.message = detail.unwrap_or_else(|| describe(now).to_owned());
                    status.server_version = server_version;
                    match now {
                        ConnectionState::Reconnecting | ConnectionState::Failed => {
                            status.trouble = reason.map(|reason| reason.user_message());
                        }
                        // Nothing is known to be better until the next attempt has succeeded.
                        ConnectionState::Connecting | ConnectionState::Authenticating => {}
                        ConnectionState::Connected | ConnectionState::Disconnected => {
                            status.trouble = None;
                        }
                    }
                    // The list of entities always follows. Saying so from the start keeps the moment
                    // before it is asked for from looking like a failure to read it.
                    status.loading = now == ConnectionState::Connected;
                });
            }
            ClientEvent::StateChanged { entity_id, new } => {
                let new = new.map(Arc::new);
                state.house.record(&entity_id, new.clone());
                self.emit(HubEvent::Entity {
                    entity_id,
                    state: new,
                });
            }
            ClientEvent::Resynchronised => {
                if let Some(client) = state.client.clone() {
                    let load = snapshot::load(Arc::downgrade(self), client, epoch);
                    self.runtime.spawn(load);
                }
            }
        }
        true
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // A snapshot waiting to retry holds a client of its own, which would keep the connection.
        self.lock().discard_client();
    }
}

/// Carries one client's events into the hub for as long as both matter.
async fn pump(hub: Weak<Shared>, epoch: u64, mut events: mpsc::UnboundedReceiver<ClientEvent>) {
    while let Some(event) = events.recv().await {
        if !hub.upgrade().is_some_and(|hub| hub.receive(epoch, event)) {
            return;
        }
    }
}

fn describe(state: ConnectionState) -> &'static str {
    match state {
        ConnectionState::Disconnected => "Disconnected.",
        ConnectionState::Connecting => "Connecting…",
        ConnectionState::Authenticating => "Authenticating…",
        ConnectionState::Connected => "Connected.",
        ConnectionState::Reconnecting => "Connection lost. Reconnecting…",
        ConnectionState::Failed => "Could not connect.",
    }
}

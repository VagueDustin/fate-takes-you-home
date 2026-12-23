// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A Home Assistant WebSocket server, faithful enough to drive the real client against.
//!
//! The interesting failures in a protocol client are in the sequencing: does it wait to be asked
//! before sending the token, does it match replies to the right command, does it come back after
//! the socket drops. None of that is reachable without something on the other end.

mod answers;

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::{AbortHandle, JoinSet};
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;

use crate::entity::Entity;
use crate::house::House;

type Hook = Box<dyn Fn(&str) -> Vec<Value> + Send + Sync>;

/// How the server introduces itself, and the house it answers for.
pub struct FakeOptions {
    house: House,
    token: String,
    version: String,
    faults: Faults,
    before_answering: Option<Hook>,
}

impl FakeOptions {
    /// The usual token and version.
    #[must_use]
    pub fn new(house: House) -> Self {
        Self {
            house,
            token: "an-invented-token-for-an-invented-house".to_owned(),
            version: "2026.8.0".to_owned(),
            faults: Faults::default(),
            before_answering: None,
        }
    }

    /// The one token that is let in.
    #[must_use]
    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.token = token.into();
        self
    }

    /// The version reported at sign-in.
    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// What goes wrong from the first connection.
    #[must_use]
    pub fn faults(mut self, faults: Faults) -> Self {
        self.faults = faults;
        self
    }

    /// Runs with each command's type before it is answered. The entities it returns are pushed as
    /// state changes, which puts them between a client's question and its reply.
    #[must_use]
    pub fn before_answering(
        mut self,
        hook: impl Fn(&str) -> Vec<Value> + Send + Sync + 'static,
    ) -> Self {
        self.before_answering = Some(Box::new(hook));
        self
    }
}

impl From<House> for FakeOptions {
    fn from(house: House) -> Self {
        Self::new(house)
    }
}

/// What the server gets wrong, and can be told to stop getting wrong.
#[derive(Debug, Clone, Default)]
pub struct Faults {
    /// Hang up before the WebSocket handshake, as a server that is still starting does.
    pub refuse_connections: bool,
    /// Complete the handshake and then say nothing.
    pub never_greet: bool,
    /// Refuse the subscription, which ends a client's attempt while the socket is still open.
    pub refuse_subscriptions: bool,
    /// Never answer a service call, as an integration that hangs leaves it.
    pub ignore_service_calls: bool,
    /// Refuse every service call with this message.
    pub refuse_service_calls_with: Option<String>,
    /// Never answer a ping, as a proxy in front of a dead server leaves it.
    pub ignore_pings: bool,
    /// Command types to answer as if from a server too old to know them.
    pub unknown_commands: Vec<String>,
}

/// The running server. Dropping it hangs up on everybody.
pub struct FakeHomeAssistant {
    shared: Arc<Shared>,
    address: SocketAddr,
    listener: AbortHandle,
}

struct Shared {
    token: String,
    version: String,
    before_answering: Option<Hook>,
    state: Mutex<State>,
    /// Ticks whenever anything a test might be waiting for has happened.
    activity: watch::Sender<()>,
}

struct State {
    house: House,
    faults: Faults,
    received: Vec<Value>,
    connections: Vec<Connection>,
    opened: usize,
    closes: usize,
}

/// One client. Dropping `outgoing` ends its task, and with it the socket.
struct Connection {
    number: usize,
    outgoing: mpsc::UnboundedSender<Message>,
    signed_in: bool,
    /// Ids belong to a connection: a reconnect rightly starts again from one.
    last_id: u64,
    subscriptions: Vec<u64>,
}

impl FakeHomeAssistant {
    /// Starts listening on a free port of this machine, reachable from nowhere else.
    ///
    /// Has to run on a Tokio runtime, and goes on using it.
    ///
    /// # Errors
    ///
    /// When no port can be had.
    pub async fn start(options: impl Into<FakeOptions>) -> io::Result<Self> {
        let options = options.into();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            token: options.token,
            version: options.version,
            before_answering: options.before_answering,
            state: Mutex::new(State {
                house: options.house,
                faults: options.faults,
                received: Vec::new(),
                connections: Vec::new(),
                opened: 0,
                closes: 0,
            }),
            activity: watch::Sender::new(()),
        });
        let accepting = tokio::spawn(accept(listener, Arc::clone(&shared)));

        Ok(Self {
            shared,
            address,
            listener: accepting.abort_handle(),
        })
    }

    /// The address to give a client.
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// The token to give a client.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.shared.token
    }

    /// The version reported at sign-in.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.shared.version
    }

    /// Every frame received and dealt with, in order.
    #[must_use]
    pub fn received(&self) -> Vec<Value> {
        self.shared.lock().received.clone()
    }

    /// How many connections have completed the WebSocket handshake.
    #[must_use]
    pub fn connection_count(&self) -> usize {
        self.shared.lock().opened
    }

    /// How many clients have said goodbye, rather than vanishing.
    #[must_use]
    pub fn closes_received(&self) -> usize {
        self.shared.lock().closes
    }

    /// Changes what goes wrong from now on.
    pub fn set_faults(&self, faults: Faults) {
        self.shared.lock().faults = faults;
    }

    /// One entity as the house has it now.
    #[must_use]
    pub fn state(&self, entity_id: &str) -> Option<Value> {
        self.shared.lock().house.state(entity_id)
    }

    /// Puts an entity in the house, or changes it, and tells every subscriber.
    pub fn push_state(&self, entity: &Value) {
        self.shared.lock().push(entity);
    }

    /// Takes an entity out of the house and tells every subscriber.
    pub fn remove_state(&self, entity_id: &str) {
        let mut state = self.shared.lock();
        state.house.entities.remove(entity_id);
        state.tell_subscribers(entity_id, &Value::Null);
    }

    /// Sends every client some text, whatever it says.
    pub fn push_raw(&self, text: &str) {
        for connection in &self.shared.lock().connections {
            connection.send(Message::text(text));
        }
    }

    /// Drops every connection without a goodbye, as a crash would.
    pub fn drop_connections(&self) {
        self.shared.lock().connections.clear();
    }

    /// Waits until `condition` holds, checking again whenever something happens here.
    ///
    /// Waits for ever if it never does, so put a timeout around it.
    pub async fn wait_until(&self, mut condition: impl FnMut(&Self) -> bool) {
        let mut activity = self.shared.activity.subscribe();
        while !condition(self) {
            if activity.changed().await.is_err() {
                return;
            }
        }
    }

    /// Waits for the first command of this type. As [`wait_until`](Self::wait_until), for ever.
    pub async fn wait_for_command(&self, kind: &str) -> Value {
        let mut found = Value::Null;
        self.wait_until(|server| {
            let received = server.received();
            match received.into_iter().find(|frame| frame["type"] == kind) {
                Some(frame) => {
                    found = frame;
                    true
                }
                None => false,
            }
        })
        .await;
        found
    }
}

impl Drop for FakeHomeAssistant {
    fn drop(&mut self) {
        self.listener.abort();
        self.shared.lock().connections.clear();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn connection(&mut self, number: usize) -> Option<&mut Connection> {
        self.connections
            .iter_mut()
            .find(|connection| connection.number == number)
    }

    fn push(&mut self, entity: &Value) {
        self.house.put(entity);
        let entity = Entity::from_json(entity);
        self.tell_subscribers(&entity.id, &entity.to_json());
    }

    fn tell_subscribers(&self, entity_id: &str, new_state: &Value) {
        for connection in &self.connections {
            for id in &connection.subscriptions {
                connection.send_json(&json!({
                    "id": id,
                    "type": "event",
                    "event": {
                        "event_type": "state_changed",
                        "origin": "LOCAL",
                        "data": {
                            "entity_id": entity_id, "old_state": null, "new_state": new_state,
                        },
                    },
                }));
            }
        }
    }
}

impl Connection {
    fn send(&self, message: Message) {
        // The client may have gone since, which is for its own task to notice.
        let _ = self.outgoing.send(message);
    }

    fn send_json(&self, frame: &Value) {
        self.send(Message::text(frame.to_string()));
    }
}

async fn accept(listener: TcpListener, shared: Arc<Shared>) {
    // Owned by this task, so that ending it ends them.
    let mut connections = JoinSet::new();
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            // Windows reports a client that hung up while still in the queue as a failure to
            // accept. That is no reason to turn the next one away, only to not spin.
            tokio::time::sleep(Duration::from_millis(10)).await;
            continue;
        };
        while connections.try_join_next().is_some() {}
        if !shared.lock().faults.refuse_connections {
            connections.spawn(serve(stream, Arc::clone(&shared)));
        }
    }
}

async fn serve(stream: TcpStream, shared: Arc<Shared>) {
    let Ok(mut socket) = accept_async(stream).await else {
        return;
    };
    let (outgoing, mut frames) = mpsc::unbounded_channel();
    let number = {
        let mut state = shared.lock();
        state.opened += 1;
        let connection = Connection {
            number: state.opened,
            outgoing,
            signed_in: false,
            last_id: 0,
            subscriptions: Vec::new(),
        };
        // Home Assistant speaks first.
        if !state.faults.never_greet {
            connection.send_json(&json!({
                "type": "auth_required", "ha_version": shared.version,
            }));
        }
        state.connections.push(connection);
        state.opened
    };
    shared.activity.send_replace(());

    loop {
        tokio::select! {
            frame = frames.recv() => {
                let Some(frame) = frame else { break };
                if socket.send(frame).await.is_err() {
                    break;
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(command) = serde_json::from_str(&text) {
                        shared.answer(number, command);
                    }
                }
                Some(Ok(Message::Close(_))) => {
                    shared.lock().closes += 1;
                    shared.activity.send_replace(());
                    // The answering goodbye is already queued inside the socket.
                    let _ = socket.flush().await;
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
        }
    }

    shared
        .lock()
        .connections
        .retain(|connection| connection.number != number);
    shared.activity.send_replace(());
}

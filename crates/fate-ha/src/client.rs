// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A supervised Home Assistant connection.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::connection::supervise;
use crate::error::HaError;
use crate::model::EntityState;
use crate::options::ClientOptions;
use crate::service::ServiceCall;

/// Where the client is in its connection's life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    /// Not started, or stopped on purpose.
    #[default]
    Disconnected,
    /// Opening the socket.
    Connecting,
    /// The socket is open and the token is being checked.
    Authenticating,
    /// Signed in.
    Connected,
    /// Waiting before the next attempt.
    Reconnecting,
    /// Stopped for a reason retrying cannot fix, such as a rejected token.
    Failed,
}

/// Something the client noticed.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientEvent {
    /// The connection moved on.
    Connection {
        /// Where it is now.
        state: ConnectionState,
        /// A sentence worth showing. Never contains the token.
        detail: Option<String>,
        /// How long until the next attempt, when reconnecting.
        retry_in: Option<Duration>,
    },
    /// An entity changed.
    StateChanged {
        /// Which one.
        entity_id: String,
        /// Its new state, or `None` when it was removed.
        new: Option<EntityState>,
    },
    /// The subscription is live. Changes during the gap before it were never delivered, so the
    /// whole state set has to be read again.
    Resynchronised,
}

/// A connection that looks after itself: it signs in, subscribes to state changes, and comes back
/// with exponential backoff for as long as a handle to it exists.
///
/// A rejected token is terminal. Retrying cannot fix it, so the client moves to
/// [`ConnectionState::Failed`] and stays there.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

struct Inner {
    link: Arc<Link>,
    /// Dropping this stops the supervisor just as sending `true` does.
    stop: watch::Sender<bool>,
    supervisor: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}

impl Client {
    /// Starts connecting. Events arrive on the receiver, in order.
    #[must_use]
    pub fn start(
        options: ClientOptions,
        runtime: &Handle,
    ) -> (Self, mpsc::UnboundedReceiver<ClientEvent>) {
        let (events, received) = mpsc::unbounded_channel();
        let (stop, stopping) = watch::channel(false);
        let link = Arc::new(Link {
            options,
            events,
            status: Mutex::default(),
        });
        let supervisor = runtime.spawn(supervise(Arc::clone(&link), stopping));

        let inner = Inner {
            link,
            stop,
            supervisor: tokio::sync::Mutex::new(Some(supervisor)),
        };
        let client = Self {
            inner: Arc::new(inner),
        };
        (client, received)
    }

    /// The options this client was started with.
    #[must_use]
    pub fn options(&self) -> &ClientOptions {
        &self.inner.link.options
    }

    /// Where the connection is now.
    #[must_use]
    pub fn state(&self) -> ConnectionState {
        self.inner.link.status().state
    }

    /// The Home Assistant version reported at the last sign-in.
    #[must_use]
    pub fn server_version(&self) -> Option<String> {
        self.inner.link.status().server_version.clone()
    }

    /// Why the last connection ended, when it did not end on purpose.
    pub(crate) fn last_error(&self) -> Option<HaError> {
        self.inner.link.status().last_error.clone()
    }

    /// Sends a command, a JSON object without its `id`, and waits for its result.
    ///
    /// Home Assistant can keep a healthy socket open while a hung integration never answers, so
    /// this gives up after the command timeout. It has to run on a Tokio runtime.
    ///
    /// # Errors
    ///
    /// When the server refuses, never answers, or is not there.
    pub async fn command(&self, command: Value) -> Result<Value, HaError> {
        let Value::Object(body) = command else {
            return Err(HaError::Command {
                code: "invalid_format".to_owned(),
                message: "A command has to be a JSON object.".to_owned(),
            });
        };

        let outbox = self
            .inner
            .link
            .status()
            .outbox
            .clone()
            .ok_or_else(HaError::not_connected)?;
        let (reply, answer) = oneshot::channel();
        outbox
            .send(Request { body, reply })
            .map_err(|_| HaError::not_connected())?;

        match timeout(self.options().command_timeout, answer).await {
            Ok(Ok(result)) => result,
            // The connection owns every unanswered request, so ending it is what fails them.
            Ok(Err(_)) => Err(HaError::Connection(
                "The connection closed before a reply arrived.".to_owned(),
            )),
            Err(_) => Err(HaError::Timeout),
        }
    }

    /// Asks Home Assistant to do something, and waits until it has.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn call(&self, call: &ServiceCall) -> Result<(), HaError> {
        self.command(call.to_command()).await.map(drop)
    }

    /// Closes the connection and waits for that to finish.
    pub async fn stop(&self) {
        self.begin_stop();
        // Held until the goodbye is over, so that everybody who asks waits for it, and left in
        // place until then in case this one is cancelled.
        let mut supervisor = self.inner.supervisor.lock().await;
        if let Some(running) = supervisor.as_mut() {
            // Only a panic can fail this, and the panic has already been reported.
            let _ = running.await;
            *supervisor = None;
            // A rejected token leaves the supervisor finished but the state at Failed.
            self.inner
                .link
                .announce(ConnectionState::Disconnected, None, None);
        }
    }

    /// Asks the connection to close, without waiting.
    pub(crate) fn begin_stop(&self) {
        self.inner.stop.send_replace(true);
    }
}

/// A command waiting to be written, and where its answer goes.
pub(crate) struct Request {
    pub body: Map<String, Value>,
    pub reply: oneshot::Sender<Result<Value, HaError>>,
}

/// What the supervisor and the handles share.
pub(crate) struct Link {
    pub options: ClientOptions,
    pub events: mpsc::UnboundedSender<ClientEvent>,
    status: Mutex<LinkStatus>,
}

#[derive(Default)]
struct LinkStatus {
    state: ConnectionState,
    server_version: Option<String>,
    outbox: Option<mpsc::UnboundedSender<Request>>,
    last_error: Option<HaError>,
}

impl Link {
    fn status(&self) -> MutexGuard<'_, LinkStatus> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets commands through, now that the server has accepted the token.
    pub fn open(&self, server_version: Option<String>) -> mpsc::UnboundedReceiver<Request> {
        let (outbox, requests) = mpsc::unbounded_channel();
        let mut status = self.status();
        status.server_version = server_version;
        status.outbox = Some(outbox);
        requests
    }

    /// Turns commands away again, remembering why.
    pub fn close(&self, reason: Option<HaError>) {
        let mut status = self.status();
        status.outbox = None;
        status.last_error = reason;
    }

    /// Moves to `state` and says so, unless there is nothing new to say.
    pub fn announce(
        &self,
        state: ConnectionState,
        detail: Option<String>,
        retry_in: Option<Duration>,
    ) {
        {
            let mut status = self.status();
            if status.state == state && detail.is_none() {
                return;
            }
            status.state = state;
        }
        self.emit(ClientEvent::Connection {
            state,
            detail,
            retry_in,
        });
    }

    /// Sends an event. Nobody listening is not a problem: commands work without it.
    pub fn emit(&self, event: ClientEvent) {
        let _ = self.events.send(event);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One connection's life, and the loop that keeps starting new ones.
//!
//! A connection is a single task that owns its socket, its command ids and every unanswered
//! request. Home Assistant refuses an id that is not greater than the last, and with one writer
//! they cannot reach the wire out of order; and when the task ends, whatever was still waiting
//! ends with it.

use std::collections::HashMap;
use std::convert::Infallible;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep, timeout_at};

use crate::client::{ClientEvent, ConnectionState, Link, Request};
use crate::error::HaError;
use crate::options::ClientOptions;
use crate::socket::Socket;
use crate::wire::Frame;

/// Connects, and connects again, until told to stop or turned away for good.
pub(crate) async fn supervise(link: Arc<Link>, mut stop: watch::Receiver<bool>) {
    let floor = link.options.reconnect_min_delay;
    let mut delay = floor;

    loop {
        let mut live = false;
        let Some(reason) = attempt(&link, &mut stop, &mut live).await else {
            break;
        };

        if let HaError::Auth(detail) = reason {
            log::warn!("Home Assistant rejected the access token; not retrying.");
            link.announce(ConnectionState::Failed, Some(detail), None);
            return;
        }
        // In the ordinary log, because it is the only record of why an outage happened.
        log::warn!("The connection was lost or never made: {reason}");

        // Going live is what ends an outage, so only that starts the next one from the floor.
        // Signing in is not enough, or a server that keeps refusing the subscription would be
        // retried at the floor for ever.
        if live {
            delay = floor;
        }
        link.announce(
            ConnectionState::Reconnecting,
            Some(format!("Retrying in {}.", describe_delay(delay))),
            Some(delay),
        );
        tokio::select! {
            () = stopped(&mut stop) => break,
            () = sleep(delay) => {}
        }
        delay = (delay * 2).min(link.options.reconnect_max_delay);
    }

    link.announce(ConnectionState::Disconnected, None, None);
}

/// Returns once the client is told to stop, or the last handle to it is gone.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopping| *stopping).await;
}

/// Runs one connection to its end. `None` means it ended because it was told to.
async fn attempt(
    link: &Link,
    stop: &mut watch::Receiver<bool>,
    live: &mut bool,
) -> Option<HaError> {
    let host = link
        .options
        .websocket_url()
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    link.announce(
        ConnectionState::Connecting,
        Some(format!("Contacting {host}…")),
        None,
    );

    let opened = tokio::select! {
        () = stopped(stop) => return None,
        opened = Socket::open(&link.options) => opened,
    };
    let mut socket = match opened {
        Ok(socket) => socket,
        Err(reason) => {
            let reason = without_token(reason, &link.options);
            link.close(Some(reason.clone()));
            return Some(reason);
        }
    };

    let ending = tokio::select! {
        () = stopped(stop) => None,
        Err(reason) = converse(link, &mut socket, live) => {
            Some(without_token(reason, &link.options))
        }
    };
    // Before the goodbye, which can take a moment: a command sent into it would only time out.
    link.close(ending.clone());
    socket.close().await;
    ending
}

/// Takes the token out of a reason, which is shown and logged. Some of the words in one are the
/// server's, or those of whatever answered in its place, and it has just been sent the token.
fn without_token(reason: HaError, options: &ClientOptions) -> HaError {
    let token = options.access_token.expose();
    let clean = |text: String| {
        if token.is_empty() {
            text
        } else {
            text.replace(token, "(token)")
        }
    };
    match reason {
        HaError::Auth(text) => HaError::Auth(clean(text)),
        HaError::Connection(text) => HaError::Connection(clean(text)),
        HaError::Command { code, message } => HaError::Command {
            code: clean(code),
            message: clean(message),
        },
        HaError::Timeout => HaError::Timeout,
    }
}

/// Signs in, subscribes, then answers commands and relays events until something goes wrong.
async fn converse(
    link: &Link,
    socket: &mut Socket,
    live: &mut bool,
) -> Result<Infallible, HaError> {
    let options = &link.options;
    link.announce(
        ConnectionState::Authenticating,
        Some("Presenting access token…".to_owned()),
        None,
    );
    let version = authenticate(socket, options).await?;
    let connected = describe_connected(version.as_deref());
    let mut requests = link.open(version);
    link.announce(ConnectionState::Connected, Some(connected), None);

    let mut session = Session {
        socket,
        last_id: 0,
        waiting: HashMap::new(),
    };
    let subscription = json!({ "type": "subscribe_events", "event_type": "state_changed" });
    let mut watch = Watch::Subscription(session.send(object(subscription)).await?);
    let mut alarm = pin!(sleep(options.command_timeout));

    loop {
        tokio::select! {
            frame = session.socket.receive() => {
                let frame = frame?;
                match frame.kind.as_str() {
                    "result" | "pong" if watch.awaits(&frame) => {
                        if let Watch::Subscription(_) = watch {
                            frame.into_reply()?;
                            *live = true;
                            link.emit(ClientEvent::Resynchronised);
                        }
                        watch = Watch::Resting;
                        alarm.as_mut().reset(Instant::now() + options.ping_interval);
                    }
                    "result" | "pong" => session.answer(frame),
                    "event" => relay(link, frame),
                    other => log::debug!("Ignoring unsolicited '{other}' frame."),
                }
            }
            Some(request) = requests.recv() => session.ask(request).await?,
            () = &mut alarm => match watch {
                Watch::Subscription(_) => return Err(HaError::Timeout),
                Watch::Resting => {
                    session.forget_abandoned();
                    watch = Watch::Pong(session.send(object(json!({ "type": "ping" }))).await?);
                    alarm.as_mut().reset(Instant::now() + options.command_timeout);
                }
                // The TCP connection can stay open long after the server is gone.
                Watch::Pong(_) => {
                    return Err(HaError::Connection(
                        "Home Assistant stopped answering keepalive pings.".to_owned(),
                    ));
                }
            },
        }
    }
}

/// What the connection's one alarm is timing.
///
/// The ping is an ordinary command rather than a WebSocket ping, because Home Assistant itself
/// answers it. A protocol ping would be answered by a proxy in front of a dead server.
#[derive(Clone, Copy)]
enum Watch {
    /// The reply to the subscription, with its id.
    Subscription(u64),
    /// The rest before the next ping.
    Resting,
    /// The reply to a ping, with its id.
    Pong(u64),
}

impl Watch {
    fn awaits(self, frame: &Frame) -> bool {
        match self {
            Self::Subscription(id) | Self::Pong(id) => frame.id == Some(id),
            Self::Resting => false,
        }
    }
}

/// The commands under way on one connection.
struct Session<'a> {
    socket: &'a mut Socket,
    last_id: u64,
    waiting: HashMap<u64, oneshot::Sender<Result<Value, HaError>>>,
}

impl Session<'_> {
    async fn send(&mut self, mut body: Map<String, Value>) -> Result<u64, HaError> {
        self.last_id += 1;
        body.insert("id".to_owned(), self.last_id.into());
        self.socket.send(&Value::Object(body)).await?;
        Ok(self.last_id)
    }

    async fn ask(&mut self, request: Request) -> Result<(), HaError> {
        // Somebody who has already been told it timed out should not find it happened after all.
        if request.reply.is_closed() {
            return Ok(());
        }
        let id = self.send(request.body).await?;
        self.waiting.insert(id, request.reply);
        Ok(())
    }

    fn answer(&mut self, frame: Frame) {
        if let Some(reply) = frame.id.and_then(|id| self.waiting.remove(&id)) {
            // The asker may have given up, which is its own business.
            let _ = reply.send(frame.into_reply());
        }
    }

    /// Drops the requests whose askers gave up, which an answer that never comes would leave here.
    fn forget_abandoned(&mut self) {
        self.waiting.retain(|_, reply| !reply.is_closed());
    }
}

/// Waits for the server to introduce itself, which Home Assistant does before it is told
/// anything.
pub(crate) async fn greet(socket: &mut Socket, deadline: Instant) -> Result<Frame, HaError> {
    let greeting = timeout_at(deadline, socket.receive()).await.map_err(|_| {
        HaError::Connection(
            "Home Assistant accepted the socket but never sent a greeting.".to_owned(),
        )
    })??;
    if greeting.kind != "auth_required" {
        // Some proxies complete the upgrade and then speak nonsense.
        return Err(HaError::Connection(format!(
            "Expected an authentication challenge but received '{}'. Check that the address \
             points at Home Assistant itself and not a proxy error page.",
            greeting.kind
        )));
    }
    Ok(greeting)
}

/// Exchanges the token for a session, returning the server's version.
///
/// The server speaks first, and the token is not sent until it has asked.
async fn authenticate(
    socket: &mut Socket,
    options: &ClientOptions,
) -> Result<Option<String>, HaError> {
    let deadline = Instant::now() + options.command_timeout;
    let failure = |message: &str| HaError::Connection(message.to_owned());

    greet(socket, deadline).await?;

    let token = options.access_token.expose();
    socket
        .send(&json!({ "type": "auth", "access_token": token }))
        .await?;

    let verdict = timeout_at(deadline, socket.receive())
        .await
        .map_err(|_| failure("Home Assistant never answered the authentication attempt."))??;
    match verdict.kind.as_str() {
        "auth_ok" => Ok(verdict.ha_version),
        "auth_invalid" => Err(HaError::Auth(
            match verdict.message.filter(|detail| !detail.is_empty()) {
                Some(detail) => format!("Home Assistant rejected the access token: {detail}"),
                None => "Home Assistant rejected the access token. Generate a new Long-Lived \
                         Access Token from your profile page and paste it again."
                    .to_owned(),
            },
        )),
        other => Err(HaError::Connection(format!(
            "Unexpected reply during authentication: '{other}'."
        ))),
    }
}

fn relay(link: &Link, frame: Frame) {
    if let Some(change) = frame.event.and_then(|event| event.into_state_change()) {
        link.emit(ClientEvent::StateChanged {
            entity_id: change.entity_id,
            new: change.new_state,
        });
    }
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(body) => body,
        _ => Map::new(),
    }
}

/// The status line while everything is well.
pub(crate) fn describe_connected(version: Option<&str>) -> String {
    let version = version.unwrap_or("(unknown version)");
    format!("Connected to Home Assistant {version}.")
}

fn describe_delay(delay: Duration) -> String {
    let seconds = delay.as_secs_f64();
    if seconds < 60.0 {
        format!("{}s", seconds.round())
    } else {
        format!("{}m", (seconds / 60.0).round())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_repeats_the_token_does_not_get_it_shown() {
        let token = "t".repeat(64);
        let options = ClientOptions::new("http://192.0.2.10:8123", token.as_str());
        for reason in [
            HaError::Auth(format!("Invalid token: {token}")),
            HaError::Connection(format!("Closed (1008): {token}")),
            HaError::Command {
                code: token.clone(),
                message: format!("No such token {token}"),
            },
        ] {
            let shown = without_token(reason, &options).to_string();
            assert!(!shown.contains(&token), "{shown}");
            assert!(shown.contains("(token)"), "{shown}");
        }
    }

    #[test]
    fn a_long_delay_is_described_in_minutes() {
        assert_eq!(describe_delay(Duration::from_secs(2)), "2s");
        assert_eq!(describe_delay(Duration::from_secs(59)), "59s");
        assert_eq!(describe_delay(Duration::from_secs(120)), "2m");
    }
}

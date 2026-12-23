// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Opening, reading and closing the WebSocket.

use std::net::IpAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::ServerName;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};
use url::{Host, Url};

use crate::error::HaError;
use crate::options::ClientOptions;
use crate::tls;
use crate::wire::Frame;

/// A big house's registry arrives as one frame, and the library's 16 MiB default would refuse it.
const LARGEST_FRAME: usize = 64 * 1024 * 1024;

/// The longest to wait for the server to say goodbye back.
const CLOSE_PATIENCE: Duration = Duration::from_secs(3);

/// The bytes under the WebSocket, encrypted or not.
trait Transport: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Transport for T {}

/// An open WebSocket speaking Home Assistant's JSON frames.
pub(crate) struct Socket {
    stream: WebSocketStream<Box<dyn Transport>>,
    patience: Duration,
}

impl Socket {
    /// Connects, giving up after the command timeout.
    pub async fn open(options: &ClientOptions) -> Result<Self, HaError> {
        let url = options
            .websocket_url()
            .map_err(|error| HaError::Connection(unreachable(&error)))?;

        let stream = timeout(options.command_timeout, handshake(options, &url))
            .await
            .map_err(|_| {
                HaError::Connection(format!(
                    "Timed out connecting to {}. Is Home Assistant reachable from this PC?",
                    url.host_str().unwrap_or_default()
                ))
            })??;

        Ok(Self {
            stream,
            patience: options.command_timeout,
        })
    }

    /// Writes one frame. A write that cannot finish means the connection is dead.
    pub async fn send(&mut self, frame: &Value) -> Result<(), HaError> {
        let message = Message::text(frame.to_string());
        match timeout(self.patience, self.stream.send(message)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                log::debug!("Could not write to the socket: {error}");
                Err(HaError::Connection(
                    "Failed to send to Home Assistant.".to_owned(),
                ))
            }
            Err(_) => Err(HaError::Connection(
                "Failed to send to Home Assistant.".to_owned(),
            )),
        }
    }

    /// The next frame that can be read. Safe to drop and call again.
    ///
    /// One malformed frame should not kill an otherwise working connection, so those are skipped.
    pub async fn receive(&mut self) -> Result<Frame, HaError> {
        loop {
            let message = match self.stream.next().await {
                Some(Ok(message)) => message,
                Some(Err(error)) => {
                    log::debug!("The socket failed: {error}");
                    return Err(dropped());
                }
                None => return Err(dropped()),
            };

            match message {
                Message::Text(text) => match serde_json::from_str(&text) {
                    Ok(frame) => return Ok(frame),
                    Err(error) => {
                        log::warn!("Discarded an unparseable frame from Home Assistant: {error}");
                    }
                },
                Message::Close(Some(frame)) => {
                    return Err(HaError::Connection(format!(
                        "Home Assistant closed the connection ({}): {}",
                        frame.code, frame.reason
                    )));
                }
                Message::Close(None) => {
                    return Err(HaError::Connection(
                        "Home Assistant closed the connection.".to_owned(),
                    ));
                }
                _ => {}
            }
        }
    }

    /// Says goodbye and waits a moment for the answer. The socket is being discarded either way.
    pub async fn close(mut self) {
        let goodbye = CloseFrame {
            code: CloseCode::Normal,
            reason: "Client shutting down".into(),
        };
        let polite = async {
            self.stream.close(Some(goodbye)).await?;
            while let Some(message) = self.stream.next().await {
                message?;
            }
            Ok::<(), WsError>(())
        };
        let _ = timeout(CLOSE_PATIENCE.min(self.patience), polite).await;
    }
}

async fn handshake(
    options: &ClientOptions,
    url: &Url,
) -> Result<WebSocketStream<Box<dyn Transport>>, HaError> {
    let unreachable = |error: &dyn std::fmt::Display| HaError::Connection(unreachable(error));

    let host = url
        .host()
        .ok_or_else(|| unreachable(&url::ParseError::EmptyHost))?;
    let port = url.port_or_known_default().unwrap_or(80);
    let tcp = match host {
        Host::Domain(name) => TcpStream::connect((name, port)).await,
        Host::Ipv4(address) => TcpStream::connect((address, port)).await,
        Host::Ipv6(address) => TcpStream::connect((address, port)).await,
    }
    .map_err(|error| unreachable(&error))?;
    // A tap is one tiny frame, and holding it back to fill a packet is latency somebody can feel.
    if let Err(error) = tcp.set_nodelay(true) {
        log::debug!("Could not turn off send coalescing: {error}");
    }

    let transport: Box<dyn Transport> = if url.scheme() == "wss" {
        let name = match host {
            Host::Domain(name) => {
                ServerName::try_from(name.to_owned()).map_err(|error| unreachable(&error))?
            }
            Host::Ipv4(address) => ServerName::from(IpAddr::V4(address)),
            Host::Ipv6(address) => ServerName::from(IpAddr::V6(address)),
        };
        let config = tls::client_config(options.allow_invalid_certificate)
            .map_err(|error| unreachable(&error))?;
        let encrypted = TlsConnector::from(config)
            .connect(name, tcp)
            .await
            .map_err(|error| unreachable(&error))?;
        Box::new(encrypted)
    } else {
        Box::new(tcp)
    };

    let config = WebSocketConfig::default()
        .max_message_size(Some(LARGEST_FRAME))
        .max_frame_size(Some(LARGEST_FRAME));
    client_async_with_config(url.as_str(), transport, Some(config))
        .await
        .map(|(stream, _)| stream)
        .map_err(|error| HaError::Connection(describe_refused_upgrade(&error)))
}

fn describe_refused_upgrade(error: &WsError) -> String {
    use tokio_tungstenite::tungstenite::error::ProtocolError;

    match error {
        WsError::Http(_)
        | WsError::HttpFormat(_)
        | WsError::Protocol(ProtocolError::HttparseError(_)) => {
            "That address answered, but not with a WebSocket. Check the port and any reverse proxy."
                .to_owned()
        }
        WsError::Protocol(
            ProtocolError::MissingConnectionUpgradeHeader
            | ProtocolError::MissingUpgradeWebSocketHeader
            | ProtocolError::SecWebSocketAcceptKeyMismatch,
        ) => "The server refused the WebSocket upgrade. A proxy in front of Home Assistant may be \
              stripping the upgrade headers."
            .to_owned(),
        other => unreachable(other),
    }
}

fn unreachable(error: &(impl std::fmt::Display + ?Sized)) -> String {
    format!("Could not reach Home Assistant: {error}")
}

fn dropped() -> HaError {
    HaError::Connection("The connection to Home Assistant dropped.".to_owned())
}

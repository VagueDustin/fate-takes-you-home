// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What can go wrong between the app and the house.

use thiserror::Error;

/// A failure, worded for the person reading it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HaError {
    /// The server rejected the access token. Retrying will not help.
    #[error("{0}")]
    Auth(String),
    /// The server understood the command and refused it.
    #[error("Home Assistant refused the request ({code}): {message}")]
    Command {
        /// Home Assistant's own code, for example `service_not_found`.
        code: String,
        /// Home Assistant's own wording.
        message: String,
    },
    /// The socket dropped, or was never open.
    #[error("{0}")]
    Connection(String),
    /// The server never answered.
    #[error("Timed out waiting for Home Assistant.")]
    Timeout,
}

impl HaError {
    /// The message for a toast or a tile.
    ///
    /// A refusal is the server's own sentence and nothing around it: it already says exactly what
    /// is missing, and the code in front of it helps nobody holding a mouse.
    #[must_use]
    pub fn user_message(&self) -> String {
        match self {
            Self::Command { message, .. } => message.clone(),
            other => other.to_string(),
        }
    }

    pub(crate) fn not_connected() -> Self {
        Self::Connection("Not connected to Home Assistant.".to_owned())
    }
}

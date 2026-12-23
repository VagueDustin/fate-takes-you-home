// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The frames Home Assistant sends.

use serde::Deserialize;
use serde_json::Value;

use crate::error::HaError;
use crate::model::EntityState;

/// Every inbound frame, with whichever of these fields its type uses.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Frame {
    pub id: Option<u64>,
    #[serde(rename = "type")]
    pub kind: String,
    success: Option<bool>,
    result: Value,
    error: Option<Refusal>,
    pub event: Option<Event>,
    pub ha_version: Option<String>,
    pub message: Option<String>,
}

impl Frame {
    /// The reply this frame carries.
    pub fn into_reply(self) -> Result<Value, HaError> {
        if self.success == Some(false) {
            return Err(self.error.unwrap_or_default().into());
        }
        Ok(self.result)
    }
}

/// Why a command was refused.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Refusal {
    code: Value,
    message: Option<String>,
}

impl From<Refusal> for HaError {
    fn from(refusal: Refusal) -> Self {
        Self::Command {
            code: match refusal.code {
                Value::String(code) => code,
                // Older servers number their errors.
                Value::Number(code) => code.to_string(),
                _ => "unknown".to_owned(),
            },
            message: refusal
                .message
                .unwrap_or_else(|| "No detail supplied.".to_owned()),
        }
    }
}

/// Something that happened in the house.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Event {
    event_type: String,
    data: Value,
}

impl Event {
    /// The state change this event reports, when it is one that can be read.
    pub fn into_state_change(self) -> Option<StateChange> {
        if self.event_type != "state_changed" {
            return None;
        }
        match serde_json::from_value::<StateChange>(self.data) {
            Ok(change) if !change.entity_id.is_empty() => Some(change),
            Ok(_) => None,
            Err(error) => {
                log::debug!("Discarded an unparseable event payload: {error}");
                None
            }
        }
    }
}

/// The payload of a `state_changed` event. No new state means the entity was removed.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct StateChange {
    pub entity_id: String,
    pub new_state: Option<EntityState>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn frame(value: Value) -> Frame {
        serde_json::from_value(value).expect("a well-formed frame")
    }

    #[test]
    fn a_refusal_keeps_its_code_however_it_is_written() {
        for (code, expected) in [
            (json!("not_found"), "not_found"),
            (json!(3), "3"),
            (json!(null), "unknown"),
        ] {
            let reply = frame(json!({
                "id": 1, "type": "result", "success": false,
                "error": { "code": code, "message": "No." },
            }))
            .into_reply();
            assert_eq!(
                reply,
                Err(HaError::Command {
                    code: expected.to_owned(),
                    message: "No.".to_owned(),
                })
            );
        }
    }

    #[test]
    fn a_refusal_without_detail_says_so() {
        let error = frame(json!({ "id": 1, "type": "result", "success": false }))
            .into_reply()
            .expect_err("a refusal");
        assert_eq!(error.user_message(), "No detail supplied.");
        assert_eq!(
            error.to_string(),
            "Home Assistant refused the request (unknown): No detail supplied."
        );
    }

    #[test]
    fn only_a_readable_state_change_is_one() {
        let change = |event: Value| {
            serde_json::from_value::<Event>(event)
                .expect("a well-formed event")
                .into_state_change()
        };
        assert!(change(json!({ "event_type": "call_service", "data": {} })).is_none());
        assert!(change(json!({ "event_type": "state_changed", "data": {} })).is_none());
        assert!(change(json!({ "event_type": "state_changed", "data": 4 })).is_none());
        let removed = change(json!({
            "event_type": "state_changed",
            "data": { "entity_id": "light.gone", "new_state": null },
        }));
        assert!(removed.is_some_and(|change| change.new_state.is_none()));
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the server says to each command.

use jiff::Timestamp;
use serde_json::{Map, Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::{Shared, State};
use crate::services::Refusal;

/// `None` is no answer at all.
type Reply = Option<Result<Value, Refusal>>;

impl Shared {
    /// Deals with one frame from one client, then records it.
    ///
    /// Recorded last, so that a test which has seen a command arrive can count on whatever it set
    /// up, a subscription above all.
    pub(super) fn answer(&self, number: usize, command: Value) {
        let kind = command["type"].as_str().unwrap_or_default();
        let mut state = self.lock();

        if kind == "auth" {
            self.check_token(&mut state, number, &command);
        } else if let Some(id) = state.admit(number, &command) {
            if let Some(hook) = &self.before_answering {
                for entity in hook(kind) {
                    state.push(&entity);
                }
            }
            let reply = self.reply_to(&mut state, number, id, kind, &command);
            if let (Some(reply), Some(connection)) = (reply, state.connection(number)) {
                connection.send_json(&match reply {
                    Ok(Value::String(pong)) if pong == "pong" => json!({ "id": id, "type": pong }),
                    Ok(result) => {
                        json!({ "id": id, "type": "result", "success": true, "result": result })
                    }
                    Err(refusal) => refused(id, &refusal),
                });
            }
        }

        state.received.push(command);
        drop(state);
        self.activity.send_replace(());
    }

    fn check_token(&self, state: &mut State, number: usize, command: &Value) {
        let Some(connection) = state.connection(number) else {
            return;
        };
        if command["access_token"] == self.token.as_str() {
            connection.signed_in = true;
            connection.send_json(&json!({ "type": "auth_ok", "ha_version": self.version }));
        } else {
            connection.send_json(&json!({
                "type": "auth_invalid", "message": "Invalid access token",
            }));
            connection.send(Message::Close(None));
        }
    }

    fn reply_to(
        &self,
        state: &mut State,
        number: usize,
        id: u64,
        kind: &str,
        command: &Value,
    ) -> Reply {
        let State { house, faults, .. } = state;
        if faults
            .unknown_commands
            .iter()
            .any(|unknown| unknown == kind)
        {
            return Some(Err(unknown_command(kind)));
        }

        Some(Ok(match kind {
            "ping" if faults.ignore_pings => return None,
            "ping" => json!("pong"),
            "subscribe_events" if faults.refuse_subscriptions => {
                return Some(Err(Refusal {
                    code: "unauthorized",
                    message: "Unauthorized".to_owned(),
                }));
            }
            "subscribe_events" => {
                if matches!(command["event_type"].as_str(), None | Some("state_changed"))
                    && let Some(connection) = state.connection(number)
                {
                    connection.subscriptions.push(id);
                }
                Value::Null
            }
            "call_service" => return state.call_service(command),
            "get_states" => house.states().into(),
            "get_config" => json!({ "location_name": house.name, "version": self.version }),
            "auth/current_user" => {
                json!({ "id": "keeper", "name": "The Keeper", "is_admin": true })
            }
            "config/area_registry/list" => house.areas.clone().into(),
            "config/floor_registry/list" => house.floors.clone().into(),
            "config/device_registry/list" => house.devices.clone().into(),
            "config/entity_registry/list" => house.registry.clone().into(),
            "history/history_during_period" => {
                let time = |key: &str| command[key].as_str()?.parse::<Timestamp>().ok();
                let end = time("end_time").unwrap_or_else(Timestamp::now);
                let start = time("start_time").unwrap_or(end);
                house.history(&strings(&command["entity_ids"]), start, end)
            }
            _ => return Some(Err(unknown_command(kind))),
        }))
    }
}

impl State {
    /// Returns the command's id, or refuses it as Home Assistant would.
    ///
    /// An id has to be greater than the last on its connection. A client that lets two sends race
    /// can hand ids out in order and still write them out of order, which passes against anything
    /// more forgiving than this and fails against a real house.
    fn admit(&mut self, number: usize, command: &Value) -> Option<u64> {
        let connection = self.connection(number)?;
        if !connection.signed_in {
            connection.send_json(&json!({
                "type": "auth_invalid", "message": "Auth message incorrectly formatted",
            }));
            return None;
        }
        let id = command["id"].as_u64().unwrap_or(0);
        if id <= connection.last_id {
            let refusal = Refusal {
                code: "id_reuse",
                message: "Identifier values have to increase.".to_owned(),
            };
            connection.send_json(&refused(id, &refusal));
            return None;
        }
        connection.last_id = id;
        Some(id)
    }

    fn call_service(&mut self, command: &Value) -> Reply {
        if self.faults.ignore_service_calls {
            return None;
        }
        if let Some(message) = self.faults.refuse_service_calls_with.clone() {
            return Some(Err(Refusal {
                code: "service_not_found",
                message,
            }));
        }

        let nothing = Map::new();
        let data = command["service_data"].as_object().unwrap_or(&nothing);
        let mut entity_ids = strings(&command["target"]["entity_id"]);
        // The older place for them, which still works.
        entity_ids.extend(data.get("entity_id").map(strings).unwrap_or_default());

        let outcome = self.house.call(
            command["domain"].as_str().unwrap_or_default(),
            command["service"].as_str().unwrap_or_default(),
            &entity_ids,
            data,
        );
        // The changes go out before the reply, as they do from a service that waits for its
        // devices.
        Some(outcome.map(|changes| {
            for change in changes {
                let entity_id = change["entity_id"].as_str().unwrap_or_default();
                self.tell_subscribers(entity_id, &change);
            }
            json!({ "context": { "id": "invented" }, "response": null })
        }))
    }
}

/// One string, or a list of them.
fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(one) => vec![one],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn refused(id: u64, refusal: &Refusal) -> Value {
    json!({
        "id": id, "type": "result", "success": false,
        "error": { "code": refusal.code, "message": refusal.message },
    })
}

fn unknown_command(kind: &str) -> Refusal {
    Refusal {
        code: "unknown_command",
        message: format!("Unknown command {kind}"),
    }
}

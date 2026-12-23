// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The questions the app asks, with typed answers.

use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::client::Client;
use crate::error::HaError;
use crate::model::{EntityState, HistoryPoint, parse_finite};
use crate::registry::{Area, Device, Floor, RegistryEntry, ServerConfig};

impl Client {
    /// Every entity's state.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command), as for all of these.
    pub async fn get_states(&self) -> Result<Vec<EntityState>, HaError> {
        self.list("get_states").await
    }

    /// The server's name and version.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn get_config(&self) -> Result<ServerConfig, HaError> {
        let reply = self.command(json!({ "type": "get_config" })).await?;
        Ok(serde_json::from_value(reply).unwrap_or_default())
    }

    /// The rooms.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn areas(&self) -> Result<Vec<Area>, HaError> {
        self.list("config/area_registry/list").await
    }

    /// The floors, or none from a server too old to have them: they arrived in 2024.4.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn floors(&self) -> Result<Vec<Floor>, HaError> {
        match self.list("config/floor_registry/list").await {
            Err(HaError::Command { code, .. })
                if matches!(code.as_str(), "unknown_command" | "not_found") =>
            {
                Ok(Vec::new())
            }
            answer => answer,
        }
    }

    /// The devices.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn devices(&self) -> Result<Vec<Device>, HaError> {
        self.list("config/device_registry/list").await
    }

    /// The registry's record of every entity.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn entity_registry(&self) -> Result<Vec<RegistryEntry>, HaError> {
        self.list("config/entity_registry/list").await
    }

    /// One entity's recorded readings between two moments, oldest first.
    ///
    /// # Errors
    ///
    /// As for [`command`](Self::command).
    pub async fn numeric_history(
        &self,
        entity_id: &str,
        start: Timestamp,
        end: Timestamp,
    ) -> Result<Vec<HistoryPoint>, HaError> {
        let reply = self
            .command(json!({
                "type": "history/history_during_period",
                "start_time": start.to_string(),
                "end_time": end.to_string(),
                "entity_ids": [entity_id],
                "minimal_response": true,
                "no_attributes": true,
            }))
            .await?;
        Ok(parse_numeric_history(&reply, entity_id))
    }

    /// The name of the account behind the token.
    pub(crate) async fn current_user_name(&self) -> Result<Option<String>, HaError> {
        let reply = self.command(json!({ "type": "auth/current_user" })).await?;
        Ok(reply.get("name").and_then(Value::as_str).map(str::to_owned))
    }

    async fn list<T: DeserializeOwned>(&self, kind: &str) -> Result<Vec<T>, HaError> {
        let reply = self.command(json!({ "type": kind })).await?;
        Ok(read_list(reply, kind))
    }
}

/// Reads what can be read. One integration's malformed entry should not cost the whole house.
fn read_list<T: DeserializeOwned>(reply: Value, kind: &str) -> Vec<T> {
    let Value::Array(items) = reply else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            serde_json::from_value(item)
                .inspect_err(|error| log::debug!("Skipped an unreadable {kind} entry: {error}"))
                .ok()
        })
        .collect()
}

/// Reads the readings out of a history reply.
///
/// Rows come compressed as `{"s": state, "lu": epoch seconds}`, except that the first sometimes
/// has the long keys instead. A row that is not a number is skipped, because the caller is drawing
/// a line and a line through "unavailable" is nonsense.
#[must_use]
pub fn parse_numeric_history(reply: &Value, entity_id: &str) -> Vec<HistoryPoint> {
    let Some(Value::Array(rows)) = reply.get(entity_id) else {
        return Vec::new();
    };
    rows.iter().filter_map(read_history_row).collect()
}

fn read_history_row(row: &Value) -> Option<HistoryPoint> {
    let state = row.get("s").or_else(|| row.get("state"))?.as_str()?;
    let value = parse_finite(state)?;

    let written_out = |key: &str| {
        row.get(key)
            .and_then(|time| Timestamp::deserialize(time).ok())
    };
    let time = match row.get("lu").and_then(Value::as_f64) {
        #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
        Some(seconds) => Timestamp::from_microsecond((seconds * 1e6).round() as i64).ok()?,
        None => written_out("last_updated").or_else(|| written_out("last_changed"))?,
    };
    Some(HistoryPoint { time, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_history_rows_parse_and_non_numbers_are_skipped() {
        let reply = json!({
            "sensor.temp": [
                { "state": "20.5", "last_updated": "2026-08-24T00:00:00+00:00" },
                { "s": "21.0", "lu": 1_787_875_200.5 },
                { "s": "unavailable", "lu": 1_787_878_800 },
                { "s": "nan", "lu": 1_787_878_900 },
                { "s": 4, "lu": 1_787_879_000 },
                "not a row",
                { "s": "21.5", "lu": 1_787_882_400 },
                { "state": "22", "last_changed": "2026-08-29T00:00:00+00:00" },
                { "s": "23" },
            ],
        });
        let points = parse_numeric_history(&reply, "sensor.temp");
        let values: Vec<f64> = points.iter().map(|point| point.value).collect();
        assert_eq!(values, [20.5, 21.0, 21.5, 22.0]);
        assert!(points.is_sorted_by_key(|point| point.time));
        assert_eq!(points[1].time.as_millisecond(), 1_787_875_200_500);
    }

    #[test]
    fn history_for_an_absent_entity_is_empty() {
        assert!(parse_numeric_history(&Value::Null, "sensor.none").is_empty());
        assert!(parse_numeric_history(&json!({}), "sensor.none").is_empty());
    }

    #[test]
    fn one_malformed_entry_does_not_lose_the_list() {
        let reply = json!([
            { "entity_id": "light.a", "state": "on" },
            { "entity_id": ["light.b"] },
            { "entity_id": "light.c", "state": "off" },
        ]);
        let states: Vec<EntityState> = read_list(reply, "get_states");
        assert_eq!(states.len(), 2);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Readings that were never taken.

use std::f64::consts::TAU;

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

use crate::entity::Entity;

const DAY: f64 = 86_400.0;
const SHORTEST_STEP: i64 = 600;
const MOST_ROWS: i64 = 300;

/// How a kind of reading moves over a day.
struct Habit {
    /// How far it swings either side of its middle between day and night.
    swing: f64,
    /// How much it wobbles over an hour or so.
    ripple: f64,
    /// How much it climbs, or runs down, in an hour.
    drift: f64,
    /// What it never goes below.
    floor: f64,
}

/// The rows a recorder would hold for this entity, compressed, oldest first.
///
/// Made from the entity's name and the clock alone, so the same question always gets the same
/// answer. The line is drawn backwards from the reading on show, and so always ends at it.
pub(crate) fn rows(entity: &Entity, start: Timestamp, end: Timestamp) -> Vec<Value> {
    let Ok(now) = entity.state.parse::<f64>() else {
        return Vec::new();
    };
    let (first, last) = (start.as_second(), end.as_second());
    if first >= last || !now.is_finite() {
        return Vec::new();
    }

    let habit = habit(entity.text("device_class"), now);
    let phase = phase(&entity.id);
    let decimals = entity
        .state
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let step = SHORTEST_STEP.max((last - first) / MOST_ROWS);
    let at_end = habit.offset(end, phase);

    (first..last)
        .step_by(usize::try_from(step).unwrap_or(1))
        .chain([last])
        .filter_map(|second| {
            let time = Timestamp::from_second(second).ok()?;
            let hours_ago = end.duration_since(time).as_secs_f64() / 3600.0;
            let offset = habit.offset(time, phase) - at_end - habit.drift * hours_ago;
            let value = (now + offset).max(habit.floor.min(now));
            Some(json!({ "s": format!("{value:.decimals$}"), "lu": second }))
        })
        .collect()
}

impl Habit {
    fn offset(&self, time: Timestamp, phase: f64) -> f64 {
        let seconds = time.duration_since(Timestamp::UNIX_EPOCH).as_secs_f64();
        let turns = |period: f64, phase: f64| (TAU * (seconds / period + phase)).sin();
        self.swing * turns(DAY, phase)
            + self.ripple * (turns(5400.0, phase * 3.0) + 0.5 * turns(2300.0, phase * 7.0))
    }
}

fn habit(device_class: Option<&str>, now: f64) -> Habit {
    let (swing, ripple, drift, floor) = match device_class {
        Some("temperature") => (1.8, 0.15, 0.0, -50.0),
        Some("humidity") => (6.0, 0.8, 0.0, 0.0),
        Some("power") => (now * 0.4, now * 0.25, 0.0, 0.0),
        Some("energy") => (0.0, 0.0, 0.35, 0.0),
        Some("illuminance") => (now * 0.9, now * 0.08, 0.0, 0.0),
        Some("battery") => (0.0, 0.0, -0.02, 0.0),
        Some("carbon_dioxide") => (140.0, 30.0, 0.0, 400.0),
        _ => (now.abs() * 0.08, now.abs() * 0.02, 0.0, f64::MIN),
    };
    Habit {
        swing,
        ripple,
        drift,
        floor,
    }
}

/// Where in its day an entity starts, so that two thermometers do not draw the same line.
fn phase(entity_id: &str) -> f64 {
    let hash = entity_id.bytes().fold(0_u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(byte.into())
    });
    f64::from(hash % 1000) / 1000.0
}

/// How long ago something last happened, spread out so the house does not look switched on all
/// at once.
pub(crate) fn invented_moment(entity_id: &str, now: Timestamp) -> Timestamp {
    #[expect(clippy::cast_possible_truncation, reason = "a fraction of a few hours")]
    let seconds = 60 + (phase(entity_id) * 4.0 * 3600.0) as i64;
    now.checked_sub(SignedDuration::from_secs(seconds))
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;

    fn sensor(id: &str, state: &str, device_class: &str) -> Entity {
        let mut attributes = Map::new();
        attributes.insert("device_class".to_owned(), device_class.into());
        Entity::new(id, state, attributes, Timestamp::UNIX_EPOCH)
    }

    fn values(entity: &Entity) -> Vec<f64> {
        let start: Timestamp = "2026-03-01T00:00:00Z".parse().expect("a time");
        let end: Timestamp = "2026-03-02T00:00:00Z".parse().expect("a time");
        rows(entity, start, end)
            .iter()
            .map(|row| {
                row["s"]
                    .as_str()
                    .expect("a state")
                    .parse()
                    .expect("a number")
            })
            .collect()
    }

    #[test]
    fn a_day_of_readings_moves_and_ends_at_the_one_on_show() {
        let readings = values(&sensor("sensor.cellar_temperature", "11.4", "temperature"));
        assert_eq!(readings.len(), 145);
        assert_eq!(readings.last(), Some(&11.4));
        let (low, high) = readings
            .iter()
            .fold((f64::MAX, f64::MIN), |(low, high), value| {
                (low.min(*value), high.max(*value))
            });
        assert!(high - low > 1.0 && high - low < 6.0, "{low} to {high}");
    }

    #[test]
    fn the_same_question_gets_the_same_answer() {
        let entity = sensor("sensor.cellar_temperature", "11.4", "temperature");
        assert_eq!(values(&entity), values(&entity));
        let other = sensor("sensor.library_temperature", "11.4", "temperature");
        assert_ne!(values(&entity), values(&other));
    }

    #[test]
    fn a_meter_only_climbs_and_power_is_never_negative() {
        let meter = values(&sensor("sensor.house_energy", "812.5", "energy"));
        assert!(meter.is_sorted() && meter[0] < 812.0);
        let power = values(&sensor("sensor.kitchen_power", "64", "power"));
        assert!(power.iter().all(|watts| *watts >= 0.0));
    }

    #[test]
    fn words_and_empty_windows_have_no_history() {
        let moon = sensor("sensor.moon", "waning_gibbous", "enum");
        assert!(values(&moon).is_empty());
        let now = Timestamp::now();
        let entity = sensor("sensor.a", "1", "temperature");
        assert!(rows(&entity, now, now).is_empty());
    }
}

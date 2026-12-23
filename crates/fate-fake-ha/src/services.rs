// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the house does when it is asked to do something.

mod climate;
mod covers;
mod fans;
mod inputs;
mod lights;
mod media;

use jiff::Timestamp;
use serde_json::{Map, Value};

use crate::entity::Entity;
use crate::house::House;

/// Why a service call was refused, in Home Assistant's terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// For example `service_not_found`.
    pub code: &'static str,
    /// The sentence somebody will read.
    pub message: String,
}

/// What one entity made of a service.
enum Outcome {
    /// Done, or harmlessly ignored.
    Done,
    /// This domain has no such service.
    Unknown,
}

type Answer = Result<Outcome, Refusal>;
type Data = Map<String, Value>;

impl House {
    /// Performs a service, returning the new state of everything it changed, in order.
    ///
    /// # Errors
    ///
    /// When Home Assistant would refuse: no such service, or a value out of range. Then nothing
    /// has changed, because nobody will be told that anything did.
    pub fn call(
        &mut self,
        domain: &str,
        service: &str,
        entity_ids: &[&str],
        data: &Map<String, Value>,
    ) -> Result<Vec<Value>, Refusal> {
        let before = self.entities.clone();
        let mut changes = Vec::new();
        for id in self.targets(domain, service, entity_ids) {
            if let Err(refusal) = self.act(domain, service, &id, data, &mut changes) {
                self.entities = before;
                return Err(refusal);
            }
        }
        Ok(changes)
    }

    fn targets(&self, domain: &str, service: &str, entity_ids: &[&str]) -> Vec<String> {
        // Every script is also a service of its own, called without a target.
        if domain == "script" && entity_ids.is_empty() {
            return vec![format!("script.{service}")];
        }
        let everything = entity_ids.contains(&"all");
        self.entities
            .values()
            // A light service aimed at a switch does nothing, as in Home Assistant.
            .filter(|entity| domain == "homeassistant" || entity.domain() == domain)
            .filter(|entity| everything || entity_ids.contains(&entity.id.as_str()))
            .map(|entity| entity.id.clone())
            .collect()
    }

    fn act(
        &mut self,
        domain: &str,
        service: &str,
        id: &str,
        data: &Data,
        changes: &mut Vec<Value>,
    ) -> Result<(), Refusal> {
        let Some(entity) = self.entities.get_mut(id) else {
            return Ok(());
        };
        if entity.is_unavailable() {
            return Ok(());
        }

        let before = entity.clone();
        // `homeassistant.turn_on` passes over anything that cannot be turned on.
        if let Outcome::Unknown = perform(entity, service, data)?
            && domain != "homeassistant"
        {
            return Err(Refusal {
                code: "service_not_found",
                message: format!("Service {domain}.{service} not found."),
            });
        }

        let ran = runs(entity, service);
        if ran {
            let now = Timestamp::now().to_string();
            match entity.domain() {
                "scene" => entity.state = now,
                _ => entity.set("last_triggered", now),
            }
        }
        if *entity != before {
            entity.last_updated = Timestamp::now();
            if entity.state != before.state {
                entity.last_changed = entity.last_updated;
            }
            changes.push(entity.to_json());
        }

        if ran {
            for step in self.routines.get(id).cloned().unwrap_or_default() {
                self.act(
                    step.domain,
                    step.service,
                    step.entity_id,
                    &step.data,
                    changes,
                )?;
            }
        }
        Ok(())
    }
}

/// Whether this service runs the entity's routine, rather than switching or reporting on it.
fn runs(entity: &Entity, service: &str) -> bool {
    match entity.domain() {
        "scene" => service == "turn_on",
        // A script here finishes at once, so it is always being started and never stopped.
        "script" => {
            matches!(service, "turn_on" | "toggle")
                || entity
                    .id
                    .split_once('.')
                    .is_some_and(|(_, name)| name == service)
        }
        "automation" => service == "trigger",
        _ => false,
    }
}

fn perform(entity: &mut Entity, service: &str, data: &Data) -> Answer {
    match entity.domain() {
        "light" => Ok(lights::perform(entity, service, data)),
        "cover" | "valve" => Ok(covers::perform(entity, service, data)),
        "fan" => Ok(fans::perform(entity, service, data)),
        "climate" => climate::perform(entity, service, data),
        "water_heater" => climate::heat_water(entity, service, data),
        "humidifier" => climate::humidify(entity, service, data),
        "media_player" => Ok(media::perform(entity, service, data)),
        "number" | "input_number" => inputs::set_number(entity, service, data),
        "select" | "input_select" => inputs::select(entity, service, data),
        "button" | "input_button" => Ok(inputs::press(entity, service)),
        "lock" => Ok(turn_key(entity, service)),
        "vacuum" => Ok(sweep(entity, service, data)),
        "scene" => Ok(known(service == "turn_on")),
        "script" => Ok(known(runs(entity, service) || service == "turn_off")),
        "automation" if service == "trigger" => Ok(Outcome::Done),
        "switch" | "input_boolean" | "siren" | "automation" => Ok(switch(entity, service)),
        _ => Ok(Outcome::Unknown),
    }
}

fn known(known: bool) -> Outcome {
    if known {
        Outcome::Done
    } else {
        Outcome::Unknown
    }
}

/// Turns `toggle` into whichever of the other two it means.
fn resolve_toggle(service: &str, is_on: bool) -> &str {
    match service {
        "toggle" if is_on => "turn_off",
        "toggle" => "turn_on",
        other => other,
    }
}

fn switch(entity: &mut Entity, service: &str) -> Outcome {
    let state = match resolve_toggle(service, entity.state == "on") {
        "turn_on" => "on",
        "turn_off" => "off",
        _ => return Outcome::Unknown,
    };
    entity.state = state.to_owned();
    Outcome::Done
}

fn turn_key(lock: &mut Entity, service: &str) -> Outcome {
    let state = match service {
        "lock" => "locked",
        "unlock" => "unlocked",
        "open" => "open",
        _ => return Outcome::Unknown,
    };
    lock.state = state.to_owned();
    Outcome::Done
}

fn sweep(vacuum: &mut Entity, service: &str, data: &Data) -> Outcome {
    let state = match service {
        "start" | "turn_on" | "clean_spot" => "cleaning",
        "pause" => "paused",
        "stop" => "idle",
        "return_to_base" | "turn_off" => "returning",
        "locate" => return Outcome::Done,
        "set_fan_speed" => {
            if let Some(speed) = data.get("fan_speed") {
                vacuum.set("fan_speed", speed.clone());
            }
            return Outcome::Done;
        }
        _ => return Outcome::Unknown,
    };
    vacuum.state = state.to_owned();
    Outcome::Done
}

/// Makes a newly invented entity consistent with its own state: one that starts off puts away
/// what only shows while it is on.
pub(crate) fn settle(entity: &mut Entity) {
    if entity.state == "off" {
        match entity.domain() {
            "light" => lights::turn_off(entity),
            "media_player" => media::turn_off(entity),
            _ => {}
        }
    } else if entity.domain() == "light" {
        lights::show_warmth(entity);
    }
}

fn number(data: &Data, name: &str) -> Option<f64> {
    data.get(name)?.as_f64()
}

fn text<'a>(data: &'a Data, name: &str) -> Option<&'a str> {
    data.get(name)?.as_str()
}

/// A whole number written as one, as Home Assistant does for positions and levels.
fn whole(value: f64) -> Value {
    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    Value::from(value.round() as i64)
}

#[cfg(test)]
mod tests;

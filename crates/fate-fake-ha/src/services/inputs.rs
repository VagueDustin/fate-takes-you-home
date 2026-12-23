// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Numbers, choices and buttons.

use jiff::Timestamp;

use super::{Answer, Data, Outcome, Refusal, number, text};
use crate::entity::Entity;

pub(super) fn set_number(entity: &mut Entity, service: &str, data: &Data) -> Answer {
    let least = entity.number("min").unwrap_or(0.0);
    let most = entity.number("max").unwrap_or(100.0);
    let step = entity.number("step").unwrap_or(1.0);
    let now = entity.state.parse::<f64>().unwrap_or(least);

    let (wanted, places) = match service {
        "set_value" => match number(data, "value") {
            Some(value) if (least..=most).contains(&value) => (value, places(value)),
            Some(value) => {
                return Err(Refusal {
                    code: "service_validation_error",
                    message: format!(
                        "Value {value} for {} is outside valid range {least} - {most}",
                        entity.id
                    ),
                });
            }
            None => return Ok(Outcome::Done),
        },
        "increment" => ((now + step).min(most), places(now).max(places(step))),
        "decrement" => ((now - step).max(least), places(now).max(places(step))),
        _ => return Ok(Outcome::Unknown),
    };
    // Written the way the entity already writes itself: 20 stays 20, and 20.0 stays 20.0.
    let decimals = places.max(usize::from(entity.state.contains('.')));
    entity.state = format!("{wanted:.decimals$}");
    Ok(Outcome::Done)
}

/// How many decimal places a number needs.
fn places(value: f64) -> usize {
    value
        .to_string()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

pub(super) fn select(entity: &mut Entity, service: &str, data: &Data) -> Answer {
    let options = entity.list("options");
    let now = options.iter().position(|option| *option == entity.state);
    let Some(last) = options.len().checked_sub(1) else {
        return Ok(Outcome::Done);
    };

    let chosen = match service {
        "select_option" => {
            let Some(wanted) = text(data, "option") else {
                return Ok(Outcome::Done);
            };
            options
                .iter()
                .find(|option| **option == wanted)
                .ok_or_else(|| Refusal {
                    code: "service_validation_error",
                    message: format!(
                        "Option {wanted} is not valid for {}, valid options are: {}",
                        entity.id,
                        options.join(", ")
                    ),
                })?
        }
        "select_next" => &options[now.map_or(0, |now| if now == last { 0 } else { now + 1 })],
        "select_previous" => &options[now.map_or(last, |now| now.checked_sub(1).unwrap_or(last))],
        "select_first" => &options[0],
        "select_last" => &options[last],
        _ => return Ok(Outcome::Unknown),
    };
    entity.state = (*chosen).to_owned();
    Ok(Outcome::Done)
}

pub(super) fn press(button: &mut Entity, service: &str) -> Outcome {
    if service != "press" {
        return Outcome::Unknown;
    }
    button.state = Timestamp::now().to_string();
    Outcome::Done
}

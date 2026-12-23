// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Heating, cooling, hot water and damp.

use super::{Answer, Data, Outcome, Refusal, number, resolve_toggle, switch, text, whole};
use crate::entity::Entity;

pub(super) fn perform(climate: &mut Entity, service: &str, data: &Data) -> Answer {
    match resolve_toggle(service, climate.state != "off") {
        "turn_on" => {
            let modes = climate.list("hvac_modes");
            let mode = modes.into_iter().find(|mode| *mode != "off");
            climate.state = mode.unwrap_or("heat").to_owned();
        }
        "turn_off" => climate.state = "off".to_owned(),
        "set_hvac_mode" => set_mode(climate, data)?,
        "set_temperature" => {
            for name in ["temperature", "target_temp_low", "target_temp_high"] {
                set_target(climate, data, name)?;
            }
            set_mode(climate, data)?;
        }
        "set_preset_mode" => choose(climate, data, "preset_mode", "preset_modes")?,
        "set_fan_mode" => choose(climate, data, "fan_mode", "fan_modes")?,
        _ => return Ok(Outcome::Unknown),
    }
    climate.set("hvac_action", action(climate));
    Ok(Outcome::Done)
}

pub(super) fn heat_water(heater: &mut Entity, service: &str, data: &Data) -> Answer {
    match service {
        "set_temperature" => set_target(heater, data, "temperature")?,
        "set_operation_mode" => choose(heater, data, "operation_mode", "operation_list")?,
        "turn_on" => heater.set("operation_mode", "eco"),
        "turn_off" => heater.set("operation_mode", "off"),
        _ => return Ok(Outcome::Unknown),
    }
    if let Some(mode) = heater.text("operation_mode") {
        heater.state = mode.to_owned();
    }
    Ok(Outcome::Done)
}

pub(super) fn humidify(humidifier: &mut Entity, service: &str, data: &Data) -> Answer {
    match service {
        "set_humidity" => {
            if let Some(wanted) = number(data, "humidity") {
                let least = humidifier.number("min_humidity").unwrap_or(0.0);
                let most = humidifier.number("max_humidity").unwrap_or(100.0);
                in_range(wanted, least, most, "humidity")?;
                humidifier.set("humidity", whole(wanted));
            }
        }
        "set_mode" => choose(humidifier, data, "mode", "available_modes")?,
        _ => return Ok(switch(humidifier, service)),
    }
    Ok(Outcome::Done)
}

fn set_mode(climate: &mut Entity, data: &Data) -> Result<(), Refusal> {
    let Some(mode) = text(data, "hvac_mode") else {
        return Ok(());
    };
    offered(climate, mode, "hvac_modes")?;
    climate.state = mode.to_owned();
    Ok(())
}

fn set_target(entity: &mut Entity, data: &Data, name: &str) -> Result<(), Refusal> {
    let Some(wanted) = number(data, name) else {
        return Ok(());
    };
    let least = entity.number("min_temp").unwrap_or(7.0);
    let most = entity.number("max_temp").unwrap_or(35.0);
    in_range(wanted, least, most, "temperature")?;
    entity.set(name, wanted);
    Ok(())
}

fn choose(entity: &mut Entity, data: &Data, name: &str, offers: &str) -> Result<(), Refusal> {
    let Some(choice) = text(data, name) else {
        return Ok(());
    };
    offered(entity, choice, offers)?;
    entity.set(name, choice);
    Ok(())
}

fn offered(entity: &Entity, choice: &str, offers: &str) -> Result<(), Refusal> {
    let offers = entity.list(offers);
    if offers.contains(&choice) {
        return Ok(());
    }
    Err(Refusal {
        code: "service_validation_error",
        message: format!(
            "{choice} is not a valid choice for {}. Valid choices are: {}.",
            entity.id,
            offers.join(", ")
        ),
    })
}

fn in_range(wanted: f64, least: f64, most: f64, what: &str) -> Result<(), Refusal> {
    if (least..=most).contains(&wanted) {
        return Ok(());
    }
    Err(Refusal {
        code: "service_validation_error",
        message: format!(
            "Provided {what} {wanted} is not valid. Accepted range is {least} to {most}."
        ),
    })
}

fn action(climate: &Entity) -> &'static str {
    let now = climate.number("current_temperature").unwrap_or(20.0);
    let wanted = climate.number("temperature").unwrap_or(now);
    match climate.state.as_str() {
        "off" => "off",
        "dry" => "drying",
        "fan_only" => "fan",
        "heat" | "heat_cool" | "auto" if now < wanted => "heating",
        "cool" | "heat_cool" if now > wanted => "cooling",
        _ => "idle",
    }
}

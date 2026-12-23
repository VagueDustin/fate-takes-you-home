// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A thermostat's target, a step at a time, and its modes.

use fate_ha::{EntityState, ServiceCall, domains, humanise};

use super::{ActionGroup, TileAction, choices};
use crate::control;

/// No room is asked to be warmer than this in Celsius, so a target above it is in Fahrenheit.
///
/// Thermostats rarely report their unit, and a sensible step depends on it.
const FAHRENHEIT_ABOVE: f64 = 45.0;

/// What a thermostat is aiming for.
#[derive(Debug, Clone, Copy)]
enum Target {
    One(f64),
    /// The least and most it lets the room reach.
    Band(f64, f64),
}

impl Target {
    fn of(entity: &EntityState) -> Option<Self> {
        use domains::climate as feature;
        if entity.supports(feature::TARGET_TEMPERATURE)
            && let Some(target) = entity.attr_f64("temperature")
        {
            return Some(Self::One(target));
        }
        if !entity.supports(feature::TARGET_TEMPERATURE_RANGE) {
            return None;
        }
        Some(Self::Band(
            entity.attr_f64("target_temp_low")?,
            entity.attr_f64("target_temp_high")?,
        ))
    }

    const fn ends(self) -> (f64, f64) {
        match self {
            Self::One(target) => (target, target),
            Self::Band(low, high) => (low, high),
        }
    }

    /// Moves it, keeping a band as wide as it was. `None` when there is no room to.
    fn moved(self, by: f64, limits: (f64, f64)) -> Option<Self> {
        let (low, high) = self.ends();
        // One that is out of range already may still be brought back towards it.
        let room = if by > 0.0 {
            limits.1 - high
        } else {
            low - limits.0
        };
        if room <= 0.0 {
            return None;
        }
        let by = by.signum() * by.abs().min(room);
        let tidy = |value: f64| (value * 1e6).round() / 1e6;
        Some(match self {
            Self::One(target) => Self::One(tidy(target + by)),
            Self::Band(low, high) => Self::Band(tidy(low + by), tidy(high + by)),
        })
    }

    fn call(self, entity_id: &str) -> ServiceCall {
        match self {
            Self::One(target) => control::set_temperature(entity_id, target),
            Self::Band(low, high) => control::set_temperature_range(entity_id, low, high),
        }
    }
}

pub(super) fn actions(entity: &EntityState) -> Vec<TileAction> {
    let id = entity.entity_id.as_str();
    let mut actions = Vec::new();

    if let Some(target) = Target::of(entity) {
        let limits = (
            entity.attr_f64("min_temp").unwrap_or(f64::NEG_INFINITY),
            entity.attr_f64("max_temp").unwrap_or(f64::INFINITY),
        );
        let step = entity
            .attr_f64("target_temp_step")
            .filter(|step| *step > 0.0)
            .unwrap_or(if target.ends().1 > FAHRENHEIT_ABOVE {
                1.0
            } else {
                0.5
            });
        for (name, label, by) in [("cooler", "Cooler", -step), ("warmer", "Warmer", step)] {
            let moved = target.moved(by, limits);
            let call = moved.unwrap_or(target).call(id);
            actions.push(
                TileAction::button(ActionGroup::Level, name, label, call).enabled(moved.is_some()),
            );
        }
    }

    actions.extend(choices(
        entity.attr_strings("hvac_modes"),
        Some(&entity.state),
        "mode",
        humanise,
        |mode| control::set_hvac_mode(id, mode),
    ));
    actions
}

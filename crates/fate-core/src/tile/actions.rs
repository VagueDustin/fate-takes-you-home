// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What an entity can do beyond its tap and its slider.

mod climate;

use fate_ha::{EntityState, ServiceCall, domains, humanise, parse_finite};
use serde_json::Value;

use crate::control;
use crate::numbers::json_number;

/// What an action is part of, so that related ones can be drawn together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionGroup {
    /// Play, skip and mute.
    Transport,
    /// Open, stop, close, lock, dock: one-off orders.
    Command,
    /// A setting moved up or down.
    Level,
    /// One of several modes, options or presets, of which one is active.
    Choice,
    /// The colour of a light.
    Colour,
}

/// What an action needs to be told.
#[derive(Debug, Clone, PartialEq)]
pub enum ActionInput {
    /// Nothing: it is a button.
    None,
    /// A number, answered with [`TileAction::call_with_number`].
    Number(NumberRange),
    /// A colour, answered with [`TileAction::call_with_rgb`].
    Rgb {
        /// The colour it is now.
        current: Option<[u8; 3]>,
    },
}

/// The numbers an action accepts.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberRange {
    /// The least.
    pub min: f64,
    /// The most.
    pub max: f64,
    /// The distance between one and the next.
    pub step: f64,
    /// What it is now.
    pub current: Option<f64>,
    /// What it is measured in.
    pub unit: Option<String>,
}

impl NumberRange {
    /// The nearest number that is a whole number of steps from the least, and in range.
    #[must_use]
    pub fn snap(&self, value: f64) -> f64 {
        let snapped = if self.step > 0.0 {
            ((value - self.min) / self.step)
                .round()
                .mul_add(self.step, self.min)
        } else {
            value
        };
        // Steps of a tenth are not exact in binary, and nobody wants 21.700000000000003 sent.
        let tidy = (snapped * 1e6).round() / 1e6;
        tidy.max(self.min).min(self.max)
    }
}

/// One thing an entity can be asked to do.
#[derive(Debug, Clone, PartialEq)]
pub struct TileAction {
    /// Stable for this entity, for example `next` or `mode:heat`.
    pub id: String,
    /// What it says.
    pub label: String,
    /// What it belongs with.
    pub group: ActionGroup,
    /// Whether it would do anything right now.
    pub enabled: bool,
    /// Whether it is what the entity is already doing.
    pub active: bool,
    /// Whether to ask before doing it.
    pub needs_confirmation: bool,
    /// What it needs to be told.
    pub input: ActionInput,
    /// The call, missing only the answer to `input`.
    call: ServiceCall,
    /// The parameter that answer goes in.
    parameter: &'static str,
}

impl TileAction {
    fn button(
        group: ActionGroup,
        id: impl Into<String>,
        label: impl Into<String>,
        call: ServiceCall,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group,
            enabled: true,
            active: false,
            needs_confirmation: false,
            input: ActionInput::None,
            call,
            parameter: "",
        }
    }

    fn asking(mut self, input: ActionInput, parameter: &'static str) -> Self {
        self.input = input;
        self.parameter = parameter;
        self
    }

    const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    fn answered(&self, answer: Value) -> Option<ServiceCall> {
        self.enabled
            .then(|| self.call.clone().with(self.parameter, answer))
    }

    /// The call a button makes. `None` while disabled, or for an action that needs an answer.
    #[must_use]
    pub fn call(&self) -> Option<ServiceCall> {
        (self.enabled && self.input == ActionInput::None).then(|| self.call.clone())
    }

    /// The call for a number, held to the range. `None` unless a number is what it needs.
    ///
    /// Send one when a slider settles, not for every frame of a drag.
    #[must_use]
    pub fn call_with_number(&self, value: f64) -> Option<ServiceCall> {
        match &self.input {
            ActionInput::Number(range) if value.is_finite() => {
                self.answered(json_number(range.snap(value)))
            }
            _ => None,
        }
    }

    /// The call for a colour. `None` unless a colour is what it needs.
    #[must_use]
    pub fn call_with_rgb(&self, rgb: [u8; 3]) -> Option<ServiceCall> {
        match self.input {
            ActionInput::Rgb { .. } => self.answered(rgb.to_vec().into()),
            _ => None,
        }
    }
}

/// Everything an entity can do beyond its tap and its slider, by what it reports it supports.
pub(super) fn secondary(entity: &EntityState) -> Vec<TileAction> {
    match entity.domain() {
        domains::LIGHT => light(entity),
        domains::MEDIA_PLAYER => media(entity),
        domains::COVER | domains::VALVE => travel(entity),
        domains::CLIMATE => climate::actions(entity),
        domains::FAN => presets(entity),
        domains::NUMBER | domains::INPUT_NUMBER => number(entity).into_iter().collect(),
        domains::SELECT | domains::INPUT_SELECT => options(entity),
        domains::LOCK => locks(entity),
        domains::VACUUM => vacuum(entity),
        _ => Vec::new(),
    }
}

/// A row of choices, with the current one active.
fn choices(
    names: Vec<String>,
    current: Option<&str>,
    id_prefix: &str,
    label: impl Fn(&str) -> String,
    call: impl Fn(&str) -> ServiceCall,
) -> Vec<TileAction> {
    names
        .into_iter()
        .map(|name| {
            TileAction::button(
                ActionGroup::Choice,
                format!("{id_prefix}:{name}"),
                label(&name),
                call(&name),
            )
            .active(current == Some(name.as_str()))
        })
        .collect()
}

fn light(entity: &EntityState) -> Vec<TileAction> {
    let modes = entity.attr_strings("supported_color_modes");
    let id = entity.entity_id.as_str();
    let mut actions = Vec::new();

    if modes.iter().any(|mode| mode == "color_temp") {
        // Older servers report mireds only, which run the other way.
        let limit = |kelvin: &str, mireds: &str, usual: f64| {
            entity
                .attr_f64(kelvin)
                .or_else(|| {
                    let mireds = entity.attr_f64(mireds).filter(|value| *value > 0.0)?;
                    Some((1_000_000.0 / mireds).round())
                })
                .unwrap_or(usual)
        };
        let min = limit("min_color_temp_kelvin", "max_mireds", 2000.0);
        let max = limit("max_color_temp_kelvin", "min_mireds", 6500.0);
        let range = NumberRange {
            min,
            max: max.max(min),
            step: 1.0,
            current: entity.attr_f64("color_temp_kelvin"),
            unit: Some("K".to_owned()),
        };
        let call = ServiceCall::new(domains::LIGHT, "turn_on").on(id);
        actions.push(
            TileAction::button(
                ActionGroup::Level,
                "colour_temp",
                "Colour temperature",
                call,
            )
            .active(entity.attr("color_mode").and_then(Value::as_str) == Some("color_temp"))
            .asking(ActionInput::Number(range), "color_temp_kelvin"),
        );
    }

    if modes.iter().any(|mode| domains::mode_is_colour(mode)) {
        let call = ServiceCall::new(domains::LIGHT, "turn_on").on(id);
        let showing = entity
            .attr("color_mode")
            .and_then(Value::as_str)
            .is_some_and(domains::mode_is_colour);
        actions.push(
            TileAction::button(ActionGroup::Colour, "rgb", "Colour", call)
                .active(showing)
                .asking(
                    ActionInput::Rgb {
                        current: entity.attr_rgb("rgb_color"),
                    },
                    "rgb_color",
                ),
        );
    }
    actions
}

fn media(entity: &EntityState) -> Vec<TileAction> {
    use domains::media_player as feature;
    let id = entity.entity_id.as_str();
    let button = |name: &str, label: &str, call| {
        TileAction::button(ActionGroup::Transport, name, label, call)
    };
    let mut actions = Vec::new();

    if entity.supports(feature::PREVIOUS_TRACK) {
        actions.push(button(
            "previous",
            "Previous track",
            control::previous_track(id),
        ));
    }
    if entity.supports(feature::PLAY) || entity.supports(feature::PAUSE) {
        let playing = entity.state == "playing";
        let label = if playing { "Pause" } else { "Play" };
        actions.push(button("play_pause", label, control::play_pause(id)).active(playing));
    }
    if entity.supports(feature::NEXT_TRACK) {
        actions.push(button("next", "Next track", control::next_track(id)));
    }
    if entity.supports(feature::VOLUME_MUTE) {
        let muted = entity.attr_bool("is_volume_muted").unwrap_or(false);
        let label = if muted { "Unmute" } else { "Mute" };
        actions.push(button("mute", label, control::set_muted(id, !muted)).active(muted));
    }
    actions
}

fn command(id: &str, label: &str, call: ServiceCall) -> TileAction {
    TileAction::button(ActionGroup::Command, id, label, call)
}

/// Covers and valves, whose features have the same bits.
fn travel(entity: &EntityState) -> Vec<TileAction> {
    use domains::cover as feature;
    let id = entity.entity_id.as_str();
    let state = entity.state.as_str();
    let position = entity.attr_f64("current_position");
    // One that only guesses where it is may be wrong, so both ways stay open to it.
    let guessing = entity.attr_bool("assumed_state").unwrap_or(false);
    let can_open = guessing || position.map_or(state != "open", |at| at < 100.0);
    let can_close = guessing || position.map_or(state != "closed", |at| at > 0.0);

    let mut actions = Vec::new();
    if entity.supports(feature::OPEN) {
        actions.push(
            command("open", "Open", control::turn_on(id))
                .enabled(can_open)
                .active(state == "opening"),
        );
    }
    if entity.supports(feature::STOP)
        && let Some(stop) = control::stop(id)
    {
        actions.push(command("stop", "Stop", stop));
    }
    if entity.supports(feature::CLOSE)
        && let Some(close) = control::turn_off(id)
    {
        actions.push(
            command("close", "Close", close)
                .enabled(can_close)
                .active(state == "closing"),
        );
    }
    actions
}

fn presets(fan: &EntityState) -> Vec<TileAction> {
    if !fan.supports(domains::fan::PRESET_MODE) {
        return Vec::new();
    }
    let current = fan.attr_string("preset_mode");
    choices(
        fan.attr_strings("preset_modes"),
        current.as_deref(),
        "preset",
        humanise,
        |preset| control::set_fan_preset(&fan.entity_id, preset),
    )
}

fn number(entity: &EntityState) -> Option<TileAction> {
    let min = entity.attr_f64("min")?;
    let max = entity.attr_f64("max").filter(|max| *max > min)?;
    let range = NumberRange {
        min,
        max,
        step: entity
            .attr_f64("step")
            .filter(|step| *step > 0.0)
            .unwrap_or(1.0),
        current: parse_finite(&entity.state),
        unit: entity.attr_string("unit_of_measurement"),
    };
    let call = ServiceCall::new(entity.domain(), "set_value").on(&entity.entity_id);
    Some(
        TileAction::button(ActionGroup::Level, "value", "Value", call)
            .asking(ActionInput::Number(range), "value"),
    )
}

fn options(select: &EntityState) -> Vec<TileAction> {
    choices(
        select.attr_strings("options"),
        Some(&select.state),
        "option",
        // The user's own words, or a snake_case key when the integration never named it.
        |option| {
            if option.contains(char::is_uppercase) || option.contains(' ') {
                option.to_owned()
            } else {
                humanise(option)
            }
        },
        |option| control::select_option(&select.entity_id, option),
    )
}

fn locks(entity: &EntityState) -> Vec<TileAction> {
    let id = entity.entity_id.as_str();
    let state = entity.state.as_str();
    let mut unlock = command("unlock", "Unlock", control::unlock(id))
        .enabled(state != "unlocked")
        .active(state == "unlocked");
    unlock.needs_confirmation = true;
    vec![
        command("lock", "Lock", control::lock(id))
            .enabled(state != "locked")
            .active(state == "locked"),
        unlock,
    ]
}

fn vacuum(entity: &EntityState) -> Vec<TileAction> {
    use domains::vacuum as feature;
    let id = entity.entity_id.as_str();
    let state = entity.state.as_str();
    let mut actions = Vec::new();
    if entity.supports(feature::START) {
        let cleaning = state == "cleaning";
        actions.push(
            command("start", "Start", control::start_vacuum(id))
                .enabled(!cleaning)
                .active(cleaning),
        );
    }
    if entity.supports(feature::PAUSE) {
        actions.push(
            command("pause", "Pause", control::pause_vacuum(id))
                .enabled(matches!(state, "cleaning" | "returning"))
                .active(state == "paused"),
        );
    }
    if entity.supports(feature::RETURN_HOME) {
        actions.push(
            command("dock", "Return to dock", control::dock_vacuum(id))
                .enabled(!matches!(state, "docked" | "returning"))
                .active(matches!(state, "docked" | "returning")),
        );
    }
    if entity.supports(feature::LOCATE) {
        actions.push(command("locate", "Locate", control::locate_vacuum(id)));
    }
    actions
}

#[cfg(test)]
mod tests;

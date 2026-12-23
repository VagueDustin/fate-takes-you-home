// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Turns what a device can do into the controls its sheet shows, and an answer from one of them
//! back into a call.

use fate_core::format_reading;
use fate_core::tile::{ActionGroup, ActionInput, NumberRange, Tile, TileAction, TileView};
use fate_ha::ServiceCall;
use slint::{Color, ModelRc, SharedString, VecModel};

use crate::light;
use crate::paint::px;
use crate::ui::{ActionData, ControlData, ControlKind, SwatchData};

/// The id of the control that is the tile's own slider.
pub(crate) const LEVEL: &str = "level";

/// More steps than this and a slider is easier than pressing plus.
const STEPPER_LIMIT: f64 = 40.0;

/// Longer labels than this do not fit three buttons side by side.
const SHORT_LABEL: usize = 9;

/// The controls for a tile, in the order they are shown.
pub(crate) fn build(tile: &Tile, view: &TileView) -> Vec<ControlData> {
    let mut controls = Vec::new();
    if let Some((_, value)) = view.slider {
        controls.push(ControlData {
            kind: ControlKind::Slider,
            id: LEVEL.into(),
            label: level_name(view).into(),
            text: format!("{value:.0}%").into(),
            value: px(value),
            maximum: 100.0,
            step: 1.0,
            ..ControlData::default()
        });
    }

    let actions = tile.secondary();
    let mut rest = actions.as_slice();
    while let Some(first) = rest.first() {
        // Neighbours of one group are one control: a row of buttons, or one set of choices.
        let together = rest
            .iter()
            .take_while(|action| {
                action.group == first.group
                    && action.input == ActionInput::None
                    && prefix(&action.id) == prefix(&first.id)
            })
            .count()
            .max(1);
        let (group, others) = rest.split_at(together);
        controls.push(control(first, group, view.is_busy));
        rest = others;
    }
    controls
}

/// What a tile's slider moves, in words.
pub(crate) const fn level_name(view: &TileView) -> &'static str {
    use fate_core::tile::SliderRole;
    match view.slider {
        Some((SliderRole::Brightness, _)) => "Brightness",
        Some((SliderRole::Speed, _)) => "Speed",
        Some((SliderRole::Position, _)) => "Position",
        Some((SliderRole::Volume, _)) => "Volume",
        None => "",
    }
}

fn control(first: &TileAction, group: &[TileAction], busy: bool) -> ControlData {
    let id: SharedString = first.id.as_str().into();
    match &first.input {
        ActionInput::Number(range) => number(id, first, range),
        ActionInput::Rgb { .. } => ControlData {
            kind: ControlKind::Swatches,
            id,
            label: first.label.as_str().into(),
            swatches: model(
                light::SWATCHES
                    .iter()
                    .map(|(name, [r, g, b])| SwatchData {
                        id: format!("{}:{r},{g},{b}", first.id).into(),
                        label: (*name).into(),
                        colour: Color::from_rgb_u8(*r, *g, *b),
                    })
                    .collect(),
            ),
            ..ControlData::default()
        },
        ActionInput::None if first.group == ActionGroup::Choice => ControlData {
            kind: ControlKind::Choice,
            id: prefix(&first.id).unwrap_or_default().into(),
            label: match prefix(&first.id) {
                Some("mode") => "Mode",
                Some("preset") => "Preset",
                _ => "Option",
            }
            .into(),
            options: model(
                group
                    .iter()
                    .map(|action| action.label.as_str().into())
                    .collect(),
            ),
            current: group
                .iter()
                .position(|action| action.active)
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1),
            ..ControlData::default()
        },
        ActionInput::None => ControlData {
            kind: ControlKind::Actions,
            id,
            label: match first.group {
                ActionGroup::Transport => "Playback",
                ActionGroup::Level => "Target",
                _ => "Controls",
            }
            .into(),
            wide: group.iter().any(|action| action.label.len() > SHORT_LABEL),
            actions: model(
                group
                    .iter()
                    .map(|action| ActionData {
                        id: action.id.as_str().into(),
                        label: action.label.as_str().into(),
                        // One pressed while the last is on its way waits for it. Greyed out for
                        // that moment it would blink, and lose the keyboard focus.
                        enabled: action.enabled || busy,
                        active: action.active,
                        careful: action.needs_confirmation,
                    })
                    .collect(),
            ),
            ..ControlData::default()
        },
    }
}

fn number(id: SharedString, action: &TileAction, range: &NumberRange) -> ControlData {
    let value = range.current.unwrap_or(range.min);
    let is_white = action.id == "colour_temp";
    let few = (range.max - range.min) / range.step <= STEPPER_LIMIT;
    ControlData {
        kind: if few && !is_white {
            ControlKind::Stepper
        } else {
            ControlKind::Slider
        },
        id,
        label: action.label.as_str().into(),
        text: range
            .current
            .map(|value| format_reading(value, range.unit.as_deref()))
            .unwrap_or_default()
            .into(),
        value: px(value),
        minimum: px(range.min),
        maximum: px(range.max),
        // A kelvin at a time would take thousands of presses of an arrow key.
        step: if is_white { 50.0 } else { px(range.step) },
        warm_to_cool: is_white,
        ..ControlData::default()
    }
}

/// How a number control reads at `value`, while the server has yet to say so itself.
pub(crate) fn reading(tile: &Tile, id: &str, value: f64) -> Option<String> {
    match pressed(tile, id)?.input {
        ActionInput::Number(range) => Some(format_reading(value, range.unit.as_deref())),
        _ => None,
    }
}

/// The part of an id that says which set of choices it is one of.
fn prefix(id: &str) -> Option<&str> {
    id.split_once(':').map(|(prefix, _)| prefix)
}

/// The action for a choice, by the id of its control and its place in it.
pub(crate) fn chosen(tile: &Tile, control: &str, index: usize) -> Option<TileAction> {
    tile.secondary()
        .into_iter()
        .filter(|action| prefix(&action.id) == Some(control))
        .nth(index)
}

/// The action behind a button.
pub(crate) fn pressed(tile: &Tile, id: &str) -> Option<TileAction> {
    tile.secondary().into_iter().find(|action| action.id == id)
}

/// The call for a colour, when the id is a swatch's.
pub(crate) fn swatch(tile: &Tile, id: &str) -> Option<ServiceCall> {
    let (action, colour) = id.split_once(':')?;
    let mut parts = colour.split(',').map(|part| part.parse().ok());
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    pressed(tile, action)?.call_with_rgb(rgb)
}

/// The call for a number.
pub(crate) fn answered(tile: &Tile, id: &str, value: f64) -> Option<ServiceCall> {
    pressed(tile, id)?.call_with_number(value)
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use fate_ha::EntityState;
    use serde_json::json;
    use slint::Model;

    use super::*;

    fn tile(id: &str, state: &str, attributes: serde_json::Value) -> Tile {
        let entity: EntityState = serde_json::from_value(
            json!({ "entity_id": id, "state": state, "attributes": attributes }),
        )
        .unwrap();
        Tile::new(entity, None, None)
    }

    fn controls(tile: &Tile) -> Vec<ControlData> {
        build(tile, &tile.view(Instant::now()))
    }

    #[test]
    fn a_colour_lamp_gets_brightness_white_and_swatches() {
        let lamp = tile(
            "light.long_table",
            "on",
            json!({
                "supported_color_modes": ["color_temp", "rgb"], "color_mode": "color_temp",
                "brightness": 128, "color_temp_kelvin": 2900,
                "min_color_temp_kelvin": 2000, "max_color_temp_kelvin": 6500,
            }),
        );
        let controls = controls(&lamp);
        let kinds: Vec<_> = controls.iter().map(|control| control.kind).collect();
        assert_eq!(
            kinds,
            [
                ControlKind::Slider,
                ControlKind::Slider,
                ControlKind::Swatches
            ]
        );
        assert!(controls[1].warm_to_cool);

        let first = controls[2].swatches.row_data(0).unwrap();
        let call = swatch(&lamp, &first.id).unwrap();
        assert!(call.to_command().to_string().contains("rgb_color"));
    }

    #[test]
    fn the_modes_of_a_thermostat_are_one_choice_and_its_target_another_control() {
        let thermostat = tile(
            "climate.library",
            "heat",
            json!({
                "supported_features": 1, "temperature": 19.5, "min_temp": 7, "max_temp": 30,
                "hvac_modes": ["off", "heat", "auto"],
            }),
        );
        let controls = controls(&thermostat);
        assert_eq!(controls.len(), 2);
        assert_eq!(controls[0].kind, ControlKind::Actions);
        assert_eq!(controls[0].actions.row_count(), 2);
        assert_eq!(
            (controls[1].kind, controls[1].current),
            (ControlKind::Choice, 1)
        );

        let auto = chosen(&thermostat, "mode", 2).unwrap();
        assert_eq!(auto.id, "mode:auto");
    }

    #[test]
    fn a_mangled_swatch_id_does_nothing() {
        let lamp = tile("light.a", "on", json!({ "supported_color_modes": ["rgb"] }));
        for id in ["rgb", "rgb:", "rgb:1,2", "rgb:1,2,300", "other:1,2,3"] {
            assert!(swatch(&lamp, id).is_none(), "{id}");
        }
    }
}

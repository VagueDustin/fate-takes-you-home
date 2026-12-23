// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Covers and valves, which are the same thing with different names.

use super::{Data, Outcome, number, whole};
use crate::entity::Entity;

pub(super) fn perform(cover: &mut Entity, service: &str, data: &Data) -> Outcome {
    let is_open = cover.state != "closed";
    let position = match service {
        // `homeassistant.turn_on` and `turn_off` arrive as themselves.
        "open_cover" | "open_valve" | "turn_on" => 100.0,
        "close_cover" | "close_valve" | "turn_off" => 0.0,
        "toggle" if is_open => 0.0,
        "toggle" => 100.0,
        "set_cover_position" | "set_valve_position" => match number(data, "position") {
            Some(position) => position.round().clamp(0.0, 100.0),
            None => return Outcome::Done,
        },
        // Everything here moves at once, so there is never anything to stop.
        "stop_cover" | "stop_valve" => return Outcome::Done,
        _ => return Outcome::Unknown,
    };

    if cover.attributes.contains_key("current_position") {
        cover.set("current_position", whole(position));
    }
    let state = if position > 0.0 { "open" } else { "closed" };
    cover.state = state.to_owned();
    Outcome::Done
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Media players.

use jiff::Timestamp;

use super::{Data, Outcome, number, resolve_toggle, whole};
use crate::entity::Entity;

const WHILE_ON: [&str; 7] = [
    "media_title",
    "media_artist",
    "media_duration",
    "media_position",
    "media_position_updated_at",
    "media_content_type",
    "source",
];

/// Music nobody has recorded: title, artist and seconds.
const RECORDS: [(&str, &str, u32); 4] = [
    ("The Long Winter Reel", "The Cellar Band", 214),
    ("Candles at Midnight", "The Cellar Band", 187),
    ("Rain on the Dome", "Orla and the Lanterns", 251),
    ("Lanterns, Lanterns", "Orla and the Lanterns", 163),
];

pub(super) fn perform(player: &mut Entity, service: &str, data: &Data) -> Outcome {
    let volume = player.number("volume_level").unwrap_or(0.0);

    match resolve_toggle(service, player.state != "off") {
        "turn_on" => {
            if player.state == "off" {
                player.bring_back();
                player.state = "idle".to_owned();
            }
        }
        "turn_off" => turn_off(player),
        "media_play" => play(player),
        "media_pause" => pause(player),
        "media_play_pause" if player.state == "playing" => pause(player),
        "media_play_pause" => play(player),
        "media_stop" => {
            player.put_away(&WHILE_ON);
            player.state = "idle".to_owned();
        }
        "media_next_track" => change_record(player, 1),
        "media_previous_track" => change_record(player, RECORDS.len() - 1),
        "media_seek" => {
            if let Some(position) = number(data, "seek_position") {
                seek(player, position);
            }
        }
        "volume_set" => {
            if let Some(level) = number(data, "volume_level") {
                set_volume(player, level);
            }
        }
        "volume_up" => set_volume(player, volume + 0.05),
        "volume_down" => set_volume(player, volume - 0.05),
        "volume_mute" => copy(player, data, "is_volume_muted"),
        "select_source" => copy(player, data, "source"),
        _ => return Outcome::Unknown,
    }
    Outcome::Done
}

pub(super) fn turn_off(player: &mut Entity) {
    player.put_away(&WHILE_ON);
    player.state = "off".to_owned();
}

fn play(player: &mut Entity) {
    player.bring_back();
    if player.text("media_title").is_none() {
        change_record(player, 1);
    }
    player.state = "playing".to_owned();
}

fn pause(player: &mut Entity) {
    if player.state == "playing" {
        player.state = "paused".to_owned();
    }
}

fn change_record(player: &mut Entity, by: usize) {
    let now = player.text("media_title");
    let playing = RECORDS.iter().position(|(title, ..)| Some(*title) == now);
    let next = playing.map_or(0, |index| (index + by) % RECORDS.len());
    let (title, artist, seconds) = RECORDS[next];
    player.set("media_title", title);
    player.set("media_artist", artist);
    player.set("media_duration", seconds);
    seek(player, 0.0);
}

fn seek(player: &mut Entity, position: f64) {
    player.set("media_position", whole(position));
    player.set("media_position_updated_at", Timestamp::now().to_string());
}

fn set_volume(player: &mut Entity, level: f64) {
    // To two places, or stepping up and down leaves a tail of rounding error on show.
    player.set(
        "volume_level",
        (level.clamp(0.0, 1.0) * 100.0).round() / 100.0,
    );
}

fn copy(player: &mut Entity, data: &Data, name: &str) {
    if let Some(value) = data.get(name) {
        player.set(name, value.clone());
    }
}

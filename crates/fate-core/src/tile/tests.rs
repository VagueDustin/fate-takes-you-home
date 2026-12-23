// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};

use super::*;

fn entity(id: &str, state: &str, attributes: Value) -> EntityState {
    serde_json::from_value(json!({ "entity_id": id, "state": state, "attributes": attributes }))
        .unwrap()
}

fn lock(state: &str) -> EntityState {
    entity("lock.cellar", state, json!({}))
}

fn lamp(brightness: f64) -> EntityState {
    entity(
        "light.long_table",
        "on",
        json!({ "supported_color_modes": ["brightness"], "brightness": brightness }),
    )
}

/// A tile and a clock that does as it is told.
struct Bench {
    tile: Tile,
    start: Instant,
}

impl Bench {
    fn new(entity: EntityState) -> Self {
        Self {
            tile: Tile::new(entity, None, None),
            start: Instant::now(),
        }
    }

    fn at(&self, millis: u64) -> Instant {
        self.start + Duration::from_millis(millis)
    }

    fn view(&self, millis: u64) -> TileView {
        self.tile.view(self.at(millis))
    }

    fn slider(&self, millis: u64) -> f64 {
        self.view(millis).slider.unwrap().1.round()
    }

    fn tap(&mut self, millis: u64) -> Option<String> {
        self.tile.tap(self.at(millis)).map(|call| call.service)
    }

    fn drag(&mut self, value: f64, millis: u64) -> Option<ServiceCall> {
        self.tile.drag_slider(value, self.at(millis))
    }

    fn poll(&mut self, millis: u64) -> Option<Value> {
        self.tile
            .poll(self.at(millis))
            .map(|call| call.data["brightness_pct"].clone())
    }
}

#[test]
fn a_tap_shows_at_once_and_lasts_until_the_server_should_have_spoken() {
    let mut bench = Bench::new(lock("locked"));
    assert!(bench.view(0).needs_confirmation);
    assert_eq!(bench.tap(0).as_deref(), Some("unlock"));
    let view = bench.view(10);
    assert_eq!((view.state_text.as_str(), view.is_on), ("Unlocked", true));
    assert!(view.is_busy && !view.is_interactive());

    bench.tile.command_finished(Ok(()));
    assert!(bench.view(2999).is_on);
    assert_eq!(bench.tile.next_wake(bench.at(100)), Some(bench.at(3000)));
    assert!(!bench.view(3000).is_on);
    assert_eq!(bench.tile.next_wake(bench.at(3000)), None);
}

#[test]
fn a_refused_toggle_shows_the_real_state_at_once() {
    let mut bench = Bench::new(lock("locked"));
    bench.tap(0);
    bench
        .tile
        .command_finished(Err("The lock is jammed.".to_owned()));
    let view = bench.view(10);
    assert_eq!(view.error.as_deref(), Some("The lock is jammed."));
    assert_eq!((view.state_text.as_str(), view.is_on), ("Locked", false));

    bench.tap(20);
    assert_eq!(bench.view(20).error, None);
}

#[test]
fn a_state_event_overrides_the_guess_made_on_a_tap() {
    let mut bench = Bench::new(lock("locked"));
    bench.tap(0);
    bench.tile.command_finished(Ok(()));
    // Accepted, but the bolt never moved.
    bench.tile.update(lock("locked"));
    assert_eq!(bench.view(10).state_text, "Locked");
}

#[test]
fn a_tap_toggles_from_the_current_state() {
    let mut bench = Bench::new(lock("locked"));
    bench.tile.update(lock("unlocked"));
    assert!(!bench.view(0).needs_confirmation);
    assert_eq!(bench.tap(0).as_deref(), Some("lock"));
}

#[test]
fn a_second_tap_before_the_event_goes_back_the_other_way() {
    let mut bench = Bench::new(lock("locked"));
    assert_eq!(bench.tap(0).as_deref(), Some("unlock"));
    bench.tile.command_finished(Ok(()));
    assert_eq!(bench.tap(200).as_deref(), Some("lock"));
}

#[test]
fn a_tap_that_is_asked_about_says_which_way_it_goes() {
    let outright = |state: &str| {
        let bench = Bench::new(entity("switch.gate_motor", state, json!({})));
        let call = bench.tile.tap_outright(bench.at(0));
        call.map(|call| call.service)
    };
    assert_eq!(outright("off").as_deref(), Some("turn_on"));
    assert_eq!(outright("on").as_deref(), Some("turn_off"));
    assert_eq!(outright("unavailable"), None);

    // From what is on show, as the tap itself goes, and not while the last is on its way.
    let mut bench = Bench::new(lock("locked"));
    let service = |bench: &Bench| {
        let call = bench.tile.tap_outright(bench.at(200));
        call.map(|call| call.service)
    };
    assert_eq!(service(&bench).as_deref(), Some("unlock"));
    bench.tap(0);
    assert_eq!(service(&bench), None);
    bench.tile.command_finished(Ok(()));
    assert_eq!(service(&bench).as_deref(), Some("lock"));
}

#[test]
fn a_silent_player_is_asked_about_the_way_a_press_of_it_goes() {
    // Home Assistant's own toggle turns a player on when it is off, idle or in standby.
    for (state, service) in [
        ("playing", "turn_off"),
        ("paused", "turn_off"),
        ("buffering", "turn_off"),
        ("on", "turn_off"),
        ("idle", "turn_on"),
        ("standby", "turn_on"),
        ("off", "turn_on"),
    ] {
        let mut bench = Bench::new(entity("media_player.gramophone", state, json!({})));
        let call = bench.tile.tap_outright(bench.at(0)).unwrap();
        assert_eq!(call.service, service, "{state}");
        // And that is what is shown until the server has spoken.
        assert_eq!(bench.tap(0).as_deref(), Some("toggle"));
        assert_eq!(bench.view(10).is_on, service == "turn_on", "{state}");
    }
}

#[test]
fn a_tile_is_not_interactive_while_its_command_is_in_flight() {
    let blind = entity(
        "cover.library",
        "closed",
        json!({ "supported_features": 3 }),
    );
    let mut bench = Bench::new(blind);
    assert_eq!(bench.tap(0).as_deref(), Some("open_cover"));
    assert_eq!(bench.tap(10), None);
    assert!(bench.tile.secondary().iter().all(|action| !action.enabled));
    bench.tile.command_finished(Ok(()));
    assert!(bench.view(20).is_interactive());
    assert!(bench.tile.secondary()[0].enabled);
}

#[test]
fn a_switch_asked_to_go_off_says_so() {
    let mut bench = Bench::new(entity("switch.kettle", "on", json!({})));
    assert_eq!(bench.tap(0).as_deref(), Some("toggle"));
    assert_eq!(bench.view(10).state_text, "Off");
}

#[test]
fn firing_something_is_not_the_same_as_switching_it_on() {
    let mut bench = Bench::new(entity("automation.dusk", "off", json!({})));
    assert_eq!(bench.tap(0).as_deref(), Some("trigger"));
    assert_eq!(bench.view(10).state_text, "Disabled");
    assert!(!bench.view(10).is_on);
}

#[test]
fn what_only_reports_or_is_away_cannot_be_tapped() {
    assert_eq!(
        Bench::new(entity("sensor.cellar", "4", json!({}))).tap(0),
        None
    );
    let mut away = Bench::new(entity("light.a", "unavailable", json!({})));
    assert_eq!(away.tap(0), None);
    assert!(!away.view(0).is_busy);
}

#[test]
fn a_drag_is_sent_once_when_it_stops() {
    let mut bench = Bench::new(lamp(255.0));
    for (value, millis) in [(80.0, 0), (60.0, 50), (40.0, 100)] {
        assert_eq!(bench.drag(value, millis), None);
    }
    assert_eq!(bench.poll(239), None);
    assert_eq!(bench.tile.next_wake(bench.at(100)), Some(bench.at(240)));
    assert_eq!(bench.poll(240), Some(json!(40)));
    assert_eq!(bench.poll(500), None);
}

#[test]
fn a_state_event_mid_drag_does_not_overwrite_the_slider() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(40.0, 0);
    bench.tile.update(lamp(128.0));
    assert!((bench.slider(50) - 40.0).abs() < 1e-9);
    assert_eq!(bench.poll(140), Some(json!(40)));
}

#[test]
fn the_thumb_ignores_the_ramp_and_then_follows_the_server() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(40.0, 0);
    bench.poll(140);
    bench.tile.slider_finished(Ok(()));
    bench.tile.update(lamp(204.0));
    assert!((bench.slider(1339) - 40.0).abs() < 1e-9);
    assert_eq!(bench.tile.next_wake(bench.at(200)), Some(bench.at(1340)));
    assert!((bench.slider(1340) - 80.0).abs() < 1e-9);
}

#[test]
fn a_refused_level_puts_the_thumb_back_but_not_out_from_under_a_finger() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(40.0, 0);
    bench.poll(140);
    bench.tile.slider_finished(Err("No.".to_owned()));
    assert!((bench.slider(200) - 100.0).abs() < 1e-9);
    assert_eq!(bench.view(200).error.as_deref(), Some("No."));

    bench.drag(40.0, 1000);
    bench.poll(1140);
    bench.drag(20.0, 1150);
    bench.tile.slider_finished(Err("No.".to_owned()));
    assert!((bench.slider(1160) - 20.0).abs() < 1e-9);
}

#[test]
fn a_wobble_after_a_drag_has_settled_is_still_the_same_value() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(40.0, 0);
    assert!(!bench.tile.has_settled_at(40.0));
    bench.poll(140);
    bench.drag(40.2, 300);
    assert!(bench.tile.has_settled_at(40.2));
    // Back where it began, all in one go, is somewhere else.
    bench.drag(100.0, 1500);
    assert!(!bench.tile.has_settled_at(100.0));
    // And so is the same value again once the thumb has gone back to the truth.
    bench.drag(40.0, 1600);
    assert!(!bench.tile.has_settled_at(40.0));
    assert_eq!(bench.poll(1740), Some(json!(40)));
}

#[test]
fn a_light_that_is_away_cannot_be_dimmed() {
    // It still says what it could do, so it still has a slider.
    let modes = json!({ "supported_color_modes": ["brightness"] });
    let mut bench = Bench::new(entity("light.long_table", "unavailable", modes));
    assert!(bench.view(0).slider.is_some());
    bench.drag(40.0, 0);
    assert_eq!(bench.poll(140), None);
    assert!(bench.slider(140).abs() < 1e-9);
}

#[test]
fn a_drag_nobody_polled_for_is_not_lost_to_the_next_one() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(40.0, 0);
    let late = bench.at(5000);
    assert_eq!(bench.tile.next_wake(late), Some(late));
    let overdue = bench.drag(70.0, 5000).unwrap();
    assert_eq!(overdue.data["brightness_pct"], json!(40));
    assert_eq!(bench.poll(5140), Some(json!(70)));
}

#[test]
fn a_wobble_or_nonsense_is_not_a_drag() {
    let mut bench = Bench::new(lamp(255.0));
    bench.drag(99.8, 0);
    bench.drag(f64::NAN, 10);
    assert_eq!(bench.poll(1000), None);
    bench.drag(-20.0, 1000);
    assert!(bench.slider(1000).abs() < 1e-9);
}

#[test]
fn each_kind_of_slider_reads_and_sends_its_own_level() {
    for (id, attributes, role, level, service) in [
        (
            "fan.a",
            json!({ "supported_features": 1, "percentage": 30 }),
            SliderRole::Speed,
            30.0,
            "set_percentage",
        ),
        (
            "cover.a",
            json!({ "supported_features": 4, "current_position": 30 }),
            SliderRole::Position,
            30.0,
            "set_cover_position",
        ),
        (
            "valve.a",
            json!({ "supported_features": 4, "current_position": 30 }),
            SliderRole::Position,
            30.0,
            "set_valve_position",
        ),
        (
            "media_player.a",
            json!({ "supported_features": 4, "volume_level": 0.3 }),
            SliderRole::Volume,
            30.0,
            "volume_set",
        ),
    ] {
        let mut bench = Bench::new(entity(id, "on", attributes));
        assert_eq!(bench.view(0).slider.unwrap().0, role);
        assert!((bench.slider(0) - level).abs() < 1e-9);
        bench.drag(50.0, 0);
        assert_eq!(bench.tile.poll(bench.at(140)).unwrap().service, service);
    }
    let onoff = entity(
        "light.a",
        "on",
        json!({ "supported_color_modes": ["onoff"] }),
    );
    assert_eq!(Bench::new(onoff).view(0).slider, None);
}

#[test]
fn a_tile_goes_by_the_users_name_and_its_room() {
    let mut tile = Tile::new(lamp(1.0), Some(String::new()), None);
    let now = Instant::now();
    assert_eq!(tile.view(now).name, "Long Table");
    assert_eq!(tile.view(now).area, "Light");
    tile.set_label(Some("Feast".to_owned()));
    tile.set_area(Some("Great Hall".to_owned()));
    assert_eq!(tile.view(now).name, "Feast");
    assert_eq!(tile.view(now).area, "Great Hall");
}

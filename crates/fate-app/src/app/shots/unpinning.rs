// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Unpinning one pin after another without moving the hand, and with a key held down.

use std::rc::Rc;

use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

/// More than either list has room for.
const PINS: [&str; 12] = [
    "light.long_table",
    "scene.feast",
    "light.chandelier",
    "cover.tall_curtains",
    "climate.great_hall",
    "media_player.gramophone",
    "lock.front_gate",
    "light.star_ceiling",
    "light.reading_lamp",
    "light.lanterns",
    "light.shelves",
    "switch.kettle",
];

/// Places on the Settings page once it is scrolled to its end: the first row, how far apart the
/// rows are, and the button that unpins one.
const FIRST_ROW: f32 = 130.0;
const PITCH: f32 = 52.0;
const UNPIN: f32 = 1053.0;
/// The third row that is whole when a long list is scrolled to its end, and the ninth pin.
const NEAR_THE_END: f32 = 255.0;
/// The second of six, which leave the page a little shorter.
const SHORT_LIST: f32 = 204.0;
/// The fifth row in the smallest window, moved to be the last one that is whole.
const AT_THE_EDGE: (f32, f32) = (693.0, 485.0);

/// The same for the panel's list, in a panel with room for four rows.
const PANEL_ROW: (f32, f32) = (120.0, 117.0);
const PANEL_UNPIN: f32 = 361.0;
/// Its first whole row when it is scrolled to its end, and the ninth pin.
const PANEL_NEAR_THE_END: f32 = 119.0;
const LOW_PANEL: f32 = 330.0;

fn order(app: &App) -> Vec<String> {
    let settings = app.settings();
    let ids = settings.pinned.iter().map(|pin| pin.entity_id.clone());
    ids.collect()
}

fn page(app: &App) -> Hand<'_> {
    Hand(app.main.window())
}

fn panel(app: &App) -> Hand<'_> {
    Hand(app.panel.window.window())
}

/// Pins the first so many and nothing else, somewhere that no list is on show.
fn pin(app: &Rc<App>, count: usize) {
    app.go(Page::Home);
    for id in order(app) {
        app.toggle_pin(&id);
    }
    for id in &PINS[..count] {
        app.toggle_pin(id);
    }
    let _ = app.main.window().take_snapshot();
    app.go(Page::Settings);
}

/// Whether, of the first `count` pins, those three are gone that begin at `first`.
fn has_lost_three(app: &App, count: usize, first: usize) -> bool {
    let left = order(app);
    let gone: Vec<&str> = PINS[..count]
        .iter()
        .filter(|id| !left.iter().any(|kept| kept == *id))
        .copied()
        .collect();
    eprintln!("       these went: {}", gone.join(", "));
    gone == PINS[first..first + 3]
}

/// Keeps Delete down for as long as it takes to repeat five times.
fn hold_delete(hand: &Hand<'_>) {
    let text = SharedString::from(Key::Delete);
    hand.send(WindowEvent::KeyPressed { text: text.clone() });
    for _ in 0..5 {
        // Each has to be drawn for the next pin to take the keyboard.
        let _ = hand.0.take_snapshot();
        hand.send(WindowEvent::KeyPressRepeated { text: text.clone() });
    }
    hand.send(WindowEvent::KeyReleased { text });
    let _ = hand.0.take_snapshot();
}

fn lowest_row(app: &Rc<App>) {
    page(app).click(UNPIN, FIRST_ROW + PITCH * 5.0);
}

fn row_near_the_end(app: &Rc<App>) {
    page(app).click(UNPIN, NEAR_THE_END);
}

fn row_of_a_short_list(app: &Rc<App>) {
    page(app).click(UNPIN, SHORT_LIST);
}

fn row_at_the_edge(app: &Rc<App>) {
    page(app).click(AT_THE_EDGE.0, AT_THE_EDGE.1);
}

fn lowest_in_panel(app: &Rc<App>) {
    panel(app).click(PANEL_UNPIN, PANEL_ROW.1 + PITCH * 3.0);
}

fn first_at_the_end_of_the_panel(app: &Rc<App>) {
    panel(app).click(PANEL_UNPIN, PANEL_NEAR_THE_END);
}

pub(super) const SHOTS: &[Shot] = &[
    // The list scrolls to show a row that is not whole.
    ("", false, |app| {
        app.main.window().set_size(USUAL);
        pin(app, 12);
    }),
    ("unpinning", false, |app| {
        page(app).wheel(700.0, 700.0, -6000.0);
    }),
    ("", false, lowest_row),
    ("", false, lowest_row),
    ("unpinning-lowest", false, lowest_row),
    ("", false, |app| {
        expect(
            "the pins under a still pointer go one by one",
            has_lost_three(app, 12, 5),
        );
        let hears = app.main.global::<ui::App>();
        page(app).with(Key::Control, |hand| hand.key('6'));
        expect("the keyboard still works", hears.get_page() == 5);
        pin(app, 12);
    }),
    // One that was scrolled to its end is shorter by a row.
    ("", false, |app| {
        page(app).wheel(700.0, 300.0, -3000.0);
    }),
    ("", false, row_near_the_end),
    ("", false, row_near_the_end),
    ("unpinning-end", false, row_near_the_end),
    ("", false, |app| {
        expect(
            "so they do at the end of the list",
            has_lost_three(app, 12, 8),
        );
        pin(app, 6);
    }),
    // And so is a page that was.
    ("unpinning-short", false, |app| {
        page(app).wheel(700.0, 700.0, -6000.0);
    }),
    ("", false, row_of_a_short_list),
    ("", false, row_of_a_short_list),
    ("unpinning-short-end", false, row_of_a_short_list),
    ("", false, |app| {
        expect("and at the end of the page", has_lost_three(app, 6, 1));
        app.main.window().set_size(SMALLEST);
        pin(app, 12);
    }),
    // The page scrolls to show a row that is not whole.
    ("", false, |app| {
        page(app).wheel(500.0, 400.0, -6000.0);
    }),
    ("unpinning-edge", false, |app| {
        page(app).wheel(500.0, 400.0, 411.0);
    }),
    ("", false, row_at_the_edge),
    ("", false, row_at_the_edge),
    ("unpinning-edge-end", false, row_at_the_edge),
    ("", false, |app| {
        expect("and at the edge of the window", has_lost_three(app, 12, 4));
        app.main.window().set_size(USUAL);
        pin(app, 12);
    }),
    ("", false, |app| {
        page(app).wheel(700.0, 700.0, -6000.0);
    }),
    ("unpinning-held-key", false, |app| {
        let hand = page(app);
        hand.click(700.0, FIRST_ROW + PITCH);
        hold_delete(&hand);
        expect(
            "holding Delete unpins one",
            order(app).len() == 11 && !order(app).contains(&PINS[1].to_owned()),
        );
        hand.key(Key::Delete);
        let _ = hand.0.take_snapshot();
        expect(
            "and pressing it again the next",
            order(app).len() == 10 && !order(app).contains(&PINS[2].to_owned()),
        );
        // On to the button of the pin that has the keyboard now.
        hand.key(Key::Tab);
        hand.key(Key::Space);
        let _ = hand.0.take_snapshot();
        hand.key(Key::Delete);
        expect(
            "a button pressed by key leaves the keyboard on the next pin",
            order(app).len() == 8 && order(app)[1] == PINS[5],
        );
    }),
    ("", false, |app| pin(app, 12)),
    ("", true, |app| {
        app.go(Page::Home);
        app.panel.window.set_max_panel_height(LOW_PANEL);
        app.panel.window.global::<ui::Pins>().invoke_arrange(true);
    }),
    ("", true, lowest_in_panel),
    ("", true, lowest_in_panel),
    ("unpinning-panel", true, lowest_in_panel),
    ("", true, |app| {
        expect(
            "the panel's list stays under the pointer too",
            has_lost_three(app, 12, 3),
        );
        let hand = panel(app);
        hand.key(Key::Escape);
        let list = app.panel.window.global::<ui::Pins>();
        expect("and Esc is still heard", !list.get_arranging());
        pin(app, 12);
        app.go(Page::Home);
        list.invoke_arrange(true);
    }),
    ("", true, |app| {
        panel(app).wheel(PANEL_ROW.0, PANEL_ROW.1, -3000.0);
    }),
    ("", true, first_at_the_end_of_the_panel),
    ("", true, first_at_the_end_of_the_panel),
    ("unpinning-panel-end", true, first_at_the_end_of_the_panel),
    ("", true, |app| {
        expect("and so it does at its end", has_lost_three(app, 12, 8));
        let hand = panel(app);
        hand.wheel(PANEL_ROW.0, PANEL_ROW.1, 3000.0);
    }),
    ("unpinning-panel-held-key", true, |app| {
        let hand = panel(app);
        let before = order(app).len();
        hand.click(PANEL_ROW.0, PANEL_ROW.1 + PITCH);
        hold_delete(&hand);
        expect(
            "holding Delete unpins one there as well",
            order(app).len() == before - 1,
        );
        hand.key(Key::Escape);
        app.panel.window.set_max_panel_height(620.0);
    }),
];

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Editing pins, by mouse and by keyboard.

use std::rc::Rc;

use slint::ComponentHandle;
use slint::platform::Key;

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

/// Where the panel's list starts, and how far apart its rows are.
const FIRST_ROW: f32 = 28.0 + 62.0 + 4.0 + 23.0;
const PITCH: f32 = 52.0;

fn order(app: &App) -> Vec<String> {
    app.settings()
        .pinned
        .iter()
        .map(|pin| pin.entity_id.clone())
        .collect()
}

fn panel(app: &App) -> Hand<'_> {
    Hand(app.panel.window.window())
}

/// The middle of the button at the right of the panel's footer.
fn last_button(app: &App) -> (f32, f32) {
    let panel = &app.panel.window;
    (
        28.0 + panel.get_panel_width() - 45.0,
        28.0 + panel.get_panel_height() - 26.0,
    )
}

pub(super) const SHOTS: &[Shot] = &[
    ("pin-card-off", false, |app| {
        app.go(Page::Home);
        app.open_details("sensor.cellar_humidity");
    }),
    ("pin-card-small", false, |app| {
        app.main.window().set_size(SMALLEST);
        app.open_details("light.star_ceiling");
        let _ = app.main.window().take_snapshot();
        Hand(app.main.window()).wheel(600.0, 300.0, -2000.0);
    }),
    ("pin-card-opens", false, |app| {
        Hand(app.main.window()).click(692.0, 359.0);
    }),
    ("pin-card-on", false, |app| {
        app.main.window().set_size(USUAL);
        app.open_details("scene.feast");
    }),
    ("pin-card-changed", false, |app| {
        let hand = Hand(app.main.window());
        // The field, then the two switches below it.
        let sheet = app
            .main
            .window()
            .size()
            .to_logical(app.main.window().scale_factor());
        let x = sheet.width - 12.0 - 20.0 - 40.0;
        hand.click(x - 120.0, 292.0);
        hand.write("The banquet ");
        hand.click(x, 382.0);
    }),
    ("pin-card-saved", false, |app| {
        let settings = app.settings();
        let pin = settings.pin("scene.feast").cloned().unwrap_or_default();
        expect(
            "a typed label is saved",
            pin.label.as_deref() == Some("The banquet"),
        );
        expect("a switch changes the pin", pin.confirm_before_running);
        let shown = app.board.borrow().view("scene.feast");
        expect(
            "the tile goes by it",
            shown.is_some_and(|tile| tile.name == "The banquet"),
        );
        drop(settings);
        app.update_settings(|settings| settings.set_default_pin("light.long_table", true));
        app.open_details("lock.front_gate");
    }),
    ("panel-arrange", true, |app| {
        app.close_details();
        let (x, y) = last_button(app);
        panel(app).click(x, y);
    }),
    ("panel-arrange-dragging", true, |app| {
        let hand = panel(app);
        hand.down(120.0, FIRST_ROW);
        for step in 1..=8_u8 {
            hand.go(121.0, FIRST_ROW + PITCH * 3.2 * f32::from(step) / 8.0);
        }
        expect(
            "nothing is saved while dragging",
            order(app)[0] == "light.long_table",
        );
    }),
    ("panel-arrange-dropped", true, |app| {
        panel(app).up(121.0, FIRST_ROW + PITCH * 3.2);
    }),
    ("panel-arrange-keys", true, |app| {
        expect(
            "a pin dropped fourth is fourth",
            order(app)[3] == "light.long_table",
        );
        expect("the panel stays while arranging", app.panel_stays());
        // The keyboard is on the first row that was, which is fourth now.
        let hand = panel(app);
        hand.with(Key::Alt, |hand| {
            hand.key(Key::UpArrow);
            hand.key(Key::UpArrow);
        });
        expect(
            "Alt and an arrow moves a pin",
            order(app)[1] == "light.long_table",
        );
    }),
    ("panel-arrange-removed", true, |app| {
        panel(app).key(Key::Delete);
    }),
    ("panel-arrange-put-back", true, |app| {
        expect(
            "Delete unpins",
            !order(app).contains(&"light.long_table".to_owned()),
        );
        let (x, y) = last_button(app);
        panel(app).click(x - 90.0, y);
    }),
    ("panel-arrange-scrolled", true, |app| {
        expect("a pin can be put back", order(app)[1] == "light.long_table");
        let settings = app.settings();
        let pin = settings.pin("light.long_table");
        expect("as it was", pin.is_some_and(|pin| pin.is_default_action));
        drop(settings);
        // Held at the lower edge, a list too long for its panel scrolls by itself to its end.
        app.panel.window.set_max_panel_height(330.0);
        let hand = panel(app);
        let bottom = 28.0 + app.panel.window.get_panel_height() - 56.0;
        hand.down(120.0, FIRST_ROW);
        for step in 1..=8_u8 {
            hand.go(
                121.0,
                FIRST_ROW + (bottom - FIRST_ROW) * f32::from(step) / 8.0,
            );
        }
    }),
    ("panel-arranged", true, |app| {
        let first = order(app)[0].clone();
        let bottom = 28.0 + app.panel.window.get_panel_height() - 56.0;
        panel(app).up(121.0, bottom);
        app.panel.window.set_max_panel_height(620.0);
        // Letting go is noticed when the panel is next drawn.
        let _ = app.panel.window.window().take_snapshot();
        slint::Timer::single_shot(std::time::Duration::from_millis(200), {
            let app = Rc::downgrade(app);
            move || {
                if let Some(app) = app.upgrade() {
                    expect(
                        "the list scrolls under a held pin",
                        order(&app).last() == Some(&first),
                    );
                    panel(&app).key(Key::Escape);
                    let list = app.panel.window.global::<ui::Pins>();
                    expect("Esc finishes arranging", !list.get_arranging());
                    expect("and leaves the panel open", app.panel.is_open());
                }
            }
        });
    }),
];

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The pins on the Settings page, a pin whose device has gone, and taking away the last one.

use fate_core::layout::{Surface as Ground, WidgetKind, WidgetSpec};
use slint::ComponentHandle;
use slint::platform::Key;

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

/// The device that is pinned and is not in the house.
const GONE: &str = "light.long_gone";

/// Places on the Settings page once it is scrolled to its end: the first row, how far apart the
/// rows are, the last row of a list scrolled to its end, and the button that unpins it.
const FIRST_ROW: (f32, f32) = (700.0, 130.0);
const PITCH: f32 = 52.0;
const LAST_ROW: f32 = 411.0;
const UNPIN: f32 = 1053.0;

/// The first row of the panel's list.
const PANEL_ROW: (f32, f32) = (120.0, 117.0);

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

/// Presses Delete on one pin after another. Each has to be drawn for the next to take the keyboard.
fn delete_all(app: &App, hand: &Hand<'_>) {
    for _ in 0..order(app).len() {
        hand.key(Key::Delete);
        let _ = hand.0.take_snapshot();
    }
}

pub(super) const SHOTS: &[Shot] = &[
    ("", true, |app| {
        app.toggle_pin(GONE);
        app.update_settings(|settings| {
            settings.set_default_pin(GONE, true);
            let mut widget = WidgetSpec::all_lights_off();
            widget.kind = WidgetKind::QuickAction;
            widget.clamp_to(Ground::Flyout.columns());
            // With widgets of its own, the panel has nowhere to put pins in order.
            settings.flyout_widgets = Some(vec![widget]);
        });
    }),
    ("", false, |app| {
        app.close_details();
        app.main.window().set_size(USUAL);
        app.go(Page::Settings);
    }),
    ("pinned-items", false, |app| {
        page(app).wheel(700.0, 400.0, -6000.0);
    }),
    ("pinned-items-dragging", false, |app| {
        let hand = page(app);
        hand.down(FIRST_ROW.0, FIRST_ROW.1);
        for step in 1..=8_u8 {
            hand.go(
                FIRST_ROW.0,
                FIRST_ROW.1 + PITCH * 3.2 * f32::from(step) / 8.0,
            );
        }
        let before = order(app);
        hand.key(Key::Delete);
        expect("a pin in hand cannot be unpinned", order(app) == before);
    }),
    ("", false, |app| {
        let first = order(app)[0].clone();
        page(app).up(FIRST_ROW.0, FIRST_ROW.1 + PITCH * 3.2);
        let _ = app.main.window().take_snapshot();
        expect("a pin dropped fourth is fourth", order(app)[3] == first);
        page(app).with(Key::Alt, |hand| {
            hand.key(Key::UpArrow);
            hand.key(Key::UpArrow);
        });
        expect("Alt and an arrow moves it", order(app)[1] == first);
        // To the end of the list, not of the page.
        page(app).wheel(700.0, 400.0, -3000.0);
    }),
    ("pinned-items-gone", false, |app| {
        expect(
            "the device that is gone is last",
            order(app).last().is_some_and(|id| id == GONE),
        );
    }),
    ("pinned-items-removed", false, |app| {
        page(app).click(UNPIN, LAST_ROW);
        expect(
            "a pin whose device is gone can be taken away",
            !order(app).iter().any(|id| id == GONE),
        );
        let list = app.main.global::<ui::Pins>();
        expect("and put back", list.get_removed() == "Long Gone");
    }),
    ("pinned-items-empty", false, |app| {
        app.main.global::<ui::Pins>().invoke_undo();
        let _ = app.main.window().take_snapshot();
        let settings = app.settings();
        let is_default = settings.pin(GONE).is_some_and(|pin| pin.is_default_action);
        drop(settings);
        expect("as it was", is_default);
        delete_all(app, &page(app));
        expect("the last pin can go", order(app).is_empty());
    }),
    ("pinned-items-last-back", false, |app| {
        page(app).key(Key::Return);
        expect(
            "the keyboard is on the way back",
            order(app).len() == 1 && app.main.global::<ui::Pins>().get_removed() == "",
        );
    }),
    ("", false, |app| {
        page(app).key(Key::Delete);
        expect("and then on the pin", order(app).is_empty());
        app.go(Page::Home);
        for id in ["light.long_table", "scene.feast"] {
            app.toggle_pin(id);
        }
        app.update_settings(|settings| settings.flyout_widgets = None);
        app.lay_out();
        let _ = app.main.window().take_snapshot();
        expect(
            "nothing is left to put back after leaving the page",
            app.main.global::<ui::Pins>().get_removed() == "",
        );
    }),
    ("", true, |app| {
        app.panel.window.global::<ui::Pins>().invoke_arrange(true);
    }),
    ("panel-arrange-held-delete", true, |app| {
        let hand = panel(app);
        hand.down(PANEL_ROW.0, PANEL_ROW.1);
        hand.go(PANEL_ROW.0, PANEL_ROW.1 + 20.0);
        hand.key(Key::Delete);
        expect("nor can one in hand in the panel", order(app).len() == 2);
        hand.up(PANEL_ROW.0, PANEL_ROW.1);
        // Letting go is noticed when the panel is next drawn.
        let _ = hand.0.take_snapshot();
    }),
    ("panel-arrange-last-gone", true, |app| {
        delete_all(app, &panel(app));
        let list = app.panel.window.global::<ui::Pins>();
        expect(
            "the keyboard goes from one pin to the next until there is none",
            order(app).is_empty(),
        );
        expect(
            "and is offered back",
            list.get_arranging() && list.get_removed() != "",
        );
    }),
    ("panel-arrange-last-back", true, |app| {
        panel(app).key(Key::Return);
        expect("by the key that is under the hand", order(app).len() == 1);
    }),
    ("panel-arrange-done", true, |app| {
        app.toggle_pin(&order(app)[0]);
        expect(
            "with none at all it stops",
            !app.panel.window.global::<ui::Pins>().get_arranging(),
        );
    }),
    ("", false, |app| {
        app.main.window().set_size(SMALLEST);
        app.go(Page::Settings);
    }),
    ("pinned-items-none", false, |app| {
        page(app).wheel(500.0, 300.0, -6000.0);
    }),
    ("pinned-items-small", false, |app| {
        for id in [
            GONE,
            "light.long_table",
            "scene.feast",
            "light.chandelier",
            "cover.tall_curtains",
            "climate.great_hall",
            "lock.front_gate",
        ] {
            app.toggle_pin(id);
        }
        let _ = app.main.window().take_snapshot();
        page(app).wheel(500.0, 100.0, -160.0);
    }),
];

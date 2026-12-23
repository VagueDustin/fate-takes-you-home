// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures of the widgets and of arranging them, by pressing what a person would press.
//!
//! Each step also says so when what it did had no effect, because a picture of a grid cannot show
//! whether the pointer or the keyboard put it that way.

use std::rc::Rc;

use fate_core::layout::{ALL_LIGHTS_OFF, GridCell, WidgetKind, WidgetSpec};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, Model, SharedString};

use super::{App, Page, Shot};
use crate::ui::{self, WidgetData};

const LEFT: PointerEventButton = PointerEventButton::Left;

pub(super) const SHOTS: &[Shot] = &[
    ("layout-arrange", false, |app| {
        app.go(Page::Home);
        size(app, 1120.0, 760.0);
        page(app).invoke_arrange();
    }),
    ("layout-drag", false, |app| {
        // Long Table, to where Gramophone is.
        press(app, cell(0.9, 1.5));
        for step in 1..=20_u8 {
            let along = f32::from(step) / 20.0;
            drag(app, cell(0.9 + 3.9 * along, 1.5 + 1.1 * along));
        }
        check(app, "the widget is in hand", page(app).get_held() == 1);
    }),
    ("layout-dropped", false, |app| {
        release(app, cell(4.8, 2.6));
        check(app, "two of a size swap", at(app, 1) == (4, 2, 2, 1));
        check(app, "two of a size swap", at(app, 6) == (0, 1, 2, 1));
        check(
            app,
            "what is dropped is selected",
            page(app).get_selected() == 1,
        );
    }),
    ("layout-resize", false, |app| {
        // Chandelier, by its corner.
        press(app, cell(3.85, 1.8));
        for step in 1..=10_u8 {
            let along = f32::from(step) / 10.0;
            drag(app, cell(3.85 + along, 1.8 + 0.9 * along));
        }
        check(app, "it grows", at(app, 2) == (2, 1, 3, 2));
    }),
    ("layout-resized", false, |app| {
        release(app, cell(4.85, 2.7));
        check(app, "it stays that size", at(app, 2) == (2, 1, 3, 2));
    }),
    ("layout-keys", false, |app| {
        let before = at(app, 2);
        key(app, Key::RightArrow);
        check(app, "an arrow moves it", at(app, 2).0 == before.0 + 1);
        hold(app, Key::Shift, |app| key(app, Key::LeftArrow));
        check(
            app,
            "Shift and an arrow resize it",
            at(app, 2).2 == before.2 - 1,
        );
        key(app, Key::F2);
    }),
    ("layout-renamed", false, |app| {
        write(app, "Candles");
        key(app, Key::Return);
        check(app, "F2 renames it", widget(app, 2).name == "Candles");
    }),
    ("layout-removed", false, |app| {
        let before = widgets(app);
        key(app, Key::Delete);
        check(app, "Delete removes it", widgets(app) == before - 1);
    }),
    ("layout-undone", false, |app| {
        let before = widgets(app);
        // The keyboard has to have gone to a neighbour for this to work at all.
        key(app, Key::DownArrow);
        hold(app, Key::Control, |app| {
            write(app, "z");
            write(app, "z");
        });
        check(app, "Ctrl and Z bring it back", widgets(app) == before + 1);
        check(app, "with its name", widget(app, 2).name == "Candles");
    }),
    ("layout-scrolled", false, |app| {
        size(app, 760.0, 520.0);
        // Held at the bottom edge, where the page has to come to the pointer.
        press(app, LogicalPosition::new(300.0, 300.0));
        drag(app, LogicalPosition::new(300.0, 400.0));
        drag(app, LogicalPosition::new(300.0, 452.0));
    }),
    ("layout-abandoned", false, |app| {
        check(
            app,
            "the grid scrolls under a pointer at its edge",
            page(app).get_held() >= 0 && page(app).get_held_y() > 380.0,
        );
        let held = page(app).get_held();
        key(app, Key::Escape);
        check(app, "Escape lets go", page(app).get_held() < 0);
        check(app, "and goes on arranging", page(app).get_arranging());
        release(app, LogicalPosition::new(300.0, 452.0));
        check(
            app,
            "it is where it was",
            held >= 0 && page(app).get_dirty(),
        );
    }),
    ("layout-escape", false, |app| {
        size(app, 1120.0, 760.0);
        key(app, Key::Escape);
        check(app, "Escape asks first", page(app).get_arranging());
        page(app).invoke_begin_pick();
    }),
    ("layout-picker", false, |app| {
        write(app, "cel");
        key(app, Key::DownArrow);
        check(
            app,
            "typing searches",
            page(app).get_picks().row_count() < 12,
        );
    }),
    ("layout-added", false, |app| {
        let before = widgets(app);
        key(app, Key::Return);
        check(app, "Enter adds it", widgets(app) == before + 1);
        check(app, "the picker closes", !page(app).get_picking());
        check(
            app,
            "the new one is selected",
            page(app).get_selected() == before,
        );
    }),
    ("layout-panel", false, |app| {
        page(app).invoke_choose_surface(1)
    }),
    ("layout-cancelled", false, |app| {
        page(app).invoke_cancel();
        check(
            app,
            "Cancel saves nothing",
            app.settings().home_widgets.is_none(),
        );
    }),
    ("layout-every-kind", false, |app| {
        app.update_settings(|settings| {
            settings.home_widgets = Some(every_kind());
            settings.show_home_summary = true;
        });
        app.lay_out();
    }),
    ("layout-every-kind-narrow", false, |app| {
        size(app, 760.0, 900.0)
    }),
    ("layout-every-kind-wide", false, |app| {
        size(app, 1800.0, 900.0)
    }),
    ("layout-tapped", false, |app| {
        size(app, 1120.0, 900.0);
        click(app, "light.chandelier");
        click(app, "light.long_table");
    }),
    ("layout-question", false, |app| {
        let lamps: Vec<bool> = page(app)
            .get_widgets()
            .iter()
            .filter(|widget| widget.tile.id == "light.long_table")
            .map(|widget| widget.tile.on)
            .collect();
        check(
            app,
            "a lamp shown twice agrees with itself",
            lamps == [false, false],
        );
        click(app, "lock.front_gate");
        let question = app.main.global::<ui::Confirm>().get_title();
        check(
            app,
            "unlocking asks first",
            question == "Unlock Front Gate?",
        );
    }),
    ("layout-kept", false, |app| {
        app.confirm(super::Surface::Main, false);
        page(app).invoke_arrange();
        page(app).invoke_select(0);
        page(app).invoke_refocus();
    }),
    ("layout-done", false, |app| {
        let was = at(app, 0);
        key(app, Key::F2);
        write(app, "Oops");
        key(app, Key::Escape);
        check(
            app,
            "Escape forgets a name",
            widget(app, 0).name == "Long Table",
        );
        hold(app, Key::Shift, |app| key(app, Key::DownArrow));
        check(app, "and the keyboard is back", at(app, 0).3 == was.3 + 1);
        page(app).invoke_done();
        let saved = app.settings().home_widgets.clone().unwrap_or_default();
        check(
            app,
            "Done saves it",
            saved.first().is_some_and(|widget| widget.h == 3),
        );
        check(app, "Done leaves", !page(app).get_arranging());
        app.update_settings(|settings| settings.home_widgets = Some(every_kind()));
    }),
    ("layout-tiny", false, |app| {
        page(app).invoke_arrange();
        size(app, 760.0, 900.0);
    }),
    ("layout-panel-kinds", false, |app| {
        size(app, 1120.0, 900.0);
        page(app).invoke_cancel();
        app.update_settings(|settings| settings.flyout_widgets = Some(panel_kinds()));
        app.lay_out();
        page(app).invoke_arrange();
        page(app).invoke_choose_surface(1);
    }),
    ("layout-panel-window", true, |app| page(app).invoke_done()),
    ("layout-panel-pins", true, |app| {
        app.update_settings(|settings| {
            settings.flyout_widgets = None;
            settings.home_widgets = None;
            settings.show_home_summary = false;
        });
        app.lay_out();
        size(app, 1120.0, 760.0);
    }),
];

fn page(app: &Rc<App>) -> ui::Layout<'_> {
    app.main.global::<ui::Layout>()
}

fn check(_: &Rc<App>, what: &str, holds: bool) {
    if !holds {
        eprintln!("FAILED: {what}");
    }
}

fn widgets(app: &Rc<App>) -> i32 {
    i32::try_from(page(app).get_widgets().row_count()).unwrap_or(-1)
}

fn widget(app: &Rc<App>, index: usize) -> WidgetData {
    page(app).get_widgets().row_data(index).unwrap_or_default()
}

fn at(app: &Rc<App>, index: usize) -> (i32, i32, i32, i32) {
    let widget = widget(app, index);
    (widget.x, widget.y, widget.w, widget.h)
}

fn size(app: &Rc<App>, width: f32, height: f32) {
    app.main.window().set_size(LogicalSize::new(width, height));
}

/// A place on the grid of the full window at its usual size, in cells.
fn cell(across: f32, down: f32) -> LogicalPosition {
    LogicalPosition::new(264.0 + across * 844.0 / 6.0, 224.0 + down * 96.0)
}

fn press(app: &Rc<App>, position: LogicalPosition) {
    let window = app.main.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: LEFT,
    });
}

/// Presses the first widget of a device, wherever the page has put it.
fn click(app: &Rc<App>, id: &str) {
    let rows = page(app).get_widgets();
    let Some(widget) = rows.iter().find(|widget| widget.tile.id == id) else {
        return check(app, id, false);
    };
    let half = |size: i32| f32::from(i16::try_from(size).unwrap_or(1)) / 2.0;
    let (x, y) = (widget.x + widget.w / 2, widget.y);
    // The full page begins higher than the one being arranged, and has the summary on it.
    let across = half(2 * x) + 0.3;
    let position = LogicalPosition::new(
        264.0 + across * 844.0 / 6.0,
        152.0 + half(2 * y) * 96.0 + 20.0,
    );
    press(app, position);
    release(app, position);
}

fn drag(app: &Rc<App>, position: LogicalPosition) {
    let window = app.main.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
}

fn release(app: &Rc<App>, position: LogicalPosition) {
    let window = app.main.window();
    window.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: LEFT,
    });
}

fn key(app: &Rc<App>, key: impl Into<SharedString>) {
    let text = key.into();
    let window = app.main.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

fn write(app: &Rc<App>, text: &str) {
    for letter in text.chars() {
        key(app, letter);
    }
}

fn hold(app: &Rc<App>, held: Key, act: impl Fn(&Rc<App>)) {
    let text = SharedString::from(held);
    let window = app.main.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    act(app);
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

fn placed(kind: WidgetKind, id: &str, x: i32, y: i32, w: i32, h: i32) -> WidgetSpec {
    let mut spec = WidgetSpec::new(kind, w, h);
    spec.entity_id = (!id.is_empty()).then(|| id.to_owned());
    if kind == WidgetKind::QuickAction && id.is_empty() {
        spec.action = Some(ALL_LIGHTS_OFF.to_owned());
    }
    spec.place(GridCell::new(x, y, w, h));
    spec
}

fn every_kind() -> Vec<WidgetSpec> {
    use WidgetKind::{Activity, QuickAction, Rooms, Sparkline, Tile};
    let mut renamed = placed(Tile, "light.long_table", 3, 1, 1, 1);
    renamed.label = Some("Feast lights".to_owned());
    vec![
        placed(Tile, "light.long_table", 0, 0, 2, 2),
        placed(Sparkline, "sensor.cellar_temperature", 2, 0, 3, 2),
        placed(Tile, "sensor.cellar_humidity", 5, 0, 1, 1),
        placed(Tile, "light.chandelier", 5, 1, 1, 1),
        WidgetSpec {
            x: 0,
            y: 2,
            ..renamed
        },
        placed(QuickAction, "scene.feast", 1, 2, 1, 1),
        placed(QuickAction, "", 2, 2, 2, 1),
        placed(Tile, "sensor.courtyard_temperature", 4, 2, 2, 2),
        placed(Tile, "light.not_there", 0, 3, 2, 1),
        placed(Sparkline, "sensor.kitchen_power", 2, 3, 2, 1),
        placed(Rooms, "", 0, 4, 4, 2),
        placed(Activity, "", 4, 4, 2, 2),
        placed(Tile, "lock.front_gate", 0, 6, 2, 1),
        placed(QuickAction, "lock.front_gate", 2, 6, 1, 1),
        placed(Tile, "fan.cellar", 3, 6, 1, 1),
        placed(Tile, "fan.cellar", 4, 6, 2, 1),
    ]
}

fn panel_kinds() -> Vec<WidgetSpec> {
    use WidgetKind::{QuickAction, Sparkline, Tile};
    vec![
        placed(Tile, "light.long_table", 0, 0, 4, 1),
        placed(Tile, "light.chandelier", 0, 1, 2, 1),
        placed(QuickAction, "scene.feast", 2, 1, 1, 1),
        placed(QuickAction, "", 3, 1, 1, 1),
        placed(Sparkline, "sensor.cellar_temperature", 0, 2, 4, 2),
        placed(Tile, "climate.great_hall", 0, 4, 3, 1),
        placed(Tile, "sensor.cellar_humidity", 3, 4, 1, 1),
    ]
}

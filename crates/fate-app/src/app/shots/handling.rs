// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Presses that go wrong half way through: arranging widgets with a hand that slips, a key pressed
//! at the wrong moment, or a page that moves underneath.

use std::rc::Rc;

use fate_core::layout::{GridCell, Surface as Ground, WidgetKind, WidgetSpec};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

/// Places in the smallest window while Home is being arranged: on the part of Tall Curtains that
/// shows, and on Long Table.
const HALF_HIDDEN: (f32, f32) = (300.0, 445.0);
const IN_VIEW: (f32, f32) = (300.0, 380.0);

/// Places in the usual one: Long Table, where Gramophone is, the switch in the bar above, and the
/// week at the foot, for a graph.
const LONG_TABLE: (f32, f32) = (390.0, 368.0);
const FAR: (f32, f32) = (940.0, 474.0);
const SUMMARY: (f32, f32) = (1076.0, 130.0);
const WEEK: (f32, f32) = (849.0, 730.0);

fn page(app: &App) -> ui::Layout<'_> {
    app.main.global::<ui::Layout>()
}

fn hand(app: &App) -> Hand<'_> {
    Hand(app.main.window())
}

/// Every widget by its name and its cells.
fn places(app: &App) -> Vec<(String, [i32; 4])> {
    page(app)
        .get_widgets()
        .iter()
        .map(|widget| {
            let cells = [widget.x, widget.y, widget.w, widget.h];
            (widget.name.to_string(), cells)
        })
        .collect()
}

fn name(app: &App, index: usize) -> String {
    let widget = page(app).get_widgets().row_data(index);
    widget.unwrap_or_default().name.to_string()
}

/// Nothing is in hand, and nothing has been changed that would have to be undone.
fn untouched(app: &App) -> bool {
    page(app).get_held() < 0 && !page(app).get_dirty() && !page(app).get_can_undo()
}

fn drag_long_table(app: &App) {
    let hand = hand(app);
    hand.down(LONG_TABLE.0, LONG_TABLE.1);
    for step in 1..=20_u8 {
        let along = f32::from(step) / 20.0;
        hand.go(
            LONG_TABLE.0 + (FAR.0 - LONG_TABLE.0) * along,
            LONG_TABLE.1 + (FAR.1 - LONG_TABLE.1) * along,
        );
    }
    expect("the widget is in hand", page(app).get_held() == 1);
}

fn graph(app: &Rc<App>) {
    let mut graph = WidgetSpec::for_surface(
        WidgetKind::Sparkline,
        Some("sensor.cellar_temperature"),
        Ground::Home,
    );
    graph.place(GridCell::new(0, 0, 3, 2));
    app.update_settings(|settings| settings.home_widgets = Some(vec![graph]));
}

/// A lamp and a reading in one cell each, where there is no room for a button of three dots.
fn small_ones(app: &Rc<App>) {
    let small = |id: &str, x| {
        let mut spec = WidgetSpec::for_surface(WidgetKind::Tile, Some(id), Ground::Home);
        spec.place(GridCell::new(x, 0, 1, 1));
        spec
    };
    let both = vec![
        small("light.long_table", 0),
        small("sensor.cellar_temperature", 1),
    ];
    app.update_settings(|settings| settings.home_widgets = Some(both));
}

/// Tabs to a widget and presses a key on it, until that opens the details of `id`. Returns how many
/// Tabs it took.
fn tab_and_press(app: &App, id: &str, press: impl Fn(&Hand<'_>)) -> Option<usize> {
    (1..=30).find(|_| {
        hand(app).key(Key::Tab);
        press(&hand(app));
        app.details_entity().as_deref() == Some(id)
    })
}

pub(super) const SHOTS: &[Shot] = &[
    ("handling-small", false, |app| {
        app.go(Page::Home);
        app.main.window().set_size(SMALLEST);
        page(app).invoke_arrange();
    }),
    ("", false, |app| {
        hand(app).down(HALF_HIDDEN.0, HALF_HIDDEN.1);
    }),
    ("handling-pressed", false, |app| {
        expect(
            "a press on a widget half out of view does not pick it up",
            page(app).get_held() < 0,
        );
        expect("it selects it", page(app).get_selected() == 4);
        hand(app).up(HALF_HIDDEN.0, HALF_HIDDEN.1);
    }),
    ("", false, |app| {
        expect("and a click moves nothing", untouched(app));
        hand(app).down(IN_VIEW.0, IN_VIEW.1);
        // What the page says when it has scrolled. Nothing makes it do so under a button held still
        // any more, but the next thing that does must not start a drag.
        page(app).invoke_scrolled(60.0);
        expect("scrolling alone is not a drag", page(app).get_held() < 0);
        hand(app).up(IN_VIEW.0, IN_VIEW.1);
        expect("and moves nothing", untouched(app));
    }),
    ("", false, |app| {
        app.main.window().set_size(USUAL);
    }),
    ("handling-caps-lock", false, |app| {
        let before = places(app);
        hand(app).click(LONG_TABLE.0, LONG_TABLE.1);
        hand(app).key(Key::RightArrow);
        expect("the keyboard is on what was clicked", places(app) != before);
        hand(app).with(Key::Control, |hand| hand.key('Z'));
        expect("Ctrl and a capital Z undo", places(app) == before);
        expect("and leave nothing to undo", untouched(app));
    }),
    ("handling-delete", false, |app| {
        let before = places(app);
        drag_long_table(app);
        hand(app).key(Key::Delete);
        hand(app).with(Key::Control, |hand| hand.key('z'));
        hand(app).key(Key::LeftArrow);
        expect(
            "no key but Esc means anything with a widget in hand",
            page(app).get_held() == 1 && places(app).len() == before.len(),
        );
        // A screen reader can still press Remove.
        page(app).invoke_remove(1);
        let left: Vec<_> = before
            .into_iter()
            .filter(|(name, _)| name != "Long Table")
            .collect();
        expect("removing it lets go of it", page(app).get_held() < 0);
        expect("the others stay where they were", places(app) == left);
        hand(app).go(FAR.0, FAR.1 - 40.0);
        hand(app).up(FAR.0, FAR.1 - 40.0);
        expect("also once the button is up", places(app) == left);
        page(app).invoke_undo();
        expect("and it can be brought back", untouched(app));
    }),
    ("handling-right-click", false, |app| {
        let before = places(app);
        drag_long_table(app);
        let position = LogicalPosition::new(FAR.0, FAR.1);
        let button = PointerEventButton::Right;
        hand(app).send(WindowEvent::PointerPressed { position, button });
        hand(app).send(WindowEvent::PointerReleased { position, button });
        expect(
            "a right click lets go of a widget",
            page(app).get_held() < 0,
        );
        hand(app).go(100.0, 500.0);
        hand(app).up(100.0, 500.0);
        expect("which goes home", places(app) == before && untouched(app));
    }),
    ("", false, |app| {
        hand(app).click(LONG_TABLE.0, LONG_TABLE.1);
        hand(app).key(Key::F2);
    }),
    ("", false, |app| {
        hand(app).write("Feast lamp");
        hand(app).click(SUMMARY.0, SUMMARY.1);
        expect("the switch is on", page(app).get_summary());
    }),
    ("handling-named", false, |app| {
        expect(
            "a name being typed survives the switch",
            name(app, 1) == "Feast lamp" && page(app).get_name() == "Feast lamp",
        );
        page(app).invoke_undo();
        page(app).invoke_undo();
        expect("each is a step of its own", untouched(app));
        page(app).invoke_begin_pick();
    }),
    ("", false, |app| {
        hand(app).key(Key::Escape);
    }),
    ("handling-escape", false, |app| {
        expect("Esc closes the picker", !page(app).get_picking());
        expect("and not the mode behind it", page(app).get_arranging());
        // The first empties a search, as everywhere, and the next one closes.
        page(app).invoke_begin_pick();
    }),
    ("", false, |app| {
        hand(app).write("cel");
        hand(app).key(Key::Escape);
        expect("Esc empties a search first", page(app).get_picking());
        page(app).invoke_search("".into());
    }),
    ("handling-picker-shut", false, |app| {
        page(app).invoke_choose_surface(1);
        expect(
            "the picker closes when the other grid is wanted",
            !page(app).get_picking() && page(app).get_of_panel(),
        );
        // What it listed is still there to be asked for.
        let picks = page(app).get_picks();
        let rooms = picks.iter().position(|pick| pick.id == "rooms");
        let before = places(app).len();
        page(app).invoke_pick(rooms.and_then(|at| i32::try_from(at).ok()).unwrap_or(-1));
        expect(
            "the panel is not given a widget it cannot show",
            rooms.is_some() && places(app).len() == before,
        );
        page(app).invoke_cancel();
        graph(app);
        page(app).invoke_arrange();
    }),
    ("handling-graph", false, |app| {
        hand(app).click(LONG_TABLE.0, 300.0);
        hand(app).key(Key::F2);
    }),
    ("handling-graph-named", false, |app| {
        hand(app).write("Cellar");
        hand(app).click(WEEK.0, WEEK.1);
        expect("the graph looks back a week", page(app).get_hours() == 2);
        expect(
            "a name being typed survives the range",
            name(app, 0) == "Cellar",
        );
        page(app).invoke_cancel();
    }),
    ("handling-narrow", false, |app| {
        app.update_settings(|settings| settings.home_widgets = None);
        app.main
            .window()
            .set_size(slint::LogicalSize::new(860.0, 620.0));
    }),
    ("handling-one-cell", false, |app| {
        app.main.window().set_size(USUAL);
        small_ones(app);
        app.main.invoke_take_focus();
    }),
    ("handling-menu-key", false, |app| {
        let tabs = tab_and_press(app, "light.long_table", |hand| hand.key(Key::Menu));
        expect("the Menu key opens the details of a lamp", tabs.is_some());
        app.close_details();
        let again = tab_and_press(app, "light.long_table", |hand| {
            hand.with(Key::Shift, |hand| hand.key(Key::F10));
        });
        expect("so do Shift and F10", again.is_some());
        app.close_details();
        let lamp = app.board.borrow().view("light.long_table");
        let was_on = lamp.is_some_and(|lamp| lamp.is_on);
        for _ in 0..tabs.unwrap_or_default() + 1 {
            hand(app).key(Key::Tab);
        }
        hand(app).key(Key::Return);
        expect(
            "a reading in one cell opens its own",
            app.details_entity().as_deref() == Some("sensor.cellar_temperature"),
        );
        let lamp = app.board.borrow().view("light.long_table");
        expect(
            "and nothing was switched on the way",
            lamp.is_some_and(|lamp| lamp.is_on) == was_on,
        );
    }),
    ("", false, |app| {
        app.close_details();
        app.update_settings(|settings| settings.home_widgets = None);
    }),
];

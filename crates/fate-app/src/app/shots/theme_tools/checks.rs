// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Steps that do something to a theme and say whether it had the effect it should have.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

use super::{key, scroll, send};
use crate::app::actions::Surface;
use crate::app::shots::{USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

thread_local! {
    /// What something was in the step before.
    static BEFORE: RefCell<String> = const { RefCell::new(String::new()) };
}

fn remember(what: impl Into<String>) {
    let what = what.into();
    BEFORE.with_borrow_mut(|before| *before = what);
}

fn is_as_before(what: &str) -> bool {
    BEFORE.with_borrow(|before| before == what)
}

fn tools(app: &App) -> ui::ThemeTools<'_> {
    app.main.global::<ui::ThemeTools>()
}

fn toast(app: &App) -> (String, String) {
    let toast = app.main.global::<ui::Toasts>().get_current();
    (toast.text.into(), toast.detail.into())
}

/// Writes a file to bring in, in the folder the invented house is thrown away with.
fn file(app: &App, name: &str, text: &str) -> PathBuf {
    let path = app.setup.folders.data.join(name);
    if let Err(error) = std::fs::write(&path, text) {
        eprintln!("{name} could not be written: {error}");
    }
    path
}

/// Holds a key down for as long as it takes to repeat a few times.
fn hold(app: &App, key: Key, repeats: usize) {
    let text = SharedString::from(key);
    send(app, WindowEvent::KeyPressed { text: text.clone() });
    for _ in 0..repeats {
        send(app, WindowEvent::KeyPressRepeated { text: text.clone() });
    }
}

fn let_go(app: &App, key: Key) {
    send(app, WindowEvent::KeyReleased { text: key.into() });
}

pub(super) fn bring_in_something_else(app: &Rc<App>) {
    app.main.window().set_size(USUAL);
    app.go(Page::Appearance);
    remember(app.theme().id);
    app.bring_in([file(
        app,
        "package.json",
        r#"{ "name": "left-pad", "version": "1.3.0", "scripts": { "test": "node test" } }"#,
    )]);
    let (title, detail) = toast(app);
    expect(
        "JSON that is no theme is refused by name",
        title == "package.json was not added" && detail.contains("does not look like a theme"),
    );
    expect("the theme in use stays", is_as_before(&app.theme().id));
}

pub(super) fn bring_in_a_huge_one(app: &Rc<App>) {
    let lights = r##"{ "color": "#2A4F9640", "radiusX": 3, "radiusY": 3 },"##.repeat(10_000);
    let text = format!(
        r##"{{ "id": "huge", "name": "Huge", "basedOn": "fate",
            "colors": {{ "depthWash": [{lights}] }},
            "typography": {{ "sizeCaption": 700, "sizeBody": 700, "sizeSubtitle": 700,
                "sizeTitle": 700, "sizeDisplay": 700, "trackingLabel": 9, "trackingDisplay": 9 }},
            "shape": {{ "strokeThickness": 400, "radiusSm": 900, "radiusMd": 900,
                "radiusLg": 900 }},
            "backdrop": {{ "shadowBlur": 9000, "shadowDepth": 9000 }} }}"##
    );
    let started = Instant::now();
    app.bring_in([file(app, "huge.json", &text)]);
    expect("a huge theme comes in", app.theme().id == "huge");
    // A minute and more without a limit, in this build.
    expect(
        "thousands of lights cost a moment",
        started.elapsed().as_secs() < 10,
    );
}

pub(super) fn ask_to_delete(app: &Rc<App>) {
    tools(app).invoke_delete();
}

pub(super) fn delete_it(app: &Rc<App>) {
    let confirm = app.main.global::<ui::Confirm>();
    let promises_nothing = !confirm.get_detail().contains("Recycle Bin");
    expect(
        "a demo does not speak of the Recycle Bin",
        confirm.get_open() && promises_nothing,
    );
    // Never on the way to the real one.
    app.confirm(Surface::Main, promises_nothing);
    let left = app.setup.folders.themes().join("huge.json").exists();
    expect("the file is gone at once", !left);
    let (title, detail) = toast(app);
    expect(
        "it says so, and nothing of a Recycle Bin",
        title == "Deleted Huge" && !detail.contains("Recycle"),
    );
    expect("the parent takes its place", app.theme().id == "fate");
}

pub(super) fn copy_and_edit_at_once(app: &Rc<App>) {
    tools(app).invoke_duplicate();
    tools(app).invoke_edit();
}

pub(super) fn open_a_colour(app: &Rc<App>) {
    app.reload_themes(false);
    expect(
        "a theme just made has not been changed by something else",
        !app.main.global::<ui::Toasts>().get_showing(),
    );
    for _ in 0..5 {
        key(app, Key::Tab, None);
    }
    key(app, Key::Return, None);
}

pub(super) fn hold_an_arrow(app: &Rc<App>) {
    key(app, Key::Tab, None);
    remember(tools(app).get_hex());
    hold(app, Key::RightArrow, 30);
    let_go(app, Key::RightArrow);
    let moved = !is_as_before(&tools(app).get_hex());
    tools(app).invoke_undo();
    expect(
        "an arrow held on the shades is one step to undo",
        moved && is_as_before(&tools(app).get_hex()) && !tools(app).get_can_undo(),
    );
}

pub(super) fn hold_an_arrow_on_the_hue(app: &Rc<App>) {
    key(app, Key::Tab, None);
    let hue = tools(app).get_hue();
    hold(app, Key::RightArrow, 60);
    let moved = tools(app).get_hue() - hue;
    // Going away with it still down is letting go of it.
    key(app, Key::Tab, None);
    let_go(app, Key::RightArrow);
    let colour = tools(app).get_hex();
    remember(colour);
    tools(app).invoke_pick(200.0, 0.5, 0.5, 1.0);
    tools(app).invoke_settled();
    tools(app).invoke_undo();
    expect(
        "an arrow held on the hue is over when the keyboard goes on",
        (60.0..=61.5).contains(&moved) && is_as_before(&tools(app).get_hex()),
    );
    tools(app).invoke_undo();
}

pub(super) fn type_then_drag(app: &Rc<App>) {
    let tools = tools(app);
    for finished in [true, false] {
        remember(tools.get_hex());
        tools.invoke_type_hex("#102030".into());
        if finished {
            tools.invoke_finish_hex();
        }
        for step in 0..10_u8 {
            tools.invoke_pick(120.0, 0.5, 0.1 + f32::from(step) / 100.0, 1.0);
        }
        tools.invoke_settled();
        tools.invoke_undo();
        expect(
            "a drag after a typed colour goes back to that",
            tools.get_hex() == "#102030",
        );
        tools.invoke_undo();
        expect(
            "and then to what was there before",
            is_as_before(&tools.get_hex()),
        );
    }
}

/// The lights behind the page, as they are listed: the colour of each, and whether it can go back.
fn lights(app: &App) -> Vec<(String, bool)> {
    tools(app)
        .get_roles()
        .iter()
        .filter(|row| row.id >= 100)
        .map(|row| (row.hex.into(), row.own))
        .collect()
}

pub(super) fn change_two_lights(app: &Rc<App>) {
    remember(format!("{:?}", lights(app)));
    let tools = tools(app);
    for (id, hue) in [(100, 0.0), (101, 120.0)] {
        tools.invoke_select(id);
        tools.invoke_pick(hue, 1.0, 1.0, 0.5);
        tools.invoke_settled();
    }
    tools.invoke_select(-1);
    scroll(app, -4000.0);
}

pub(super) fn put_one_light_back(app: &Rc<App>) {
    let changed = lights(app);
    let own = |lights: &[(String, bool)]| lights.iter().map(|(_, own)| *own).collect::<Vec<_>>();
    expect(
        "only the lights that were changed can go back",
        own(&changed) == [true, true, false],
    );
    tools(app).invoke_reset_role(101);
}

pub(super) fn put_the_other_back(app: &Rc<App>) {
    let now = lights(app);
    let own: Vec<bool> = now.iter().map(|(_, own)| *own).collect();
    expect(
        "putting one light back leaves the other",
        own == [true, false, false] && now[0].0 == "#FF000080",
    );
    tools(app).invoke_reset_role(100);
}

pub(super) fn ask_for_what_is_not_drawn(app: &Rc<App>) {
    expect(
        "with both back nothing is left of either",
        is_as_before(&format!("{:?}", lights(app))),
    );
    tools(app).invoke_cancel();
    app.bring_in([file(
        app,
        "mono-like.json",
        r#"{ "id": "mono-like", "name": "Mono-like", "basedOn": "mono",
             "ornament": { "cornerBrackets": true, "filmGrain": true } }"#,
    )]);
    tools(app).invoke_edit();
}

pub(super) fn break_a_parent(app: &Rc<App>) {
    let said = tools(app)
        .get_advice()
        .iter()
        .any(|advice| advice.detail.contains("corner brackets or film grain"));
    expect("the checks say what is not drawn", said);
    tools(app).invoke_cancel();

    app.bring_in([file(app, "parent.json", PARENT)]);
    tools(app).invoke_duplicate();
    remember(app.theme().colours.accent_default.to_css());
    in_the_folder(app, "{ oops");
    app.reload_themes(false);
    expect(
        "a theme keeps its look while its parent's file is broken",
        is_as_before(&app.theme().colours.accent_default.to_css()) && is_as_before("#C98B4A"),
    );
}

pub(super) fn mend_the_parent(app: &Rc<App>) {
    let (title, detail) = toast(app);
    expect(
        "it says whose file is broken",
        title.starts_with("Your theme cannot be read") && detail.starts_with("parent.json: "),
    );
    in_the_folder(app, &PARENT.replace("#C98B4A", "#8B4AC9"));
    app.reload_themes(false);
    expect(
        "and follows the parent again once it is mended",
        app.theme().colours.accent_default.to_css() == "#8B4AC9",
    );
    app.main.global::<ui::Toasts>().set_showing(false);
}

const PARENT: &str = r##"{ "id": "parent", "name": "Parent", "basedOn": "fate",
    "colors": { "accentDefault": "#C98B4A" } }"##;

fn in_the_folder(app: &App, text: &str) {
    let path = app.setup.folders.themes().join("parent.json");
    if let Err(error) = std::fs::write(path, text) {
        eprintln!("The parent could not be written: {error}");
    }
}

const LAMP: &str = "light.chandelier";

/// How bright the lamp is where it matters, which is in the pretend Home Assistant's answers.
fn brightness(app: &App) -> Option<f64> {
    app.hub
        .states()
        .iter()
        .find(|state| state.entity_id == LAMP)?
        .attr_f64("brightness")
}

fn level(app: &App) -> f64 {
    let view = app.board.borrow().view(LAMP);
    view.and_then(|view| view.slider).map_or(-1.0, |(_, at)| at)
}

pub(super) fn open_a_lamp(app: &Rc<App>) {
    app.open_details(LAMP);
}

/// A key nobody has let go of yet: a lamp must not wait for that.
pub(super) fn brighten_by_keyboard(app: &Rc<App>) {
    remember(format!("{:?}", brightness(app)));
    let was = level(app);
    let found = (0..12).any(|_| {
        key(app, Key::Tab, None);
        hold(app, Key::RightArrow, 0);
        level(app) != was
    });
    hold(app, Key::RightArrow, 19);
    expect(
        "a held arrow brightens a lamp a step at a time",
        found && level(app) == was + 21.0,
    );
}

pub(super) fn see_that_it_is_brighter(app: &Rc<App>) {
    let now = brightness(app);
    let sent = now.map(|now| (now / 255.0 * 100.0).round());
    expect(
        "the last value reached the lamp with the key still down",
        !is_as_before(&format!("{now:?}")) && sent == Some(level(app)),
    );
    let_go(app, Key::RightArrow);
    app.close_details();
}

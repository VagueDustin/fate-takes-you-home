// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Being asked before something happens by accident: every road to a device that asks first, every
//! way of closing the app over unsaved work, and going back a page. Each step says whether the one
//! before it did what it should have.

use std::rc::Rc;

use fate_core::shortcuts::{DeviceAction, DeviceShortcut};
use fate_ha::ServiceCall;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

use super::{Hand, Shot, USUAL, expect, shortcuts};
use crate::app::actions::Surface;
use crate::app::{App, Page};
use crate::hwnd;
use crate::ui;

const GATE: &str = "cover.courtyard_gate";
const CURTAINS: &str = "cover.tall_curtains";
const PLAYER: &str = "media_player.gramophone";
const LAMP: &str = "light.reading_lamp";

pub(super) const SHOTS: &[Shot] = &[
    ("ask-unpinned", false, |app| {
        app.main.window().set_size(USUAL);
        app.go(Page::Home);
        app.open_details(GATE);
    }),
    ("ask-tile", false, |app| {
        Hand(app.main.window()).click(SWITCH.0, SWITCH.1);
        let settings = app.settings();
        expect("a device without a pin can ask", settings.asks_first(GATE));
        expect("and needs no pin to", settings.pin(GATE).is_none());
        drop(settings);
        app.close_details();
        app.tap(GATE, Surface::Main);
    }),
    ("", false, |app| {
        expect(
            "the question says what it will do",
            asked(app) == "Open Courtyard Gate?",
        );
        expect("nothing is sent yet", is(app, GATE, "closed"));
        // Somebody else opens it while the question stands.
        do_elsewhere(app, ServiceCall::new("cover", "open_cover").on(GATE));
    }),
    ("ask-changed", false, |app| {
        expect("it was opened elsewhere", is(app, GATE, "open"));
        answer(app, Surface::Main, true);
    }),
    ("", false, |app| {
        expect("a late yes does not close it", is(app, GATE, "open"));
        let toast = app.main.global::<ui::Toasts>().get_showing();
        expect("and it says that nothing was done", toast);
        app.open_details(GATE);
        app.act(GATE, "stop");
        expect("Stop never asks", asked(app).is_empty());
    }),
    ("ask-sheet", false, |app| app.act(GATE, "close")),
    ("", false, |app| {
        expect(
            "a button in the sheet asks",
            asked(app) == "Close Courtyard Gate?" && is(app, GATE, "open"),
        );
        answer(app, Surface::Main, true);
    }),
    // ---- a slider, by pointer
    ("ask-slider-before", false, |app| {
        expect("a yes closes it", is(app, GATE, "closed"));
        app.update_settings(|settings| settings.set_asks_first(CURTAINS, true));
        app.open_details(CURTAINS);
    }),
    ("", false, |app| {
        let hand = Hand(app.main.window());
        hand.down(SLIDER.0, SLIDER.1);
        hand.go(SLIDER.0 + 5.0, SLIDER.1);
    }),
    ("ask-slider-held", false, |_| {}),
    ("ask-slider", false, |app| {
        expect("no question under a finger", asked(app).is_empty());
        expect("and nothing sent", position(app) == Some(70.0));
        Hand(app.main.window()).up(SLIDER.0 + 5.0, SLIDER.1);
    }),
    ("", false, |app| {
        eprintln!("          {}", asked(app));
        expect(
            "it asks once let go of, with the amount",
            asked(app).starts_with("Move Tall Curtains to ") && position(app) == Some(70.0),
        );
        answer(app, Surface::Main, true);
    }),
    ("", false, |app| {
        eprintln!("          {:?}", position(app));
        expect("a yes moves them", position(app) != Some(70.0));
        // By the keyboard, which has no finger to wait for.
        app.open_details(CURTAINS);
        app.drag(CURTAINS, 10.0, Surface::Main);
    }),
    ("", false, |app| {
        expect(
            "the keyboard is asked at once",
            asked(app) == "Move Tall Curtains to 10% open?",
        );
        answer(app, Surface::Main, false);
    }),
    // A hand that has come to rest and trembles as it lets go.
    ("", false, |app| {
        expect("a no moves nothing", position(app) != Some(10.0));
        let hand = Hand(app.main.window());
        hand.down(SLIDER.0 - 60.0, SLIDER.1);
        hand.go(SLIDER.0 - 65.0, SLIDER.1);
    }),
    ("", false, |app| {
        expect("held still, it does not ask", asked(app).is_empty());
        let hand = Hand(app.main.window());
        hand.go(SLIDER.0 - 64.5, SLIDER.1);
        hand.up(SLIDER.0 - 64.5, SLIDER.1);
        expect(
            "a wobble on letting go still asks",
            asked(app).starts_with("Move Tall Curtains to "),
        );
        answer(app, Surface::Main, false);
        app.close_details();
    }),
    // ---- buttons pressed while the last one is still on its way
    ("", false, |app| {
        app.update_settings(|settings| settings.set_asks_first(PLAYER, true));
        app.open_details(PLAYER);
        app.act(PLAYER, "next");
        answer(app, Surface::Main, true);
        app.act(PLAYER, "mute");
        app.act(PLAYER, "previous");
        expect("nothing is asked while it is busy", asked(app).is_empty());
    }),
    ("ask-in-turn", false, |app| {
        eprintln!("          {}", asked(app));
        expect(
            "the first of two is asked about first",
            asked(app).to_lowercase().contains("mute") && !is_muted(app),
        );
        answer(app, Surface::Main, true);
    }),
    ("", false, |app| {
        eprintln!("          {}", asked(app));
        expect("a yes does it", is_muted(app));
        expect("then the second", asked(app).contains("back"));
        // One more that waits, behind a question that gets a no.
        app.act(PLAYER, "mute");
        answer(app, Surface::Main, false);
        expect(
            "and after a no the next",
            asked(app).to_lowercase().contains("mute"),
        );
        // Closing the window is a no to all of it.
        app.act(PLAYER, "previous");
        app.forget_question();
        answer(app, Surface::Main, false);
        expect("a closed window asks no more", asked(app).is_empty());
        app.close_details();
    }),
    ("", false, |app| {
        expect("nor does it later", asked(app).is_empty() && is_muted(app));
        // Stop goes past a question, and past whatever waits behind it.
        app.act(CURTAINS, "open");
        answer(app, Surface::Main, true);
        app.act(CURTAINS, "close");
        app.act(CURTAINS, "stop");
        expect("both wait for the curtains", waiting(app) == 2);
    }),
    ("", false, |app| {
        expect(
            "Stop does not wait for an answer",
            asked(app) == "Close Tall Curtains?" && waiting(app) == 0,
        );
        app.forget_question();
        answer(app, Surface::Main, false);
    }),
    // ---- shortcuts
    ("", false, |app| {
        app.update_settings(|settings| {
            settings.set_asks_first(LAMP, true);
            settings.device_shortcuts = vec![
                shortcut("Ctrl+Alt+G", DeviceAction::Toggle, &[GATE]),
                shortcut("Ctrl+Alt+B", DeviceAction::BrightnessDown, &[LAMP]),
                shortcut(
                    "Ctrl+Alt+N",
                    DeviceAction::TurnOff,
                    &[GATE, "light.counter"],
                ),
            ];
        });
        app.claim_shortcuts(Box::new(shortcuts::Pretend));
    }),
    ("ask-keys", true, |app| press(app, 0)),
    ("", true, |app| {
        expect(
            "a shortcut's keys ask in the panel",
            asked_in_panel(app) == "Open Courtyard Gate?" && is(app, GATE, "closed"),
        );
        answer(app, Surface::Panel, true);
    }),
    ("ask-try-it", false, |app| {
        expect("a yes opens it", is(app, GATE, "open"));
        app.go(Page::Shortcuts);
        let key = app.settings().device_shortcuts[2].hotkey_key();
        app.edit_shortcut(&key);
        app.main.global::<ui::Shortcuts>().invoke_try_it();
    }),
    ("", false, |app| {
        expect(
            "Try it asks in the window",
            !asked(app).is_empty() && is(app, GATE, "open"),
        );
        answer(app, Surface::Main, true);
    }),
    ("", false, |app| {
        expect(
            "a yes runs all of it",
            is(app, GATE, "closed") && is(app, "light.counter", "off"),
        );
        app.edit_shortcut("");
        app.hotkey_down(shortcuts::registration(app, 1));
    }),
    ("ask-held-key", true, |app| {
        expect(
            "a held key asks once",
            asked_in_panel(app).ends_with("dimmer?"),
        );
        expect("and takes no steps", brightness(app) == 143.0);
        app.hotkey_up(shortcuts::registration(app, 1));
        answer(app, Surface::Panel, true);
    }),
    ("", false, |app| {
        let now = brightness(app);
        eprintln!("          {now}");
        expect("a yes is one step", now < 143.0 && now > 143.0 - 2.0 * 25.5);
        // ---- without its pin
        app.update_settings(|settings| settings.set_asks_first("scene.feast", true));
        app.toggle_pin("scene.feast");
        app.tap("scene.feast", Surface::Main);
        expect("it still asks without its pin", !asked(app).is_empty());
        answer(app, Surface::Main, false);
        app.toggle_pin("scene.feast");
        app.update_settings(|settings| settings.set_default_pin("scene.feast", true));
        app.run_default();
        expect(
            "the default pin asks in the panel",
            asked_in_panel(app).contains("Feast"),
        );
        answer(app, Surface::Panel, false);
    }),
    // ---- unsaved work
    ("unsaved-exit", false, |app| {
        app.go(Page::Home);
        disarrange(app);
        app.exit();
    }),
    ("", false, |app| {
        expect("Exit asks about an arrangement", !asked(app).is_empty());
        answer(app, Surface::Main, false);
        expect("Cancel goes on arranging", is_arranging(app));
        app.update_settings(|settings| settings.close_to_tray = false);
        app.dismiss();
        expect("so does closing for good", !asked(app).is_empty());
        answer(app, Surface::Main, false);
        // A theme as well, and an update that wants the app closed.
        app.go(Page::Appearance);
        edit_theme(app, "Unsaved");
        app.check_for_update(true);
    }),
    ("", false, |_| {}),
    ("", false, |_| {}),
    ("unsaved-downloading", false, |app| {
        app.main.global::<ui::Updates>().invoke_install();
    }),
    ("unsaved-downloading-still", false, |_| {}),
    ("unsaved-update", false, |_| {}),
    ("", false, |app| {
        expect("a finished download asks first", !asked(app).is_empty());
        answer(app, Surface::Main, false);
        app.main.global::<ui::App>().set_page(Page::About as i32);
    }),
    ("unsaved-update-waits", false, |app| {
        let page = app.main.global::<ui::Updates>();
        expect("it waits", page.get_title().contains("is downloaded"));
        page.invoke_install();
        expect(
            "and is not downloaded twice",
            page.get_stage() == ui::UpdateStage::Offered && !asked(app).is_empty(),
        );
        // Discard the theme, and then it is the arrangement's turn.
        app.main.global::<ui::Confirm>().invoke_answer_other();
    }),
    ("", false, |app| {
        expect(
            "one question at a time",
            app.main
                .global::<ui::Confirm>()
                .get_detail()
                .contains("widgets"),
        );
        answer(app, Surface::Main, true);
        expect("the arrangement is saved", !is_arranging(app));
        expect("for good", app.settings().home_widgets.is_some());
        let detail = app.main.global::<ui::Updates>().get_detail();
        expect("the update goes on", detail.contains("the demo"));
        app.update_settings(|settings| settings.close_to_tray = true);
    }),
    // ---- back
    ("back-room", false, |app| {
        app.go(Page::Home);
        app.main.global::<ui::House>().invoke_room("Kitchen".into());
        expect("a room is a search", at(app, Page::Everything, "Kitchen"));
    }),
    ("back-again", false, |app| {
        let hand = Hand(app.main.window());
        hand.with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        expect("Alt and Left goes back", at(app, Page::Home, ""));
        hand.with(Key::Alt, |hand| hand.key(Key::RightArrow));
        expect(
            "Alt and Right goes on again",
            at(app, Page::Everything, "Kitchen"),
        );
        fate_win::rehearsal::press_back(hwnd::of(app.main.window()));
    }),
    // ---- back from an unsaved theme
    ("", false, |app| {
        expect("the mouse goes back as well", at(app, Page::Home, ""));
        app.main.global::<ui::House>().invoke_room("Kitchen".into());
        app.go(Page::Appearance);
        edit_theme(app, "Unsaved");
        Hand(app.main.window()).with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        expect("going back asks about a theme", !asked(app).is_empty());
        app.main.global::<ui::Confirm>().invoke_answer_other();
        expect("then it goes", at(app, Page::Everything, "Kitchen"));
    }),
    ("", false, |app| {
        let hand = Hand(app.main.window());
        hand.with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        expect("and the next goes on from there", at(app, Page::Home, ""));
        hand.with(Key::Alt, |hand| hand.key(Key::RightArrow));
        hand.with(Key::Alt, |hand| hand.key(Key::RightArrow));
        expect("forward leads to the theme", app.page() == Page::Appearance);
        edit_theme(app, "Kept");
        hand.with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        answer(app, Surface::Main, false);
        expect("a no stays", app.page() == Page::Appearance);
        hand.with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        answer(app, Surface::Main, true);
        hand.with(Key::Alt, |hand| hand.key(Key::LeftArrow));
        expect("the same after saving it", at(app, Page::Home, ""));
    }),
    // ---- from the panel, over an unsaved theme. Last, because it closes the panel.
    ("unsaved-sheet", false, |app| {
        app.go(Page::Appearance);
        edit_theme(app, "Unsaved");
        let panel = app.panel.window.global::<ui::House>();
        panel.invoke_details("light.chandelier".into());
    }),
    ("", false, |app| {
        expect(
            "no sheet behind the question",
            !asked(app).is_empty() && app.details_entity().is_none(),
        );
        answer(app, Surface::Main, false);
        expect("nor after a no", app.details_entity().is_none());
        let panel = app.panel.window.global::<ui::House>();
        panel.invoke_details("light.chandelier".into());
    }),
    ("unsaved-sheet-after", false, |app| {
        app.main.global::<ui::Confirm>().invoke_answer_other();
        expect(
            "the sheet opens once it is answered",
            app.details_entity().as_deref() == Some("light.chandelier") && app.page() == Page::Home,
        );
    }),
    ("", false, |app| app.close_details()),
];

/// The Ask before running switch in the sheet of something unpinned, and the middle of the slider
/// of the curtains.
const SWITCH: (f32, f32) = (1052.0, 381.0);
const SLIDER: (f32, f32) = (900.0, 216.0);

/// What the window is asking, or nothing.
fn asked(app: &App) -> String {
    let confirm = app.main.global::<ui::Confirm>();
    if confirm.get_open() {
        confirm.get_title().into()
    } else {
        String::new()
    }
}

fn asked_in_panel(app: &App) -> String {
    let confirm = app.panel.window.global::<ui::Confirm>();
    if confirm.get_open() {
        confirm.get_title().into()
    } else {
        String::new()
    }
}

fn answer(app: &Rc<App>, surface: Surface, yes: bool) {
    app.confirm(surface, yes);
}

fn is(app: &App, id: &str, state: &str) -> bool {
    app.hub.find(id).is_some_and(|device| device.state == state)
}

fn position(app: &App) -> Option<f64> {
    app.hub.find(CURTAINS)?.attr_f64("current_position")
}

fn is_muted(app: &App) -> bool {
    let player = app.hub.find(PLAYER);
    player.is_some_and(|player| player.attributes["is_volume_muted"] == true)
}

/// How many things in the sheet have yet to have their turn.
fn waiting(app: &App) -> usize {
    app.details.waiting.borrow().len()
}

fn brightness(app: &App) -> f64 {
    let lamp = app.hub.find(LAMP);
    lamp.and_then(|lamp| lamp.attr_f64("brightness"))
        .unwrap_or_default()
}

fn at(app: &App, page: Page, query: &str) -> bool {
    app.page() == page && app.main.global::<ui::Browser>().get_query() == query
}

/// As another app would, without this one knowing until the house says so.
fn do_elsewhere(app: &App, call: ServiceCall) {
    let hub = app.hub.clone();
    app.setup.runtime.spawn(async move {
        let _ = hub.execute(call).await;
    });
}

fn shortcut(keys: &str, action: DeviceAction, ids: &[&str]) -> DeviceShortcut {
    DeviceShortcut {
        gesture: Some(keys.to_owned()),
        action,
        entity_ids: ids.iter().map(|&id| id.to_owned()).collect(),
        ..DeviceShortcut::default()
    }
}

fn press(app: &Rc<App>, index: usize) {
    let id = shortcuts::registration(app, index);
    expect("the shortcut has its keys", id != 0);
    app.hotkey_down(id);
    app.hotkey_up(id);
}

/// Starts arranging Home and takes a widget away.
fn disarrange(app: &Rc<App>) {
    let page = app.main.global::<ui::Layout>();
    page.invoke_arrange();
    let before = page.get_widgets().row_count();
    page.invoke_remove(0);
    expect(
        "a widget is gone",
        page.get_widgets().row_count() + 1 == before && page.get_dirty(),
    );
    expect(
        "and nothing is saved",
        app.settings().home_widgets.is_none(),
    );
}

/// Changes the theme in use without saving it.
fn edit_theme(app: &App, title: &str) {
    let tools = app.main.global::<ui::ThemeTools>();
    tools.invoke_edit();
    tools.invoke_titled(title.into());
}

fn is_arranging(app: &App) -> bool {
    app.main.global::<ui::Layout>().get_arranging()
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What is said when something is wrong, and that it goes away again once it is not.

use std::path::PathBuf;
use std::time::Duration;

use fate_ha::ClientOptions;
use slint::ComponentHandle;
use slint::platform::Key;

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Message, Page};
use crate::ui;

/// A token the invented house turns away, to see that it is never shown.
const WRONG: &str = "not-the-token-of-the-invented-house";

fn main(app: &App) -> Hand<'_> {
    Hand(app.main.window())
}

fn strips(app: &App) -> ui::Notices<'_> {
    app.main.global::<ui::Notices>()
}

fn foot(app: &App) -> ui::House<'_> {
    app.panel.window.global::<ui::House>()
}

/// Where a save is put together. A folder in its place makes every save fail.
fn in_the_way(app: &App) -> PathBuf {
    app.setup.folders.settings().with_extension("json.tmp")
}

/// Goes round to a button of the strips: past the six pages, then `along`.
fn tab_to(app: &App, along: usize) {
    app.main.invoke_take_focus();
    for _ in 0..6 + along {
        main(app).key(Key::Tab);
    }
}

fn hears_keys(app: &App, page: Page) -> bool {
    let number = char::from(b'1' + page as u8);
    main(app).with(Key::Control, |hand| hand.key(number));
    app.main.global::<ui::App>().get_page() == page as i32
}

fn wait(_: &std::rc::Rc<App>) {}

/// On the Chandelier once no strip is there, and on what is above it while one is.
const TILE: (f32, f32) = (640.0, 250.0);

fn is_lit(app: &App) -> bool {
    let shown = app.board.borrow().view("light.chandelier");
    shown.is_some_and(|tile| tile.is_on)
}

/// Lets the strip go and waits, as somebody would who was about to press something.
fn let_strip_go(app: &App) {
    strips(app).set_cut_off(false);
    // A change is only acted on as an event is handled.
    main(app).go(TILE.0, TILE.1);
    std::thread::sleep(Duration::from_millis(300));
    let _ = app.main.window().take_snapshot();
}

pub(super) const SHOTS: &[Shot] = &[
    ("notice-refused", false, |app| {
        app.go(Page::Home);
        if let Some(house) = &app.setup.demo {
            app.hub
                .configure(ClientOptions::new(house.base_url.as_str(), WRONG));
        }
    }),
    ("notice-refused-panel", true, |app| {
        let reason = strips(app).get_outage_reason();
        eprintln!("       it said: {reason}");
        expect(
            "a rejected token is said at once",
            strips(app).get_cut_off(),
        );
        expect("in the server's words", reason.contains("rejected"));
        expect("without the token", !reason.contains(WRONG));
    }),
    ("notice-refused-everything", false, |app| {
        app.go(Page::Everything);
    }),
    ("notice-refused-settings", false, |app| {
        app.go(Page::Settings);
    }),
    ("notice-refused-small", false, |app| {
        app.main.window().set_size(SMALLEST);
        app.go(Page::Shortcuts);
    }),
    ("notice-over", false, |app| {
        app.main.window().set_size(USUAL);
        let _ = app.main.window().take_snapshot();
        tab_to(app, 2);
        expect("Tab reaches Reconnect", app.main.get_on_house_notice());
        main(app).key(Key::Space);
    }),
    ("", false, |app| {
        expect("Reconnect connects", app.is_ready());
        expect("and the strip goes", !strips(app).get_cut_off());
        expect("the keyboard still works", hears_keys(app, Page::Home));
        // Nobody listens there, which Windows takes two seconds to say.
        app.hub
            .configure(ClientOptions::new("http://127.0.0.1:1", WRONG));
        app.go(Page::Everything);
    }),
    ("notice-brief", false, wait),
    ("", false, wait),
    ("notice-lost", false, |app| {
        let is_trouble = app.main.global::<ui::App>().get_link() == ui::Link::Trouble;
        let is_quiet = !strips(app).get_cut_off();
        expect("the connection is lost", is_trouble);
        expect("a reconnect is not remarked on", is_quiet);
    }),
    ("", false, wait),
    ("notice-lost-long", false, wait),
    ("notice-lost-longer", false, wait),
    ("", false, |app| {
        eprintln!("       it said: {}", strips(app).get_outage_reason());
        expect("a long outage is", strips(app).get_cut_off());
        app.connect();
    }),
    ("", false, wait),
    ("notice-unsaved", false, |app| {
        expect("until it is over", !strips(app).get_cut_off());
        app.go(Page::Home);
        let made = std::fs::create_dir(in_the_way(app));
        expect("the settings file can be blocked", made.is_ok());
        app.toggle_pin("light.lanterns");
        // Which took the place of the first warning, and used to be the end of it.
        app.toast("Something else went well", "", false);
    }),
    ("notice-unsaved-again", false, |app| {
        expect(
            "changes that are not saved are said",
            strips(app).get_unsaved(),
        );
        tab_to(app, 1);
        expect("Tab reaches Try again", app.main.get_on_file_notice());
        main(app).key(Key::Space);
        let still = app.main.global::<ui::Toasts>().get_showing();
        expect("which says so when it did not help", still);
    }),
    ("notice-both-small", false, |app| {
        app.main.window().set_size(SMALLEST);
        if let Some(house) = &app.setup.demo {
            app.hub
                .configure(ClientOptions::new(house.base_url.as_str(), WRONG));
        }
        app.main.global::<ui::Toasts>().invoke_close();
    }),
    ("notice-saved", false, |app| {
        app.main.window().set_size(USUAL);
        app.connect();
        let cleared = std::fs::remove_dir(in_the_way(app));
        expect("and unblocked", cleared.is_ok());
        tab_to(app, 1);
        main(app).key(Key::Space);
        expect("Try again saves", !strips(app).get_unsaved());
        let written = std::fs::read_to_string(app.setup.folders.settings());
        let has_pin = written.is_ok_and(|text| text.contains("light.lanterns"));
        expect("what was changed meanwhile", has_pin);
        expect("the keyboard still works", hears_keys(app, Page::Home));
        app.toggle_pin("light.lanterns");
    }),
    // The page moves up as the strip goes, and brings another tile under the pointer.
    ("", false, |app| strips(app).set_cut_off(true)),
    ("notice-under-a-hand", false, |app| {
        app.main.global::<ui::Toasts>().invoke_close();
        main(app).go(TILE.0, TILE.1);
    }),
    ("", false, |app| {
        expect("a light is off to begin with", !is_lit(app));
        let_strip_go(app);
        main(app).click(TILE.0, TILE.1);
        // The keyboard goes by what has the focus, wherever that has moved to.
        main(app).with(Key::Control, |hand| hand.key('k'));
        main(app).write("lan");
        let found = app.main.global::<ui::Browser>().get_query();
        expect("the keyboard works all the while", found == "lan");
        app.main.global::<ui::Browser>().set_query("".into());
        app.go(Page::Home);
    }),
    ("", false, wait),
    ("", false, |app| {
        expect("a press as the page moves does nothing", !is_lit(app));
        strips(app).set_cut_off(true);
    }),
    ("", false, wait),
    ("", false, |app| {
        // All at once, as it is for whoever has asked Windows for less motion.
        let theme = app.main.global::<ui::Theme>();
        let page = theme.get_page();
        theme.set_page(0);
        let_strip_go(app);
        main(app).down(TILE.0, TILE.1);
        theme.set_page(page);
    }),
    ("", false, wait),
    ("", false, wait),
    ("", false, |app| main(app).up(TILE.0, TILE.1)),
    ("", false, |app| {
        expect("nor does one held until it is still", !is_lit(app));
        main(app).click(TILE.0, TILE.1);
    }),
    ("", false, wait),
    ("notice-pressed-again", false, |app| {
        expect("the next press is taken", is_lit(app));
        main(app).click(TILE.0, TILE.1);
    }),
    ("panel-ran", true, |app| {
        app.note("Stargazing in the observatory has run");
    }),
    ("panel-wrong", true, |app| {
        let reason = "Entity light.lanterns does not support action light.turn_off, and neither \
                      does anything else on that floor.";
        app.receive(Message::AllOff(Err(reason.to_owned())));
        let said = foot(app).get_went_wrong();
        expect("the panel has the whole reason", said.ends_with(reason));
    }),
    ("", true, |app| {
        app.main.global::<ui::Toasts>().invoke_close();
        // On it, where All lights off is otherwise.
        let panel = &app.panel.window;
        let foot_of_it = 28.0 + panel.get_panel_height() - 26.0;
        Hand(panel.window()).click(100.0, foot_of_it);
        expect(
            "a press takes it away",
            foot(app).get_went_wrong().is_empty(),
        );
    }),
    ("", true, wait),
    ("", true, |app| {
        expect("and turns nothing off", foot(app).get_lights_on() > 0);
        app.all_off();
    }),
    ("panel-all-off", true, wait),
    ("", true, |app| {
        expect("as the button would have", foot(app).get_lights_on() == 0);
    }),
    ("settings-files", false, |app| {
        app.go(Page::Settings);
        let _ = app.main.window().take_snapshot();
        Hand(app.main.window()).wheel(700.0, 400.0, -5000.0);
    }),
    ("", false, |app| {
        // The last switch of the page, at its end.
        let size = app.main.window().size();
        let size = size.to_logical(app.main.window().scale_factor());
        main(app).click(size.width - 66.0, size.height - 72.0);
        expect("verbose logging is saved", app.settings().verbose_logging);
        app.update_settings(|settings| settings.verbose_logging = false);
    }),
    ("about-help", false, |app| {
        app.go(Page::About);
        let _ = app.main.window().take_snapshot();
        main(app).wheel(700.0, 400.0, -700.0);
    }),
    ("about-end", false, |app| {
        main(app).wheel(700.0, 400.0, -5000.0)
    }),
];

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The first run, from the About page to the end of the tour, nearly all of it by keyboard.

use slint::ComponentHandle;
use slint::platform::Key;

use super::{Hand, SMALLEST, Shot, USUAL, expect};
use crate::app::{App, Page};
use crate::ui;

/// What is typed as a token, to see that it is refused and never shown.
const WRONG: &str = "not-the-token-of-the-invented-house";

/// The invented house's own.
const TOKEN: &str = "an-invented-token-for-an-invented-house";

/// The invented house at an address that it was never saved with.
fn the_house_by_another_name(app: &App) -> String {
    let demo = app.setup.demo.as_ref();
    demo.map_or_else(String::new, |demo| {
        demo.base_url.replace("127.0.0.1", "localhost")
    })
}

fn main(app: &App) -> Hand<'_> {
    Hand(app.main.window())
}

fn page(app: &App) -> ui::Welcome<'_> {
    app.main.global::<ui::Welcome>()
}

fn form(app: &App) -> ui::Settings<'_> {
    app.main.global::<ui::Settings>()
}

fn is_at(app: &App, page: Page) -> bool {
    app.main.global::<ui::App>().get_page() == page as i32
}

pub(super) const SHOTS: &[Shot] = &[
    ("welcome", false, |app| {
        app.main.window().set_size(USUAL);
        app.go(Page::About);
        expect("the demo does not greet anybody", !page(app).get_open());
        page(app).invoke_begin();
    }),
    ("welcome-address", false, |app| {
        let hand = main(app);
        hand.with(Key::Control, |hand| hand.key('3'));
        expect("no page is reached through it", is_at(app, Page::About));
        hand.key(Key::Return);
        expect("Enter begins", page(app).get_step() == 1);
    }),
    ("welcome-address-checking", false, |app| {
        form(app).set_server("http://127.0.0.1:1".into());
        main(app).key(Key::Return);
    }),
    // Windows takes a second or two to say that nobody is there.
    ("welcome-address-wrong", false, |_| {}),
    ("welcome-address-token", false, |app| {
        expect(
            "a wrong address is explained",
            !page(app).get_problem().is_empty(),
        );
        // A token has three parts and begins like this. Its insides are invented.
        let token = format!("eyJ{0}.{0}.{0}", "invented".repeat(6));
        form(app).set_server(token.as_str().into());
        main(app).key(Key::Return);
        expect("a token is no address", form(app).get_server().is_empty());
        expect("but is kept", form(app).get_token() == token);
        form(app).set_token("".into());
    }),
    ("welcome-found", false, |app| page(app).invoke_look()),
    ("welcome-token", false, |app| {
        let hand = main(app);
        // From the address: the found house is next, as the empty address keeps Next out of reach.
        hand.key(Key::Tab);
        hand.key(Key::Return);
    }),
    ("welcome-token-wrong", false, |app| {
        expect("a found house can be chosen", page(app).get_step() == 2);
        let hand = main(app);
        hand.write(WRONG);
        hand.key(Key::Return);
    }),
    ("welcome-pins", false, |app| {
        let result = form(app).get_result();
        eprintln!("       it said: {result}");
        expect(
            "a wrong token is refused",
            page(app).get_step() == 2 && !result.is_empty(),
        );
        expect("without repeating it", !result.contains(WRONG));
        form(app).set_token("".into());
        page(app).invoke_edited();
        main(app).key(Key::Return);
    }),
    ("welcome-pins-search", false, |app| {
        expect("a working connection goes on", page(app).get_step() == 3);
        let hand = main(app);
        hand.write("lantern");
        // Past the button that clears the search.
        hand.key(Key::Tab);
        hand.key(Key::Tab);
        hand.key(Key::Space);
        let is_pinned = app.settings().pin("light.lanterns").is_some();
        expect("Space pins what was found", is_pinned);
    }),
    ("welcome-ready", false, |app| page(app).invoke_next()),
    ("welcome-small", false, |app| {
        app.main.window().set_size(SMALLEST);
        page(app).invoke_begin();
    }),
    ("welcome-small-token", false, |app| {
        page(app).invoke_skip();
        page(app).invoke_skip();
    }),
    ("welcome-left", false, |app| {
        main(app).key(Key::Escape);
        expect("Esc leaves", !page(app).get_open());
        let settings = app.settings();
        expect(
            "the demo writes nothing down",
            !settings.has_completed_onboarding,
        );
    }),
    ("tour-1", false, |app| {
        app.main.window().set_size(USUAL);
        page(app).invoke_tour();
    }),
    ("tour-2", false, |app| main(app).key(Key::Return)),
    ("tour-3", false, |app| main(app).key(Key::RightArrow)),
    ("tour-4", false, |app| main(app).key(Key::RightArrow)),
    ("tour-5", false, |app| {
        expect("the tour turns the pages", is_at(app, Page::Appearance));
        main(app).key(Key::RightArrow);
    }),
    ("tour-small", false, |app| {
        app.main.window().set_size(SMALLEST);
        page(app).invoke_tour();
        main(app).key(Key::RightArrow);
        main(app).key(Key::RightArrow);
    }),
    ("tour-6", false, |app| {
        for _ in 0..3 {
            main(app).key(Key::RightArrow);
        }
    }),
    ("tour-ended", false, |app| {
        main(app).key(Key::Return);
        expect("the tour ends", !page(app).get_touring());
        expect("at home", is_at(app, Page::Home));
        app.main.window().set_size(USUAL);
    }),
    // A token that this house would accept, saved with another address.
    ("welcome-token-elsewhere", false, |app| {
        let house = the_house_by_another_name(app);
        app.update_settings(|settings| {
            settings.server_url = Some("http://192.0.2.10:8123".to_owned());
            settings.protected_token = fate_win::secret::protect(TOKEN);
        });
        page(app).invoke_begin();
        page(app).invoke_next();
        expect(
            "the token is known for its own address",
            page(app).get_has_token(),
        );
        page(app).invoke_take(house.as_str().into());
    }),
    ("welcome-token-elsewhere-sent", false, |app| {
        expect("another address answers", page(app).get_step() == 2);
        expect("and is not given the token", !page(app).get_has_token());
        // The button is out of reach, and this asks all the same.
        page(app).invoke_next();
    }),
    ("settings-token-elsewhere", false, |app| {
        expect("nor when it is asked for", page(app).get_step() == 2);
        page(app).invoke_leave();
        app.go(Page::Settings);
        // Leaving the demo's setup puts the form back, which it would not do for a real house.
        form(app).set_server(the_house_by_another_name(app).into());
        form(app).invoke_address_edited();
        form(app).invoke_test();
    }),
    ("", false, |app| {
        expect(
            "the settings page does not send it either",
            !form(app).get_result_ok() && !form(app).get_result().is_empty(),
        );
        form(app).set_result("".into());
        form(app).invoke_save();
        expect(
            "and does not save the two together",
            !form(app).get_result().is_empty()
                && app.settings().server_url.as_deref() == Some("http://192.0.2.10:8123")
                && app.settings().protected_token.is_some(),
        );
        // Typed by its own name, the house is known again.
        form(app).set_server("192.0.2.10:8123/".into());
        form(app).invoke_address_edited();
        expect(
            "its own address gets it back",
            !form(app).get_other_address() && page(app).get_has_token(),
        );
        // A token pasted beside an address with a mistake in it. The demo saves nothing by its
        // button, and connects to its own house whatever is saved.
        form(app).set_server("http://192.0.2.10:8132".into());
        form(app).set_token(TOKEN.into());
        app.save_typed(TOKEN);
        expect(
            "a token that has yet to work stays in the form",
            form(app).get_token() == TOKEN,
        );
        form(app).set_server("http://192.0.2.10:8123".into());
        form(app).invoke_address_edited();
        form(app).set_result("".into());
        form(app).invoke_save();
        expect(
            "so the address can be put right",
            form(app).get_result().is_empty(),
        );
    }),
    ("settings-token-worked", false, |app| {
        expect("the house was read again", app.is_ready());
        expect(
            "a token that has worked is gone from the form",
            form(app).get_token().is_empty(),
        );
        form(app).invoke_save();
        expect(
            "and the stored one stays with its own address",
            !form(app).get_result().is_empty()
                && app.settings().server_url.as_deref() == Some("http://192.0.2.10:8132"),
        );
        // The start of another, when the connection happens to come back.
        form(app).set_token("another".into());
        app.connect();
    }),
    ("", false, |app| {
        expect(
            "one being typed is left alone",
            app.is_ready() && form(app).get_token() == "another",
        );
        app.update_settings(|settings| {
            settings.server_url = None;
            settings.protected_token = None;
        });
        form(app).set_result("".into());
        app.show_settings();
        app.go(Page::Home);
    }),
];

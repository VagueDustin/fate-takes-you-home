// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures of an update from beginning to end, brought about with the pointer and the keyboard
//! wherever a person would use them.

use std::fs;
use std::rc::Rc;

use fate_core::SettingsStore;
use fate_core::updates::notes;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, SharedString};

use super::{App, Event, Trouble};
use crate::app::shots::expect;
use crate::app::{Page, demo_settings};
use crate::ui;

/// A picture's name, whether it is of the panel, and what to do before taking it.
type Shot = (&'static str, bool, fn(&Rc<App>));

pub(crate) const SHOTS: &[Shot] = &[
    ("updates-offered", false, |app| {
        app.go(Page::Home);
        app.check_for_update(true);
        // About, in the rail.
        click(app, 100.0, 294.0);
    }),
    ("updates-link-clicked", false, |app| {
        // Nobody wants a browser to open because pictures are being taken.
        let links = app.main.global::<ui::App>();
        links.on_open_link(app.weakly_with(|app, link: SharedString| {
            app.toast("This would open", &link, false);
        }));
        click(app, 943.0, 559.0);
    }),
    ("updates-notes", false, |app| scroll(app, -420.0)),
    ("updates-link-focused", false, |app| {
        // Past the page's own buttons to the first note with a link in it.
        for _ in 0..12 {
            press(app, Key::Tab.into());
        }
        app.main.global::<ui::Toasts>().set_showing(false);
        press(app, Key::Return.into());
    }),
    ("updates-downloading", false, |app| {
        scroll(app, 2000.0);
        start_from_keyboard(app);
    }),
    ("updates-cancelled", false, |app| {
        press(app, Key::Tab.into());
        press(app, " ".into());
    }),
    ("updates-downloading-again", false, start_from_keyboard),
    ("updates-still-downloading", false, |_| {}),
    ("updates-demo-over", false, |_| {}),
    ("updates-own-signature", false, |app| {
        let own = fate_win::installer::CheckError::OwnSignature("not trusted here".to_owned());
        app.update_event(Event::Fetched {
            turn: app.next_turn(),
            result: Err(own.into()),
        });
    }),
    ("updates-failed", false, |app| {
        app.updates.offer.replace(None);
        app.main.global::<ui::Updates>().set_offered("".into());
        app.mark_page();
        app.show_stage(ui::UpdateStage::Checking);
        let refused = fate_win::web::WebError::Refused(403);
        app.update_event(Event::Answered {
            turn: app.next_turn(),
            result: Err(Trouble::Web(refused)),
        });
    }),
    ("updates-none", false, |app| {
        app.show_stage(ui::UpdateStage::Checking);
        app.update_event(Event::Answered {
            turn: app.next_turn(),
            result: Ok("[]".to_owned()),
        });
    }),
    ("updates-changes", false, |app| {
        app.go(Page::Home);
        app.show_changes(&notes::read(
            "It is here.\n\n### Added\n\n- **A page** for `Shortcuts`.\n- Rooms.",
        ));
    }),
    ("updates-changes-small", false, |app| {
        let window = app.main.window();
        window.set_size(LogicalSize::new(760.0, 520.0));
        app.go(Page::About);
    }),
    ("updates-offered-small", false, |app| {
        app.main.global::<ui::Updates>().set_updated(false);
        app.check_for_update(true);
        scroll(app, -230.0);
    }),
    ("updates-setting-small", false, |app| {
        app.go(Page::Settings);
        scroll(app, -560.0);
    }),
    ("updates-over", false, |app| {
        app.main.window().set_size(LogicalSize::new(1120.0, 760.0));
        app.go(Page::Home);
    }),
    ("settings-damaged", false, |app| {
        // What starting does with the settings, in the same order, but for the house and the setup
        // that it would go on to.
        let path = app.setup.folders.settings();
        let written = fs::write(&path, "{ \"pinned\": [");
        expect("the settings can be damaged", written.is_ok());
        app.settings.replace(SettingsStore::open(&path));
        app.show_changes_once();
        app.follow_saving();
        let strip = app.main.global::<ui::Notices>();
        expect(
            "a damaged file is said for as long as nothing is saved over it",
            strip.get_unsaved() && strip.get_file().contains("could not be read"),
        );
        expect(
            "and nobody is greeted as somebody new",
            app.settings.borrow().problem().is_some(),
        );
    }),
    ("", false, |app| {
        app.update_settings(|settings| settings.verbose_logging = true);
        let strip = app.main.global::<ui::Notices>();
        expect("a change of one's own ends it", !strip.get_unsaved());
        app.show_changes_once();
        let known = app.settings().last_run_version.clone();
        expect("and then the version is kept", known.is_some());
        app.update_settings(|settings| {
            settings.verbose_logging = false;
            demo_settings(settings);
        });
    }),
];

fn send(app: &App, event: WindowEvent) {
    if let Err(error) = app.main.window().dispatch_event_with_result(event) {
        eprintln!("The window would not take that: {error}");
    }
}

fn click(app: &App, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    send(app, WindowEvent::PointerMoved { position });
    send(app, WindowEvent::PointerPressed { position, button });
    send(app, WindowEvent::PointerReleased { position, button });
}

fn scroll(app: &App, delta_y: f32) {
    send(
        app,
        WindowEvent::PointerScrolled {
            position: LogicalPosition::new(500.0, 300.0),
            delta_x: 0.0,
            delta_y,
        },
    );
}

fn press(app: &App, text: SharedString) {
    send(app, WindowEvent::KeyPressed { text: text.clone() });
    send(app, WindowEvent::KeyReleased { text });
}

/// Finds the button that updates by tabbing from the top, as somebody without a mouse would.
fn start_from_keyboard(app: &Rc<App>) {
    app.main.invoke_take_focus();
    // Six pages in the rail and two links before it.
    for _ in 0..9 {
        press(app, Key::Tab.into());
    }
    press(app, Key::Return.into());
}

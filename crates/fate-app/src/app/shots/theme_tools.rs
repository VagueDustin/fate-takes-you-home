// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures of the theme tools. Most steps press what somebody would press, because a picture of
//! an editor says nothing about whether it can be used.

mod checks;

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

use super::{App, Page, Shot};

pub(super) const SHOTS: &[Shot] = &[
    ("theme-added", false, |app| {
        app.go(Page::Appearance);
        app.bring_in([brass(app, GOOD)]);
    }),
    ("theme-asks", false, |app| app.bring_in([brass(app, GOOD)])),
    // Tab to Keep both, and press it.
    ("theme-both", false, |app| {
        key(app, Key::Tab, None);
        key(app, Key::Return, None);
    }),
    ("theme-refused", false, |app| {
        app.bring_in([brass(app, BAD)])
    }),
    ("editor", false, |app| {
        app.main.global::<crate::ui::ThemeTools>().invoke_edit()
    }),
    // Tiles and buttons, then its picker, held down.
    ("editor-picker", false, |app| click(app, 400.0, 345.0)),
    ("editor-drag", false, |app| {
        press(app, 500.0, 500.0);
        for step in 0..40_u8 {
            moved(
                app,
                500.0 + f32::from(step) * 5.0,
                500.0 - f32::from(step) * 2.0,
            );
        }
    }),
    ("editor-dropped", false, |app| {
        release(app, 700.0, 420.0);
        moved(app, 900.0, 680.0);
    }),
    // One step takes the whole drag back.
    ("editor-undone", false, |app| {
        key(app, Key::Control, Some("z"))
    }),
    ("editor-keys", false, |app| {
        key(app, Key::Tab, None);
        for _ in 0..12 {
            key(app, Key::RightArrow, None);
        }
    }),
    ("editor-hex", false, |app| {
        click(app, 700.0, 565.0);
        key(app, Key::Control, Some("a"));
        for letter in "teal".chars() {
            key(app, letter, None);
        }
        key(app, Key::Return, None);
    }),
    ("editor-shape", false, |app| click(app, 420.0, 132.0)),
    ("editor-type", false, |app| click(app, 522.0, 132.0)),
    ("editor-fonts", false, |app| click(app, 400.0, 260.0)),
    ("editor-motion", false, |app| click(app, 624.0, 132.0)),
    ("editor-extras", false, |app| click(app, 726.0, 132.0)),
    // Glowing buttons, gilded titles and lit edges, set in the draft and shown everywhere.
    ("editor-ornate", false, |app| {
        click(app, 743.0, 526.0);
        click(app, 743.0, 582.0);
        moved(app, 900.0, 680.0);
    }),
    ("editor-last-colour", false, |app| {
        click(app, 320.0, 132.0);
        scroll(app, -4000.0);
        click(app, 500.0, 640.0);
    }),
    ("editor-fixed", false, |app| click(app, 1056.0, 561.0)),
    ("editor-leaving", false, |app| app.go(Page::Home)),
    ("editor-stayed", false, |app| key(app, Key::Escape, None)),
    ("editor-saved", false, |app| click(app, 1068.0, 727.0)),
    ("theme-renaming", false, |app| {
        app.main
            .global::<crate::ui::ThemeTools>()
            .invoke_start_renaming();
    }),
    ("theme-renamed", false, |app| {
        key(app, Key::Control, Some("a"));
        for letter in "Old Brass".chars() {
            key(app, letter, None);
        }
        key(app, Key::Return, None);
    }),
    ("theme-deleting", false, |app| {
        app.main.global::<crate::ui::ThemeTools>().invoke_delete();
    }),
    ("theme-kept", false, |app| {
        key(app, Key::Escape, None);
        scroll(app, -4000.0);
    }),
    ("theme-fonts", false, |app| click(app, 600.0, 420.0)),
    ("theme-dropping", false, |app| {
        app.main
            .window()
            .set_size(slint::LogicalSize::new(760.0, 520.0));
        app.theme_file_near(true);
    }),
    ("editor-narrow", false, |app| {
        app.theme_file_near(false);
        app.main.global::<crate::ui::ThemeTools>().invoke_edit();
    }),
    ("editor-narrow-picker", false, |app| {
        click(app, 450.0, 345.0)
    }),
    ("editor-narrow-checks", false, |app| {
        click(app, 325.0, 487.0)
    }),
    // A shipped theme, and the keyboard alone: past the name, the tabs and two colours, to open
    // the third and turn its shade down.
    ("editor-light", false, |app| {
        app.main.global::<crate::ui::ThemeTools>().invoke_cancel();
        app.main
            .window()
            .set_size(slint::LogicalSize::new(1120.0, 760.0));
        let themes = app.main.global::<crate::ui::Appearance>().get_themes();
        let light = slint::Model::iter(&themes).position(|theme| theme.id == "daybreak");
        app.choose_theme(light.and_then(|at| i32::try_from(at).ok()).unwrap_or(0));
        app.main.global::<crate::ui::ThemeTools>().invoke_edit();
        for _ in 0..5 {
            key(app, Key::Tab, None);
        }
        key(app, Key::Return, None);
    }),
    ("editor-light-keys", false, |app| {
        key(app, Key::Tab, None);
        for _ in 0..30 {
            key(app, Key::DownArrow, None);
        }
    }),
    ("editor-light-fixed", false, |app| click(app, 1050.0, 508.0)),
    ("editor-light-type", false, |app| {
        click(app, 522.0, 132.0);
        click(app, 400.0, 260.0);
        for letter in "geor".chars() {
            key(app, letter, None);
        }
    }),
    ("editor-light-georgia", false, |app| {
        key(app, Key::Return, None)
    }),
    ("editor-light-saved", false, |app| {
        key(app, Key::Control, Some("s"));
    }),
    ("theme-not-one", false, checks::bring_in_something_else),
    ("theme-huge", false, checks::bring_in_a_huge_one),
    ("theme-huge-deleting", false, checks::ask_to_delete),
    ("theme-huge-deleted", false, checks::delete_it),
    ("editor-at-once", false, checks::copy_and_edit_at_once),
    ("", false, checks::open_a_colour),
    ("", false, checks::hold_an_arrow),
    ("", false, checks::hold_an_arrow_on_the_hue),
    ("", false, checks::type_then_drag),
    ("editor-lights", false, checks::change_two_lights),
    ("editor-light-back", false, checks::put_one_light_back),
    ("", false, checks::put_the_other_back),
    ("editor-not-drawn", false, checks::ask_for_what_is_not_drawn),
    ("theme-parent-broken", false, checks::break_a_parent),
    ("", false, checks::mend_the_parent),
    ("", false, checks::open_a_lamp),
    ("", false, checks::brighten_by_keyboard),
    ("theme-mended", false, checks::see_that_it_is_brighter),
];

const GOOD: &str = r##"{
  "id": "brass", "name": "Brass", "description": "Warm, and a little worn.",
  "basedOn": "midnight-foil",
  "colors": { "accentDefault": "#C98B4A", "textFaint": "#6B5A48" }
}"##;
const BAD: &str = r##"{ "id": "brass", "colors": { "accentDefault": "not a colour" } }"##;

/// A theme from somewhere else, in the folder the invented house is thrown away with.
fn brass(app: &App, text: &str) -> std::path::PathBuf {
    let path = app.setup.folders.data.join("brass.json");
    if let Err(error) = std::fs::write(&path, text) {
        eprintln!("The theme to import could not be written: {error}");
    }
    path
}

fn send(app: &App, event: WindowEvent) {
    app.main.window().dispatch_event(event);
}

fn moved(app: &App, x: f32, y: f32) {
    send(
        app,
        WindowEvent::PointerMoved {
            position: LogicalPosition::new(x, y),
        },
    );
}

fn press(app: &App, x: f32, y: f32) {
    moved(app, x, y);
    send(
        app,
        WindowEvent::PointerPressed {
            position: LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        },
    );
}

fn release(app: &App, x: f32, y: f32) {
    send(
        app,
        WindowEvent::PointerReleased {
            position: LogicalPosition::new(x, y),
            button: PointerEventButton::Left,
        },
    );
}

fn scroll(app: &App, by: f32) {
    send(
        app,
        WindowEvent::PointerScrolled {
            position: LogicalPosition::new(500.0, 400.0),
            delta_x: 0.0,
            delta_y: by,
        },
    );
}

fn click(app: &App, x: f32, y: f32) {
    press(app, x, y);
    release(app, x, y);
}

/// Presses a key, or holds it while another is pressed.
fn key(app: &App, key: impl Into<slint::SharedString>, with: Option<&str>) {
    let text = key.into();
    // Nothing has the keyboard in a window that is not in front, which this one never is.
    send(app, WindowEvent::WindowActiveChanged(true));
    send(app, WindowEvent::KeyPressed { text: text.clone() });
    if let Some(with) = with {
        self::key(app, with, None);
    }
    send(app, WindowEvent::KeyReleased { text });
}

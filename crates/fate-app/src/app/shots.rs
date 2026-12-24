// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures of every page of the invented house, for looking at a change without a desktop.

mod handling;
mod layout;
mod notices;
mod pinned_items;
mod pins;
mod safety;
mod theme_tools;
mod unpinning;
mod welcome;

use std::cell::Cell;
use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model, PhysicalPosition, SharedString, Timer,
    TimerMode, Window,
};

use super::actions::Surface;
use super::shortcuts::rehearsal as shortcuts;
use super::updates::pictures as updates;
use super::{App, Page};
use crate::ui;

/// Off the edge of any screen. A window has to be shown before it can be drawn, but nobody needs
/// to see it.
const NOWHERE: PhysicalPosition = PhysicalPosition { x: -6000, y: -5000 };

/// How long each page is given to finish moving. Windows nobody can see only move on when they
/// are drawn, so they are drawn all the way through.
const FRAME: Duration = Duration::from_millis(40);
const FRAMES: usize = 30;
const FRAMES_WITHOUT_PICTURE: usize = 8;

/// A picture: its name, whether it is of the panel, and what to do before taking it. Without a name
/// it is only a step on the way to the next one, and gets less time.
type Shot = (&'static str, bool, fn(&Rc<App>));

/// Pictures that follow on from one another, by the name that `FATE_SHOTS` knows them by.
const SECTIONS: &[(&str, &[Shot])] = &[
    ("pages", PAGES),
    ("shortcuts", SHORTCUTS),
    ("layout", layout::SHOTS),
    ("layout", handling::SHOTS),
    ("pins", pins::SHOTS),
    ("pins", pinned_items::SHOTS),
    ("pins", unpinning::SHOTS),
    ("welcome", welcome::SHOTS),
    ("themes", theme_tools::SHOTS),
    ("updates", updates::SHOTS),
    ("notices", notices::SHOTS),
    ("safety", safety::SHOTS),
];

/// Looks something up on the Everything page, with tiles of a size.
fn find(app: &Rc<App>, text: &str, size: i32) {
    app.main.global::<ui::Browser>().set_query(text.into());
    app.size_tiles(size);
}

/// Puts the pointer on the device whose name has no room even over several lines.
fn point_at_the_longest(app: &Rc<App>) {
    let rows = app.main.global::<ui::Browser>().get_rows();
    let place = rows.iter().enumerate().find_map(|(line, row)| {
        let tile = row
            .tiles
            .iter()
            .position(|tile| tile.name.contains("Bearing"))?;
        Some((line, tile))
    });
    expect("the long names are listed", place.is_some());
    let (line, tile) = place.unwrap_or_default();
    #[expect(clippy::cast_precision_loss, reason = "a handful of tiles")]
    let at = (
        250.0 + 280.0 * tile as f32 + 100.0,
        238.0 + 46.0 + 96.0 * (line as f32 - 1.0) + 42.0,
    );
    Hand(app.main.window()).go(at.0, at.1);
}

const PAGES: &[Shot] = &[
    ("home", false, |app| app.go(Page::Home)),
    ("details", false, |app| app.open_details("light.chandelier")),
    ("details-sensor", false, |app| {
        app.open_details("sensor.cellar_temperature")
    }),
    ("details-climate", false, |app| {
        app.open_details("climate.great_hall")
    }),
    ("confirm", false, |app| {
        app.close_details();
        app.tap("lock.front_gate", Surface::Main);
    }),
    ("everything", false, |app| {
        app.confirm(Surface::Main, false);
        app.go(Page::Everything);
    }),
    ("names", false, |app| find(app, "observatory", 0)),
    ("names-pointed-at", false, point_at_the_longest),
    ("names-medium", false, |app| find(app, "observatory", 1)),
    ("names-large", false, |app| find(app, "observatory", 2)),
    ("", false, |app| find(app, "", 0)),
    ("shortcuts", false, |app| app.go(Page::Shortcuts)),
    ("appearance", false, |app| app.go(Page::Appearance)),
    ("settings", false, |app| app.go(Page::Settings)),
    ("about", false, |app| app.go(Page::About)),
    ("panel", true, |_| {}),
];

const SHORTCUTS: &[Shot] = &[
    ("shortcuts-none", false, |app| app.go(Page::Shortcuts)),
    ("shortcuts", false, shortcuts::furnish),
    ("", false, shortcuts::close_the_other_program),
    ("", false, shortcuts::press_a_box),
    ("shortcuts-held", false, shortcuts::hold_modifiers),
    ("shortcuts-refused", false, shortcuts::press_a_copying_key),
    ("", false, shortcuts::press_a_good_key),
    ("", false, shortcuts::press_a_box_again),
    ("", false, shortcuts::press_escape),
    ("", false, shortcuts::press_enter_then_tab),
    ("", false, shortcuts::go_to_another_program),
    ("shortcuts-editor", false, shortcuts::press_a_chevron),
    ("", false, shortcuts::press_add_devices),
    ("shortcuts-typed", false, shortcuts::type_part_of_a_name),
    ("", false, shortcuts::lose_a_combination),
    ("", false, shortcuts::take_it_back),
    ("", false, shortcuts::add_two_devices),
    ("shortcuts-tried", false, shortcuts::try_it),
    ("", false, shortcuts::press_the_keys),
    ("shortcuts-hold", false, shortcuts::hold_a_dimming_key),
    ("", false, shortcuts::let_go),
    ("shortcuts-door", false, shortcuts::try_a_locked_door),
    ("", false, shortcuts::say_yes),
    ("shortcuts-small", false, shortcuts::shrink),
    (
        "shortcuts-small-editor",
        false,
        shortcuts::open_in_a_small_window,
    ),
    ("", false, shortcuts::grow_and_remove),
    ("shortcuts-new", false, shortcuts::add_another),
    ("", false, shortcuts::type_at_once),
    ("", false, |app| app.edit_shortcut("")),
    ("", false, shortcuts::press_a_clear_button),
    ("", false, shortcuts::lock_by_key),
    ("shortcuts-door-asks", true, shortcuts::press_it_again),
    ("", true, shortcuts::say_yes_in_the_panel),
    (
        "shortcuts-failed",
        true,
        shortcuts::press_keys_for_a_lost_device,
    ),
    ("shortcuts-value", false, shortcuts::give_it_a_value),
    ("", false, shortcuts::tab_to_the_slider),
    ("", false, shortcuts::take_the_value_away),
    ("", false, shortcuts::press_down),
];

/// Takes every picture into `folder`, then leaves. `FATE_SHOTS` holds the sections to take, with
/// commas between them, because all of them together take minutes.
pub(crate) fn take(app: &Rc<App>, folder: PathBuf) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(&folder)?;
    app.main.window().set_position(NOWHERE);
    app.main.show()?;
    app.panel.park(NOWHERE)?;

    let only = std::env::var("FATE_SHOTS").unwrap_or_default();
    let shots: Vec<&Shot> = SECTIONS
        .iter()
        .filter(|(name, _)| only.is_empty() || only.split(',').any(|only| only == *name))
        .flat_map(|(_, shots)| *shots)
        .collect();
    let (shot, frame) = (Cell::new(0), Cell::new(0));
    let app = app.clone();
    let timer = Rc::new(Timer::default());
    let own = timer.clone();
    timer.start(TimerMode::Repeated, FRAME, move || {
        let _keep = &own;
        // The tiles arrive a moment after the connection has them. After that a picture may well be
        // of an app that has lost its house.
        let is_first = shot.get() == 0 && frame.get() == 0;
        if is_first && !app.has_house.get() || app.board.borrow().is_empty() {
            return;
        }
        let Some((name, of_panel, prepare)) = shots.get(shot.get()) else {
            app.quit();
            return;
        };
        let window = if *of_panel {
            app.panel.window.window()
        } else {
            app.main.window()
        };
        let frames = if name.is_empty() {
            FRAMES_WITHOUT_PICTURE
        } else {
            FRAMES
        };
        match frame.get() {
            0 => prepare(&app),
            last if last == frames => {
                if !name.is_empty()
                    && let Err(error) = save(window, &folder.join(format!("{name}.png")))
                {
                    eprintln!("{name} could not be saved: {error}");
                }
                shot.set(shot.get() + 1);
                frame.set(0);
                return;
            }
            _ => {
                let _ = window.take_snapshot();
            }
        }
        frame.set(frame.get() + 1);
    });
    Ok(())
}

fn save(window: &Window, path: &Path) -> Result<(), Box<dyn Error>> {
    let frame = window.take_snapshot()?;
    let mut png = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        frame.width(),
        frame.height(),
    );
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(frame.as_bytes())?;
    Ok(())
}

/// The window as it first opens, and as small as it goes.
const USUAL: LogicalSize = LogicalSize {
    width: 1120.0,
    height: 760.0,
};
const SMALLEST: LogicalSize = LogicalSize {
    width: 760.0,
    height: 520.0,
};

/// Real input for a window that nobody can see.
struct Hand<'a>(&'a Window);

impl Hand<'_> {
    fn send(&self, event: WindowEvent) {
        if let Err(error) = self.0.dispatch_event_with_result(event) {
            eprintln!("An event could not be sent: {error}");
        }
    }

    fn go(&self, x: f32, y: f32) {
        let position = LogicalPosition { x, y };
        self.send(WindowEvent::PointerMoved { position });
    }

    fn down(&self, x: f32, y: f32) {
        self.go(x, y);
        self.send(WindowEvent::PointerPressed {
            position: LogicalPosition { x, y },
            button: PointerEventButton::Left,
        });
    }

    fn up(&self, x: f32, y: f32) {
        self.send(WindowEvent::PointerReleased {
            position: LogicalPosition { x, y },
            button: PointerEventButton::Left,
        });
    }

    fn wheel(&self, x: f32, y: f32, by: f32) {
        self.send(WindowEvent::PointerScrolled {
            position: LogicalPosition { x, y },
            delta_x: 0.0,
            delta_y: by,
        });
    }

    fn click(&self, x: f32, y: f32) {
        self.down(x, y);
        self.up(x, y);
    }

    fn key(&self, key: impl Into<SharedString>) {
        let text = key.into();
        self.send(WindowEvent::KeyPressed { text: text.clone() });
        self.send(WindowEvent::KeyReleased { text });
    }

    /// Does something with a key held down.
    fn with(&self, key: Key, act: impl FnOnce(&Self)) {
        let text = SharedString::from(key);
        self.send(WindowEvent::KeyPressed { text: text.clone() });
        act(self);
        self.send(WindowEvent::KeyReleased { text });
    }

    fn write(&self, text: &str) {
        for letter in text.chars() {
            self.key(letter);
        }
    }
}

/// Says whether what was done had the effect it should have.
pub(in crate::app) fn expect(what: &str, happened: bool) {
    eprintln!("{} {what}", if happened { "ok    " } else { "FAILED" });
}

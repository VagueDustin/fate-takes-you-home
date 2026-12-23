// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The shortcuts page used as somebody would, one step to a picture. Each step first says whether the
//! one before it did what it should have.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use fate_core::shortcuts::{DeviceAction, DeviceShortcut};
use fate_win::hotkeys::{HotkeyError, HotkeyRegistrar, HotkeySpec, Modifiers};
use fate_win::rehearsal;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, Model, SharedString};

use crate::app::App;
use crate::app::actions::Surface;
use crate::hwnd;
use crate::ui;

/// Stands in for Windows, where another program has one combination already.
pub(in crate::app) struct Pretend;

/// Whether that program has been closed.
static CLOSED: AtomicBool = AtomicBool::new(false);

impl HotkeyRegistrar for Pretend {
    fn register(&self, _: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        if spec.to_string() == "Ctrl+Alt+W" && !CLOSED.load(Ordering::Relaxed) {
            Err(HotkeyError::Taken(spec))
        } else {
            Ok(())
        }
    }

    fn unregister(&self, _: u32) {}
}

const NONE: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: false,
    win: false,
};
const CTRL: Modifiers = Modifiers { ctrl: true, ..NONE };
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };

fn check(what: &str, is_so: bool) {
    eprintln!("{} {what}", if is_so { "  ok    " } else { "  FAILED" });
}

fn click(app: &App, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    for event in [
        WindowEvent::PointerMoved { position },
        WindowEvent::PointerPressed { position, button },
        WindowEvent::PointerReleased { position, button },
    ] {
        app.main.window().dispatch_event(event);
    }
}

fn key(app: &App, text: impl Into<SharedString>) {
    let text = text.into();
    let window = app.main.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

/// Through Windows and winit, which is the way a recorder hears them.
fn real_key(app: &App, modifiers: Modifiers, virtual_key: u16) {
    rehearsal::hold(modifiers);
    rehearsal::press(hwnd::of(app.main.window()), virtual_key);
}

/// Somebody at the desk may have brought another window to the front, which ends a recording.
fn keep_recording(app: &App) {
    if app.main.global::<ui::Shortcuts>().get_recording() != "OpenPanel" {
        click(app, 960.0, 212.0);
    }
}

fn own(app: &App, name: &str) -> Option<String> {
    app.settings().shortcuts.get(name).cloned().flatten()
}

fn state(app: &App, id: &str) -> String {
    let device = app.hub.find(id);
    device.map_or_else(String::new, |device| device.state.clone())
}

fn brightness(app: &App, id: &str) -> f64 {
    let device = app.hub.find(id);
    device
        .and_then(|device| device.attr_f64("brightness"))
        .unwrap_or_default()
}

fn devices(app: &App, index: usize) -> Vec<String> {
    let settings = app.settings();
    let shortcut = settings.device_shortcuts.get(index);
    shortcut.map_or_else(Vec::new, |shortcut| shortcut.entity_ids.clone())
}

/// The id a shortcut is registered under.
pub(in crate::app) fn registration(app: &App, index: usize) -> u32 {
    let key = app.settings().device_shortcuts[index].hotkey_key();
    let hotkeys = app.shortcuts.hotkeys.borrow();
    (1..200)
        .find(|&id| hotkeys.key_for(id) == Some(key.as_str()))
        .unwrap_or_default()
}

pub(in crate::app) fn furnish(app: &Rc<App>) {
    let unset = app.settings().shortcuts.values().all(Option::is_none);
    check("the app's own shortcuts start unset", unset);
    let shortcut = |label: Option<&str>, keys: &str, action, ids: &[&str]| DeviceShortcut {
        label: label.map(str::to_owned),
        gesture: Some(keys.to_owned()),
        action,
        entity_ids: ids.iter().map(|&id| id.to_owned()).collect(),
        ..DeviceShortcut::default()
    };
    app.update_settings(|settings| {
        for (name, keys) in [("OpenPanel", "Ctrl+Alt+H"), ("OpenWindow", "Ctrl+Alt+W")] {
            let keys = Some(keys.to_owned());
            settings.shortcuts.insert(name.to_owned(), keys);
        }
        settings.device_shortcuts = vec![
            shortcut(
                Some("Evening lights"),
                "Ctrl+Alt+L",
                DeviceAction::Toggle,
                &["light.long_table", "light.counter", "light.shelves"],
            ),
            shortcut(
                None,
                "Ctrl+Alt+Down",
                DeviceAction::BrightnessDown,
                &["light.reading_lamp"],
            ),
            shortcut(
                None,
                "Ctrl+Alt+L",
                DeviceAction::Toggle,
                &["lock.front_gate"],
            ),
        ];
    });
    app.claim_shortcuts(Box::new(Pretend));
}

pub(in crate::app) fn close_the_other_program(app: &Rc<App>) {
    let hotkeys = app.shortcuts.hotkeys.borrow();
    let taken = hotkeys.failure_for("OpenWindow").unwrap_or_default();
    check("a taken combination says so", taken.contains("another"));
    drop(hotkeys);
    let timer = &app.shortcuts.retry_timer;
    check("and is asked for again now and then", timer.running());
    CLOSED.store(true, Ordering::Relaxed);
    timer.set_interval(Duration::from_millis(50));
}

pub(in crate::app) fn press_a_box(app: &Rc<App>) {
    let hotkeys = app.shortcuts.hotkeys.borrow();
    let is_ours = hotkeys.failure_for("OpenWindow").is_none();
    check("it is ours once the other program has closed", is_ours);
    drop(hotkeys);
    let is_still = !app.shortcuts.retry_timer.running();
    check("nothing ticks after that", is_still);
    click(app, 960.0, 212.0);
    let page = app.main.global::<ui::Shortcuts>();
    check("a box records", page.get_recording() == "OpenPanel");
    check("every shortcut is let go of", registration(app, 0) == 0);
}

pub(in crate::app) fn hold_modifiers(app: &Rc<App>) {
    keep_recording(app);
    real_key(app, CTRL_ALT, 0x12);
}

pub(in crate::app) fn press_a_copying_key(app: &Rc<App>) {
    keep_recording(app);
    real_key(app, CTRL, 0x43);
}

pub(in crate::app) fn press_a_good_key(app: &Rc<App>) {
    let refused = app.main.global::<ui::Shortcuts>().get_refused();
    check("copying is refused", refused.contains("Ctrl+C"));
    keep_recording(app);
    real_key(app, CTRL_ALT, 0x4A);
}

pub(in crate::app) fn press_a_box_again(app: &Rc<App>) {
    rehearsal::hold(NONE);
    let keys = own(app, "OpenPanel");
    check("new keys are saved", keys.as_deref() == Some("Ctrl+Alt+J"));
    check("the rest are taken back", registration(app, 0) != 0);
    click(app, 960.0, 212.0);
}

pub(in crate::app) fn press_escape(app: &Rc<App>) {
    keep_recording(app);
    real_key(app, NONE, 0x1B);
}

pub(in crate::app) fn press_enter_then_tab(app: &Rc<App>) {
    let page = app.main.global::<ui::Shortcuts>();
    let kept = own(app, "OpenPanel").as_deref() == Some("Ctrl+Alt+J");
    let stopped = page.get_recording().is_empty();
    check("Esc stops and keeps the keys", kept && stopped);
    key(app, Key::Return);
    check("Enter starts a box", page.get_recording() == "OpenPanel");
    real_key(app, NONE, 0x09);
}

pub(in crate::app) fn go_to_another_program(app: &Rc<App>) {
    let page = app.main.global::<ui::Shortcuts>();
    check("Tab leaves the box", page.get_recording().is_empty());
    click(app, 960.0, 212.0);
    check("it records again", page.get_recording() == "OpenPanel");
    let window = app.main.window();
    window.dispatch_event(WindowEvent::WindowActiveChanged(false));
}

pub(in crate::app) fn press_a_chevron(app: &Rc<App>) {
    let page = app.main.global::<ui::Shortcuts>();
    let stopped = page.get_recording().is_empty() && registration(app, 0) != 0;
    check("leaving the window ends a recording", stopped);
    let window = app.main.window();
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    let key = app.settings().device_shortcuts[0].hotkey_key();
    page.invoke_edit(key.into());
}

pub(in crate::app) fn press_add_devices(app: &Rc<App>) {
    app.main.global::<ui::Shortcuts>().invoke_pick(true);
}

pub(in crate::app) fn type_part_of_a_name(app: &Rc<App>) {
    for letter in ["l", "a"] {
        key(app, letter);
    }
}

/// Another program takes a combination while somebody is choosing from the list, and the app asks
/// for it again and again.
pub(in crate::app) fn lose_a_combination(app: &Rc<App>) {
    CLOSED.store(false, Ordering::Relaxed);
    app.suspend_shortcuts();
    app.resume_shortcuts();
    key(app, Key::DownArrow);
    key(app, Key::DownArrow);
    let page = app.main.global::<ui::Shortcuts>();
    check("the third match is marked", page.get_marked() == 2);
}

pub(in crate::app) fn take_it_back(app: &Rc<App>) {
    let is_asking = app.shortcuts.hotkeys.borrow().is_waiting();
    let page = app.main.global::<ui::Shortcuts>();
    check(
        "asking again leaves the list as it was",
        is_asking && page.get_marked() == 2,
    );
    key(app, Key::UpArrow);
    key(app, Key::UpArrow);
    CLOSED.store(true, Ordering::Relaxed);
    app.retry_shortcuts();
    let hotkeys = app.shortcuts.hotkeys.borrow();
    let is_ours = hotkeys.failure_for("OpenWindow").is_none();
    let rows = page.get_own();
    let row = rows.iter().find(|row| row.key == "OpenWindow");
    let is_quiet = row.is_some_and(|row| row.problem.is_empty());
    check("and the page says when it has it", is_ours && is_quiet);
}

pub(in crate::app) fn add_two_devices(app: &Rc<App>) {
    let query = app.main.global::<ui::Shortcuts>().get_query();
    check("the picker has the keyboard", query == "la");
    key(app, Key::DownArrow);
    key(app, Key::Return);
    for letter in ["d", "o", "m", "e"] {
        key(app, letter);
    }
    key(app, Key::Return);
}

pub(in crate::app) fn try_it(app: &Rc<App>) {
    let devices = devices(app, 0);
    eprintln!("          {devices:?}");
    check("two devices were added from the box", devices.len() == 5);
    key(app, Key::Escape);
    let page = app.main.global::<ui::Shortcuts>();
    check("Esc closes the picker", !page.get_picking());
    page.invoke_try_it();
}

pub(in crate::app) fn press_the_keys(app: &Rc<App>) {
    let dark = state(app, "light.long_table") == "off" && state(app, "light.shelves") == "off";
    check("Try it turned the group off", dark);
    app.hotkey_down(registration(app, 0));
    app.hotkey_up(registration(app, 0));
}

pub(in crate::app) fn hold_a_dimming_key(app: &Rc<App>) {
    let lit = state(app, "light.long_table") == "on" && state(app, "light.shelves") == "on";
    check("its keys turned the group on again", lit);
    eprintln!("          {}", brightness(app, "light.reading_lamp"));
    app.hotkey_down(registration(app, 1));
}

pub(in crate::app) fn let_go(app: &Rc<App>) {
    let now = brightness(app, "light.reading_lamp");
    eprintln!("          {now}");
    check("a held key takes several steps", now < 143.0 - 2.0 * 25.5);
    app.hotkey_up(registration(app, 1));
    check("letting go stops it", !app.shortcuts.hold_timer.running());
}

pub(in crate::app) fn try_a_locked_door(app: &Rc<App>) {
    let page = app.main.global::<ui::Shortcuts>();
    let key = app.settings().device_shortcuts[2].hotkey_key();
    page.invoke_edit(key.into());
    page.invoke_try_it();
}

pub(in crate::app) fn say_yes(app: &Rc<App>) {
    check(
        "the door is still locked",
        state(app, "lock.front_gate") == "locked",
    );
    check("it asks", app.main.global::<ui::Confirm>().get_open());
    app.confirm(Surface::Main, true);
}

pub(in crate::app) fn shrink(app: &Rc<App>) {
    let open = state(app, "lock.front_gate") == "unlocked";
    check("a yes unlocks it", open);
    app.edit_shortcut("");
    app.main.window().set_size(LogicalSize::new(760.0, 520.0));
}

pub(in crate::app) fn open_in_a_small_window(app: &Rc<App>) {
    let key = app.settings().device_shortcuts[1].hotkey_key();
    app.main.global::<ui::Shortcuts>().invoke_edit(key.into());
}

pub(in crate::app) fn grow_and_remove(app: &Rc<App>) {
    app.main.window().set_size(LogicalSize::new(1120.0, 760.0));
    let page = app.main.global::<ui::Shortcuts>();
    let key = app.settings().device_shortcuts[1].hotkey_key();
    page.invoke_remove(key.into());
    check("it is gone", app.settings().device_shortcuts.len() == 2);
    check("the editor closed", page.get_editing().is_empty());
}

pub(in crate::app) fn add_another(app: &Rc<App>) {
    app.main.global::<ui::Shortcuts>().invoke_add();
}

pub(in crate::app) fn type_at_once(app: &Rc<App>) {
    key(app, "z");
    let page = app.main.global::<ui::Shortcuts>();
    check(
        "a new one starts in the search box",
        page.get_query() == "z",
    );
    check(
        "and is saved already",
        app.settings().device_shortcuts.len() == 3,
    );
}

pub(in crate::app) fn press_a_clear_button(app: &Rc<App>) {
    click(app, 1012.0, 496.0);
}

pub(in crate::app) fn lock_by_key(app: &Rc<App>) {
    let gesture = app.settings().device_shortcuts[0].gesture.clone();
    check("the clear button unsets it", gesture.is_none());
    let id = registration(app, 1);
    check("the clash is over, so the other has the keys", id != 0);
    app.hotkey_down(id);
    app.hotkey_up(id);
}

pub(in crate::app) fn press_it_again(app: &Rc<App>) {
    let locked = state(app, "lock.front_gate") == "locked";
    check("an unlocked door is locked without asking", locked);
    app.hotkey_down(registration(app, 1));
}

pub(in crate::app) fn say_yes_in_the_panel(app: &Rc<App>) {
    let asks = app.panel.window.global::<ui::Confirm>().get_open();
    let locked = state(app, "lock.front_gate") == "locked";
    check("the keys ask in the panel first", asks && locked);
    app.confirm(Surface::Panel, true);
}

pub(in crate::app) fn press_keys_for_a_lost_device(app: &Rc<App>) {
    let open = state(app, "lock.front_gate") == "unlocked";
    check("a yes in the panel unlocks it", open);
    app.update_settings(|settings| {
        settings.device_shortcuts[1].entity_ids = vec!["light.long_gone".to_owned()];
    });
    app.hotkey_down(registration(app, 1));
}

pub(in crate::app) fn give_it_a_value(app: &Rc<App>) {
    let page = app.main.global::<ui::Shortcuts>();
    let key = app.settings().device_shortcuts[0].hotkey_key();
    page.invoke_edit(key.into());
    let mut all = DeviceAction::ALL.iter();
    let dimmer = all.position(|&action| action == DeviceAction::BrightnessDown);
    page.invoke_choose_action(dimmer.and_then(|at| i32::try_from(at).ok()).unwrap_or(-1));
}

pub(in crate::app) fn tab_to_the_slider(app: &Rc<App>) {
    click(app, 960.0, 245.0);
    key(app, Key::Tab);
    key(app, Key::RightArrow);
}

pub(in crate::app) fn take_the_value_away(app: &Rc<App>) {
    let value = app.main.global::<ui::Shortcuts>().get_value();
    check("Tab goes from the name to the value", value == 15.0);
    app.main.global::<ui::Shortcuts>().invoke_choose_action(0);
}

pub(in crate::app) fn press_down(app: &Rc<App>) {
    key(app, Key::DownArrow);
    let action = app.main.global::<ui::Shortcuts>().get_action();
    check("the keyboard moved on to the action", action == 1);
}

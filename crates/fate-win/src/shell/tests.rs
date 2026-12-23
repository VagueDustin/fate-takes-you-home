// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Drives the hidden window with the messages Windows would send it. No icon is ever added, no
//! window shown and no input sent.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, PBT_APMRESUMEAUTOMATIC, PostMessageW, RegisterWindowMessageW, SendMessageW, WM_CLOSE,
    WM_DISPLAYCHANGE, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_POWERBROADCAST,
    WM_SETTINGCHANGE,
};
use windows::core::w;

use super::click_away::WM_CLICKED_AWAY;
use super::*;
use crate::single_instance;

/// Generous, because a busy build machine is not a failure. Nothing waits this long when it works.
const PATIENCE: Duration = Duration::from_secs(5);

struct Desk {
    identity: AppIdentity,
    shell: ShellHandle,
    events: Receiver<ShellEvent>,
}

impl Desk {
    fn new(name: &str) -> Self {
        let identity =
            AppIdentity::new(format!("Test.{name}.{}", std::process::id()), "Long Table");
        let (sender, events) = channel();
        let on_event = move |event| {
            let _ = sender.send(event);
        };
        let shell = ShellThread::spawn(
            &identity,
            TrayIconImages::none(),
            "Long Table",
            Box::new(on_event),
        )
        .unwrap();

        Self {
            identity,
            shell,
            events,
        }
    }

    fn post(&self, message: u32, wparam: usize, lparam: isize) {
        let hwnd = Some(self.shell.link().hwnd());
        unsafe { PostMessageW(hwnd, message, WPARAM(wparam), LPARAM(lparam)) }.unwrap();
    }

    fn next(&self) -> ShellEvent {
        self.events.recv_timeout(PATIENCE).expect("no event came")
    }

    /// Skips what the real desktop may broadcast during the test.
    fn wait_for(&self, wanted: ShellEvent) {
        while self.next() != wanted {}
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.shell.shutdown();
    }
}

/// Every modifier with a key no keyboard has had for decades.
fn unused_combination(key: &str) -> HotkeySpec {
    HotkeySpec::parse(&format!("Ctrl+Alt+Shift+Win+{key}")).unwrap()
}

#[test]
fn a_second_launch_reaches_the_first_with_what_it_wanted() {
    let desk = Desk::new("SecondLaunch");

    single_instance::signal(&desk.identity, LaunchIntent::Panel);

    desk.wait_for(ShellEvent::SecondInstance(LaunchIntent::Panel));
}

#[test]
fn a_launch_under_another_identity_is_not_ours() {
    let desk = Desk::new("Ours");
    let preview = AppIdentity::new("Test.Preview", "Long Table");

    single_instance::signal(&preview, LaunchIntent::Panel);
    single_instance::signal(&desk.identity, LaunchIntent::Tray);

    let first = std::iter::repeat_with(|| desk.next())
        .find(|event| matches!(event, ShellEvent::SecondInstance(_)));
    assert_eq!(first, Some(ShellEvent::SecondInstance(LaunchIntent::Tray)));
}

#[test]
fn a_combination_somebody_else_has_is_reported_as_taken() {
    let owner = Desk::new("HotkeyOwner");
    let other = Desk::new("HotkeyOther");
    let spec = unused_combination("F24");

    owner.shell.register_hotkey(1, spec).unwrap();
    let error = other.shell.register_hotkey(1, spec).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Ctrl+Alt+Shift+Win+F24 is already in use by another program."
    );

    owner.shell.unregister_hotkey(1);
    other.shell.register_hotkey(1, spec).unwrap();
}

#[test]
fn a_press_is_followed_by_its_release_once_the_keys_are_up() {
    let desk = Desk::new("HotkeyHold");
    desk.shell
        .register_hotkey(7, unused_combination("F23"))
        .unwrap();

    desk.post(WM_HOTKEY, 7, 0);
    desk.wait_for(ShellEvent::HotkeyDown(7));
    desk.wait_for(ShellEvent::HotkeyUp(7));
}

#[test]
fn a_shortcut_released_while_held_still_reports_being_let_go() {
    let desk = Desk::new("HotkeyChanged");
    desk.shell
        .register_hotkey(8, unused_combination("F22"))
        .unwrap();

    desk.post(WM_HOTKEY, 8, 0);
    desk.wait_for(ShellEvent::HotkeyDown(8));
    desk.shell.unregister_hotkey(8);
    desk.wait_for(ShellEvent::HotkeyUp(8));
}

#[test]
fn a_shortcut_can_be_claimed_from_inside_an_event() {
    let identity = AppIdentity::new(format!("Test.Inside.{}", std::process::id()), "Long Table");
    let (handle_sender, handle_receiver) = channel::<ShellHandle>();
    let (result_sender, results) = channel();
    let on_event = move |event| {
        if let ShellEvent::PowerResumed = event {
            let shell = handle_receiver.recv().unwrap();
            let _ = result_sender.send(shell.register_hotkey(1, unused_combination("F21")));
            shell.shutdown();
        }
    };
    let shell =
        ShellThread::spawn(&identity, TrayIconImages::none(), "", Box::new(on_event)).unwrap();

    handle_sender.send(shell.clone()).unwrap();
    let resumed = WPARAM(PBT_APMRESUMEAUTOMATIC as usize);
    unsafe { SendMessageW(shell.link().hwnd(), WM_POWERBROADCAST, Some(resumed), None) };

    assert_eq!(results.recv_timeout(PATIENCE).unwrap(), Ok(()));
}

#[test]
fn a_click_without_a_known_icon_is_anchored_somewhere() {
    let desk = Desk::new("Clicks");

    desk.post(tray::WM_TRAY, 0, WM_LBUTTONUP as isize);
    desk.post(tray::WM_TRAY, 0, WM_LBUTTONDBLCLK as isize);

    let clicks: Vec<ShellEvent> = std::iter::repeat_with(|| desk.next())
        .filter(|event| *event != ShellEvent::DisplayChanged)
        .take(2)
        .collect();
    assert!(matches!(clicks[0], ShellEvent::TrayClick { anchor, .. } if !anchor.is_empty()));
    assert_eq!(clicks[1], ShellEvent::TrayDoubleClick);
}

#[test]
fn what_windows_announces_is_passed_on() {
    let desk = Desk::new("Announcements");

    desk.post(WM_DISPLAYCHANGE, 32, 0);
    desk.wait_for(ShellEvent::DisplayChanged);

    desk.post(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize, 0);
    desk.wait_for(ShellEvent::PowerResumed);

    // Windows refuses to post this one, since it carries a pointer.
    let scheme = LPARAM(w!("ImmersiveColorSet").as_ptr() as isize);
    unsafe {
        SendMessageW(
            desk.shell.link().hwnd(),
            WM_SETTINGCHANGE,
            None,
            Some(scheme),
        )
    };
    desk.wait_for(ShellEvent::SystemThemeChanged);
}

#[test]
fn a_press_reported_after_the_panel_closed_is_ignored() {
    let desk = Desk::new("ClickAway");

    desk.shell.watch_click_away(Vec::new());
    desk.post(WM_CLICKED_AWAY, 1, 0);
    desk.wait_for(ShellEvent::ClickedAway);

    desk.shell.stop_watching();
    desk.post(WM_CLICKED_AWAY, 1, 0);
    desk.post(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize, 0);

    let next = std::iter::repeat_with(|| desk.next())
        .find(|event| matches!(event, ShellEvent::ClickedAway | ShellEvent::PowerResumed));
    assert_eq!(next, Some(ShellEvent::PowerResumed));
}

#[test]
fn a_session_that_does_not_end_after_all_is_not_announced() {
    let desk = Desk::new("Session");

    desk.post(WM_ENDSESSION, 0, 0);
    desk.post(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize, 0);
    desk.post(WM_ENDSESSION, 1, 0);

    let order: Vec<ShellEvent> = std::iter::repeat_with(|| desk.next())
        .filter(|event| matches!(event, ShellEvent::PowerResumed | ShellEvent::SessionEnding))
        .take(2)
        .collect();
    assert_eq!(order, [ShellEvent::PowerResumed, ShellEvent::SessionEnding]);
}

#[test]
fn being_asked_to_close_does_not_take_the_window_away() {
    let desk = Desk::new("Close");

    desk.post(WM_CLOSE, 0, 0);
    desk.wait_for(ShellEvent::SessionEnding);

    assert!(unsafe { IsWindow(Some(desk.shell.link().hwnd())) }.as_bool());
}

#[test]
fn explorer_restarting_does_not_conjure_up_an_icon_there_never_was() {
    let desk = Desk::new("Explorer");
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

    desk.post(taskbar_created, 0, 0);
    desk.wait_for(ShellEvent::DisplayChanged);

    assert_eq!(desk.shell.icon_rect(), None);
}

#[test]
fn a_handler_that_panics_does_not_end_the_thread() {
    let identity = AppIdentity::new(format!("Test.Panic.{}", std::process::id()), "Long Table");
    let (sender, events) = channel();
    let on_event = move |event| match event {
        ShellEvent::SessionEnding => panic!("on purpose"),
        event => sender.send(event).unwrap_or_default(),
    };
    let shell =
        ShellThread::spawn(&identity, TrayIconImages::none(), "", Box::new(on_event)).unwrap();

    unsafe {
        SendMessageW(shell.link().hwnd(), WM_CLOSE, None, None);
    }
    single_instance::signal(&identity, LaunchIntent::Window);

    let survived = std::iter::from_fn(|| events.recv_timeout(PATIENCE).ok())
        .any(|event| event == ShellEvent::SecondInstance(LaunchIntent::Window));
    assert!(survived);
}

#[test]
fn the_icon_is_gone_by_the_time_the_last_handle_is() {
    let identity = AppIdentity::new(format!("Test.Drop.{}", std::process::id()), "Long Table");
    let shell =
        ShellThread::spawn(&identity, TrayIconImages::none(), "", Box::new(|_| ())).unwrap();
    let hwnd = shell.link().hwnd();
    let other = shell.clone();

    drop(shell);
    assert!(unsafe { IsWindow(Some(hwnd)) }.as_bool());

    // An application usually ends right after this, and an icon left then stays as a ghost.
    drop(other);
    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
}

#[test]
fn after_shutting_down_nothing_waits_and_nothing_is_left() {
    let desk = Desk::new("Shutdown");
    let hwnd = desk.shell.link().hwnd();

    desk.shell.shutdown();

    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    assert_eq!(
        desk.shell.register_hotkey(1, unused_combination("F20")),
        Err(HotkeyError::Closed)
    );
    desk.shell.shutdown();
}

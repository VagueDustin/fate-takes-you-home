// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The shell thread: its hidden window, its message loop and what each message means.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EndMenu, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, KillTimer, MSG, MSGFLT_ALLOW,
    PBT_APMRESUMEAUTOMATIC, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SPI_SETCLIENTAREAANIMATION, SPI_SETWORKAREA, SetTimer, SetWindowLongPtrW, TranslateMessage,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ENDSESSION,
    WM_HOTKEY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::dpi::PhysicalPixels;
use crate::hotkeys::{HotkeyError, HotkeySpec};
use crate::icon::TrayIconImages;
use crate::single_instance::{LaunchIntent, activation_message};
use crate::{AppIdentity, Rect};

use super::click_away::{self, WM_CLICKED_AWAY};
use super::gestures::{Gesture, GestureReader};
use super::link::{Command, Link, WM_WAKE};
use super::tray::{TrayIcon, WM_TRAY};
use super::{MenuItem, ShellEvent, menu};

/// Watches held shortcuts. Windows says when one is pressed but never when it is let go.
const HELD_KEYS: usize = 1;
const HELD_KEYS_INTERVAL: u32 = 40;

/// Windows announces one change of theme or display as a burst of messages, so each kind is
/// reported once the burst is over.
const THEME_SETTLED: usize = 2;
const DISPLAY_SETTLED: usize = 3;
const SETTLE_INTERVAL: u32 = 100;

pub(super) struct Worker {
    link: Arc<Link>,
    on_event: Box<dyn Fn(ShellEvent) + Send>,
    taskbar_created: u32,
    activated: u32,
    tray: TrayIcon,
    gestures: RefCell<GestureReader>,
    menu: RefCell<Vec<MenuItem>>,
    menu_open: Cell<bool>,
    hotkeys: RefCell<HashMap<u32, HotkeySpec>>,
    /// Shortcuts pressed and not yet let go. Kept apart from the registrations, so that letting go
    /// of the keys is still noticed after a shortcut is changed while held.
    held: RefCell<Vec<(u32, HotkeySpec)>>,
    watches: Cell<usize>,
}

impl Worker {
    /// The whole life of the shell thread.
    pub(super) fn run(
        identity: &AppIdentity,
        icon: TrayIconImages,
        tooltip: String,
        on_event: Box<dyn Fn(ShellEvent) + Send>,
        ready: &SyncSender<windows::core::Result<Arc<Link>>>,
    ) {
        let _pixels = PhysicalPixels::enter();
        menu::follow_dark_mode();

        let window = match HiddenWindow::create(identity) {
            Ok(window) => window,
            Err(error) => {
                // Nobody is listening only if the caller has gone, and then nothing is owed.
                let _ = ready.send(Err(error));
                return;
            }
        };

        let link = Arc::new(Link::new(window.0));
        let worker = Self {
            tray: TrayIcon::new(Arc::clone(&link), icon, tooltip),
            link: Arc::clone(&link),
            on_event,
            // SAFETY: both strings outlive their calls.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            activated: activation_message(identity),
            gestures: RefCell::default(),
            menu: RefCell::default(),
            menu_open: Cell::new(false),
            hotkeys: RefCell::default(),
            held: RefCell::default(),
            watches: Cell::new(0),
        };

        worker.accept_from_ordinary_programs();
        window.attach(&worker);

        // Before the icon: Explorer can take seconds to answer at sign-in, and the caller has
        // better things to do than wait.
        let _ = ready.send(Ok(link));
        worker.tray.show();

        pump_messages();

        worker.clean_up();
        window.detach();
        drop(window);
        worker.link.close();
    }

    /// Running as administrator, Windows would otherwise keep both of these out: Explorer and a
    /// second launch normally have fewer rights.
    fn accept_from_ordinary_programs(&self) {
        for message in [self.taskbar_created, self.activated] {
            // SAFETY: applies to this thread's own window. Zero is refused.
            let allowed = unsafe {
                ChangeWindowMessageFilterEx(self.link.hwnd(), message, MSGFLT_ALLOW, None)
            };

            if let Err(error) = allowed {
                log::debug!("Could not open the shell window to message {message}: {error}");
            }
        }
    }

    fn clean_up(&self) {
        click_away::stop();
        self.tray.remove();

        let ids: Vec<u32> = self.hotkeys.borrow().keys().copied().collect();
        for id in ids {
            self.unregister_hotkey(id);
        }
    }

    /// Handles a message, or returns `None` to leave it to Windows.
    fn on_message(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_WAKE => {
                while let Some(command) = self.link.next() {
                    self.execute(command);
                }
            }
            // Under version 4 the report is in the low word, and the high word is the icon's id.
            WM_TRAY => self.on_tray(lparam.0 as u32 & 0xFFFF, wparam),
            WM_CLICKED_AWAY => {
                if click_away::is_current(wparam.0) {
                    self.emit(ShellEvent::ClickedAway);
                }
            }
            WM_HOTKEY => self.on_hotkey(wparam.0 as u32),
            WM_TIMER => self.on_timer(wparam.0),
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.settle(DISPLAY_SETTLED),
            WM_DWMCOLORIZATIONCOLORCHANGED => self.settle(THEME_SETTLED),
            WM_SETTINGCHANGE => {
                self.on_setting_changed(wparam, lparam);
                return None;
            }
            WM_POWERBROADCAST => {
                // Sent on every wake. The other resume messages only follow it.
                if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize {
                    self.emit(ShellEvent::PowerResumed);
                }
                return None;
            }
            // A zero here means some application refused and the session carries on.
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    self.emit(ShellEvent::SessionEnding);
                }
            }
            // An installer or Task Manager asking politely. Left to Windows this would destroy the
            // window, taking the icon and shortcuts with it while the application ran on.
            WM_CLOSE => self.emit(ShellEvent::SessionEnding),
            _ if message == self.taskbar_created && message != 0 => {
                self.tray.on_taskbar_created();
                self.settle(DISPLAY_SETTLED);
            }
            _ if message == self.activated && message != 0 => {
                self.emit(ShellEvent::SecondInstance(LaunchIntent::from_wire(
                    wparam.0,
                )));
            }
            _ => return None,
        }

        Some(LRESULT(0))
    }

    fn execute(&self, command: Command) {
        match command {
            Command::SetTooltip(tooltip) => self.tray.set_tooltip(tooltip),
            Command::SetIcon(images) => self.tray.set_images(images),
            Command::SetMenu(items) => {
                self.menu.replace(items);
            }
            Command::RegisterHotkey { id, spec, reply } => {
                // The caller cannot have stopped waiting: it waits for as long as this takes.
                let _ = reply.send(self.register_hotkey(id, spec));
            }
            Command::UnregisterHotkey(id) => self.unregister_hotkey(id),
            Command::WatchClickAway(windows) => {
                let number = self.watches.get().wrapping_add(1);
                self.watches.set(number);
                click_away::start(self.link.hwnd(), number, windows, self.link.icon_rect());
            }
            Command::StopWatching => click_away::stop(),
            Command::Notify { title, body } => self.tray.notify(&title, &body),
            Command::Shutdown => {
                // An open menu runs a loop of its own inside ours, and has to end first.
                // SAFETY: neither call takes anything. The first fails when no menu is open.
                unsafe {
                    let _ = EndMenu();
                    PostQuitMessage(0);
                }
            }
        }
    }

    fn on_tray(&self, notification: u32, wparam: WPARAM) {
        let gesture = self
            .gestures
            .borrow_mut()
            .read(notification, Instant::now());

        match gesture {
            Some(Gesture::Click) => {
                let anchor = self.link.icon_rect().unwrap_or_else(|| {
                    let at = self.tray.click_position(wparam);
                    Rect::new(at.x, at.y, 1, 1)
                });
                let pressed = self.gestures.borrow_mut().take_press();
                self.emit(ShellEvent::TrayClick { anchor, pressed });
            }
            Some(Gesture::DoubleClick) => self.emit(ShellEvent::TrayDoubleClick),
            Some(Gesture::MiddleClick) => self.emit(ShellEvent::TrayMiddleClick),
            Some(Gesture::Menu) => self.show_menu(self.tray.click_position(wparam)),
            None => {}
        }
    }

    fn show_menu(&self, at: POINT) {
        let items = self.menu.borrow().clone();

        // Messages keep arriving while the menu is up, including another right click.
        if items.is_empty() || self.menu_open.replace(true) {
            return;
        }

        let chosen = menu::show(self.link.hwnd(), &items, at);
        self.menu_open.set(false);

        if let Some(id) = chosen {
            self.emit(ShellEvent::MenuCommand(id));
        }
    }

    fn register_hotkey(&self, id: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        // Windows would keep both combinations under the one id.
        self.unregister_hotkey(id);

        // SAFETY: registers against this thread's own window with plain numbers.
        unsafe {
            RegisterHotKey(
                Some(self.link.hwnd()),
                id.cast_signed(),
                spec.native_modifiers(),
                u32::from(spec.virtual_key()),
            )
        }
        .map_err(|error| {
            log::debug!("Windows refused the shortcut {spec}: {error}");
            HotkeyError::Taken(spec)
        })?;

        self.hotkeys.borrow_mut().insert(id, spec);
        Ok(())
    }

    fn unregister_hotkey(&self, id: u32) {
        if self.hotkeys.borrow_mut().remove(&id).is_none() {
            return;
        }

        // SAFETY: as in `register_hotkey`.
        if let Err(error) = unsafe { UnregisterHotKey(Some(self.link.hwnd()), id.cast_signed()) } {
            log::debug!("Could not release a shortcut: {error}");
        }
    }

    fn on_hotkey(&self, id: u32) {
        let Some(spec) = self.hotkeys.borrow().get(&id).copied() else {
            return;
        };

        // Pressed again before the last press was noticed as let go.
        let was_held = {
            let mut held = self.held.borrow_mut();
            let before = held.len();
            held.retain(|&(other, _)| other != id);
            let was_held = held.len() != before;
            held.push((id, spec));
            was_held
        };

        if was_held {
            self.emit(ShellEvent::HotkeyUp(id));
        }
        self.start_timer(HELD_KEYS, HELD_KEYS_INTERVAL);
        self.emit(ShellEvent::HotkeyDown(id));
    }

    fn on_timer(&self, timer: usize) {
        match timer {
            HELD_KEYS => {
                let released: Vec<(u32, HotkeySpec)> = self
                    .held
                    .borrow_mut()
                    .extract_if(.., |(_, spec)| !spec.is_down())
                    .collect();

                if self.held.borrow().is_empty() {
                    self.stop_timer(HELD_KEYS);
                }
                for (id, _) in released {
                    self.emit(ShellEvent::HotkeyUp(id));
                }
            }
            THEME_SETTLED => {
                self.stop_timer(THEME_SETTLED);
                menu::follow_dark_mode();
                self.emit(ShellEvent::SystemThemeChanged);
            }
            DISPLAY_SETTLED => {
                self.stop_timer(DISPLAY_SETTLED);
                // The taskbar's scaling may have changed, and with it the size of icon it wants.
                self.tray.show();
                self.emit(ShellEvent::DisplayChanged);
            }
            _ => {}
        }
    }

    fn on_setting_changed(&self, wparam: WPARAM, lparam: LPARAM) {
        if wparam.0 == SPI_SETWORKAREA.0 as usize {
            self.settle(DISPLAY_SETTLED);
        } else if wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize
            || names_colour_scheme(PCWSTR(lparam.0 as *const u16))
        {
            self.settle(THEME_SETTLED);
        }
    }

    /// Starts the wait over, so that the report comes once the messages stop.
    fn settle(&self, timer: usize) {
        self.start_timer(timer, SETTLE_INTERVAL);
    }

    fn start_timer(&self, timer: usize, interval: u32) {
        // SAFETY: a timer on this thread's own window, which reports by message.
        if unsafe { SetTimer(Some(self.link.hwnd()), timer, interval, None) } == 0 {
            log::warn!("Could not start a shell timer.");
        }
    }

    fn stop_timer(&self, timer: usize) {
        // SAFETY: as in `start_timer`. Stopping one that is not running only fails.
        let _ = unsafe { KillTimer(Some(self.link.hwnd()), timer) };
    }

    /// A panic must not cross back into Windows, which would end the process, and one bad handler
    /// should not cost the user the tray icon.
    fn emit(&self, event: ShellEvent) {
        if panic::catch_unwind(AssertUnwindSafe(|| (self.on_event)(event))).is_err() {
            log::error!("A handler for {event:?} panicked.");
        }
    }
}

/// Whether a settings broadcast is the one for light, dark and accent colours.
fn names_colour_scheme(name: PCWSTR) -> bool {
    // SAFETY: for this message the pointer is null or a terminated string Windows has copied into
    // this process.
    !name.is_null() && unsafe { name.to_string() }.is_ok_and(|name| name == "ImmersiveColorSet")
}

fn pump_messages() {
    let mut message = MSG::default();

    // SAFETY: the message is live throughout. Zero means quit and minus one an error, after either
    // of which there is nothing left to pump.
    unsafe {
        while GetMessageW(&raw mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// The window Windows talks to, destroyed when dropped.
///
/// Never visible, but a real top-level window: a message-only one is left out of broadcasts, so it
/// would never hear a second launch, nor that Explorer has restarted and lost the icon.
struct HiddenWindow(HWND);

impl HiddenWindow {
    fn create(identity: &AppIdentity) -> windows::core::Result<Self> {
        let class = HSTRING::from(identity.window_class());
        let title = HSTRING::from(&identity.product_name);

        // SAFETY: the strings outlive the calls, and the procedure lives as long as the process.
        unsafe {
            let module = GetModuleHandleW(PCWSTR::null())?;
            let description = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_procedure),
                hInstance: module.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };

            // Fails when an earlier shell thread registered it, which is as good. Anything else
            // shows up as a window that cannot be created.
            RegisterClassExW(&raw const description);

            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                &class,
                &title,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )
            .map(Self)
        }
    }

    /// Starts sending messages to `worker`, which must stay put until [`detach`](Self::detach).
    fn attach(&self, worker: &Worker) {
        // SAFETY: the slot belongs to this window's owner, and the pointer is taken out of it
        // before the worker goes.
        unsafe { SetWindowLongPtrW(self.0, GWLP_USERDATA, std::ptr::from_ref(worker) as isize) };
    }

    fn detach(&self) {
        // SAFETY: as in `attach`.
        unsafe { SetWindowLongPtrW(self.0, GWLP_USERDATA, 0) };
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: created by this thread and destroyed only here.
        if let Err(error) = unsafe { DestroyWindow(self.0) } {
            log::debug!("Could not destroy the shell window: {error}");
        }
    }
}

unsafe extern "system" fn window_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the slot is null or a worker that `attach` put there and that outlives the window's
    // messages. Windows calls this only on the thread that owns both, and a worker is only ever
    // borrowed shared, so a message arriving inside another is fine.
    unsafe {
        let worker = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Worker;

        worker
            .as_ref()
            .and_then(|worker| worker.on_message(message, wparam, lparam))
            .unwrap_or_else(|| DefWindowProcW(hwnd, message, wparam, lparam))
    }
}

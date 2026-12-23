// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The application's presence in Windows while no window is open: the tray icon, its menu,
//! system-wide shortcuts, and what the system announces.
//!
//! It runs on a thread of its own with a hidden window of its own, so it owes nothing to any UI
//! toolkit's message loop and stays responsive while the interface is busy.

mod click_away;
mod gestures;
mod link;
mod menu;
mod tray;
mod worker;

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use crate::hotkeys::{HotkeyError, HotkeyRegistrar, HotkeySpec};
use crate::icon::TrayIconImages;
use crate::single_instance::LaunchIntent;
use crate::{AppIdentity, Rect};

use link::{Command, Link};
use worker::Worker;

pub use click_away::WatchedWindow;
pub use menu::MenuItem;

/// Something that happened outside the application's own windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    /// The icon was clicked, or chosen with Enter. Sent at once, without waiting to see whether a
    /// second click follows, because waiting would make the panel feel broken.
    TrayClick {
        /// The icon's rectangle, or the pointer's position when the icon's is not known.
        anchor: Rect,
        /// When the button went down, if Explorer said. The click is reported when it comes up,
        /// and by then the press may already have taken the focus from an open panel.
        pressed: Option<Instant>,
    },
    /// The icon was double-clicked. A `TrayClick` came first; its effect should be superseded.
    TrayDoubleClick,
    /// The icon was clicked with the middle button.
    TrayMiddleClick,
    /// A menu item was chosen, by its id.
    MenuCommand(u32),
    /// A shortcut was pressed, by its id. Holding it does not repeat this.
    HotkeyDown(u32),
    /// The shortcut's keys are no longer all held. Always follows its `HotkeyDown`.
    HotkeyUp(u32),
    /// The application was launched again while running.
    SecondInstance(LaunchIntent),
    /// The mouse was pressed outside the watched windows and the tray icon.
    ClickedAway,
    /// A display, its scaling or the space the taskbar leaves has changed.
    DisplayChanged,
    /// Light or dark mode, the accent colour or the animation setting has changed.
    SystemThemeChanged,
    /// The computer woke up.
    PowerResumed,
    /// Windows is shutting down or signing out, or an installer has asked the application to
    /// close. The process may be ended as soon as the callback returns, so save before it does.
    SessionEnding,
}

/// Why the shell thread could not start.
#[derive(Debug, thiserror::Error)]
pub enum ShellError {
    /// No thread to run it on.
    #[error("Could not start the tray thread.")]
    Thread(#[from] std::io::Error),
    /// No window to hear from Windows with.
    #[error("Could not create the tray window.")]
    Window(#[from] windows::core::Error),
}

/// Starts the shell thread.
pub struct ShellThread;

impl ShellThread {
    /// Starts the thread, adds the icon and returns a handle to both.
    ///
    /// `on_event` runs on the shell thread and must hand the event on rather than act on it: until
    /// it returns, no click or shortcut is noticed. It may call the handle it is given events for.
    ///
    /// # Errors
    ///
    /// When Windows will not give the application a thread or a window. An icon that cannot be
    /// added is not an error: at sign-in the notification area may not exist yet, and the icon is
    /// added when it does.
    pub fn spawn(
        identity: &AppIdentity,
        icon: TrayIconImages,
        tooltip: &str,
        on_event: Box<dyn Fn(ShellEvent) + Send>,
    ) -> Result<ShellHandle, ShellError> {
        let (ready, started) = mpsc::sync_channel(1);
        let identity = identity.clone();
        let tooltip = tooltip.to_owned();

        thread::Builder::new()
            .name("shell".to_owned())
            .spawn(move || Worker::run(&identity, icon, tooltip, on_event, &ready))?;

        let link = started
            .recv()
            .map_err(|_| std::io::Error::other("the shell thread ended before it was ready"))??;

        Ok(ShellHandle(Arc::new(Owner(link))))
    }
}

/// Takes the icon away with the last handle, waiting for it to go: the process usually ends right
/// afterwards, and an icon still there then stays beside the clock as a ghost.
struct Owner(Arc<Link>);

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

/// Talks to the shell thread from anywhere. Once the thread has shut down, every method does
/// nothing.
#[derive(Clone)]
pub struct ShellHandle(Arc<Owner>);

impl ShellHandle {
    /// Changes the text shown while hovering over the icon.
    pub fn set_tooltip(&self, tooltip: impl Into<String>) {
        self.post(Command::SetTooltip(tooltip.into()));
    }

    /// Changes the icon, for example to show that the connection is down.
    pub fn set_icon(&self, icon: TrayIconImages) {
        self.post(Command::SetIcon(icon));
    }

    /// Sets what a right click on the icon offers.
    pub fn set_menu(&self, items: Vec<MenuItem>) {
        self.post(Command::SetMenu(items));
    }

    /// Where the icon is. `None` while it is hidden or not added, which is normal for a newly
    /// installed application, so have something else to anchor to:
    /// [`Taskbar::fallback_anchor`](crate::placement::Taskbar::fallback_anchor).
    #[must_use]
    pub fn icon_rect(&self) -> Option<Rect> {
        self.link().icon_rect()
    }

    /// Claims a system-wide shortcut. The id comes back in the events and must not be above
    /// `0xBFFF`. Claiming under an id already in use replaces what it had.
    ///
    /// # Errors
    ///
    /// When another application has the combination, or the shell thread has gone.
    pub fn register_hotkey(&self, id: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.link()
            .send(Command::RegisterHotkey { id, spec, reply });
        answer.recv().unwrap_or(Err(HotkeyError::Closed))
    }

    /// Lets go of a shortcut.
    pub fn unregister_hotkey(&self, id: u32) {
        self.link().send(Command::UnregisterHotkey(id));
    }

    /// Reports presses outside these windows until [`stop_watching`](Self::stop_watching).
    ///
    /// Losing the focus is not enough to dismiss a panel on: a click on the bare desktop or the
    /// taskbar moves no focus. The icon does not count as outside, because its click already
    /// toggles the panel. Watch only while the panel is open: a mouse hook costs every mouse
    /// movement on the machine a little.
    ///
    /// The whole of each window counts as inside. For one with a shadow around it, use
    /// [`watch_click_away_from`](Self::watch_click_away_from).
    pub fn watch_click_away(&self, hwnds: Vec<isize>) {
        let whole = |hwnd| WatchedWindow { hwnd, shadow: 0 };
        self.watch_click_away_from(hwnds.into_iter().map(whole).collect());
    }

    /// The same for windows larger than they look, whose shadow should count as outside.
    pub fn watch_click_away_from(&self, windows: Vec<WatchedWindow>) {
        self.post(Command::WatchClickAway(windows));
    }

    /// Stops reporting presses outside.
    pub fn stop_watching(&self) {
        self.post(Command::StopWatching);
    }

    /// Shows a silent notification from the icon: a toast on current Windows, a balloon before.
    ///
    /// Meant for something that did not happen, with no window open to say so.
    pub fn notify(&self, title: impl Into<String>, body: impl Into<String>) {
        self.post(Command::Notify {
            title: title.into(),
            body: body.into(),
        });
    }

    /// Removes the icon, releases every shortcut and ends the thread, waiting briefly for it.
    pub fn shutdown(&self) {
        self.link().shutdown();
    }

    fn post(&self, command: Command) {
        self.link().post(command);
    }

    fn link(&self) -> &Link {
        &self.0.0
    }
}

impl std::fmt::Debug for ShellHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellHandle").finish_non_exhaustive()
    }
}

impl HotkeyRegistrar for ShellHandle {
    fn register(&self, id: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        self.register_hotkey(id, spec)
    }

    fn unregister(&self, id: u32) {
        self.unregister_hotkey(id);
    }
}

#[cfg(test)]
mod tests;

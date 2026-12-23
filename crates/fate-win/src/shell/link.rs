// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the handles and the shell thread share.
//!
//! Commands travel in a queue and the window message is only a nudge. A message that carried a
//! pointer could be forged by any program running as the same user.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageW, WM_APP};

use crate::Rect;
use crate::hotkeys::{HotkeyError, HotkeySpec};
use crate::icon::TrayIconImages;

use super::{MenuItem, WatchedWindow, tray};

/// Tells the shell thread to look at its queue.
pub(super) const WM_WAKE: u32 = WM_APP + 1;

/// Long enough for Explorer to take the icon back, short enough not to hold up an exit.
const SHUTDOWN_PATIENCE: Duration = Duration::from_secs(2);

/// Something to do on the shell thread.
pub(super) enum Command {
    SetTooltip(String),
    SetIcon(TrayIconImages),
    SetMenu(Vec<MenuItem>),
    RegisterHotkey {
        id: u32,
        spec: HotkeySpec,
        reply: SyncSender<Result<(), HotkeyError>>,
    },
    UnregisterHotkey(u32),
    WatchClickAway(Vec<WatchedWindow>),
    StopWatching,
    Notify {
        title: String,
        body: String,
    },
    Shutdown,
}

#[derive(Default)]
struct Queue {
    commands: VecDeque<Command>,
    closed: bool,
}

pub(super) struct Link {
    /// An `HWND`, kept as a number because window handles may be used from any thread.
    hwnd: isize,
    thread: ThreadId,
    icon_added: AtomicBool,
    queue: Mutex<Queue>,
    closed: Condvar,
}

impl Link {
    /// Made on the shell thread, for its window.
    pub(super) fn new(hwnd: HWND) -> Self {
        Self {
            hwnd: hwnd.0 as isize,
            thread: thread::current().id(),
            icon_added: AtomicBool::new(false),
            queue: Mutex::default(),
            closed: Condvar::new(),
        }
    }

    pub(super) const fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    /// Queues a command and returns at once.
    pub(super) fn post(&self, command: Command) {
        if self.enqueue(command) {
            // SAFETY: the message carries nothing, and a stale handle makes the call fail.
            let woken = unsafe { PostMessageW(Some(self.hwnd()), WM_WAKE, WPARAM(0), LPARAM(0)) };

            if let Err(error) = woken {
                log::warn!("Could not wake the shell thread: {error}");
            }
        }
    }

    /// Queues a command and waits for the shell thread to get to it.
    ///
    /// Sending rather than posting is what makes this safe from inside an event callback: on the
    /// shell thread itself Windows runs the handler directly instead of waiting for it.
    pub(super) fn send(&self, command: Command) {
        if self.enqueue(command) {
            // SAFETY: as in `post`.
            unsafe { SendMessageW(self.hwnd(), WM_WAKE, None, None) };
        }
    }

    fn enqueue(&self, command: Command) -> bool {
        let mut queue = self.lock();

        // Dropping the command also drops its reply channel, so nobody waits for an answer.
        if queue.closed {
            return false;
        }

        queue.commands.push_back(command);
        true
    }

    /// The next command. The queue is not held while it runs, since running one can let another
    /// message in.
    pub(super) fn next(&self) -> Option<Command> {
        self.lock().commands.pop_front()
    }

    pub(super) fn shutdown(&self) {
        self.post(Command::Shutdown);

        // Called from an event, the thread cannot end until the caller returns.
        if thread::current().id() == self.thread {
            return;
        }

        let queue = self.lock();
        let waited = self
            .closed
            .wait_timeout_while(queue, SHUTDOWN_PATIENCE, |queue| !queue.closed);

        if waited.is_ok_and(|(_, result)| result.timed_out()) {
            log::warn!("The shell thread did not end in time.");
        }
    }

    /// Refuses commands from now on, and drops any left.
    pub(super) fn close(&self) {
        let mut queue = self.lock();
        queue.closed = true;
        queue.commands.clear();
        drop(queue);
        self.closed.notify_all();
    }

    pub(super) fn set_icon_added(&self, added: bool) {
        self.icon_added.store(added, Ordering::Release);
    }

    pub(super) fn is_icon_added(&self) -> bool {
        self.icon_added.load(Ordering::Acquire)
    }

    /// Asks Explorer directly, from whichever thread wants to know.
    pub(super) fn icon_rect(&self) -> Option<Rect> {
        self.is_icon_added()
            .then(|| tray::icon_rect(self.hwnd()))
            .flatten()
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        // Nothing can panic while it is held in a way that leaves the queue half changed.
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

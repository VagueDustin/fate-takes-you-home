// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Opening, placing and closing the tray panel.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use fate_theme::Theme;
use fate_win::placement::{self, PlacementRequest};
use fate_win::shell::{ShellHandle, WatchedWindow};
use fate_win::window::{self, Activation, Stacking};
use fate_win::{LogicalSize, Rect};
use slint::{ComponentHandle, PlatformError, Timer};

use crate::paint::px;
use crate::ui::{Confirm, PanelWindow};
use crate::{MAKING_PANEL, hwnd};

/// The transparent frame the shadow is drawn in. The panel's own `frame` has to agree.
const SHADOW: f64 = 28.0;

/// How long after the panel closed a tray click is still the one that closed it, when nobody knows
/// when it was pressed.
const SAME_CLICK: Duration = Duration::from_millis(250);

/// How far apart the press and the closing it causes can be noticed.
const SAME_PRESS: Duration = Duration::from_millis(100);

/// The panel window and where it belongs.
pub(crate) struct Panel {
    /// The window. Hidden while closed, never destroyed, so opening it is immediate.
    pub(crate) window: PanelWindow,
    shell: RefCell<Option<ShellHandle>>,
    anchor: Cell<Option<Rect>>,
    measures: Cell<Measures>,
    /// The transparent frame as last placed, in physical pixels.
    shadow: Cell<i32>,
    closed_at: Cell<Option<Instant>>,
    closing: Timer,
    #[cfg(feature = "shots")]
    parked: Cell<bool>,
}

/// Whether a tray click is the one that has just closed the panel. Pressing the icon takes the focus
/// from the panel, which closes it, and the click is reported only when the button comes up. Without
/// this the panel would come straight back.
fn is_closing_click(closed: Option<Instant>, pressed: Option<Instant>, now: Instant) -> bool {
    closed.is_some_and(|closed| match pressed {
        Some(pressed) => pressed <= closed + SAME_PRESS,
        None => now.duration_since(closed) <= SAME_CLICK,
    })
}

/// What the theme says about the panel's size and motion.
#[derive(Debug, Clone, Copy, Default)]
struct Measures {
    margin: f64,
    max_height: f64,
    leave: Duration,
}

impl Panel {
    pub(crate) fn new() -> Result<Rc<Self>, PlatformError> {
        MAKING_PANEL.store(true, Ordering::Relaxed);
        let window = PanelWindow::new().inspect(|window| {
            // Asking for the window is what makes it.
            let _ = window.window();
        });
        MAKING_PANEL.store(false, Ordering::Relaxed);
        let panel = Rc::new(Self {
            window: window?,
            shell: RefCell::default(),
            anchor: Cell::default(),
            measures: Cell::default(),
            shadow: Cell::default(),
            closed_at: Cell::default(),
            closing: Timer::default(),
            #[cfg(feature = "shots")]
            parked: Cell::default(),
        });
        panel.window.set_frame(px(SHADOW));

        let on = |act: fn(&Rc<Self>)| {
            let panel = Rc::downgrade(&panel);
            move || {
                if let Some(panel) = panel.upgrade() {
                    act(&panel);
                }
            }
        };
        panel.window.on_dismissed(on(Self::close));
        // Alt and F4. Slint's own answer would hide the window and leave it thinking it was open.
        panel.window.window().on_close_requested({
            let close = on(Self::close);
            move || {
                close();
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
        // Not at once: this arrives while the window is still being laid out.
        let resized = Rc::downgrade(&panel);
        panel.window.on_resized(move || {
            let resized = Weak::clone(&resized);
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(panel) = resized.upgrade()
                    && panel.is_open()
                {
                    panel.place(Activation::Keep);
                }
            });
        });
        Ok(panel)
    }

    /// Who to ask where the tray icon is.
    pub(crate) fn set_shell(&self, shell: ShellHandle) {
        self.shell.replace(Some(shell));
    }

    /// Takes the sizes and timings from a theme.
    pub(crate) fn set_theme(&self, theme: &Theme) {
        self.measures.set(Measures {
            margin: theme.shape.flyout_margin,
            max_height: theme.shape.flyout_max_height,
            leave: theme.motion.flyout_close,
        });
        if self.is_open() {
            self.place(Activation::Keep);
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.window.get_open()
    }

    /// Answers a click on the tray icon, which went down at `pressed` when that is known.
    pub(crate) fn toggle(self: &Rc<Self>, anchor: Option<Rect>, pressed: Option<Instant>) {
        if self.is_open() {
            self.close();
        } else if !is_closing_click(self.closed_at.get(), pressed, Instant::now()) {
            self.open(anchor);
        }
    }

    /// Follows the tray icon to wherever a change of display has put it.
    pub(crate) fn follow_icon(&self) {
        if self.is_open() {
            self.anchor.set(
                self.shell
                    .borrow()
                    .as_ref()
                    .and_then(ShellHandle::icon_rect),
            );
            self.place(Activation::Keep);
            self.watch();
        }
    }

    /// Opens the panel beside `anchor`, or beside the tray icon.
    pub(crate) fn open(self: &Rc<Self>, anchor: Option<Rect>) {
        // Parked, it is open already, and must not take the keyboard from whoever is at the desk.
        #[cfg(feature = "shots")]
        if self.parked.get() {
            return;
        }
        self.closing.stop();
        self.anchor
            .set(anchor.or_else(|| self.shell.borrow().as_ref()?.icon_rect()));
        self.window.invoke_rewind();
        self.place(Activation::Keep);
        if let Err(error) = self.window.show() {
            log::error!("The panel could not be shown: {error}");
            return;
        }
        // Again now that it certainly exists: the first time ever there was no window to place.
        self.place(Activation::Take);

        // The panel is still transparent at this point, so whatever Windows puts on screen before
        // the first frame is drawn is nothing at all. It starts to move one frame later.
        let panel = Rc::downgrade(self);
        Timer::single_shot(Duration::from_millis(16), move || {
            if let Some(panel) = panel.upgrade() {
                panel.arrive();
            }
        });
    }

    fn arrive(&self) {
        self.window.set_open(true);
        let hwnd = hwnd::of(self.window.window());
        window::force_foreground(hwnd);
        self.window.invoke_take_focus();
        self.watch();
    }

    fn watch(&self) {
        if let Some(shell) = &*self.shell.borrow() {
            let hwnd = hwnd::of(self.window.window());
            // The shadow is part of the window but not of the panel, and a press on it is outside.
            shell.watch_click_away_from(vec![WatchedWindow {
                hwnd,
                shadow: self.shadow.get(),
            }]);
        }
    }

    /// Closes the panel, hiding the window once it has faded.
    pub(crate) fn close(self: &Rc<Self>) {
        if !self.is_open() {
            return;
        }
        // Closing it is an answer too. Left open, the question would be waiting hours later.
        self.window.global::<Confirm>().invoke_answer(false);
        self.window.set_open(false);
        self.closed_at.set(Some(Instant::now()));
        if let Some(shell) = &*self.shell.borrow() {
            shell.stop_watching();
        }
        let panel = Rc::downgrade(self);
        // One frame more than the fade, so the last thing drawn is an empty window. That is what
        // Windows shows for a moment the next time it opens.
        let after = self.measures.get().leave + Duration::from_millis(34);
        self.closing
            .start(slint::TimerMode::SingleShot, after, move || {
                if let Some(panel) = panel.upgrade()
                    && let Err(error) = panel.window.hide()
                {
                    log::warn!("The panel could not be hidden: {error}");
                }
            });
    }

    /// Shows the panel somewhere of no interest to the taskbar, to be drawn rather than used.
    #[cfg(feature = "shots")]
    pub(crate) fn park(&self, at: slint::PhysicalPosition) -> Result<(), PlatformError> {
        self.parked.set(true);
        self.window
            .set_max_panel_height(px(self.measures.get().max_height));
        self.window.window().set_position(at);
        self.window.show()?;
        self.window.set_open(true);
        Ok(())
    }

    #[cfg(feature = "shots")]
    pub(crate) fn is_parked(&self) -> bool {
        self.parked.get()
    }

    /// Puts the window where its content now belongs, in physical pixels.
    pub(crate) fn place(&self, activation: Activation) {
        #[cfg(feature = "shots")]
        if self.parked.get() {
            return;
        }
        let measures = self.measures.get();
        let taskbar = placement::taskbar();
        let anchor = self
            .anchor
            .get()
            .unwrap_or_else(|| taskbar.fallback_anchor());
        let monitor = placement::monitor_for(anchor);
        let room = f64::from(monitor.work_area.height) / monitor.scale() - 2.0 * measures.margin;
        self.window
            .set_max_panel_height(px(measures.max_height.min(room)));

        let placed = placement::place(&PlacementRequest {
            anchor,
            taskbar,
            monitor,
            panel: LogicalSize::new(
                self.window.get_panel_width().into(),
                self.window.get_panel_height().into(),
            ),
            margin: measures.margin,
            shadow: SHADOW,
        });
        self.shadow.set(placed.panel.x - placed.window.x);
        let (from_x, from_y) = placed.edge.slide();
        self.window.set_from_x(px(from_x));
        self.window.set_from_y(px(from_y));

        let hwnd = hwnd::of(self.window.window());
        if hwnd != 0 {
            window::make_tool_window(hwnd);
            window::set_bounds(hwnd, placed.window, Stacking::Topmost, activation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_click_on_the_icon_still_closes_the_panel_for_good() {
        let start = Instant::now();
        let at = |ms| Some(start + Duration::from_millis(ms));
        // Pressed at 0, closed by it at 5, let go after nearly a second.
        assert!(is_closing_click(
            at(5),
            at(0),
            start + Duration::from_millis(900)
        ));
        // A press of its own, soon after.
        assert!(!is_closing_click(
            at(5),
            at(300),
            start + Duration::from_millis(350)
        ));
        // Chosen with Enter, so there was no press.
        assert!(is_closing_click(
            at(5),
            None,
            start + Duration::from_millis(100)
        ));
        assert!(!is_closing_click(
            at(5),
            None,
            start + Duration::from_millis(600)
        ));
        assert!(!is_closing_click(None, at(0), start));
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pressing things.

use std::rc::Rc;
use std::time::{Duration, Instant};

use fate_core::settings::TrayAction;
use fate_core::tile::{Tile, TileKind};
use fate_ha::ServiceCall;
use slint::SharedString;

use super::asking::{Allowed, Order};
use super::{App, Message, Sent};
use crate::controls;

/// Which window something was pressed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Surface {
    #[default]
    Main,
    Panel,
}

/// Something asked of a device from its sheet.
#[derive(Debug, Clone)]
pub(super) enum Wish {
    Number { control: SharedString, value: f32 },
    Choice { control: String, index: usize },
    Action(String),
}

impl Wish {
    /// Whether it sets something to a value, as opposed to pressing a button once more.
    pub(super) fn is_value(&self) -> bool {
        !matches!(self, Self::Action(action) if !action.contains(':'))
    }

    /// The control it came from. Every colour is one control.
    pub(super) fn control(&self) -> &str {
        match self {
            Self::Number { control, .. } => control,
            Self::Choice { control, .. } => control,
            Self::Action(action) => action.split(':').next().unwrap_or(action),
        }
    }
}

/// What a wish comes to, if the device can do it now.
pub(super) fn wish_call(tile: &Tile, wish: &Wish) -> Option<ServiceCall> {
    match wish {
        Wish::Number { control, value } => controls::answered(tile, control, (*value).into()),
        Wish::Choice { control, index } => controls::chosen(tile, control, *index)?.call(),
        Wish::Action(action) => match controls::pressed(tile, action) {
            Some(action) => action.call(),
            None => controls::swatch(tile, action),
        },
    }
}

impl App {
    /// Sends a call and reports back with a message.
    pub(super) fn send(&self, entity_id: &str, sent: Sent, call: ServiceCall, _: Allowed) {
        let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
        let entity_id = entity_id.to_owned();
        self.setup.runtime.spawn(async move {
            let result = hub
                .execute(call)
                .await
                .map_err(|error| error.user_message());
            let _ = outbox.send(Message::Answered {
                entity_id,
                sent,
                result,
            });
        });
    }

    pub(super) fn answered(self: &Rc<Self>, id: &str, sent: Sent, result: Result<(), String>) {
        let view = self.board.borrow().view(id);
        if let Some(view) = view {
            match &result {
                Err(reason) => {
                    let what = format!("{}: {reason}", view.name);
                    self.note_failure(&what);
                    if sent == Sent::Gesture {
                        self.notify(&what);
                    }
                }
                Ok(()) if view.kind == TileKind::Momentary => {
                    self.note(&format!("{} has run", view.name));
                }
                Ok(()) => {}
            }
        }
        self.board.borrow_mut().change(id, |tile| match sent {
            Sent::Command | Sent::Gesture => tile.command_finished(result),
            Sent::Slider => tile.slider_finished(result),
        });
        self.schedule_board();
        self.refresh_details_of(id);
        self.grant_waiting(id);
    }

    /// A tile was pressed.
    pub(super) fn tap(self: &Rc<Self>, id: &str, surface: Surface) {
        if let Some(allowed) = self.may_send(surface, Order::Tap(id.to_owned())) {
            self.tap_now(id, Sent::Command, None, allowed);
        }
    }

    /// Presses a tile, sending what was `agreed` to if it had to be asked about. Returns whether
    /// there was anything to send.
    pub(super) fn tap_now(
        self: &Rc<Self>,
        id: &str,
        sent: Sent,
        agreed: Option<ServiceCall>,
        allowed: Allowed,
    ) -> bool {
        let call = self
            .board
            .borrow_mut()
            .change(id, |tile| tile.tap(Instant::now()))
            .flatten();
        let was_sent = call.is_some();
        if let Some(call) = call {
            self.send(id, sent, agreed.unwrap_or(call), allowed);
        }
        self.schedule_board();
        self.refresh_details_of(id);
        was_sent
    }

    pub(super) fn drag(self: &Rc<Self>, id: &str, value: f32, surface: Surface) {
        let value = f64::from(value);
        let dragged = self.board.borrow_mut().change(id, |tile| {
            let overdue = tile.drag_slider(value, Instant::now());
            (overdue, tile.has_settled_at(value))
        });
        let Some((overdue, has_settled)) = dragged else {
            return;
        };
        // A hand that trembles as it lets go says the same value again. Nothing settles a second
        // time after that, so what is held for the question has to stay.
        self.slid_in(surface);
        if !has_settled {
            self.moved_on();
        }
        if let Some(call) = overdue {
            self.slid(id, call);
        }
        self.schedule_board();
        self.refresh_details_of(id);
    }

    /// Sleeps until the board next has something to do.
    pub(super) fn schedule_board(self: &Rc<Self>) {
        let Some(at) = self.board.borrow().next_wake() else {
            self.board_timer.stop();
            return;
        };
        let app = Rc::downgrade(self);
        // A millisecond late rather than early: early would find nothing due and wake again.
        let wait = at.saturating_duration_since(Instant::now()) + Duration::from_millis(1);
        self.board_timer
            .start(slint::TimerMode::SingleShot, wait, move || {
                let Some(app) = app.upgrade() else {
                    return;
                };
                let calls = app.board.borrow_mut().wake();
                for (id, call) in calls {
                    app.slid(&id, call);
                }
                app.refresh_details();
                app.schedule_board();
            });
    }

    /// Presses one of a device's extra controls.
    pub(super) fn act(self: &Rc<Self>, id: &str, action_id: &str) {
        self.grant(id, Wish::Action(action_id.to_owned()));
    }

    /// Does something from the sheet, or keeps it until its turn has come.
    pub(super) fn grant(self: &Rc<Self>, id: &str, wish: Wish) {
        if self.board.borrow().tile(id).is_none() {
            return;
        }
        if self.has_to_wait(id, &wish) {
            self.details.wait(id, wish);
            return;
        }
        let call = {
            let board = self.board.borrow();
            board.tile(id).and_then(|tile| wish_call(tile, &wish))
        };
        if matches!(wish, Wish::Number { .. }) {
            self.release_held(id);
        }
        let Some(call) = call else {
            return;
        };
        let order = Order::Wish {
            id: id.to_owned(),
            wish,
        };
        if let Some(allowed) = self.may_send(Surface::Main, order) {
            self.send_command(id, call, allowed);
        }
    }

    /// Whether something else comes first: what the device was last asked to do, or the question
    /// in the window, for something that would have one of its own. A question put over another
    /// would be the end of the first without anybody having answered it.
    pub(super) fn has_to_wait(&self, id: &str, wish: &Wish) -> bool {
        let is_busy = self
            .board
            .borrow()
            .view(id)
            .is_some_and(|view| view.is_busy);
        is_busy || self.is_asking() && self.would_ask(id, wish)
    }

    pub(super) fn send_command(&self, id: &str, call: ServiceCall, allowed: Allowed) {
        self.board
            .borrow_mut()
            .change(id, |tile| tile.command_started());
        self.send(id, Sent::Command, call, allowed);
        self.refresh_details_of(id);
    }

    pub(super) fn all_off(&self) {
        let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
        self.setup.runtime.spawn(async move {
            let result = hub
                .all_lights_off()
                .await
                .map_err(|error| error.user_message());
            let _ = outbox.send(Message::AllOff(result));
        });
    }

    // ---------------------------------------------------------------- the tray

    /// Does what the user chose for a gesture on the tray icon.
    pub(super) fn tray_action(self: &Rc<Self>, action: TrayAction) {
        match action {
            TrayAction::None => {}
            TrayAction::ToggleFlyout => self.panel.toggle(None, None),
            TrayAction::OpenMainWindow => {
                self.panel.close();
                self.open(None);
            }
            TrayAction::RunDefaultAction => self.run_default(),
        }
    }

    /// Runs the default pin. There may be no window open to say how it went, so a failure is
    /// announced from the icon.
    pub(super) fn run_default(self: &Rc<Self>) {
        let pin = self
            .settings()
            .default_pin()
            .map(|pin| (pin.entity_id.clone(), pin.label.clone()));
        let Some((id, label)) = pin else {
            self.notify("No pin is marked as the default one.");
            return;
        };
        // Before the first answer from the server every pin looks as though it had been removed.
        if !self.is_ready() {
            self.notify("Not connected to Home Assistant.");
            return;
        }
        let Some(view) = self.board.borrow().view(&id) else {
            let name = label.unwrap_or(id);
            self.notify(&format!("{name} is no longer in Home Assistant."));
            return;
        };
        let Some(allowed) = self.may_send(Surface::Panel, Order::Tap(id.clone())) else {
            return;
        };
        if !self.tap_now(&id, Sent::Gesture, None, allowed) && !view.is_busy {
            self.notify(&format!("{} has nothing to run.", view.name));
        }
    }
}

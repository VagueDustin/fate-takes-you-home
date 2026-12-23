// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Asking before something that should not happen by accident.
//!
//! There is one gate, [`App::may_send`], and every road to a device goes through it: a tile, a
//! widget, a button or a slider in the sheet, the default pin and a shortcut. Sending needs an
//! [`Allowed`], which only this file can make, so a new road cannot forget to ask.
//!
//! A question holds the very calls it was about. The house does not stand still while a dialog is
//! open, and a yes to opening a gate must not close one that has been opened since.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use fate_core::caution::{Caution, caution, in_words};
use fate_core::shortcuts::DeviceShortcut;
use fate_core::tile::TileKind;
use fate_ha::ServiceCall;
use slint::ComponentHandle;

use super::actions::{Surface, Wish, wish_call};
use super::shortcuts::From;
use super::{App, Sent};
use crate::ui;

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Asking {
    /// What each window is asking, by [`Surface`].
    ///
    /// Each has a question of its own. With one between them, a dialog left open in one window
    /// would answer for whatever the other had asked since.
    questions: [RefCell<Option<Question>>; 2],
    /// Which window a slider was last moved in.
    slid_in: Cell<Surface>,
    /// What a slider has settled on under a finger that is still on it. It is asked about once it
    /// is let go of, or the dialog would open under the pointer.
    under_finger: RefCell<Option<Order>>,
}

/// Something wanted from a device, by whichever road.
pub(super) enum Order {
    /// A tile or a widget pressed.
    Tap(String),
    /// A tile's own slider, and what it came to rest at.
    Slide { id: String, call: ServiceCall },
    /// Something in the sheet.
    Wish { id: String, wish: Wish },
    /// A shortcut, by its keys or from its page, and what to call it.
    Shortcut {
        shortcut: DeviceShortcut,
        name: String,
        from: From,
    },
}

/// Leave to send something: either nobody has to be asked about it, or somebody has said yes.
pub(super) struct Allowed(());

/// Something waiting for a yes.
struct Question {
    order: Order,
    /// Exactly what a yes sends.
    calls: Vec<ServiceCall>,
    /// How the devices stood when it was asked.
    standing: Vec<Standing>,
    why: Caution,
}

/// As much of a device's state as an answer depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Standing {
    /// `None` for something that is only ever fired, and for a device that has gone.
    is_on: Option<bool>,
    is_away: bool,
}

impl App {
    pub(super) fn wire_asking(self: &Rc<Self>) {
        for hands in self.both::<ui::Hands>() {
            hands.on_let_go(self.weakly(|app| app.let_go()));
        }
    }

    /// Whether an order may be carried out now. When it has to be asked about it may not, and the
    /// question has just been opened in that window.
    pub(super) fn may_send(self: &Rc<Self>, surface: Surface, order: Order) -> Option<Allowed> {
        let Some((calls, why)) = self.why_to_ask(&order) else {
            return Some(Allowed(()));
        };
        let is_slid = matches!(
            order,
            Order::Slide { .. }
                | Order::Wish {
                    wish: Wish::Number { .. },
                    ..
                }
        );
        if is_slid
            && self
                .both::<ui::Hands>()
                .iter()
                .any(ui::Hands::get_on_slider)
        {
            self.asking.under_finger.replace(Some(order));
            return None;
        }
        self.ask(surface, order, calls, why);
        None
    }

    /// What an order would send and why it has to be asked about, if it has to be. One that comes
    /// to nothing is left to whoever carries it out to explain.
    fn why_to_ask(&self, order: &Order) -> Option<(Vec<ServiceCall>, Caution)> {
        let calls = self.plan(order)?;
        let settings = self.settings();
        let why = caution(&calls, |id| settings.asks_first(id))?;
        Some((calls, why))
    }

    /// Whether something in the sheet would be asked about.
    pub(super) fn would_ask(&self, id: &str, wish: &Wish) -> bool {
        let order = Order::Wish {
            id: id.to_owned(),
            wish: wish.clone(),
        };
        self.why_to_ask(&order).is_some()
    }

    /// Whether the main window is asking about a device.
    pub(super) fn is_asking(&self) -> bool {
        self.asking.questions[Surface::Main as usize]
            .borrow()
            .is_some()
    }

    /// What an order comes to, with the house as it is now.
    fn plan(&self, order: &Order) -> Option<Vec<ServiceCall>> {
        let board = self.board.borrow();
        let one = |call: Option<ServiceCall>| call.map(|call| vec![call]);
        match order {
            Order::Tap(id) => one(board.tile(id)?.tap_outright(Instant::now())),
            Order::Slide { id, call } => {
                let is_here = !board.tile(id)?.entity().is_unavailable();
                is_here.then(|| vec![call.clone()])
            }
            Order::Wish { id, wish } => one(wish_call(board.tile(id)?, wish)),
            Order::Shortcut { shortcut, .. } => self.plan_shortcut(shortcut).ok(),
        }
    }

    fn standing(&self, calls: &[ServiceCall]) -> Vec<Standing> {
        let board = self.board.borrow();
        calls
            .iter()
            .flat_map(|call| &call.entity_ids)
            .map(|id| {
                let view = board.view(id);
                Standing {
                    is_on: view
                        .as_ref()
                        .filter(|view| view.kind != TileKind::Momentary)
                        .map(|view| view.is_on),
                    is_away: view.is_none_or(|view| view.is_unavailable),
                }
            })
            .collect()
    }

    /// What to call a device here, which is what its tile says.
    fn name_of(&self, id: &str) -> String {
        let view = self.board.borrow().view(id);
        view.map_or_else(|| self.device_name(id), |view| view.name)
    }

    fn names_of(&self, ids: &[String]) -> String {
        match ids {
            [one] => self.name_of(one),
            [one, two] => format!("{} and {}", self.name_of(one), self.name_of(two)),
            many => format!("{} devices", many.len()),
        }
    }

    fn confirm_in(&self, surface: Surface) -> ui::Confirm<'_> {
        let [main, panel] = self.both::<ui::Confirm>();
        match surface {
            Surface::Main => main,
            Surface::Panel => panel,
        }
    }

    fn ask(self: &Rc<Self>, surface: Surface, order: Order, calls: Vec<ServiceCall>, why: Caution) {
        // That dialog is busy with a question of its own, and a yes to it must stay a yes to that.
        if surface == Surface::Main && self.is_asking_about_theme() {
            log::info!("Something else is being asked, so nothing was sent.");
            return;
        }
        // Asking needs somewhere to ask.
        match surface {
            Surface::Main if !self.main.window().is_visible() => self.open(None),
            Surface::Panel if !self.panel.is_open() => self.panel.open(None),
            Surface::Main | Surface::Panel => {}
        }

        let words: Vec<String> = calls
            .iter()
            .map(|call| in_words(call, &self.names_of(&call.entity_ids)))
            .collect();
        let title = match (&order, words.as_slice()) {
            (_, [only]) => format!("{only}?"),
            (Order::Shortcut { name, .. }, _) => format!("Run {name}?"),
            (_, words) => format!("{}?", words.join(", ")),
        };
        let confirm = self.confirm_in(surface);
        confirm.set_title(title.into());
        confirm.set_detail(match why {
            Caution::Unlocks => "Anybody outside will be able to open it.".into(),
            Caution::AskedFor => self.why_it_asks(&calls, &words).into(),
        });
        confirm.set_action(
            match why {
                Caution::Unlocks => "Unlock",
                Caution::AskedFor => "Go ahead",
            }
            .into(),
        );
        confirm.set_open(true);

        let standing = self.standing(&calls);
        self.asking.questions[surface as usize].replace(Some(Question {
            order,
            calls,
            standing,
            why,
        }));
        self.settle_focus(surface);
    }

    /// What it would do, when the title has no room to say, and which device it asks because of.
    fn why_it_asks(&self, calls: &[ServiceCall], words: &[String]) -> String {
        let settings = self.settings();
        let asking: Vec<String> = calls
            .iter()
            .flat_map(|call| &call.entity_ids)
            .filter(|id| settings.asks_first(id))
            .cloned()
            .collect();
        drop(settings);
        let is_all_there_is = calls
            .iter()
            .map(|call| call.entity_ids.len())
            .sum::<usize>()
            == 1;
        let why = match asking.as_slice() {
            _ if is_all_there_is => "It is set to ask first.".to_owned(),
            [one] => format!("{} is set to ask first.", self.name_of(one)),
            more => format!("{} are set to ask first.", self.names_of(more)),
        };
        if words.len() < 2 {
            return why;
        }
        format!("{}. {why}", words.join(". "))
    }

    pub(super) fn confirm(self: &Rc<Self>, surface: Surface, yes: bool) {
        if self.theme_question_answered(surface, yes) {
            return;
        }
        let confirm = self.confirm_in(surface);
        if confirm.get_open() {
            confirm.set_open(false);
            self.settle_focus(surface);
        }
        let question = self.asking.questions[surface as usize].take();
        if let Some(question) = question.filter(|_| yes) {
            let is_as_it_was = self.plan(&question.order).as_ref() == Some(&question.calls)
                && self.standing(&question.calls) == question.standing;
            if is_as_it_was {
                self.carry_out(question);
            } else {
                self.refuse(surface, &question);
            }
        }
        // Whatever the answer was, others may have been waiting for it.
        self.grant_all_waiting();
    }

    /// Gives up on whatever the main window's dialog was asking, because something else needs it or
    /// the window is closing. What was waiting behind it goes too, or it would be done at some
    /// later time when nobody is expecting it.
    pub(super) fn forget_question(&self) {
        let question = self.asking.questions[Surface::Main as usize].take();
        if question.is_some() {
            self.details.forget_waiting();
            self.refresh_details();
        }
    }

    /// Does exactly what was agreed to.
    fn carry_out(self: &Rc<Self>, question: Question) {
        let Question {
            order, mut calls, ..
        } = question;
        let allowed = Allowed(());
        match order {
            Order::Shortcut { name, from, .. } => {
                // The keys it began with have long been let go of.
                let from = match from {
                    From::Keys(_) => From::Keys(None),
                    From::Page => From::Page,
                };
                self.send_all(calls, name, from, allowed);
            }
            Order::Tap(id) => {
                self.tap_now(&id, Sent::Command, calls.pop(), allowed);
            }
            Order::Slide { id, .. } => {
                if let Some(call) = calls.pop() {
                    self.send(&id, Sent::Slider, call, allowed);
                }
            }
            Order::Wish { id, .. } => {
                if let Some(call) = calls.pop() {
                    self.send_command(&id, call, allowed);
                }
            }
        }
    }

    /// Says why a yes did nothing.
    fn refuse(self: &Rc<Self>, surface: Surface, question: &Question) {
        let reason = if question.why == Caution::Unlocks {
            "There is nothing to unlock any more.".to_owned()
        } else {
            let ids = question.calls.iter().flat_map(|call| &call.entity_ids);
            let ids: Vec<String> = ids.cloned().collect();
            match ids.as_slice() {
                [one] => format!("{} has changed since you were asked.", self.name_of(one)),
                _ => "One of its devices has changed since you were asked.".to_owned(),
            }
        };
        log::info!("A yes came too late, so nothing was sent.");
        self.note_failure(&reason);
        if surface == Surface::Main {
            self.toast("Nothing was done", &reason, true);
        }
    }

    // ---------------------------------------------------------------- sliders

    /// A slider is being moved in this window, which is where to ask about it.
    pub(super) fn slid_in(&self, surface: Surface) {
        self.asking.slid_in.set(surface);
    }

    /// A slider has gone on to another value. Whatever it was held at before is no longer wanted.
    pub(super) fn moved_on(&self) {
        self.asking.under_finger.take();
    }

    /// A slider has come to rest.
    pub(super) fn slid(self: &Rc<Self>, id: &str, call: ServiceCall) {
        let order = Order::Slide {
            id: id.to_owned(),
            call: call.clone(),
        };
        if let Some(allowed) = self.may_send(self.asking.slid_in.get(), order) {
            self.send(id, Sent::Slider, call, allowed);
        }
    }

    fn let_go(self: &Rc<Self>) {
        match self.asking.under_finger.take() {
            Some(Order::Slide { id, call }) => self.slid(&id, call),
            Some(Order::Wish { id, wish }) => self.grant(&id, wish),
            _ => {}
        }
    }
}

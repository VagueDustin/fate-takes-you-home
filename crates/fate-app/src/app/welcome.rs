// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The first run: the guided setup and the tour.

use std::cell::Cell;
use std::rc::Rc;

use fate_core::browser::BrowserQuery;
use fate_core::settings::EntityGrouping;
use fate_core::welcome::{self, Known, Step};
use fate_ha::{Found, find_servers, knock, looks_like_token};
use fate_win::system;
use slint::{ComponentHandle, Model, SharedString, VecModel};

use super::actions::Surface;
use super::{App, Message, Page};
use crate::board::replace;
use crate::glyphs;
use crate::ui::{self, FirstPinData, FoundData};

/// How many things are offered at once. More than this and it is quicker to type a name.
const OFFERED: usize = 12;
const MATCHES: usize = 24;

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Welcome {
    /// Counts the questions asked of the network. An answer to any but the last is to something
    /// that has been changed since.
    asked: Cell<u32>,
    /// The connection is being tested from here, and the setup goes on if it works.
    testing: Cell<bool>,
    found: Rc<VecModel<FoundData>>,
    picks: Rc<VecModel<FirstPinData>>,
}

/// Something the setup asked for came back.
#[derive(Debug)]
pub(crate) enum News {
    /// Whether there is a Home Assistant at the address, and its version.
    Knocked {
        asked: u32,
        result: Result<Option<String>, String>,
    },
    /// What answered on the network.
    Found { asked: u32, found: Vec<Found> },
}

impl App {
    pub(super) fn wire_welcome(self: &Rc<Self>) {
        let page = self.main.global::<ui::Welcome>();
        page.set_found(self.welcome.found.clone().into());
        page.set_picks(self.welcome.picks.clone().into());
        page.on_begin(self.weakly(|app| app.begin_setup()));
        page.on_next(self.weakly(|app| app.next_step()));
        page.on_skip(self.weakly(|app| app.go_to_step(app.step().next(app.known()))));
        page.on_back(self.weakly(|app| app.go_to_step(app.step().back(app.known()))));
        page.on_leave(self.weakly(|app| app.leave_setup()));
        page.on_edited(self.weakly(|app| {
            app.forget_answers();
            app.address_changed();
        }));
        page.on_look(self.weakly(|app| app.look_for_servers()));
        page.on_take(self.weakly_with(|app, url| {
            app.main.global::<ui::Settings>().set_server(url);
            app.check_address();
        }));
        page.on_open_token_page(self.weakly(|app| app.open_token_page()));
        page.on_find(self.weakly_with(|app, _: SharedString| app.offer_pins()));
        page.on_tour(self.weakly(|app| app.begin_tour()));
        let app = Rc::downgrade(self);
        page.on_go_to_stop(move |stop, page| {
            if let Some(app) = app.upgrade() {
                app.go_to_stop(stop, page);
            }
        });
        page.on_end_tour(self.weakly_with(|app, finished| app.end_tour(finished)));
    }

    /// Greets somebody new. Anybody who is connected already counts as greeted, however they came
    /// to be connected.
    pub(super) fn welcome(self: &Rc<Self>) {
        // Settings that could not be read may well be complete, and are not to be started over.
        if self.is_demo() || self.settings.borrow().problem().is_some() {
            return;
        }
        if welcome::is_needed(&self.settings()) {
            self.begin_setup();
        } else {
            self.greeted();
        }
    }

    fn greeted(&self) {
        if !self.is_demo() && !self.settings().has_completed_onboarding {
            self.update_settings(|settings| settings.has_completed_onboarding = true);
        }
    }

    // ---------------------------------------------------------------- the steps

    pub(super) fn begin_setup(self: &Rc<Self>) {
        self.close_details();
        let form = self.main.global::<ui::Settings>();
        let typed = form.get_server();
        self.show_settings();
        if let Some(demo) = &self.setup.demo {
            form.set_server(demo.base_url.as_str().into());
        } else if !typed.trim().is_empty() {
            // From the last time through, or from the settings page a moment ago.
            form.set_server(typed);
        }
        self.welcome.found.set_vec(Vec::new());
        let page = self.main.global::<ui::Welcome>();
        page.set_looked(false);
        page.set_touring(false);
        page.set_open(true);
        self.go_to_step(Step::Hello);
    }

    fn step(&self) -> Step {
        let step = self.main.global::<ui::Welcome>().get_step();
        usize::try_from(step)
            .ok()
            .and_then(|step| Step::ALL.get(step))
            .copied()
            .unwrap_or(Step::Hello)
    }

    fn known(&self) -> Known {
        let form = self.main.global::<ui::Settings>();
        Known {
            has_address: !form.get_server().trim().is_empty(),
            is_configured: self.is_demo() || self.settings().is_configured(),
        }
    }

    fn go_to_step(self: &Rc<Self>, step: Step) {
        self.forget_answers();
        let page = self.main.global::<ui::Welcome>();
        self.address_changed();
        page.set_step(super::connection::position(&Step::ALL, step));
        if step == Step::Pins {
            page.set_query(SharedString::default());
            self.offer_pins();
        }
        self.settle_focus(Surface::Main);
    }

    /// Does what the step's main button says.
    fn next_step(self: &Rc<Self>) {
        match self.step() {
            Step::Address => self.check_address(),
            Step::Token => {
                let form = self.main.global::<ui::Settings>();
                if !form.get_testing() {
                    self.welcome.testing.set(true);
                    self.test_connection();
                }
            }
            step @ (Step::Hello | Step::Pins) => self.go_to_step(step.next(self.known())),
            Step::Ready => self.close_setup(),
        }
    }

    fn close_setup(self: &Rc<Self>) {
        self.forget_answers();
        self.greeted();
        // A token that was pasted and never used is not left lying about in the form.
        self.main
            .global::<ui::Settings>()
            .set_token(SharedString::default());
        if self.is_demo() {
            // The address of the invented house is no setting of anybody's.
            self.show_settings();
        }
        self.main.global::<ui::Welcome>().set_open(false);
        self.visit(Page::Home);
    }

    fn leave_setup(self: &Rc<Self>) {
        let is_done = self.step() == Step::Ready;
        self.close_setup();
        if !is_done {
            self.toast(
                "You can carry on whenever you like",
                "The setup is on the About page.",
                false,
            );
        }
    }

    /// Whatever was said about the address and the token was about what they were before.
    fn forget_answers(&self) {
        self.welcome
            .asked
            .set(self.welcome.asked.get().wrapping_add(1));
        self.welcome.testing.set(false);
        let page = self.main.global::<ui::Welcome>();
        page.set_knocking(false);
        page.set_looking(false);
        page.set_problem(SharedString::default());
        self.main
            .global::<ui::Settings>()
            .set_result(SharedString::default());
    }

    /// Asks the network something, and has the answer sent back unless the question has changed.
    fn ask_network(&self, question: impl Future<Output = News> + Send + 'static) {
        let outbox = self.outbox();
        self.setup.runtime.spawn(async move {
            let _ = outbox.send(Message::Welcome(question.await));
        });
    }

    pub(super) fn welcome_news(self: &Rc<Self>, news: News) {
        let page = self.main.global::<ui::Welcome>();
        let asked = match &news {
            News::Knocked { asked, .. } | News::Found { asked, .. } => *asked,
        };
        if asked != self.welcome.asked.get() || !page.get_open() {
            return;
        }
        match news {
            News::Knocked {
                result: Ok(version),
                ..
            } => {
                let version = version.map_or_else(String::new, |version| format!(" {version}"));
                page.set_greeting(
                    format!("Home Assistant{version} answered at that address.").into(),
                );
                self.go_to_step(Step::Token);
            }
            News::Knocked {
                result: Err(reason),
                ..
            } => {
                page.set_knocking(false);
                page.set_problem(reason.into());
            }
            News::Found { found, .. } => {
                page.set_looking(false);
                page.set_looked(true);
                self.welcome.found.set_vec(
                    found
                        .into_iter()
                        .map(|found| FoundData {
                            name: match found.version {
                                Some(version) => format!("{} ({version})", found.name),
                                None => found.name,
                            }
                            .into(),
                            url: found.url.into(),
                        })
                        .collect::<Vec<_>>(),
                );
            }
        }
    }

    // ---------------------------------------------------------------- the address

    /// Makes sure that something answers at the address before asking for a token to give it.
    fn check_address(self: &Rc<Self>) {
        let form = self.main.global::<ui::Settings>();
        let page = self.main.global::<ui::Welcome>();
        self.forget_answers();
        let typed = form.get_server();
        if looks_like_token(&typed) {
            // Not left where it can be read, nor sent to a name server as the name of a computer.
            form.set_server(SharedString::default());
            form.set_token(typed);
            page.set_problem(
                "That was an access token. It is kept for the next step. This one needs the \
                 address you type in your browser to open Home Assistant."
                    .into(),
            );
            return;
        }
        page.set_knocking(true);
        let options = self.typed_options();
        let asked = self.welcome.asked.get();
        self.ask_network(async move {
            let result = knock(&options).await.map_err(|error| error.user_message());
            News::Knocked { asked, result }
        });
    }

    fn look_for_servers(self: &Rc<Self>) {
        self.forget_answers();
        let page = self.main.global::<ui::Welcome>();
        page.set_looking(true);
        page.set_looked(false);
        self.welcome.found.set_vec(Vec::new());
        let asked = self.welcome.asked.get();
        // The invented house is on nobody's network.
        let invented = self.setup.demo.as_ref().map(|demo| Found {
            name: "Fernhollow".to_owned(),
            url: demo.base_url.clone(),
            version: None,
        });
        self.ask_network(async move {
            let found = match invented {
                Some(invented) => vec![invented],
                None => find_servers().await,
            };
            News::Found { asked, found }
        });
    }

    // ---------------------------------------------------------------- the token

    fn open_token_page(self: &Rc<Self>) {
        if self.is_demo() {
            self.toast(
                "The invented house has no page to open",
                "It also needs no token. Press Test and connect.",
                false,
            );
            return;
        }
        let problem = match self.typed_options().security_page() {
            Ok(page) => system::open_url(&page).err().map(|error| error.to_string()),
            Err(error) => Some(error.to_string()),
        };
        if let Some(problem) = problem {
            self.toast("That could not be opened", &problem, true);
        }
    }

    /// The test asked for here has its answer. A connection that works is saved, and the setup goes
    /// on.
    pub(super) fn connection_tested(self: &Rc<Self>, works: bool) {
        let page = self.main.global::<ui::Welcome>();
        if !page.get_open() {
            return;
        }
        let form = self.main.global::<ui::Settings>();
        if !self.welcome.testing.replace(false) {
            // About an address or a token that has been changed since.
            form.set_result(SharedString::default());
            return;
        }
        if !works {
            return;
        }
        if !self.is_demo() {
            self.save_connection();
            // Windows would not encrypt the token, and the form says so.
            if !self.settings().is_configured() {
                return;
            }
            // It has worked, and going back from here to another address must not take it there.
            form.set_token(SharedString::default());
        }
        self.go_to_step(Step::Pins);
    }

    // ---------------------------------------------------------------- the first pins

    /// Lists what matches, or with nothing typed what is most worth having.
    fn offer_pins(&self) {
        let page = self.main.global::<ui::Welcome>();
        let typed = page.get_query();
        let ids: Vec<String> = if typed.trim().is_empty() {
            let mut ids: Vec<String> = self
                .settings()
                .pinned
                .iter()
                .map(|pin| pin.entity_id.clone())
                .collect();
            // What is hidden, and what is only a setting of some device, is no first pin.
            let states = self.hub.states();
            let first = welcome::first_pins(
                states.iter().map(AsRef::as_ref).filter(|state| {
                    self.hub
                        .registry_entry(&state.entity_id)
                        .is_none_or(|entry| !entry.is_hidden() && !entry.is_auxiliary())
                }),
                OFFERED,
            );
            for id in first {
                if ids.len() < OFFERED && !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids
        } else {
            let found = self.browser.borrow().query(&BrowserQuery {
                text: &typed,
                grouping: EntityGrouping::None,
                show_unavailable: true,
                show_auxiliary: false,
            });
            let ids = found.groups.iter().flat_map(|group| &group.entity_ids);
            ids.take(MATCHES).map(ToString::to_string).collect()
        };

        let picks: Vec<FirstPinData> = {
            let (board, settings) = (self.board.borrow(), self.settings());
            ids.iter()
                .filter_map(|id| {
                    let view = board.view(id)?;
                    Some(FirstPinData {
                        id: id.as_str().into(),
                        name: view.name.into(),
                        detail: view.area.into(),
                        glyph: glyphs::path(view.glyph).into(),
                        chosen: settings.pin(id).is_some(),
                    })
                })
                .collect()
        };
        page.set_nothing(if picks.is_empty() && self.is_ready() {
            fate_core::browser::empty_message(
                true,
                self.board.borrow().len(),
                &BrowserQuery {
                    text: &typed,
                    grouping: EntityGrouping::None,
                    show_unavailable: true,
                    show_auxiliary: false,
                },
            )
            .into()
        } else {
            SharedString::default()
        });
        replace(&self.welcome.picks, picks, |pick| &pick.id);
    }

    /// The house has been read, or something in it was pinned.
    pub(super) fn follow_picks(&self) {
        let page = self.main.global::<ui::Welcome>();
        if !page.get_open() || self.step() != Step::Pins {
            return;
        }
        if self.welcome.picks.row_count() == 0 {
            self.offer_pins();
            return;
        }
        for (index, mut pick) in self.welcome.picks.iter().enumerate() {
            let chosen = self.settings().pin(&pick.id).is_some();
            if chosen != pick.chosen {
                pick.chosen = chosen;
                self.welcome.picks.set_row_data(index, pick);
            }
        }
    }

    // ---------------------------------------------------------------- the tour

    fn begin_tour(self: &Rc<Self>) {
        self.close_setup();
        self.main.global::<ui::Welcome>().set_touring(true);
        self.go_to_stop(0, Page::Home as i32);
    }

    /// The tour's stops are listed where they are drawn, beside the controls they point at.
    fn go_to_stop(self: &Rc<Self>, stop: i32, page: i32) {
        self.main.global::<ui::Welcome>().set_stop(stop);
        self.main.global::<ui::App>().invoke_go(page);
        self.settle_focus(Surface::Main);
    }

    fn end_tour(self: &Rc<Self>, finished: bool) {
        self.main.global::<ui::Welcome>().set_touring(false);
        if finished {
            self.go(Page::Home);
        }
        self.settle_focus(Surface::Main);
    }
}

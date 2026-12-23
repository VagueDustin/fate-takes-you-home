// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The connection to Home Assistant, and the settings page that describes it.

use std::rc::Rc;
use std::time::Duration;

use fate_core::house::HouseSummary;
use fate_core::settings::TrayAction;
use fate_ha::{AccessToken, ClientOptions, ConnectionState, HubEvent, HubStatus, domains};
use fate_win::{secret, system};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::{App, Message};
use crate::board::replace;
use crate::ui::{self, CountData, Link, RoomData};

/// How long a burst of changes is gathered before the house is counted again.
const GATHER: Duration = Duration::from_millis(80);

/// Said when the address in the form is not the one that the stored token was saved with. The field
/// for the token says that much already.
const FOR_ANOTHER: &str = "Paste a token made at this address first.";

impl App {
    /// Connects to whichever house this run is about.
    pub(super) fn connect(&self) {
        let options = self.setup.demo.clone().or_else(|| self.saved_options());
        let configured = options.is_some();
        for app in self.both::<ui::App>() {
            app.set_configured(configured);
        }
        match options {
            Some(options) => self.hub.configure(options),
            None => self.hub.disconnect(),
        }
        self.show_status(&self.hub.status());
    }

    fn saved_options(&self) -> Option<ClientOptions> {
        let settings = self.settings();
        if !settings.is_configured() {
            return None;
        }
        // A token Windows cannot decrypt came from another account or computer. An empty one makes
        // the hub say that a token is needed, which is the truth and what to do about it.
        let token = settings
            .protected_token
            .as_deref()
            .and_then(secret::unprotect)
            .unwrap_or_default();
        let mut options = ClientOptions::new(
            settings.server_url.clone()?,
            AccessToken::from(token.as_str()),
        );
        options.allow_invalid_certificate = settings.allow_invalid_certificate;
        Some(options)
    }

    pub(super) fn hub_event(self: &Rc<Self>, event: HubEvent) {
        match event {
            HubEvent::Status(status) => {
                if status.state == ConnectionState::Connected {
                    self.forget_used_token();
                }
                self.show_status(&status);
            }
            HubEvent::SnapshotReloaded => {
                self.board.borrow_mut().reload(&self.hub, &self.settings());
                self.has_house
                    .set(self.hub.status().state == ConnectionState::Connected);
                self.show_status(&self.hub.status());
                self.count_house();
                self.forget_graphs();
                self.lay_out();
                self.relist();
                self.refresh_details();
                self.follow_pins();
                self.follow_picks();
                // Until now there were only ids to call the devices by.
                self.apply_shortcuts();
            }
            HubEvent::Entity {
                entity_id,
                state: Some(state),
            } => {
                let mut board = self.board.borrow_mut();
                let was_away = board
                    .tile(&entity_id)
                    .map(|tile| tile.entity().is_unavailable());
                let is_new = board.take_in(&state, &self.hub, &self.settings());
                if is_new {
                    board.arrange_pins(&self.settings());
                }
                board.refresh(&entity_id);
                drop(board);
                if is_new {
                    self.lay_out();
                }
                if is_new || was_away.is_some_and(|was| was != state.is_unavailable()) {
                    self.relist_soon();
                }
                self.after_change(&entity_id);
            }
            HubEvent::Entity {
                entity_id,
                state: None,
            } => {
                let mut board = self.board.borrow_mut();
                board.remove(&entity_id);
                board.arrange_pins(&self.settings());
                drop(board);
                self.lay_out();
                self.relist_soon();
                self.after_change(&entity_id);
            }
        }
    }

    fn after_change(self: &Rc<Self>, entity_id: &str) {
        self.schedule_board();
        self.refresh_details_of(entity_id);
        if !self.recount_timer.running() {
            let app = Rc::downgrade(self);
            self.recount_timer
                .start(slint::TimerMode::SingleShot, GATHER, move || {
                    if let Some(app) = app.upgrade() {
                        app.count_house();
                    }
                });
        }
    }

    /// Whether what is on screen is the house as it is now.
    pub(super) fn is_ready(&self) -> bool {
        self.has_house.get()
    }

    fn show_status(&self, status: &HubStatus) {
        if status.state != ConnectionState::Connected {
            self.has_house.set(false);
        }
        let link = match status.state {
            ConnectionState::Connected if status.loading => Link::Busy,
            ConnectionState::Connected if self.is_ready() => Link::Ready,
            ConnectionState::Connecting | ConnectionState::Authenticating => Link::Busy,
            // Connected, and the list of devices could not be read.
            ConnectionState::Connected | ConnectionState::Reconnecting => Link::Trouble,
            ConnectionState::Failed => Link::Failed,
            ConnectionState::Disconnected => Link::Idle,
        };
        let home = status.location_name.as_deref().unwrap_or("Home Assistant");
        self.follow_outage(status, link);
        for app in self.both::<ui::App>() {
            app.set_link(link);
            app.set_status(status.message.as_str().into());
            app.set_home_name(home.into());
        }
        if let Some(shell) = &*self.shell.borrow() {
            let state = if link == Link::Ready {
                home
            } else {
                &status.message
            };
            shell.set_tooltip(format!("{}\n{state}", self.setup.identity.product_name));
        }
    }

    /// Counts the lights and rooms again.
    pub(super) fn count_house(&self) {
        let states = self.hub.states();
        let rooms: std::collections::HashMap<&str, String> = states
            .iter()
            .filter(|state| state.domain() == domains::LIGHT)
            .filter_map(|state| {
                let id = state.entity_id.as_str();
                Some((id, self.hub.area_for(id)?.name))
            })
            .collect();
        let summary = HouseSummary::new(states.iter().map(AsRef::as_ref), |state| {
            rooms.get(state.entity_id.as_str()).map(String::as_str)
        });

        let lights = summary.count(fate_core::house::ActivityKind::Lights);
        for house in self.both::<ui::House>() {
            house.set_lights_on(i32::try_from(lights).unwrap_or(i32::MAX));
        }
        self.main
            .global::<ui::House>()
            .set_headline(summary.headline(self.is_ready()).into());
        let rooms = summary.rooms.iter().map(|room| RoomData {
            id: room.name.as_str().into(),
            name: room.name.as_str().into(),
            detail: room.detail().into(),
            lit: room.is_lit(),
            lights: i32::try_from(room.lights_on).unwrap_or(i32::MAX),
        });
        replace(&self.rooms, rooms.collect(), |room| &room.id);
        let counts = summary.activity.iter().map(|activity| CountData {
            label: activity.kind.label().into(),
            value: activity.count.to_string().into(),
            lit: true,
        });
        replace(&self.counts, counts.collect(), |count| &count.label);
    }

    // ---------------------------------------------------------------- the settings page

    /// Fills the settings page in from what is saved.
    pub(super) fn show_settings(&self) {
        let page = self.main.global::<ui::Settings>();
        let settings = self.settings();
        page.set_server(settings.server_url.as_deref().unwrap_or_default().into());
        page.set_token(SharedString::default());
        self.address_changed();
        page.set_token_hint(self.token_hint().into());
        page.set_self_signed(settings.allow_invalid_certificate);
        page.set_close_to_tray(settings.close_to_tray);
        page.set_keep_panel_open(settings.pin_flyout_open);
        page.set_double_click(position(TrayAction::ALL, settings.tray_double_click_action));
        page.set_middle_click(position(TrayAction::ALL, settings.tray_middle_click_action));
        page.set_autostart(
            self.autostart
                .as_ref()
                .is_some_and(|start| start.is_enabled()),
        );
        page.set_verbose(settings.verbose_logging);
        page.set_folder(self.setup.folders.data.display().to_string().into());
        self.main
            .global::<ui::Updates>()
            .set_automatic(settings.check_for_updates);
    }

    /// Works out again whether the stored token is for the address in the form.
    pub(super) fn address_changed(&self) {
        let form = self.main.global::<ui::Settings>();
        let address = form.get_server();
        let is_invented = self
            .setup
            .demo
            .as_ref()
            .is_some_and(|demo| demo.base_url == address.trim());
        self.main
            .global::<ui::Welcome>()
            .set_has_token(is_invented || self.settings().token_for(&address).is_some());
        form.set_other_address(self.is_for_another());
    }

    /// Whether there is a stored token, and it is not for the address in the form.
    fn is_for_another(&self) -> bool {
        let address = self.main.global::<ui::Settings>().get_server();
        let settings = self.settings();
        !address.trim().is_empty()
            && settings.protected_token.is_some()
            && settings.token_for(&address).is_none()
    }

    fn token_hint(&self) -> String {
        if self.is_demo() {
            return "The invented house needs no token of yours.".to_owned();
        }
        let token = self
            .settings()
            .protected_token
            .as_deref()
            .and_then(secret::unprotect);
        format!(
            "{} Create one in Home Assistant under your profile, Security, Long-Lived Access \
             Tokens. It is encrypted for this Windows account.",
            secret::describe(token.as_ref().map(|token| token.as_str()))
        )
    }

    /// The options as typed, with the stored token when no new one was and it is for this address.
    pub(super) fn typed_options(&self) -> ClientOptions {
        let page = self.main.global::<ui::Settings>();
        let typed = page.get_token();
        // The invented house has a token of its own, which nobody is asked for.
        if let Some(demo) = &self.setup.demo
            && typed.trim().is_empty()
            && page.get_server().trim() == demo.base_url
        {
            return demo.clone();
        }
        let token = if typed.trim().is_empty() {
            let stored = self
                .settings()
                .token_for(&page.get_server())
                .and_then(secret::unprotect);
            AccessToken::from(stored.unwrap_or_default().as_str())
        } else {
            AccessToken::from(typed.as_str())
        };
        let mut options = ClientOptions::new(page.get_server().trim(), token);
        options.allow_invalid_certificate = page.get_self_signed();
        options
    }

    pub(super) fn test_connection(self: &Rc<Self>) {
        let page = self.main.global::<ui::Settings>();
        if page.get_token().trim().is_empty() && self.is_for_another() {
            self.tested(Err(FOR_ANOTHER.to_owned()));
            return;
        }
        page.set_testing(true);
        page.set_result(SharedString::default());
        let options = self.typed_options();
        let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
        let test = self
            .setup
            .runtime
            .spawn(async move { hub.test_connection(options).await });
        self.setup.runtime.spawn(async move {
            // Whatever becomes of it, the button has to come back.
            let result = match test.await {
                Ok(result) => result
                    .map(|report| report.to_string())
                    .map_err(|error| error.user_message()),
                Err(_) => Err("The test stopped unexpectedly. The log says why.".to_owned()),
            };
            let _ = outbox.send(Message::Tested(result));
        });
    }

    pub(super) fn tested(self: &Rc<Self>, result: Result<String, String>) {
        let page = self.main.global::<ui::Settings>();
        let works = result.is_ok();
        page.set_testing(false);
        page.set_result_ok(works);
        page.set_result(result.unwrap_or_else(|reason| reason).into());
        self.connection_tested(works);
    }

    pub(super) fn save_connection(self: &Rc<Self>) {
        let page = self.main.global::<ui::Settings>();
        let typed = page.get_token();
        // Saved beside the new address, the old token would be sent there. Dropped instead, it
        // would be lost over a mistyped address.
        if typed.trim().is_empty() && self.is_for_another() {
            page.set_result_ok(false);
            page.set_result(FOR_ANOTHER.into());
            return;
        }
        if self.is_demo() {
            self.toast(
                "This is the invented house",
                "Start the app without --demo to connect it to yours.",
                false,
            );
            return;
        }
        self.save_typed(&typed);
    }

    /// Saves the address and the token in the form, and connects with them.
    pub(super) fn save_typed(self: &Rc<Self>, typed: &str) {
        let page = self.main.global::<ui::Settings>();
        let token = (!typed.trim().is_empty()).then(|| secret::protect(typed.trim()));
        if token == Some(None) {
            page.set_result_ok(false);
            page.set_result("Windows would not encrypt the token, so it was not saved.".into());
            return;
        }
        let server = page.get_server().trim().to_owned();
        let saved = self.save_settings(|settings| {
            settings.server_url = (!server.is_empty()).then_some(server);
            settings.allow_invalid_certificate = page.get_self_signed();
            if let Some(token) = token {
                settings.protected_token = token;
            }
        });
        page.set_result(SharedString::default());
        self.show_settings();
        // What is stored stays with the address it was saved with. Should that turn out to be
        // mistyped, whoever is still here to put it right has the token in the form as well.
        page.set_token(typed.into());
        self.connect();
        if saved && self.settings().is_configured() {
            self.toast("Saved. Connecting now.", "", false);
        }
    }

    /// Empties the form of a token that has just been let in, now that it is of no more use there.
    /// One that somebody is about to replace it with is left.
    fn forget_used_token(&self) {
        let form = self.main.global::<ui::Settings>();
        let typed = form.get_token();
        if typed.trim().is_empty() {
            return;
        }
        let stored = self
            .settings()
            .protected_token
            .as_deref()
            .and_then(secret::unprotect);
        if stored.is_some_and(|stored| stored.as_str() == typed.trim()) {
            form.set_token(SharedString::default());
        }
    }

    pub(super) fn forget_token(self: &Rc<Self>) {
        let saved = self.save_settings(|settings| settings.protected_token = None);
        self.show_settings();
        self.connect();
        if saved {
            self.toast("The token is forgotten on this computer", "", false);
        }
    }

    pub(super) fn set_autostart(self: &Rc<Self>, enabled: bool) {
        let Some(autostart) = &self.autostart else {
            self.show_settings();
            return;
        };
        if let Err(error) = autostart.set_enabled(enabled) {
            self.toast(
                "Starting with Windows was not changed",
                &error.to_string(),
                true,
            );
        }
        let now = autostart.is_enabled();
        self.update_settings(|settings| settings.start_with_windows = now);
        self.main.global::<ui::Settings>().set_autostart(now);
    }

    /// Opens a file or folder, or says why not.
    pub(super) fn open_path(self: &Rc<Self>, path: &std::path::Path) {
        if let Err(error) = system::open_path(path) {
            self.toast("That could not be opened", &error.to_string(), true);
        }
    }
}

pub(super) fn position<T: PartialEq + Copy>(all: &[T], one: T) -> i32 {
    all.iter()
        .position(|other| *other == one)
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(0)
}

pub(super) fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Everything page.

use std::rc::Rc;
use std::time::Duration;

use fate_core::browser::{Browser, BrowserEntry, BrowserQuery};
use fate_core::settings::{EntityGrouping, TileSize};
use slint::ComponentHandle;

use super::App;
use super::connection::position;
use crate::ui;

/// Entities come and go in crowds when an integration restarts.
const GATHER: Duration = Duration::from_millis(250);

impl App {
    /// Takes in the shape of the house afresh.
    pub(super) fn relist(&self) {
        let floors = self.hub.floors();
        let states = self.hub.states();
        self.browser
            .replace(Browser::new(states.iter().filter_map(|state| {
                let id = state.entity_id.as_str();
                let area = self.hub.area_for(id);
                let floor = area
                    .as_ref()
                    .and_then(|area| area.floor_id.as_deref())
                    .and_then(|id| floors.iter().find(|floor| floor.floor_id == id));
                BrowserEntry::new(
                    state,
                    self.hub.registry_entry(id).as_ref(),
                    area.as_ref().map(|area| area.name.as_str()),
                    floor.map(|floor| floor.name.as_str()),
                )
            })));
        self.search();
    }

    pub(super) fn relist_soon(self: &Rc<Self>) {
        if self.relist_timer.running() {
            return;
        }
        let app = Rc::downgrade(self);
        self.relist_timer
            .start(slint::TimerMode::SingleShot, GATHER, move || {
                if let Some(app) = app.upgrade() {
                    app.relist();
                }
            });
    }

    /// Lists what the page asks for now.
    pub(super) fn search(&self) {
        let page = self.main.global::<ui::Browser>();
        let settings = self.settings();
        page.set_grouping(position(EntityGrouping::ALL, settings.grouping));
        page.set_tile_size(position(TileSize::ALL, settings.tile_size));
        page.set_unavailable(settings.show_unavailable);
        page.set_diagnostics(settings.show_auxiliary_entities);

        let text = page.get_query();
        let query = BrowserQuery {
            text: &text,
            grouping: settings.grouping,
            show_unavailable: settings.show_unavailable,
            show_auxiliary: settings.show_auxiliary_entities,
        };
        let found = self.browser.borrow().query(&query);
        let columns = usize::try_from(page.get_columns()).unwrap_or(1);
        self.board.borrow_mut().arrange_rows(&found.groups, columns);
        page.set_summary(if found.matched == found.total {
            format!("{} entities", found.total).into()
        } else {
            format!("{} of {} entities", found.matched, found.total).into()
        });
        page.set_empty(
            fate_core::browser::empty_message(self.is_ready(), found.total, &query).into(),
        );
    }

    pub(super) fn group_by(&self, index: i32) {
        let grouping = usize::try_from(index)
            .ok()
            .and_then(|index| EntityGrouping::ALL.get(index))
            .copied()
            .unwrap_or_default();
        self.update_browser(|settings| settings.grouping = grouping);
    }

    pub(super) fn size_tiles(&self, index: i32) {
        let size = usize::try_from(index)
            .ok()
            .and_then(|index| TileSize::ALL.get(index))
            .copied()
            .unwrap_or_default();
        self.update_browser(|settings| settings.tile_size = size);
    }

    pub(super) fn update_browser(&self, change: impl FnOnce(&mut fate_core::AppSettings)) {
        self.update_settings(change);
        self.search();
    }
}

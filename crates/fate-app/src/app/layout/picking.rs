// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Choosing a widget to add.

use std::rc::Rc;

use fate_core::layout::{Surface as Ground, WidgetKind, WidgetSpec};

use fate_core::tile::TileKind;
use fate_core::{Candidate, suggest};
use fate_ha::RegistryEntry;
use slint::{ComponentHandle, Model, SharedString};

use super::App;
use crate::board::is_numeric;
use crate::glyphs::{self, nav};
use crate::ui::{self, PickData};

/// More than anybody will scroll through. The search is quicker.
const LIMIT: usize = 200;

/// What stands for the widgets that belong to no device. No entity id is without a dot.
const ROOMS: &str = "rooms";
const ACTIVITY: &str = "activity";
const ALL_OFF: &str = "all-off";

/// What a chosen device becomes, in the order the page offers them.
const KINDS: [WidgetKind; 3] = [
    WidgetKind::Tile,
    WidgetKind::QuickAction,
    WidgetKind::Sparkline,
];

impl App {
    pub(super) fn wire_picking(self: &Rc<Self>) {
        let page = self.main.global::<ui::Layout>();
        page.on_begin_pick(self.weakly(|app| {
            app.commit_name();
            let page = app.main.global::<ui::Layout>();
            page.set_query(SharedString::default());
            page.set_pick_kind(0);
            app.list_picks();
            page.set_picking(true);
        }));
        page.on_cancel_pick(self.weakly(|app| {
            let page = app.main.global::<ui::Layout>();
            page.set_picking(false);
            // Nothing was added, so the keyboard goes back to the button that was pressed.
            page.set_selected(-1);
            app.edit(|edit| edit.selected = None);
            app.summon();
        }));
        page.on_choose_kind(self.weakly_with(|app, kind| {
            app.main.global::<ui::Layout>().set_pick_kind(kind);
            app.list_picks();
        }));
        page.on_search(self.weakly_with(|app, _: SharedString| app.list_picks()));
        page.on_pick(self.weakly_with(|app, index: i32| app.pick(index)));
    }

    fn pick_kind(&self) -> WidgetKind {
        let kind = self.main.global::<ui::Layout>().get_pick_kind();
        usize::try_from(kind)
            .ok()
            .and_then(|kind| KINDS.get(kind))
            .copied()
            .unwrap_or_default()
    }

    fn list_picks(&self) {
        let query = self.main.global::<ui::Layout>().get_query();
        let kind = self.pick_kind();
        let mut picks = self.whole_house(kind, &query);

        let board = self.board.borrow();
        let states = self.hub.states();
        let offered: Vec<_> = states
            .iter()
            .filter(|state| {
                let id = state.entity_id.as_str();
                let entry = self.hub.registry_entry(id);
                let put_away = entry.as_ref().is_some_and(|entry| {
                    // Diagnostics are there for whoever knows to ask for them.
                    entry.is_hidden()
                        || query.trim().is_empty() && RegistryEntry::is_auxiliary(entry)
                });
                !put_away
                    && board.tile(id).is_some_and(|tile| match kind {
                        WidgetKind::Sparkline => is_numeric(tile),
                        WidgetKind::QuickAction => board
                            .view(id)
                            .is_some_and(|view| view.kind != TileKind::Readout),
                        _ => true,
                    })
            })
            .map(|state| {
                let area = self.hub.area_for(&state.entity_id).map(|area| area.name);
                (state, area)
            })
            .collect();
        let found = suggest(
            offered
                .iter()
                .map(|(state, area)| Candidate::new(state, area.as_deref())),
            &[],
            &query,
            LIMIT,
        );
        picks.extend(found.into_iter().map(|found| {
            let glyph = board
                .view(&found.entity_id)
                .map(|view| glyphs::path(view.glyph))
                .unwrap_or_default();
            PickData {
                id: found.entity_id.into(),
                name: found.name.into(),
                detail: found.detail.into(),
                glyph: glyph.into(),
            }
        }));
        self.layout.picks.set_vec(picks);
    }

    /// The widgets about the house as a whole, which come before any device.
    fn whole_house(&self, kind: WidgetKind, query: &str) -> Vec<PickData> {
        let edit = self.layout.edit.borrow();
        let Some(editor) = edit.as_ref().map(super::Edit::editor) else {
            return Vec::new();
        };
        let mut picks = Vec::new();
        let has = |kind| editor.widgets().iter().any(|widget| widget.kind == kind);
        if kind == WidgetKind::QuickAction {
            picks.push((
                ALL_OFF,
                "All lights off",
                "Turns every light in the house off",
                "M12,3.6 L12,11.4 M7.6,6.4 A7.4,7.4 0 1 0 16.4,6.4",
            ));
        }
        // Only the home page keeps count of the house, and once is enough.
        if kind == WidgetKind::Tile && editor.surface() == Ground::Home {
            if !has(WidgetKind::Activity) {
                picks.push((
                    ACTIVITY,
                    "Activity",
                    "What is on, open, playing or unlocked",
                    nav::EVERYTHING,
                ));
            }
            if !has(WidgetKind::Rooms) {
                picks.push((
                    ROOMS,
                    "Rooms",
                    "Every room with lights, instead of the list under the widgets",
                    nav::HOME,
                ));
            }
        }
        let query = query.trim().to_lowercase();
        picks
            .into_iter()
            .filter(|(_, name, ..)| name.to_lowercase().contains(&query))
            .map(|(id, name, detail, glyph)| PickData {
                id: id.into(),
                name: name.into(),
                detail: detail.into(),
                glyph: glyph.into(),
            })
            .collect()
    }

    fn pick(self: &Rc<Self>, index: i32) {
        let Some(chosen) = usize::try_from(index)
            .ok()
            .and_then(|index| self.layout.picks.row_data(index))
        else {
            return;
        };
        let kind = self.pick_kind();
        self.main.global::<ui::Layout>().set_picking(false);
        self.edit(|edit| {
            let ground = edit.editor().surface();
            let widget = match chosen.id.as_str() {
                ROOMS => WidgetSpec::for_surface(WidgetKind::Rooms, None, ground),
                ACTIVITY => WidgetSpec::for_surface(WidgetKind::Activity, None, ground),
                ALL_OFF => WidgetSpec::all_lights_off(),
                id => WidgetSpec::for_surface(kind, Some(id), ground),
            };
            // It would be saved, and then never seen.
            if widget.can_show(ground, true) {
                edit.selected = Some(edit.editor_mut().add(widget));
            }
        });
        self.summon();
    }
}

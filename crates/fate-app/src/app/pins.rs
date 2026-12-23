// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Everything about a pin: its order, its label, the default one, and whether it asks first.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use fate_core::Arrangement;
use fate_core::settings::PinnedEntity;
use fate_core::tile::TileKind;
use fate_ha::{domains, humanise};
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};

use super::App;
use super::actions::Surface;
use crate::glyphs;
use crate::ui::{self, PinRow};

/// How long a label has to be left alone before it is saved. Every save writes the file.
const REST: Duration = Duration::from_millis(500);

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Pins {
    /// The list being put in order in each window, by [`Surface`].
    lists: [List; 2],
    /// Pins let go of since the app started. Pinning one again brings back its label and the rest,
    /// so that switching a pin off to see what happens costs nothing.
    let_go: RefCell<HashMap<String, PinnedEntity>>,
    /// A label that has been typed and not saved yet, and whose it is.
    typed: RefCell<Option<(String, SharedString)>>,
    rest: Timer,
}

/// The pins in one window, while they are being put in order there.
#[derive(Default)]
struct List {
    is_arranging: Cell<bool>,
    /// Which row is where.
    arrangement: RefCell<Arrangement>,
    rows: Rc<VecModel<PinRow>>,
    /// The last pin taken away there, and where it was.
    removed: RefCell<Option<(PinnedEntity, usize)>>,
}

impl App {
    pub(super) fn wire_pins(self: &Rc<Self>) {
        let card = self.main.global::<ui::Pins>();
        card.on_set_label(self.weakly_with(|app, label| app.type_label(label)));
        card.on_settle_label(self.weakly(|app| app.settle_label()));
        card.on_set_asks(self.weakly_with(|app, asks| {
            app.change_pin(|settings, id| settings.set_asks_first(id, asks));
        }));
        card.on_set_default(self.weakly_with(|app, is_default| {
            app.change_pin(|settings, id| settings.set_default_pin(id, is_default));
        }));

        for surface in [Surface::Main, Surface::Panel] {
            let list = self.pin_list(surface);
            list.set_rows(self.pins.lists[surface as usize].rows.clone().into());
            list.on_arrange(self.weakly_with(move |app, on| app.arrange_pins(surface, on)));
            let app = Rc::downgrade(self);
            list.on_move(move |row, slot| {
                if let Some(app) = app.upgrade() {
                    app.move_pin(surface, row, slot);
                }
            });
            list.on_call(self.weakly_with(move |app, slot| app.call_pin(surface, slot)));
            list.on_settle(self.weakly(move |app| app.settle_order(surface)));
            list.on_remove(self.weakly_with(move |app, row| app.remove_pin(surface, row)));
            list.on_undo(self.weakly(move |app| app.put_pin_back(surface)));
        }
    }

    /// What a window knows about its list.
    fn pin_list(&self, surface: Surface) -> ui::Pins<'_> {
        match surface {
            Surface::Main => self.main.global::<ui::Pins>(),
            Surface::Panel => self.panel.window.global::<ui::Pins>(),
        }
    }

    /// Whether a window was last used by keyboard.
    fn is_on_keys(&self, surface: Surface) -> bool {
        match surface {
            Surface::Main => self.main.global::<ui::Hands>(),
            Surface::Panel => self.panel.window.global::<ui::Hands>(),
        }
        .get_on_keys()
    }

    /// Whether the panel stays when something else is pressed. While pins are being arranged it
    /// does, or a hand that slipped off the edge would lose the panel and the pin with it.
    pub(super) fn panel_stays(&self) -> bool {
        let list = &self.pins.lists[Surface::Panel as usize];
        self.settings().pin_flyout_open || list.is_arranging.get()
    }

    // ---------------------------------------------------------------- pinning

    pub(super) fn toggle_pin(self: &Rc<Self>, id: &str) {
        self.settle_label();
        let pinned = self.settings().pin(id).cloned();
        let key = id.to_ascii_lowercase();
        match pinned {
            Some(pin) => {
                self.update_settings(|settings| settings.set_pinned(id, false));
                self.pins.let_go.borrow_mut().insert(key, pin);
            }
            None => {
                let pin = self
                    .pins
                    .let_go
                    .borrow_mut()
                    .remove(&key)
                    .unwrap_or_else(|| PinnedEntity {
                        entity_id: id.to_owned(),
                        ..PinnedEntity::default()
                    });
                self.update_settings(|settings| settings.restore_pin(pin, usize::MAX));
            }
        }
        self.pins_changed(id);
        if self.details_entity().as_deref() == Some(id) {
            self.show_pin();
        }
    }

    /// Shows a change to one pin everywhere it is on show.
    fn pins_changed(self: &Rc<Self>, id: &str) {
        let mut board = self.board.borrow_mut();
        let label = self.settings().pin_label(id).map(str::to_owned);
        board.change(id, |tile| tile.set_label(label));
        board.arrange_pins(&self.settings());
        board.refresh(id);
        drop(board);
        self.refresh_details_of(id);
        self.show_pin_options();
        self.follow_pins();
        self.follow_picks();
    }

    // ---------------------------------------------------------------- the card in the sheet

    /// Fills the card in for the device whose sheet has just opened.
    pub(super) fn show_pin(&self) {
        let card = self.main.global::<ui::Pins>();
        let Some(id) = self.details_entity() else {
            return;
        };
        let label = self.settings().pin_label(&id).unwrap_or_default().into();
        card.set_label(label);
        self.show_pin_options();
    }

    /// The same, but for the label, which somebody may be in the middle of.
    fn show_pin_options(&self) {
        let Some(id) = self.details_entity() else {
            return;
        };
        let board = self.board.borrow();
        let Some(tile) = board.tile(&id) else {
            return;
        };
        let settings = self.settings();
        let pin = settings.pin(&id);
        let is_default = pin.is_some_and(|pin| pin.is_default_action);
        let card = self.main.global::<ui::Pins>();
        card.set_server_name(tile.entity().friendly_name().into());
        card.set_runnable(TileKind::of(tile.entity().domain()) != TileKind::Readout);
        card.set_asks(settings.asks_first(&id));
        card.set_asks_hint(
            if tile.entity().domain() == domains::LOCK {
                "Unlocking always asks. This asks before locking as well."
            } else {
                "For anything you would not want to set off by accident. Its shortcuts ask as well."
            }
            .into(),
        );
        card.set_is_default(is_default);
        let mut hint = settings.default_pin_hint().to_owned();
        if let Some(other) = settings.default_pin().filter(|_| !is_default) {
            hint = format!("{hint} At present that is {}.", self.pin_name(other));
        }
        card.set_default_hint(hint.into());
    }

    /// What to call a pin, whether or not the house still has the device.
    fn pin_name(&self, pin: &PinnedEntity) -> String {
        let label = pin.label.clone().filter(|label| !label.is_empty());
        label.unwrap_or_else(|| {
            self.hub.find(&pin.entity_id).map_or_else(
                || {
                    let id = pin.entity_id.as_str();
                    humanise(id.split_once('.').map_or(id, |(_, name)| name))
                },
                |entity| entity.friendly_name(),
            )
        })
    }

    fn change_pin(self: &Rc<Self>, change: impl FnOnce(&mut fate_core::AppSettings, &str)) {
        let Some(id) = self.details_entity() else {
            return;
        };
        // Or a name typed a moment ago would seem to go back to what it was.
        self.settle_label();
        self.update_settings(|settings| change(settings, &id));
        self.pins_changed(&id);
    }

    /// Shows a label as it is typed, and saves it once the typing stops.
    fn type_label(self: &Rc<Self>, label: SharedString) {
        let Some(id) = self.details_entity() else {
            return;
        };
        let shown = Some(label.trim().to_owned());
        self.board
            .borrow_mut()
            .change(&id, |tile| tile.set_label(shown));
        self.refresh_details_of(&id);
        self.pins.typed.replace(Some((id, label)));
        let app = Rc::downgrade(self);
        self.pins.rest.start(TimerMode::SingleShot, REST, move || {
            if let Some(app) = app.upgrade() {
                app.settle_label();
                app.follow_pins();
            }
        });
    }

    /// Saves a label that has been typed, if there is one.
    pub(super) fn settle_label(&self) {
        self.pins.rest.stop();
        let typed = self.pins.typed.take();
        if let Some((id, label)) = typed {
            self.update_settings(|settings| settings.set_pin_label(&id, &label));
        }
    }

    // ---------------------------------------------------------------- putting them in order

    fn arrange_pins(self: &Rc<Self>, surface: Surface, on: bool) {
        let pins = &self.pins.lists[surface as usize];
        if pins.is_arranging.replace(on) == on {
            return;
        }
        let list = self.pin_list(surface);
        self.forget_removed(surface);
        list.set_wanted(SharedString::default());
        if on {
            self.settle_label();
            pins.arrangement.take();
            pins.rows.set_vec(Vec::new());
            self.follow_pins_in(surface);
        }
        // There may have been nothing to arrange.
        let on = pins.is_arranging.get();
        list.set_arranging(on);
        // On the Settings page the list is one thing among many, and leaves the keyboard alone.
        if surface == Surface::Main {
            return;
        }
        if on {
            // So that the arrow keys work at once.
            self.call_pin(surface, 0);
        } else {
            self.settle_focus(surface);
        }
    }

    /// Sends the keyboard to the pin in a slot.
    fn call_pin(&self, surface: Surface, slot: i32) {
        let arrangement = self.pins.lists[surface as usize].arrangement.borrow();
        let id = usize::try_from(slot)
            .ok()
            .and_then(|slot| arrangement.in_order().nth(slot));
        self.pin_list(surface)
            .set_wanted(id.unwrap_or_default().into());
    }

    /// Brings the lists being arranged up to date with what is pinned now.
    pub(super) fn follow_pins(self: &Rc<Self>) {
        self.follow_pins_in(Surface::Main);
        self.follow_pins_in(Surface::Panel);
    }

    /// The same for one window. The rows that are still wanted stay as they are and slide to their
    /// places.
    fn follow_pins_in(self: &Rc<Self>, surface: Surface) {
        let pins = &self.pins.lists[surface as usize];
        // Under somebody's hand it waits: letting go saves the order, which ends up here.
        if !pins.is_arranging.get() || self.pin_list(surface).get_holding() {
            return;
        }
        let is_back = pins
            .removed
            .borrow()
            .as_ref()
            .is_some_and(|(pin, _)| self.settings().pin(&pin.entity_id).is_some());
        if is_back {
            // Pinned again somewhere else, so there is nothing left to put back.
            self.forget_removed(surface);
        }
        let ids: Vec<String> = self
            .settings()
            .pinned
            .iter()
            .map(|pin| pin.entity_id.clone())
            .collect();
        // The panel has nothing to say about an empty list, except that the last of it can still be
        // put back.
        if ids.is_empty() && surface == Surface::Panel && pins.removed.borrow().is_none() {
            self.arrange_pins(surface, false);
            return;
        }
        let mut arrangement = pins.arrangement.borrow_mut();
        arrangement.follow(&ids);
        let rows = &pins.rows;
        for index in (0..rows.row_count()).rev() {
            let gone = rows
                .row_data(index)
                .is_none_or(|row| !arrangement.rows().iter().any(|id| row.id == *id));
            if gone {
                rows.remove(index);
            }
        }
        for (index, id) in arrangement.rows().iter().enumerate() {
            let Some(row) = self.pin_row(id, arrangement.slot(index)) else {
                continue;
            };
            match rows.row_data(index) {
                None => rows.push(row),
                Some(old) if old != row => rows.set_row_data(index, row),
                Some(_) => {}
            }
        }
    }

    fn pin_row(&self, id: &str, slot: Option<usize>) -> Option<PinRow> {
        let settings = self.settings();
        let pin = settings.pin(id)?;
        let view = self.board.borrow().view(id);
        let mut detail = match &view {
            Some(view) => view.area.clone(),
            // Nothing is known of any of them until the house has been read.
            None if self.is_ready() => "Not in Home Assistant any more".to_owned(),
            None => "Not connected".to_owned(),
        };
        if pin.is_default_action {
            detail.push_str(" · default action");
        }
        if pin.confirm_before_running {
            detail.push_str(" · asks first");
        }
        let glyph = view.map_or(fate_core::tile::Glyph::Generic, |view| view.glyph);
        Some(PinRow {
            id: id.into(),
            name: self.pin_name(pin).into(),
            detail: detail.into(),
            glyph: glyphs::path(glyph).into(),
            slot: slot.and_then(|slot| i32::try_from(slot).ok()).unwrap_or(0),
        })
    }

    /// Moves a row to a slot, for now only in the list itself.
    fn move_pin(&self, surface: Surface, row: i32, slot: i32) {
        let (Ok(row), Ok(slot)) = (usize::try_from(row), usize::try_from(slot)) else {
            return;
        };
        let pins = &self.pins.lists[surface as usize];
        let mut arrangement = pins.arrangement.borrow_mut();
        if !arrangement.move_to(row, slot) {
            return;
        }
        for (index, mut row) in pins.rows.iter().enumerate() {
            let slot = arrangement
                .slot(index)
                .and_then(|slot| i32::try_from(slot).ok());
            if let Some(slot) = slot.filter(|slot| *slot != row.slot) {
                row.slot = slot;
                pins.rows.set_row_data(index, row);
            }
        }
    }

    /// Saves the order a list is in.
    fn settle_order(self: &Rc<Self>, surface: Surface) {
        let order: Vec<String> = self.pins.lists[surface as usize]
            .arrangement
            .borrow()
            .in_order()
            .map(str::to_owned)
            .collect();
        self.update_settings(|settings| settings.order_pins(&order));
        self.board.borrow_mut().arrange_pins(&self.settings());
        self.forget_removed(surface);
        self.follow_pins();
    }

    fn remove_pin(self: &Rc<Self>, surface: Surface, row: i32) {
        let pins = &self.pins.lists[surface as usize];
        let row = usize::try_from(row).ok();
        let Some((id, slot)) = row.and_then(|row| {
            let arrangement = pins.arrangement.borrow();
            Some((arrangement.rows().get(row)?.clone(), arrangement.slot(row)?))
        }) else {
            return;
        };
        let pin = self.settings().pin(&id).cloned();
        let Some(pin) = pin else {
            return;
        };
        let list = self.pin_list(surface);
        // Known before the pin goes, or the panel would stop arranging when the last one does.
        list.set_removed(self.pin_name(&pin).into());
        pins.removed.replace(Some((pin, slot)));
        self.toggle_pin(&id);
        // The button that was pressed has gone, and the keyboard with it. With no row left to take
        // it, the button that puts the pin back does.
        let left = pins.rows.row_count();
        if left > 0 && !self.is_on_keys(surface) {
            // Slint scrolls whatever takes the keyboard into view, and the next row is still on its
            // way up. That would put another pin under a pointer about to press again.
            self.settle_focus(surface);
            return;
        }
        let last = left.saturating_sub(1);
        self.call_pin(surface, i32::try_from(slot.min(last)).unwrap_or(-1));
    }

    fn put_pin_back(self: &Rc<Self>, surface: Surface) {
        let removed = self.pins.lists[surface as usize].removed.take();
        let Some((pin, slot)) = removed else {
            return;
        };
        self.forget_removed(surface);
        let id = pin.entity_id.clone();
        self.pins
            .let_go
            .borrow_mut()
            .remove(&id.to_ascii_lowercase());
        self.update_settings(|settings| settings.restore_pin(pin, slot));
        self.pins_changed(&id);
        if self.details_entity().as_deref() == Some(id.as_str()) {
            self.show_pin();
        }
        self.pin_list(surface).set_wanted(id.into());
    }

    fn forget_removed(&self, surface: Surface) {
        self.pins.lists[surface as usize].removed.take();
        self.pin_list(surface).set_removed(SharedString::default());
    }
}

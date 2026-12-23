// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The shortcuts page: its rows, the editor of a device shortcut, and the device picker in it.

use std::rc::Rc;
use std::time::Duration;

use fate_core::shortcuts::{AppShortcut, DeviceAction, DeviceShortcut, is_targetable};
use fate_core::tile::Glyph;
use fate_core::{Candidate, suggest};
use fate_win::hotkeys::HotkeySpec;
use slint::{ComponentHandle, Model, ModelRc, SharedString, TimerMode, VecModel};

use super::{From, find};
use crate::app::App;
use crate::app::connection::{model, position};
use crate::glyphs;
use crate::paint::px;
use crate::ui::{self, ShortcutData, ShortcutDevice};

/// How long after the last letter a name is saved.
const SETTLED: Duration = Duration::from_millis(400);

/// As long as a name may be before it no longer fits a message.
const LONGEST_NAME: usize = 60;

/// Enough to browse a room or two before typing. In a house of thousands the rest would be built
/// again for every letter.
const MOST_FOUND: usize = 60;

impl App {
    pub(super) fn wire_shortcuts_page(self: &Rc<Self>) {
        let state = &self.shortcuts;
        let page = self.main.global::<ui::Shortcuts>();
        page.set_own(state.own.clone().into());
        page.set_devices(state.devices.clone().into());
        page.set_targets(state.targets.clone().into());
        page.set_found(state.found.clone().into());
        let actions = DeviceAction::ALL.iter().map(|action| action.label().into());
        page.set_actions(model(actions.collect()));

        page.on_record(self.weakly_with(|app, key: SharedString| app.start_recording(&key)));
        page.on_stop(self.weakly(|app| app.stop_recording()));
        page.on_clear(self.weakly_with(|app, key: SharedString| app.set_keys(&key, None)));

        page.on_add(self.weakly(|app| app.add_shortcut()));
        page.on_edit(self.weakly_with(|app, key: SharedString| app.edit_shortcut(&key)));
        page.on_remove(self.weakly_with(|app, key: SharedString| app.remove_shortcut(&key)));
        page.on_rename(self.weakly_with(|app, _: SharedString| app.rename_soon()));
        page.on_choose_action(self.weakly_with(|app, index| app.choose_action(index)));
        page.on_set_value(self.weakly_with(|app, value| {
            app.main.global::<ui::Shortcuts>().set_value(value);
        }));
        page.on_settle_value(self.weakly(|app| app.settle_value()));
        page.on_remove_target(self.weakly_with(|app, id: SharedString| app.remove_target(&id)));
        page.on_try_it(self.weakly(|app| app.try_shortcut()));

        page.on_pick(self.weakly_with(|app, on| app.pick_devices(on)));
        page.on_search(self.weakly_with(|app, _: SharedString| app.find_devices()));
        page.on_add_target(self.weakly_with(|app, id: SharedString| app.add_target(&id)));
    }

    /// Draws the page again from the settings, leaving alone whatever has not changed.
    pub(super) fn show_shortcuts(&self) {
        self.show_rows();
        self.show_editor();
    }

    /// Every shortcut with its keys and what is wrong with them.
    pub(super) fn show_rows(&self) {
        let settings = self.settings();
        let hotkeys = self.shortcuts.hotkeys.borrow();
        let problem = |key: &str| hotkeys.failure_for(key).unwrap_or_default().into();

        let own = AppShortcut::ALL.iter().map(|own| {
            let keys = settings.shortcuts.get(own.name());
            let (keys, spoken) = labels(keys.and_then(Option::as_deref));
            ShortcutData {
                key: own.name().into(),
                title: own.label().into(),
                detail: own.description().into(),
                keys,
                spoken,
                problem: problem(own.name()),
            }
        });
        settle(&self.shortcuts.own, own.collect());

        let devices = settings.device_shortcuts.iter().map(|shortcut| {
            let key = shortcut.hotkey_key();
            let (keys, spoken) = labels(shortcut.gesture.as_deref());
            ShortcutData {
                title: shortcut.describe(|id| self.device_name(id)).into(),
                detail: shortcut.sentence(|id| self.device_name(id)).into(),
                keys,
                spoken,
                problem: problem(&key),
                key: key.into(),
            }
        });
        settle(&self.shortcuts.devices, devices.collect());
    }

    // ---------------------------------------------------------------- the editor

    fn edited(&self) -> Option<DeviceShortcut> {
        let key = self.shortcuts.editing.borrow().clone()?;
        self.device_shortcut(&key)
    }

    /// Changes the shortcut in the editor and saves it at once. A recorded key that did nothing
    /// until a button had been found would be a trap.
    fn change_edited(&self, change: impl FnOnce(&mut DeviceShortcut)) {
        let Some(key) = self.shortcuts.editing.borrow().clone() else {
            return;
        };
        self.update_settings(|settings| {
            let mut all = settings.device_shortcuts.iter_mut();
            if let Some(shortcut) = all.find(|shortcut| shortcut.hotkey_key() == key) {
                change(shortcut);
            }
        });
    }

    /// Everything in the editor but the name, which belongs to whoever is typing it.
    fn show_editor(&self) {
        let page = self.main.global::<ui::Shortcuts>();
        let Some(shortcut) = self.edited() else {
            page.set_editing(SharedString::default());
            return;
        };
        let action = shortcut.action;
        let is_level = action == DeviceAction::SetBrightness;
        page.set_action(position(DeviceAction::ALL, action));
        page.set_takes_value(action.takes_value());
        page.set_value_label(if is_level { "Brightness" } else { "Each step" }.into());
        page.set_value(px(shortcut.effective_value()));
        // A level of 0 is off. A step of 0 would be nothing at all.
        page.set_least(if is_level { 0.0 } else { 5.0 });
        page.set_name_hint(shortcut.describe_action(|id| self.device_name(id)).into());

        let devices = self.devices_of(&shortcut);
        let note = shortcut.note(|id| find(&devices, id));
        page.set_note(note.unwrap_or_default().into());
        let targets = shortcut.entity_ids.iter().map(|id| {
            let device = find(&devices, id);
            let skipped = action.skips(id, device);
            let area = self.hub.area_for(id).map(|area| area.name);
            let detail = if device.is_none() && self.is_ready() {
                "No longer in Home Assistant".to_owned()
            } else if skipped {
                format!("{} does nothing to it", action.label())
            } else {
                area.unwrap_or_else(|| "In no room".to_owned())
            };
            ShortcutDevice {
                id: id.as_str().into(),
                name: self.device_name(id).into(),
                detail: detail.into(),
                glyph: self.device_glyph(id),
                skipped,
            }
        });
        settle(&self.shortcuts.targets, targets.collect());
        if page.get_picking() {
            self.find_devices();
        }
    }

    fn device_glyph(&self, id: &str) -> SharedString {
        let view = self.board.borrow().view(id);
        glyphs::path(view.map_or(Glyph::Generic, |view| view.glyph)).into()
    }

    /// Opens the editor on a shortcut, or closes it when there is none by that key.
    pub(in crate::app) fn edit_shortcut(&self, key: &str) {
        self.save_name();
        self.shortcuts
            .editing
            .replace((!key.is_empty()).then(|| key.to_owned()));
        let page = self.main.global::<ui::Shortcuts>();
        let label = self.edited().and_then(|shortcut| shortcut.label);
        page.set_name(label.unwrap_or_default().into());
        self.pick_devices(false);
        self.show_editor();
        page.set_editing(key.into());
    }

    fn add_shortcut(&self) {
        let shortcut = DeviceShortcut::default();
        let key = shortcut.hotkey_key();
        self.update_settings(|settings| settings.device_shortcuts.push(shortcut));
        self.edit_shortcut(&key);
        // Without a device it does nothing, so that is what comes first.
        self.pick_devices(true);
    }

    fn remove_shortcut(&self, key: &str) {
        if self.shortcuts.editing.borrow().as_deref() == Some(key) {
            self.edit_shortcut("");
        }
        self.update_settings(|settings| {
            settings
                .device_shortcuts
                .retain(|shortcut| shortcut.hotkey_key() != key);
        });
    }

    fn rename_soon(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        self.shortcuts
            .name_timer
            .start(TimerMode::SingleShot, SETTLED, move || {
                if let Some(app) = app.upgrade() {
                    app.save_name();
                }
            });
    }

    /// Saves the name as typed. Blank means it is called by what it does.
    pub(in crate::app) fn save_name(&self) {
        self.shortcuts.name_timer.stop();
        let typed = self.main.global::<ui::Shortcuts>().get_name();
        let name: String = typed.trim().chars().take(LONGEST_NAME).collect();
        let name = (!name.is_empty()).then_some(name);
        if self.edited().is_some_and(|shortcut| shortcut.label != name) {
            self.change_edited(|shortcut| shortcut.label = name);
        }
    }

    fn choose_action(&self, index: i32) {
        let action = usize::try_from(index)
            .ok()
            .and_then(|index| DeviceAction::ALL.get(index));
        if let Some(action) = action {
            self.change_edited(|shortcut| shortcut.set_action(*action));
        }
    }

    fn settle_value(&self) {
        let value = f64::from(self.main.global::<ui::Shortcuts>().get_value());
        self.change_edited(|shortcut| shortcut.value = Some(shortcut.action.clamp_value(value)));
    }

    fn try_shortcut(self: &Rc<Self>) {
        self.save_name();
        if let Some(shortcut) = self.edited() {
            self.run_shortcut(&shortcut, From::Page);
        }
    }

    // ---------------------------------------------------------------- choosing devices

    fn pick_devices(&self, on: bool) {
        let page = self.main.global::<ui::Shortcuts>();
        page.set_query(SharedString::default());
        if on {
            self.find_devices();
        }
        page.set_picking(on);
    }

    /// Lists what could be added, best match first.
    fn find_devices(&self) {
        let page = self.main.global::<ui::Shortcuts>();
        let chosen = self.edited().map(|shortcut| shortcut.entity_ids);
        let query = page.get_query();
        let house: Vec<_> = self
            .hub
            .states()
            .into_iter()
            .filter(|device| is_targetable(device.domain()) && self.is_listed(&device.entity_id))
            .map(|device| {
                let area = self.hub.area_for(&device.entity_id);
                (device, area.map(|area| area.name))
            })
            .collect();
        let found = suggest(
            house
                .iter()
                .map(|(device, area)| Candidate::new(device, area.as_deref())),
            &chosen.unwrap_or_default(),
            &query,
            MOST_FOUND,
        );
        let found: Vec<ShortcutDevice> = found
            .into_iter()
            .map(|device| ShortcutDevice {
                glyph: self.device_glyph(&device.entity_id),
                id: device.entity_id.into(),
                name: device.name.into(),
                detail: device.detail.into(),
                skipped: false,
            })
            .collect();

        // With nothing typed the first is only the first, and Enter adding it would be a guess.
        let obvious = !query.trim().is_empty() && !found.is_empty();
        page.set_marked(if obvious { 0 } else { -1 });
        page.set_nothing_found(
            if !self.is_ready() {
                "The devices cannot be listed until Home Assistant is connected."
            } else if query.trim().is_empty() {
                "Every device is already chosen."
            } else {
                "Nothing matches. Try part of a name or a room."
            }
            .into(),
        );
        self.shortcuts.found.set_vec(found);
    }

    /// Whether Home Assistant lists an entity among the devices, rather than hiding it or keeping it
    /// for configuration.
    fn is_listed(&self, id: &str) -> bool {
        self.hub.registry_entry(id).is_none_or(|entry| {
            let disabled = entry
                .disabled_by
                .as_deref()
                .is_some_and(|by| !by.is_empty());
            !entry.is_hidden() && !entry.is_auxiliary() && !disabled
        })
    }

    fn add_target(&self, id: &str) {
        self.main
            .global::<ui::Shortcuts>()
            .set_query(SharedString::default());
        self.change_edited(|shortcut| shortcut.entity_ids.push(id.to_owned()));
    }

    fn remove_target(&self, id: &str) {
        self.change_edited(|shortcut| shortcut.entity_ids.retain(|other| other != id));
    }
}

/// A shortcut's keys as they are labelled, one by one and in one piece.
fn labels(gesture: Option<&str>) -> (ModelRc<SharedString>, SharedString) {
    let Some(spec) = gesture.and_then(HotkeySpec::parse) else {
        return (ModelRc::default(), SharedString::default());
    };
    let keys = spec.labels().into_iter().map(SharedString::from);
    (model(keys.collect()), spec.label().into())
}

/// Something in a list that can be told from its neighbours, and from itself as it was.
trait Row: Clone + 'static {
    fn id(&self) -> &SharedString;
    fn is_same(&self, other: &Self) -> bool;
}

impl Row for ShortcutData {
    fn id(&self) -> &SharedString {
        &self.key
    }

    /// Two models of the same keys are not equal, so those are compared by what they spell.
    fn is_same(&self, other: &Self) -> bool {
        let keys = other.keys.clone();
        let mine = Self {
            keys,
            ..self.clone()
        };
        mine == *other
    }
}

impl Row for ShortcutDevice {
    fn id(&self) -> &SharedString {
        &self.id
    }

    fn is_same(&self, other: &Self) -> bool {
        self == other
    }
}

/// Brings a list up to date one row at a time. The open editor is one of the rows, and built again
/// it would lose the keyboard in the middle of a word.
fn settle<T: Row>(shown: &VecModel<T>, fresh: Vec<T>) {
    for index in (0..shown.row_count()).rev() {
        let stays = shown
            .row_data(index)
            .is_some_and(|old| fresh.iter().any(|new| new.id() == old.id()));
        if !stays {
            shown.remove(index);
        }
    }
    let wanted = fresh.len();
    for (index, new) in fresh.into_iter().enumerate() {
        match shown.row_data(index) {
            Some(old) if old.id() == new.id() => {
                if !old.is_same(&new) {
                    shown.set_row_data(index, new);
                }
            }
            _ => shown.insert(index, new),
        }
    }
    while shown.row_count() > wanted {
        shown.remove(shown.row_count() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> ShortcutDevice {
        ShortcutDevice {
            id: id.into(),
            name: name.into(),
            ..ShortcutDevice::default()
        }
    }

    fn after(shown: &[&str], fresh: &[&str]) -> Vec<String> {
        let rows = |ids: &[&str]| ids.iter().map(|id| device(id, id)).collect::<Vec<_>>();
        let model = VecModel::from(rows(shown));
        settle(&model, rows(fresh));
        model.iter().map(|row| row.id.to_string()).collect()
    }

    #[test]
    fn a_list_ends_up_as_asked_whatever_it_was() {
        for (shown, fresh) in [
            (&["a", "b", "c"][..], &["a", "c"][..]),
            (&["a"], &["a", "b"]),
            (&["a", "b"], &["b", "a"]),
            (&[], &["a"]),
            (&["a"], &[]),
        ] {
            assert_eq!(after(shown, fresh), fresh);
        }
    }

    #[test]
    fn keys_that_spell_the_same_are_not_drawn_again() {
        let row = |gesture| {
            let (keys, spoken) = labels(Some(gesture));
            ShortcutData {
                keys,
                spoken,
                ..ShortcutData::default()
            }
        };
        assert!(row("Ctrl+Alt+L").is_same(&row("alt+ctrl+l")));
        assert!(!row("Ctrl+Alt+L").is_same(&row("Ctrl+Alt+M")));
    }
}

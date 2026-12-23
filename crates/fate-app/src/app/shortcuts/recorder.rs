// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Recording a shortcut's keys.
//!
//! Key presses are taken from the window before Slint sees them, because Slint reports what a key
//! types and a registration needs to know which key it is.

use fate_core::shortcuts::{AppShortcut, DEVICE_PREFIX};
use fate_win::hotkeys::{Modifiers, Recorded, is_modifier, record, virtual_key};
use slint::winit_030::winit::event::{ElementState, KeyEvent};
use slint::winit_030::winit::platform::scancode::PhysicalKeyExtScancode;
use slint::{ComponentHandle, SharedString};

use crate::app::App;
use crate::app::connection::model;
use crate::ui;

impl App {
    /// Gives the keyboard to one shortcut's box. Every shortcut is let go of meanwhile: Windows
    /// would otherwise run one that is pressed instead of handing it over.
    pub(super) fn start_recording(&self, key: &str) {
        self.shortcuts.recording.replace(Some(key.to_owned()));
        self.suspend_shortcuts();
        let page = self.main.global::<ui::Shortcuts>();
        page.set_refused(SharedString::default());
        page.set_recording(key.into());
        self.show_held();
    }

    /// Leaves whichever box is recording as it is. Does nothing when none is.
    pub(in crate::app) fn stop_recording(&self) {
        if self.shortcuts.recording.take().is_none() {
            return;
        }
        let page = self.main.global::<ui::Shortcuts>();
        page.set_recording(SharedString::default());
        page.set_refused(SharedString::default());
        self.resume_shortcuts();
    }

    /// Takes a key press if a box is recording. Returns whether the window should not hear of it.
    pub(in crate::app) fn hear_key(&self, event: &KeyEvent) -> bool {
        if self.shortcuts.recording.borrow().is_none() {
            return false;
        }
        let key = event.physical_key.to_scancode().and_then(virtual_key);
        self.show_held();
        // Letting go goes through, and so do the modifiers: the window keeps count of those, and
        // would think one was still held.
        if event.state == ElementState::Released || key.is_some_and(is_modifier) {
            return false;
        }
        if event.repeat {
            return true;
        }
        self.hear(Modifiers::held(), key.unwrap_or_default())
    }

    fn hear(&self, modifiers: Modifiers, key: u16) -> bool {
        match record(modifiers, key) {
            Recorded::PassThrough => {
                self.stop_recording();
                return false;
            }
            Recorded::Cancel => self.stop_recording(),
            Recorded::Clear => self.finish_recording(None),
            Recorded::Waiting => {}
            Recorded::Refused(refusal) => self
                .main
                .global::<ui::Shortcuts>()
                .set_refused(refusal.to_string().into()),
            Recorded::Accepted(spec) => self.finish_recording(Some(spec.to_string())),
        }
        true
    }

    /// Saves before taking the shortcuts back, so that the new one is claimed with the rest.
    fn finish_recording(&self, keys: Option<String>) {
        let recording = self.shortcuts.recording.borrow().clone();
        if let Some(key) = recording {
            self.set_keys(&key, keys);
        }
        self.stop_recording();
    }

    /// Gives a shortcut its keys, or takes them away.
    pub(super) fn set_keys(&self, key: &str, keys: Option<String>) {
        self.update_settings(|settings| {
            if key.starts_with(DEVICE_PREFIX) {
                let mut all = settings.device_shortcuts.iter_mut();
                if let Some(shortcut) = all.find(|shortcut| shortcut.hotkey_key() == key) {
                    shortcut.gesture = keys;
                }
            } else if let Some(own) = AppShortcut::ALL.iter().find(|own| own.name() == key) {
                settings.shortcuts.insert(own.name().to_owned(), keys);
            }
        });
    }

    fn show_held(&self) {
        let held = Modifiers::held().labels().into_iter();
        self.main
            .global::<ui::Shortcuts>()
            .set_held(model(held.map(SharedString::from).collect()));
    }
}

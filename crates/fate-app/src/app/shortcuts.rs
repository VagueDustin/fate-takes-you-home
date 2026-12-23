// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! System-wide shortcuts: keeping them registered, and what a press does.

mod editor;
mod recorder;
#[cfg(feature = "shots")]
pub(super) mod rehearsal;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fate_core::shortcuts::{
    AppShortcut, DeviceShortcut, HoldRepeat, STEP_INTERVAL, ShortcutProblem, registrations,
};
use fate_ha::{EntityState, ServiceCall};
use fate_win::hotkeys::{HotkeyError, HotkeyRegistrar, HotkeyRequest, HotkeySet, HotkeySpec};
use fate_win::system;
use slint::{Timer, TimerMode, VecModel};

use super::actions::Surface;
use super::asking::{Allowed, Order};
use super::{App, Message};
use crate::ui::{ShortcutData, ShortcutDevice};

/// How often a hold is looked at: well inside the gap between its steps.
const LOOK: Duration = Duration::from_millis(40);

/// How often a combination another program has is asked for again.
const RETRY: Duration = Duration::from_secs(30);

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Shortcuts {
    hotkeys: RefCell<HotkeySet>,
    claims: RefCell<Claims>,
    /// The shortcut whose box is recording, by its key.
    recording: RefCell<Option<String>>,
    /// The device shortcut being changed, by its key.
    editing: RefCell<Option<String>>,
    hold: RefCell<Option<Hold>>,
    /// Tells one hold's answers from those of the last.
    holds: Cell<u32>,
    hold_timer: Timer,
    /// Runs only while another program has something that should be ours.
    retry_timer: Timer,
    /// Saves a name once somebody has stopped typing it.
    name_timer: Timer,
    own: Rc<VecModel<ShortcutData>>,
    devices: Rc<VecModel<ShortcutData>>,
    targets: Rc<VecModel<ShortcutDevice>>,
    found: Rc<VecModel<ShortcutDevice>>,
}

/// Whoever claims combinations from Windows, once there is somebody.
#[derive(Default)]
struct Claims(Option<Box<dyn HotkeyRegistrar>>);

impl HotkeyRegistrar for Claims {
    fn register(&self, id: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        match &self.0 {
            Some(registrar) => registrar.register(id, spec),
            None => Err(HotkeyError::Closed),
        }
    }

    fn unregister(&self, id: u32) {
        if let Some(registrar) = &self.0 {
            registrar.unregister(id);
        }
    }
}

/// A stepping shortcut whose keys are down.
struct Hold {
    /// The registration it was pressed under.
    id: u32,
    /// Which shortcut it is.
    key: String,
    repeat: HoldRepeat,
    serial: u32,
    /// The last step has not been answered yet.
    in_flight: bool,
}

/// Where a shortcut was run from, which decides where the answer goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum From {
    /// Its keys, with perhaps no window open. The number is of the hold it is a step of.
    Keys(Option<u32>),
    /// The button on the page.
    Page,
}

/// A shortcut's calls have been answered.
#[derive(Debug)]
pub(crate) struct Ran {
    /// What to call it, and what to say when it worked.
    name: String,
    done: String,
    from: From,
    result: Result<(), String>,
}

impl App {
    pub(super) fn wire_shortcuts(self: &Rc<Self>) {
        // Nothing can be claimed before there is a shell. Clashes among our own show without one.
        let state = &self.shortcuts;
        state.hotkeys.borrow_mut().suspend(&*state.claims.borrow());
        let retry = self.weakly(|app| app.retry_shortcuts());
        state.retry_timer.start(TimerMode::Repeated, RETRY, retry);
        self.wire_shortcuts_page();
        self.apply_shortcuts();
    }

    /// Starts claiming combinations, now that there is something to claim them with.
    pub(super) fn claim_shortcuts(&self, registrar: Box<dyn HotkeyRegistrar>) {
        self.shortcuts.claims.replace(Claims(Some(registrar)));
        self.resume_shortcuts();
    }

    /// Registers whatever the settings now ask for and lets go of the rest. Only what differs is
    /// touched, so it costs nothing to call after every change.
    pub(super) fn apply_shortcuts(&self) {
        self.claim_wanted();
        self.show_shortcuts();
    }

    fn claim_wanted(&self) {
        let wanted = registrations(&self.settings(), |id| self.device_name(id))
            .into_iter()
            .map(|shortcut| HotkeyRequest {
                key: shortcut.key,
                gesture: shortcut.chord.map(|chord| chord.to_string()),
                name: shortcut.name,
            })
            .collect();
        let state = &self.shortcuts;
        let claims = state.claims.borrow();
        state.hotkeys.borrow_mut().apply(&*claims, wanted);
        self.watch_for_taken();
    }

    /// Asks again for what another program had, which may have closed since.
    ///
    /// Only what is said under the keys can come of it, so the editor is left alone. It may be in
    /// use, and its list of devices would go back to the top under whoever is choosing from it.
    pub(super) fn retry_shortcuts(&self) {
        let is_waiting = self.shortcuts.hotkeys.borrow().is_waiting();
        if is_waiting && self.shortcuts.recording.borrow().is_none() {
            self.claim_wanted();
            self.show_rows();
        }
    }

    /// Windows does not say when a combination is free again, so it is asked now and then, for as
    /// long as there is something to ask about.
    fn watch_for_taken(&self) {
        let timer = &self.shortcuts.retry_timer;
        if !self.shortcuts.hotkeys.borrow().is_waiting() {
            timer.stop();
        } else if !timer.running() {
            timer.restart();
        }
    }

    /// Lets go of every combination, so that one of them can be pressed in a box.
    fn suspend_shortcuts(&self) {
        let state = &self.shortcuts;
        state.hotkeys.borrow_mut().suspend(&*state.claims.borrow());
        self.watch_for_taken();
    }

    /// Takes them all back, and shows any that another program has taken meanwhile.
    fn resume_shortcuts(&self) {
        let state = &self.shortcuts;
        let claims = state.claims.borrow();
        if claims.0.is_some() && state.recording.borrow().is_none() {
            state.hotkeys.borrow_mut().resume(&*claims);
        }
        self.watch_for_taken();
        self.show_shortcuts();
    }

    /// What a device is called, or its id until Home Assistant has said.
    pub(super) fn device_name(&self, id: &str) -> String {
        self.hub
            .find(id)
            .map_or_else(|| id.to_owned(), |device| device.friendly_name())
    }

    fn device_shortcut(&self, key: &str) -> Option<DeviceShortcut> {
        self.settings()
            .device_shortcuts
            .iter()
            .find(|shortcut| shortcut.hotkey_key() == key)
            .cloned()
    }

    /// The devices of a shortcut that Home Assistant still has.
    fn devices_of(&self, shortcut: &DeviceShortcut) -> Vec<Arc<EntityState>> {
        let ids = shortcut.entity_ids.iter();
        ids.filter_map(|id| self.hub.find(id)).collect()
    }

    // ---------------------------------------------------------------- pressing

    pub(super) fn hotkey_down(self: &Rc<Self>, id: u32) {
        let key = self
            .shortcuts
            .hotkeys
            .borrow()
            .key_for(id)
            .map(str::to_owned);
        // A press may still be on its way when its shortcut has just been let go.
        let Some(key) = key else {
            return;
        };
        let own = AppShortcut::ALL.iter().find(|own| own.name() == key);
        match own {
            Some(AppShortcut::OpenPanel) => self.panel.toggle(None, None),
            Some(AppShortcut::OpenWindow) => {
                self.panel.close();
                self.open(None);
            }
            Some(AppShortcut::AllLightsOff) => self.lights_off_by_key(),
            Some(AppShortcut::RunDefaultPin) => self.run_default(),
            None => {
                if let Some(shortcut) = self.device_shortcut(&key) {
                    if shortcut.action.is_step() {
                        self.start_hold(id, key, &shortcut);
                    } else {
                        self.run_shortcut(&shortcut, From::Keys(None));
                    }
                }
            }
        }
    }

    pub(super) fn hotkey_up(&self, id: u32) {
        let mine = |hold: &Hold| hold.id == id;
        if self.shortcuts.hold.borrow().as_ref().is_some_and(mine) {
            self.end_hold();
        }
    }

    fn lights_off_by_key(self: &Rc<Self>) {
        let name = AppShortcut::AllLightsOff.label().to_owned();
        if !self.is_ready() {
            self.shortcut_failed(&name, "Not connected to Home Assistant.", From::Keys(None));
            return;
        }
        let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
        self.setup.runtime.spawn(async move {
            let result = hub.all_lights_off().await;
            let _ = outbox.send(Message::Shortcut(Ran {
                name,
                done: "All lights off".to_owned(),
                from: From::Keys(None),
                result: result.map_err(|error| error.user_message()),
            }));
        });
    }

    /// Does what a device shortcut says, or says why not. Returns whether anything was sent.
    fn run_shortcut(self: &Rc<Self>, shortcut: &DeviceShortcut, from: From) -> bool {
        let name = shortcut.describe(|id| self.device_name(id));
        // An unfinished one says so whatever the connection is like.
        if !self.is_ready() && !shortcut.entity_ids.is_empty() {
            self.shortcut_failed(&name, "Not connected to Home Assistant.", from);
            return false;
        }
        let surface = if from == From::Page {
            Surface::Main
        } else {
            Surface::Panel
        };
        if let Some(door) = self.door_to_unlock(shortcut) {
            // Exactly as pressing its tile would, which asks.
            self.tap(&door, surface);
            return false;
        }
        match self.plan_shortcut(shortcut) {
            Ok(calls) => {
                let order = Order::Shortcut {
                    shortcut: shortcut.clone(),
                    name: name.clone(),
                    from,
                };
                // Asked about, a held key does not go on stepping. Each yes is one step.
                let Some(allowed) = self.may_send(surface, order) else {
                    return false;
                };
                self.send_all(calls, name, from, allowed);
                true
            }
            Err(problem) => {
                self.shortcut_failed(&name, &explained(problem, from), from);
                false
            }
        }
    }

    /// What a shortcut would send, with the house as it is now.
    pub(super) fn plan_shortcut(
        &self,
        shortcut: &DeviceShortcut,
    ) -> Result<Vec<ServiceCall>, ShortcutProblem> {
        let devices = self.devices_of(shortcut);
        shortcut.plan(|id| find(&devices, id))
    }

    /// The door this shortcut is about, while it is locked. Its plan never unlocks one.
    fn door_to_unlock(&self, shortcut: &DeviceShortcut) -> Option<String> {
        let door = self.board.borrow().view(shortcut.only_door()?)?;
        (door.needs_confirmation && !door.is_unavailable).then_some(door.entity_id)
    }

    /// Sends one shortcut's calls in turn. One that fails does not keep the rest from going.
    pub(super) fn send_all(&self, calls: Vec<ServiceCall>, name: String, from: From, _: Allowed) {
        let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
        self.setup.runtime.spawn(async move {
            let mut result = Ok(());
            for call in calls {
                if let Err(error) = hub.execute(call).await
                    && result.is_ok()
                {
                    result = Err(error.user_message());
                }
            }
            let _ = outbox.send(Message::Shortcut(Ran {
                done: format!("{name}: done"),
                name,
                from,
                result,
            }));
        });
    }

    pub(super) fn shortcut_ran(self: &Rc<Self>, ran: Ran) {
        if let From::Keys(Some(serial)) = ran.from {
            let mut hold = self.shortcuts.hold.borrow_mut();
            if let Some(hold) = hold.as_mut().filter(|hold| hold.serial == serial) {
                hold.in_flight = false;
            }
        }
        match ran.result {
            Ok(()) => {
                self.note(&ran.done);
                if ran.from == From::Page {
                    self.toast(&ran.done, "", false);
                }
            }
            Err(reason) => {
                if let From::Keys(Some(_)) = ran.from {
                    // Stepping on into a failure only repeats it.
                    self.end_hold();
                }
                self.shortcut_failed(&ran.name, &reason, ran.from);
            }
        }
    }

    fn shortcut_failed(self: &Rc<Self>, name: &str, reason: &str, from: From) {
        log::warn!("The shortcut {name} did not run: {reason}");
        self.note_failure(&format!("{name} did not run. {reason}"));
        match from {
            From::Page => self.toast(&format!("{name} did not run"), reason, true),
            From::Keys(_) => self.notify(&format!("{name} did not run. {reason}")),
        }
    }

    // ---------------------------------------------------------------- holding

    /// Takes a step now, and another each time one is due for as long as the keys stay down.
    fn start_hold(self: &Rc<Self>, id: u32, key: String, shortcut: &DeviceShortcut) {
        let state = &self.shortcuts;
        let serial = state.holds.get().wrapping_add(1);
        state.holds.set(serial);
        let mut repeat = HoldRepeat::new(system::keyboard_repeat_delay(), STEP_INTERVAL);
        repeat.pressed(Instant::now());
        state.hold.replace(Some(Hold {
            id,
            key,
            repeat,
            serial,
            in_flight: true,
        }));
        if !self.run_shortcut(shortcut, From::Keys(Some(serial))) {
            self.end_hold();
            return;
        }
        let app = Rc::downgrade(self);
        state.hold_timer.start(TimerMode::Repeated, LOOK, move || {
            if let Some(app) = app.upgrade() {
                app.step_hold();
            }
        });
    }

    fn step_hold(self: &Rc<Self>) {
        let due = {
            let mut hold = self.shortcuts.hold.borrow_mut();
            // Letting go is reported by the shell, which ends the hold: until then they are down.
            hold.as_mut().and_then(|hold| {
                let due = hold
                    .repeat
                    .should_step(Instant::now(), true, hold.in_flight);
                hold.in_flight |= due;
                due.then(|| (hold.key.clone(), hold.serial))
            })
        };
        let Some((key, serial)) = due else {
            return;
        };
        let stepped = self
            .device_shortcut(&key)
            .is_some_and(|shortcut| self.run_shortcut(&shortcut, From::Keys(Some(serial))));
        if !stepped {
            self.end_hold();
        }
    }

    fn end_hold(&self) {
        self.shortcuts.hold_timer.stop();
        self.shortcuts.hold.take();
    }
}

fn find<'a>(devices: &'a [Arc<EntityState>], id: &str) -> Option<&'a EntityState> {
    devices
        .iter()
        .find(|device| device.entity_id == id)
        .map(AsRef::as_ref)
}

/// Why nothing was sent. On the page itself there is no need to say which page to go to.
fn explained(problem: ShortcutProblem, from: From) -> String {
    match (problem, from) {
        (ShortcutProblem::NoDevices, From::Page) => "It has no devices yet.".to_owned(),
        _ => problem.to_string(),
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Keeps what is registered in step with what the settings ask for.

use std::collections::{HashMap, HashSet};

use super::{HotkeyError, HotkeySpec};

/// The highest id an application may give a hotkey; the rest belong to shared libraries.
const LAST_ID: u32 = 0xBFFF;

/// One shortcut the settings ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyRequest {
    /// Stable identity: an application action's name, or a device shortcut's key.
    pub key: String,
    /// "Ctrl+Alt+H" text, or `None` when unset.
    pub gesture: Option<String>,
    /// What the shortcut does, for the message when two of them collide.
    pub name: String,
}

impl HotkeyRequest {
    fn spec(&self) -> Option<HotkeySpec> {
        self.gesture.as_deref().and_then(HotkeySpec::parse)
    }
}

/// Something that can claim a combination from Windows.
pub trait HotkeyRegistrar {
    /// Claims a combination under an id.
    ///
    /// # Errors
    ///
    /// When the combination cannot be claimed, usually because another application has it.
    fn register(&self, id: u32, spec: HotkeySpec) -> Result<(), HotkeyError>;

    /// Lets go of whatever is claimed under an id.
    fn unregister(&self, id: u32);
}

/// Which registrations to release and which to make.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotkeyPlan {
    /// Keys no longer wanted, or wanted on a different combination.
    pub release: Vec<String>,
    /// Keys wanted and not held on that combination, including any that failed last time.
    pub claim: Vec<String>,
}

/// Works out how to go from what is held to what is wanted, touching only what differs.
///
/// This runs on every keystroke of a shortcut's name. Dropping everything and claiming it again
/// made every system-wide key blink out per letter, long enough to lose a press or for another
/// application to take a combination in the gap.
#[must_use]
pub fn plan_changes(
    held: &HashMap<String, HotkeySpec>,
    wanted: &HashMap<String, HotkeySpec>,
) -> HotkeyPlan {
    let missing_from = |from: &HashMap<String, HotkeySpec>, other: &HashMap<String, HotkeySpec>| {
        let mut keys: Vec<String> = from
            .iter()
            .filter(|&(key, spec)| other.get(key) != Some(spec))
            .map(|(key, _)| key.clone())
            .collect();
        keys.sort_unstable();
        keys
    };

    HotkeyPlan {
        release: missing_from(held, wanted),
        claim: missing_from(wanted, held),
    }
}

/// Finds shortcuts that share a combination with an earlier one, with a message for each loser
/// naming the winner. The first in the list wins, which puts the application's own ahead.
///
/// Windows would refuse the second registration too, but only with "in use", which sends people
/// looking for another application to blame.
#[must_use]
pub fn find_conflicts(requests: &[HotkeyRequest]) -> HashMap<String, String> {
    let mut owners: HashMap<HotkeySpec, &str> = HashMap::new();
    let mut conflicts = HashMap::new();

    for request in requests {
        let Some(spec) = request.spec() else { continue };

        if let Some(owner) = owners.get(&spec) {
            conflicts.insert(
                request.key.clone(),
                format!("{} is already the shortcut for {owner}.", spec.label()),
            );
        } else {
            owners.insert(spec, &request.name);
        }
    }

    conflicts
}

/// The registered shortcuts, and why any that should be registered are not.
#[derive(Debug, Default)]
pub struct HotkeySet {
    requested: Vec<HotkeyRequest>,
    held: HashMap<String, HotkeySpec>,
    ids: HashMap<String, u32>,
    failures: HashMap<String, String>,
    logged_as_taken: HashSet<(String, HotkeySpec)>,
    last_id: u32,
    suspended: bool,
    /// Whether another program has something that should be ours.
    waiting: bool,
}

impl HotkeySet {
    /// A set with nothing registered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the registered shortcuts match the list. Call whenever the settings change.
    pub fn apply(&mut self, registrar: &impl HotkeyRegistrar, requests: Vec<HotkeyRequest>) {
        self.requested = requests;
        self.reconcile(registrar);
    }

    /// Lets go of every combination until [`resume`](Self::resume), so that one can be recorded.
    ///
    /// Windows gives a registered combination to its owner and never to the window with focus, so
    /// pressing one in a recorder would run whatever it is bound to.
    pub fn suspend(&mut self, registrar: &impl HotkeyRegistrar) {
        if !std::mem::replace(&mut self.suspended, true) {
            self.reconcile(registrar);
        }
    }

    /// Claims again every combination let go of by [`suspend`](Self::suspend).
    pub fn resume(&mut self, registrar: &impl HotkeyRegistrar) {
        if std::mem::replace(&mut self.suspended, false) {
            self.reconcile(registrar);
        }
    }

    /// Why the shortcut under a key is not registered, if it should be. Read it again after every
    /// change, since some failures are only known once a combination is asked for.
    #[must_use]
    pub fn failure_for(&self, key: &str) -> Option<&str> {
        self.failures.get(key).map(String::as_str)
    }

    /// Whether another program has one of these combinations. Windows does not say when it lets go,
    /// so it is worth calling [`apply`](Self::apply) again now and then until this is false.
    #[must_use]
    pub const fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// The key of the shortcut a hotkey event's id belongs to. `None` for an id since released.
    #[must_use]
    pub fn key_for(&self, id: u32) -> Option<&str> {
        self.ids
            .iter()
            .find(|&(_, &held)| held == id)
            .map(|(key, _)| key.as_str())
    }

    fn reconcile(&mut self, registrar: &impl HotkeyRegistrar) {
        let wanted = self.wanted();
        let plan = plan_changes(&self.held, &wanted);

        // Releases first, so a combination moving from one shortcut to another is free to take.
        for key in &plan.release {
            self.held.remove(key);
            if let Some(id) = self.ids.remove(key) {
                registrar.unregister(id);
            }
        }

        self.waiting = false;
        for key in plan.claim {
            let spec = wanted[&key];
            let id = self.next_id();

            match registrar.register(id, spec) {
                Ok(()) => {
                    self.logged_as_taken.retain(|(taken, _)| *taken != key);
                    self.ids.insert(key.clone(), id);
                    self.held.insert(key, spec);
                }
                Err(error) => {
                    self.waiting |= matches!(error, HotkeyError::Taken(_));
                    self.failures.insert(key.clone(), error.to_string());

                    // Asked for again on every change, since the other application may have let
                    // go, but worth a line in the log only the first time.
                    if self.logged_as_taken.insert((key.clone(), spec)) {
                        log::warn!("Could not register the shortcut {spec} for {key}.");
                    }
                }
            }
        }
    }

    /// The combinations to hold, noting the clashes inside the application as failures. Those are
    /// reported while suspended too, because the list alone shows them.
    fn wanted(&mut self) -> HashMap<String, HotkeySpec> {
        self.failures = find_conflicts(&self.requested);

        if self.suspended {
            return HashMap::new();
        }

        self.requested
            .iter()
            .filter(|request| !self.failures.contains_key(&request.key))
            .filter_map(|request| Some((request.key.clone(), request.spec()?)))
            .collect()
    }

    /// Never one just released: a press already on its way under the old id would otherwise run
    /// whichever shortcut took it over.
    fn next_id(&mut self) -> u32 {
        loop {
            self.last_id = self.last_id % LAST_ID + 1;

            if !self.ids.values().any(|&id| id == self.last_id) {
                return self.last_id;
            }
        }
    }
}

#[cfg(test)]
mod tests;

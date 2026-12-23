// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! System-wide shortcuts: their text form, recording one, and keeping the registered set in step
//! with the settings.

mod heard;
mod keys;
mod recorder;
mod set;
mod spec;

pub use heard::virtual_key;
pub use recorder::{Recorded, Refusal, is_modifier, record};
pub use set::{
    HotkeyPlan, HotkeyRegistrar, HotkeyRequest, HotkeySet, find_conflicts, plan_changes,
};
pub use spec::{HotkeySpec, Modifiers};

/// Why a shortcut could not be registered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyError {
    /// Almost always the reason: another application owns the combination.
    #[error("{} is already in use by another program.", .0.label())]
    Taken(HotkeySpec),
    /// The shell thread has gone, so there is nothing to register with.
    #[error("Shortcuts are not available while the application is closing.")]
    Closed,
}

/// A combination as somebody reads it off their keyboard, which is not how the settings spell it.
fn label(modifiers: Modifiers, virtual_key: u16) -> String {
    let mut parts: Vec<String> = modifiers.labels().into_iter().map(str::to_owned).collect();
    parts.push(keys::label(virtual_key));
    parts.join("+")
}

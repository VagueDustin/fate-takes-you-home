// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Repairs that reading one field at a time cannot make.

use std::collections::HashSet;

use super::{AppSettings, DEFAULT_THEME};
use crate::shortcuts;

pub(super) fn normalise(settings: &mut AppSettings) {
    // A pin with no entity has nothing to show, and of two for one entity the first is kept.
    let mut seen = HashSet::new();
    settings.pinned.retain(|pin| {
        !pin.entity_id.trim().is_empty() && seen.insert(pin.entity_id.to_ascii_lowercase())
    });

    // One place for each: a pin that is there says so itself.
    let mut asking = std::mem::take(&mut settings.ask_first);
    asking.sort_unstable_by_key(|id| id.to_ascii_lowercase());
    asking.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    for id in asking.iter().filter(|id| !id.trim().is_empty()) {
        settings.set_asks_first(id, true);
    }

    // At most one default action: the tray gesture has to be unambiguous.
    let mut found_default = false;
    for pin in &mut settings.pinned {
        pin.is_default_action &= !found_default;
        found_default |= pin.is_default_action;
    }

    shortcuts::normalise(&mut settings.device_shortcuts);

    if settings.theme_id.trim().is_empty() {
        DEFAULT_THEME.clone_into(&mut settings.theme_id);
    }

    if let Some(url) = &mut settings.server_url
        && url.trim().len() != url.len()
    {
        *url = url.trim().to_owned();
    }
}

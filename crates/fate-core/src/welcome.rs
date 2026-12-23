// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The first run: who needs it, the way through it, and what to offer somebody who has pinned
//! nothing yet.

use std::collections::HashMap;

use fate_ha::{EntityState, domains};

use crate::settings::AppSettings;

/// One step of the guided setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// What this is, and the ways in.
    Hello,
    /// Where Home Assistant is.
    Address,
    /// The access token, and a test of the two together.
    Token,
    /// The first few pins.
    Pins,
    /// Where everything is from now on.
    Ready,
}

/// What the setup has to go on so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// There is an address, tested or not.
    pub has_address: bool,
    /// There is a house to choose pins from.
    pub is_configured: bool,
}

impl Step {
    /// In order.
    pub const ALL: [Self; 5] = [
        Self::Hello,
        Self::Address,
        Self::Token,
        Self::Pins,
        Self::Ready,
    ];

    /// A step that could not be finished whatever the user did is passed by: there is no page to
    /// make a token on without an address, and nothing to pin without a house.
    const fn applies(self, known: Known) -> bool {
        match self {
            Self::Hello | Self::Address | Self::Ready => true,
            Self::Token => known.has_address,
            Self::Pins => known.is_configured,
        }
    }

    /// The step after this one. The last leads to itself.
    #[must_use]
    pub fn next(self, known: Known) -> Self {
        Self::ALL
            .into_iter()
            .skip_while(|step| *step != self)
            .skip(1)
            .find(|step| step.applies(known))
            .unwrap_or(self)
    }

    /// The step before this one. The first leads to itself.
    #[must_use]
    pub fn back(self, known: Known) -> Self {
        Self::ALL
            .into_iter()
            .rev()
            .skip_while(|step| *step != self)
            .skip(1)
            .find(|step| step.applies(known))
            .unwrap_or(self)
    }
}

/// Whether to greet somebody. Not twice, and not anybody who is connected already, however they
/// came to be.
#[must_use]
pub fn is_needed(settings: &AppSettings) -> bool {
    !settings.has_completed_onboarding && !settings.is_configured()
}

/// What to offer first, best first, and how many of each before the others have had a turn. A
/// house with forty lights should not be offered twelve of them and nothing else.
const FIRST_PINS: [(&str, usize); 14] = [
    (domains::LIGHT, 4),
    (domains::CLIMATE, 1),
    (domains::MEDIA_PLAYER, 1),
    (domains::COVER, 1),
    (domains::LOCK, 1),
    (domains::SCENE, 2),
    (domains::FAN, 1),
    (domains::SWITCH, 1),
    (domains::SCRIPT, 1),
    (domains::VACUUM, 1),
    (domains::HUMIDIFIER, 1),
    (domains::WATER_HEATER, 1),
    (domains::INPUT_BOOLEAN, 1),
    (domains::AUTOMATION, 1),
];

/// Chooses at most `limit` things worth pinning first. Leave out whatever is hidden or only a
/// device's own setting before asking; what cannot be used now is left out here.
#[must_use]
pub fn first_pins<'a>(
    house: impl IntoIterator<Item = &'a EntityState>,
    limit: usize,
) -> Vec<String> {
    let mut by_kind: HashMap<&str, Vec<(String, &str)>> = HashMap::new();
    for entity in house {
        if !entity.is_unavailable() {
            by_kind
                .entry(entity.domain())
                .or_default()
                .push((entity.friendly_name().to_lowercase(), &entity.entity_id));
        }
    }
    for found in by_kind.values_mut() {
        found.sort_unstable();
    }
    let ids = |kind: &str, from: usize, count: usize| {
        by_kind
            .get(kind)
            .into_iter()
            .flatten()
            .skip(from)
            .take(count)
            .map(|(_, id)| (*id).to_owned())
    };

    let share = FIRST_PINS
        .iter()
        .flat_map(|&(kind, share)| ids(kind, 0, share));
    let rest = FIRST_PINS
        .iter()
        .flat_map(|&(kind, share)| ids(kind, share, limit));
    share.chain(rest).take(limit).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn known(has_address: bool, is_configured: bool) -> Known {
        Known {
            has_address,
            is_configured,
        }
    }

    #[test]
    fn only_somebody_who_has_never_connected_or_been_greeted_is_greeted() {
        let mut settings = AppSettings::default();
        assert!(is_needed(&settings));
        settings.has_completed_onboarding = true;
        assert!(!is_needed(&settings));
        settings.has_completed_onboarding = false;
        settings.server_url = Some("http://homeassistant.local:8123".to_owned());
        assert!(is_needed(&settings));
        settings.protected_token = Some("blob".to_owned());
        assert!(!is_needed(&settings));
    }

    #[test]
    fn the_way_there_is_the_way_back() {
        let all = known(true, true);
        let mut step = Step::Hello;
        for expected in &Step::ALL[1..] {
            let next = step.next(all);
            assert_eq!(next, *expected);
            assert_eq!(next.back(all), step);
            step = next;
        }
        assert_eq!(Step::Ready.next(all), Step::Ready);
        assert_eq!(Step::Hello.back(all), Step::Hello);
    }

    #[test]
    fn steps_with_nothing_to_work_with_are_passed_by_both_ways() {
        assert_eq!(Step::Address.next(known(false, false)), Step::Ready);
        assert_eq!(Step::Ready.back(known(false, false)), Step::Address);
        assert_eq!(Step::Token.next(known(true, false)), Step::Ready);
        assert_eq!(Step::Ready.back(known(true, false)), Step::Token);
    }

    fn entity(id: &str, state: &str) -> EntityState {
        serde_json::from_value(json!({ "entity_id": id, "state": state })).unwrap()
    }

    #[test]
    fn the_first_pins_are_a_little_of_everything() {
        let mut house: Vec<EntityState> = (0..20)
            .map(|number| entity(&format!("light.lamp_{number:02}"), "off"))
            .collect();
        house.push(entity("sensor.damp", "4"));
        house.push(entity("scene.feast", "unknown"));
        house.push(entity("lock.gate", "locked"));
        house.push(entity("climate.hall", "unavailable"));

        let offered = first_pins(&house, 8);
        assert_eq!(
            offered,
            [
                "light.lamp_00",
                "light.lamp_01",
                "light.lamp_02",
                "light.lamp_03",
                "lock.gate",
                "scene.feast",
                // The others have had their turn.
                "light.lamp_04",
                "light.lamp_05",
            ]
        );
        assert!(first_pins(&[], 8).is_empty());
    }
}

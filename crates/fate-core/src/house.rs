// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A short account of what is on in the house.
//!
//! The first question anybody asks a home dashboard is "did I leave something on".

use std::collections::HashMap;

use fate_ha::{EntityState, domains};

/// Something worth counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivityKind {
    /// Lights.
    Lights,
    /// Switches.
    Switches,
    /// Fans.
    Fans,
    /// Covers.
    Covers,
    /// Media players that are playing.
    Media,
    /// Locks that are unlocked.
    Locks,
}

impl ActivityKind {
    const ALL: [Self; 6] = [
        Self::Lights,
        Self::Switches,
        Self::Fans,
        Self::Covers,
        Self::Media,
        Self::Locks,
    ];

    /// What the count is of.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lights => "Lights on",
            Self::Switches => "Switches on",
            Self::Fans => "Fans running",
            Self::Covers => "Covers open",
            Self::Media => "Media playing",
            Self::Locks => "Doors unlocked",
        }
    }

    /// The kind this entity adds to, if it is doing anything.
    fn of(state: &EntityState) -> Option<Self> {
        let kind = match state.domain() {
            domains::LIGHT => Self::Lights,
            domains::SWITCH => Self::Switches,
            domains::FAN => Self::Fans,
            domains::COVER => Self::Covers,
            domains::MEDIA_PLAYER => return (state.state == "playing").then_some(Self::Media),
            domains::LOCK => Self::Locks,
            _ => return None,
        };
        (state.is_on() && !state.is_unavailable()).then_some(kind)
    }
}

/// How many of one kind are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    /// What is counted.
    pub kind: ActivityKind,
    /// How many. Never 0.
    pub count: usize,
}

/// One room's lights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSummary {
    /// The room.
    pub name: String,
    /// How many are on.
    pub lights_on: usize,
    /// How many there are.
    pub lights_total: usize,
}

impl RoomSummary {
    /// Whether anything is on.
    #[must_use]
    pub const fn is_lit(&self) -> bool {
        self.lights_on > 0
    }

    /// The line under the name.
    #[must_use]
    pub fn detail(&self) -> String {
        match self.lights_on {
            0 => "Dark".to_owned(),
            1 => "1 light on".to_owned(),
            on => format!("{on} lights on"),
        }
    }
}

/// The house at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HouseSummary {
    /// Every room that has lights, lit rooms first.
    pub rooms: Vec<RoomSummary>,
    /// What is on, leaving out what is not.
    pub activity: Vec<Activity>,
}

impl HouseSummary {
    /// Counts everything in one pass. `area_of` is asked only about lights.
    #[must_use]
    pub fn new<'a>(
        states: impl IntoIterator<Item = &'a EntityState>,
        area_of: impl Fn(&EntityState) -> Option<&'a str>,
    ) -> Self {
        let mut counts = [0_usize; ActivityKind::ALL.len()];
        let mut rooms: HashMap<String, RoomSummary> = HashMap::new();

        for state in states {
            let active = ActivityKind::of(state);
            if let Some(kind) = active {
                counts[kind as usize] += 1;
            }

            // Lit or not, so that a room can honestly say "Dark" rather than disappearing.
            if state.domain() == domains::LIGHT
                && !state.is_unavailable()
                && let Some(area) = area_of(state).filter(|area| !area.trim().is_empty())
            {
                let room = rooms
                    .entry(area.to_lowercase())
                    .or_insert_with(|| RoomSummary {
                        name: area.to_owned(),
                        lights_on: 0,
                        lights_total: 0,
                    });
                room.lights_total += 1;
                room.lights_on += usize::from(active.is_some());
            }
        }

        let mut rooms: Vec<(String, RoomSummary)> = rooms.into_iter().collect();
        rooms.sort_by(|(a, one), (b, other)| (!one.is_lit(), a).cmp(&(!other.is_lit(), b)));

        Self {
            rooms: rooms.into_iter().map(|(_, room)| room).collect(),
            activity: ActivityKind::ALL
                .into_iter()
                .zip(counts)
                .filter(|&(_, count)| count > 0)
                .map(|(kind, count)| Activity { kind, count })
                .collect(),
        }
    }

    /// How many of a kind are on.
    #[must_use]
    pub fn count(&self, kind: ActivityKind) -> usize {
        self.activity
            .iter()
            .find(|activity| activity.kind == kind)
            .map_or(0, |activity| activity.count)
    }

    /// The line under the page title. `is_ready` is whether the server has sent its states.
    #[must_use]
    pub fn headline(&self, is_ready: bool) -> String {
        if !is_ready {
            return "Waiting on Home Assistant.".to_owned();
        }
        match self.count(ActivityKind::Lights) {
            0 => "Everything is dark. The house is asleep.".to_owned(),
            1 => "One light still burning.".to_owned(),
            on => format!("{on} lights still burning."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(house: &[(&str, &str, Option<&'static str>)]) -> HouseSummary {
        let states: Vec<EntityState> = house
            .iter()
            .map(|(id, state, _)| EntityState {
                entity_id: (*id).to_owned(),
                state: (*state).to_owned(),
                ..EntityState::default()
            })
            .collect();
        HouseSummary::new(&states, |state| {
            house.iter().find(|(id, ..)| *id == state.entity_id)?.2
        })
    }

    #[test]
    fn lit_rooms_come_first_and_dark_ones_are_still_there() {
        let house = summary(&[
            ("light.a", "off", Some("Cellar")),
            ("light.b", "on", Some("Library")),
            ("light.c", "on", Some("library")),
            ("light.d", "on", Some("Great Hall")),
            ("light.e", "off", Some("Great Hall")),
            ("light.f", "unavailable", Some("Attic")),
            ("light.g", "on", None),
            ("switch.a", "on", Some("Porch")),
        ]);
        let rooms: Vec<_> = house
            .rooms
            .iter()
            .map(|room| (room.name.as_str(), room.detail(), room.lights_total))
            .collect();
        assert_eq!(
            rooms,
            [
                ("Great Hall", "1 light on".to_owned(), 2),
                ("Library", "2 lights on".to_owned(), 2),
                ("Cellar", "Dark".to_owned(), 1),
            ]
        );
        assert_eq!(house.count(ActivityKind::Lights), 4);
    }

    #[test]
    fn only_what_is_happening_is_counted() {
        let house = summary(&[
            ("lock.cellar", "unlocked", None),
            ("media_player.a", "playing", None),
            ("media_player.b", "paused", None),
            ("cover.a", "closed", None),
            ("fan.a", "on", None),
            ("fan.b", "unavailable", None),
        ]);
        let counted: Vec<_> = house
            .activity
            .iter()
            .map(|activity| (activity.kind.label(), activity.count))
            .collect();
        assert_eq!(
            counted,
            [
                ("Fans running", 1),
                ("Media playing", 1),
                ("Doors unlocked", 1)
            ]
        );
    }

    #[test]
    fn the_headline_answers_did_i_leave_something_on() {
        let dark = summary(&[("light.a", "off", None)]);
        assert_eq!(dark.headline(false), "Waiting on Home Assistant.");
        assert_eq!(
            dark.headline(true),
            "Everything is dark. The house is asleep."
        );
        let one = summary(&[("light.a", "on", None)]);
        assert_eq!(one.headline(true), "One light still burning.");
        let two = summary(&[("light.a", "on", None), ("light.b", "on", None)]);
        assert_eq!(two.headline(true), "2 lights still burning.");
    }
}

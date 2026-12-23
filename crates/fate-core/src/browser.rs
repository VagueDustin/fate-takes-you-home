// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The entity browser: which entities to list, under what heading, and in what order.

use std::collections::HashMap;
use std::sync::Arc;

use fate_ha::{EntityState, RegistryEntry, domains, humanise};

use crate::settings::EntityGrouping;

/// The heading for entities without a room or floor. Always last.
const UNASSIGNED: &str = "Unassigned";

/// The heading when nothing is grouped.
const ALL_ENTITIES: &str = "All entities";

/// One entity as the browser knows it, with its search text worked out in advance.
#[derive(Debug, Clone)]
pub struct BrowserEntry {
    entity_id: Arc<str>,
    area: Option<String>,
    floor: Option<String>,
    is_unavailable: bool,
    is_auxiliary: bool,
    /// Name, id and room in lower case, a line each: whatever is typed cannot span two of them.
    key: String,
    name_length: usize,
}

impl BrowserEntry {
    /// Takes in one entity. `None` for one that is never listed: disabled, hidden, or of a kind
    /// this app does not show.
    #[must_use]
    pub fn new(
        state: &EntityState,
        entry: Option<&RegistryEntry>,
        area: Option<&str>,
        floor: Option<&str>,
    ) -> Option<Self> {
        let left_out = entry.is_some_and(|entry| {
            entry.is_hidden()
                || entry
                    .disabled_by
                    .as_deref()
                    .is_some_and(|by| !by.is_empty())
        });
        if left_out || !domains::is_supported(state.domain()) {
            return None;
        }

        let name = state.friendly_name().to_lowercase().replace('\n', " ");
        let key = format!(
            "{name}\n{}\n{}",
            state.entity_id.to_lowercase(),
            area.unwrap_or_default().to_lowercase()
        );
        Some(Self {
            entity_id: state.entity_id.as_str().into(),
            area: area.map(str::to_owned),
            floor: floor.map(str::to_owned),
            is_unavailable: state.is_unavailable(),
            is_auxiliary: entry.is_some_and(RegistryEntry::is_auxiliary),
            name_length: name.len(),
            key,
        })
    }

    fn name(&self) -> &str {
        &self.key[..self.name_length]
    }

    fn heading(&self, grouping: EntityGrouping) -> &str {
        match grouping {
            EntityGrouping::Area => self.area.as_deref().unwrap_or(UNASSIGNED),
            EntityGrouping::Floor => self.floor.as_deref().unwrap_or(UNASSIGNED),
            EntityGrouping::Domain => self.entity_id.split('.').next().unwrap_or_default(),
            EntityGrouping::None => ALL_ENTITIES,
        }
    }
}

/// How well an entity matches what was typed, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    NameStarts,
    WordStarts,
    NameContains,
    Elsewhere,
}

/// What was typed, ready to compare.
struct Search {
    text: String,
}

impl Search {
    /// `None` when nothing was typed.
    fn new(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        (!text.is_empty()).then_some(Self { text })
    }

    /// Every word has to be somewhere, though not all in the same place: "library lamp" finds
    /// the lamp that was never named after the room it is in.
    fn rank(&self, entry: &BrowserEntry) -> Option<Rank> {
        if !self
            .text
            .split_whitespace()
            .all(|word| entry.key.contains(word))
        {
            return None;
        }
        let name = entry.name();
        Some(if name.starts_with(&self.text) {
            Rank::NameStarts
        } else if name
            .match_indices(&self.text)
            .any(|(at, _)| name[..at].ends_with(' '))
        {
            Rank::WordStarts
        } else if name.contains(&self.text) {
            Rank::NameContains
        } else {
            Rank::Elsewhere
        })
    }
}

/// What to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserQuery<'a> {
    /// What was typed.
    pub text: &'a str,
    /// What the headings are.
    pub grouping: EntityGrouping,
    /// List entities that cannot be reached.
    pub show_unavailable: bool,
    /// List configuration and diagnostic entities.
    pub show_auxiliary: bool,
}

/// One heading and what is under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserGroup {
    /// The heading.
    pub title: String,
    /// The entities, in order.
    pub entity_ids: Vec<Arc<str>>,
}

impl BrowserGroup {
    /// How many entities are under the heading.
    #[must_use]
    pub fn count(&self) -> usize {
        self.entity_ids.len()
    }
}

/// The answer to one query.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrowserResult {
    /// The groups, in order.
    pub groups: Vec<BrowserGroup>,
    /// How many entities there were to search.
    pub total: usize,
    /// How many matched.
    pub matched: usize,
}

/// Everything there is to browse.
///
/// Built when the shape of the house changes, and then asked on every keystroke: the lower-casing
/// and the sorting by name are done once, here.
#[derive(Debug, Clone, Default)]
pub struct Browser {
    /// By name, then by id.
    entries: Vec<BrowserEntry>,
}

impl Browser {
    /// Takes in the house.
    #[must_use]
    pub fn new(entries: impl IntoIterator<Item = BrowserEntry>) -> Self {
        let mut entries: Vec<BrowserEntry> = entries.into_iter().collect();
        entries.sort_unstable_by(|a, b| (a.name(), &a.entity_id).cmp(&(b.name(), &b.entity_id)));
        Self { entries }
    }

    /// Lists what a query asks for.
    ///
    /// Headings are alphabetical, or while searching, best match first; entities without a room
    /// or floor are always last. Under a heading the best matches come first, then by name.
    #[must_use]
    pub fn query(&self, query: &BrowserQuery<'_>) -> BrowserResult {
        struct Group<'a> {
            heading: &'a str,
            best: Rank,
            members: Vec<(Rank, &'a BrowserEntry)>,
        }

        let search = Search::new(query.text);
        let mut total = 0;
        let mut matched = 0;
        let mut groups: Vec<Group<'_>> = Vec::new();
        let mut by_heading: HashMap<&str, usize> = HashMap::new();

        for entry in &self.entries {
            if (entry.is_unavailable && !query.show_unavailable)
                || (entry.is_auxiliary && !query.show_auxiliary)
            {
                continue;
            }
            total += 1;

            let rank = match &search {
                None => Rank::NameStarts,
                Some(search) => match search.rank(entry) {
                    Some(rank) => rank,
                    None => continue,
                },
            };
            matched += 1;

            let heading = entry.heading(query.grouping);
            let index = *by_heading.entry(heading).or_insert_with(|| {
                groups.push(Group {
                    heading,
                    best: rank,
                    members: Vec::new(),
                });
                groups.len() - 1
            });
            let group = &mut groups[index];
            group.best = group.best.min(rank);
            group.members.push((rank, entry));
        }

        groups.sort_by_cached_key(|group| {
            (
                group.heading == UNASSIGNED,
                group.best,
                group.heading.to_lowercase(),
            )
        });

        BrowserResult {
            groups: groups
                .into_iter()
                .map(|mut group| {
                    // Stable, so that equal ranks stay in the order of their names.
                    group.members.sort_by_key(|(rank, _)| *rank);
                    BrowserGroup {
                        title: match query.grouping {
                            EntityGrouping::Domain => humanise(group.heading),
                            _ => group.heading.to_owned(),
                        },
                        entity_ids: group
                            .members
                            .into_iter()
                            .map(|(_, entry)| Arc::clone(&entry.entity_id))
                            .collect(),
                    }
                })
                .collect(),
            total,
            matched,
        }
    }
}

/// Explains an empty list without making anybody guess which filter did it.
#[must_use]
pub fn empty_message(is_ready: bool, total: usize, query: &BrowserQuery<'_>) -> String {
    let typed = query.text.trim();
    if !is_ready {
        "Waiting for Home Assistant to send its entity list.".to_owned()
    } else if total == 0 && query.show_unavailable {
        "Home Assistant has not reported any entities this app can control.".to_owned()
    } else if typed.is_empty() {
        "Everything is filtered out. Try showing unavailable entities.".to_owned()
    } else if query.show_unavailable {
        format!("Nothing matches “{typed}”.")
    } else {
        format!("Nothing matches “{typed}”. Unavailable entities are hidden.")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const EVERYTHING: BrowserQuery<'_> = BrowserQuery {
        text: "",
        grouping: EntityGrouping::Area,
        show_unavailable: true,
        show_auxiliary: true,
    };

    fn state(id: &str, name: &str, value: &str) -> EntityState {
        serde_json::from_value(json!({
            "entity_id": id, "state": value, "attributes": { "friendly_name": name },
        }))
        .unwrap()
    }

    fn house() -> Browser {
        let diagnostic = RegistryEntry {
            entity_category: Some("diagnostic".to_owned()),
            ..RegistryEntry::default()
        };
        Browser::new(
            [
                (
                    state("light.b", "Desk lamp", "on"),
                    None,
                    Some("Library"),
                    Some("Upper"),
                ),
                (
                    state("light.a", "Arch", "off"),
                    None,
                    Some("Library"),
                    Some("Upper"),
                ),
                (
                    state("light.c", "Long Table", "on"),
                    None,
                    Some("great hall"),
                    Some("Ground"),
                ),
                (
                    state("switch.d", "Table lamp", "off"),
                    None,
                    Some("Cellar"),
                    None,
                ),
                (state("light.e", "Lost", "unavailable"), None, None, None),
                (
                    state("sensor.f", "Signal", "4"),
                    Some(&diagnostic),
                    Some("Cellar"),
                    None,
                ),
            ]
            .iter()
            .filter_map(|(state, entry, area, floor)| {
                BrowserEntry::new(state, *entry, *area, *floor)
            }),
        )
    }

    fn listed(query: &BrowserQuery<'_>) -> Vec<(String, Vec<String>)> {
        house()
            .query(query)
            .groups
            .into_iter()
            .map(|group| {
                let ids = group.entity_ids.iter().map(ToString::to_string).collect();
                (group.title, ids)
            })
            .collect()
    }

    fn titles(query: &BrowserQuery<'_>) -> Vec<String> {
        listed(query).into_iter().map(|(title, _)| title).collect()
    }

    #[test]
    fn rooms_are_alphabetical_with_the_unassigned_last() {
        let groups = listed(&EVERYTHING);
        assert_eq!(
            titles(&EVERYTHING),
            ["Cellar", "great hall", "Library", "Unassigned"]
        );
        assert_eq!(groups[2].1, ["light.a", "light.b"]);
    }

    #[test]
    fn the_headings_can_be_kinds_floors_or_nothing() {
        let by = |grouping| {
            titles(&BrowserQuery {
                grouping,
                ..EVERYTHING
            })
        };
        assert_eq!(by(EntityGrouping::Domain), ["Light", "Sensor", "Switch"]);
        assert_eq!(by(EntityGrouping::Floor), ["Ground", "Upper", "Unassigned"]);
        assert_eq!(by(EntityGrouping::None), ["All entities"]);
    }

    #[test]
    fn the_filters_leave_out_what_they_say() {
        let result = house().query(&BrowserQuery {
            show_unavailable: false,
            show_auxiliary: false,
            ..EVERYTHING
        });
        assert_eq!((result.total, result.matched), (4, 4));
        assert_eq!(result.groups[0].count(), 1);
    }

    #[test]
    fn hidden_disabled_and_unsupported_entities_are_never_listed() {
        let by = |field: &str| {
            serde_json::from_value::<RegistryEntry>(json!({ field: "user" })).unwrap()
        };
        let light = state("light.a", "Arch", "on");
        assert!(BrowserEntry::new(&light, Some(&by("hidden_by")), None, None).is_none());
        assert!(BrowserEntry::new(&light, Some(&by("disabled_by")), None, None).is_none());
        assert!(BrowserEntry::new(&state("zone.home", "Home", "1"), None, None, None).is_none());
    }

    #[test]
    fn a_search_finds_names_ids_and_rooms_and_puts_the_best_first() {
        let search = |text| {
            listed(&BrowserQuery {
                text,
                grouping: EntityGrouping::None,
                ..EVERYTHING
            })
            .pop()
            .map(|(_, ids)| ids)
            .unwrap_or_default()
        };
        // Starts with it, then has a word that does.
        assert_eq!(search("TABLE"), ["switch.d", "light.c"]);
        assert_eq!(search("  library "), ["light.a", "light.b"]);
        assert_eq!(search("light.c"), ["light.c"]);
        assert_eq!(search("library lamp"), ["light.b"]);
        assert!(search("dragon").is_empty());
    }

    #[test]
    fn the_room_with_the_best_match_comes_first_while_searching() {
        let query = BrowserQuery {
            text: "long",
            ..EVERYTHING
        };
        assert_eq!(titles(&query), ["great hall"]);
        let query = BrowserQuery {
            text: "a",
            ..EVERYTHING
        };
        assert_eq!(titles(&query), ["Library", "Cellar", "great hall"]);
    }

    #[test]
    fn an_empty_list_says_which_filter_did_it() {
        let hidden = BrowserQuery {
            show_unavailable: false,
            ..EVERYTHING
        };
        assert!(empty_message(false, 0, &EVERYTHING).starts_with("Waiting"));
        assert!(empty_message(true, 0, &EVERYTHING).contains("not reported any"));
        assert!(empty_message(true, 0, &hidden).starts_with("Everything is filtered out"));
        let typed = BrowserQuery {
            text: " dragon ",
            ..hidden
        };
        assert_eq!(
            empty_message(true, 9, &typed),
            "Nothing matches “dragon”. Unavailable entities are hidden."
        );
    }
}

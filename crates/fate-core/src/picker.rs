// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Choosing an entity from a list: what to offer, and in what order.

use fate_ha::EntityState;

/// Something that could be offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// The entity.
    pub entity_id: &'a str,
    /// Its name.
    pub name: String,
    /// The room it is in.
    pub area: Option<&'a str>,
}

impl<'a> Candidate<'a> {
    /// An entity, and the room it is in.
    #[must_use]
    pub fn new(entity: &'a EntityState, area: Option<&'a str>) -> Self {
        Self {
            entity_id: &entity.entity_id,
            name: entity.friendly_name(),
            area,
        }
    }
}

/// Something offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The entity.
    pub entity_id: String,
    /// Its name.
    pub name: String,
    /// Where it is, and its id.
    pub detail: String,
}

/// Chooses and orders at most `limit` suggestions, leaving out what is already chosen.
///
/// With nothing typed everything is offered room by room, so that the list is something to browse
/// rather than a blank box to guess at. Once something is typed it matches a name, an id or a
/// room, and names that start with it come first: "po" should find the power strip before the
/// teapot.
#[must_use]
pub fn suggest<'a>(
    candidates: impl IntoIterator<Item = Candidate<'a>>,
    already_chosen: &[String],
    query: &str,
    limit: usize,
) -> Vec<Suggestion> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<_> = candidates
        .into_iter()
        .filter(|candidate| {
            !already_chosen
                .iter()
                .any(|id| id.eq_ignore_ascii_case(candidate.entity_id))
        })
        .filter_map(|candidate| {
            let name = candidate.name.to_lowercase();
            let area = candidate.area.map(str::to_lowercase);
            let order = if query.is_empty() {
                // Without a room goes last, rather than first where an empty name would sort.
                (area.is_none(), area.unwrap_or_default(), name)
            } else {
                let matches = name.contains(&query)
                    || candidate.entity_id.to_ascii_lowercase().contains(&query)
                    || area.is_some_and(|area| area.contains(&query));
                if !matches {
                    return None;
                }
                (!name.starts_with(&query), String::new(), name)
            };
            Some((order, candidate))
        })
        .collect();

    // The id settles ties, so that the list does not reshuffle between keystrokes.
    found.sort_by(|(a, one), (b, other)| (a, one.entity_id).cmp(&(b, other.entity_id)));
    found
        .into_iter()
        .take(limit)
        .map(|(_, candidate)| Suggestion {
            detail: match candidate.area {
                Some(area) => format!("{area} · {}", candidate.entity_id),
                None => candidate.entity_id.to_owned(),
            },
            entity_id: candidate.entity_id.to_owned(),
            name: candidate.name,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(chosen: &[&str], query: &str, limit: usize) -> Vec<Suggestion> {
        let house = [
            ("switch.garage_plug", "Garage plug", None),
            ("light.shelf_strip", "Shelf strip", Some("Library")),
            ("light.desk_lamp", "Desk lamp", Some("Library")),
            ("switch.kettle_plug", "Kettle plug", Some("Cellar")),
            ("switch.power_strip", "Power strip", Some("Great Hall")),
            ("switch.teapot_warmer", "Teapot warmer", Some("Great Hall")),
        ]
        .map(|(entity_id, name, area)| Candidate {
            entity_id,
            name: name.to_owned(),
            area,
        });
        let chosen: Vec<String> = chosen.iter().map(|&id| id.to_owned()).collect();
        suggest(house, &chosen, query, limit)
    }

    fn names(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn with_nothing_typed_every_device_is_offered_room_by_room() {
        assert_eq!(
            names(&offered(&[], "", 50)),
            [
                "Kettle plug",
                "Power strip",
                "Teapot warmer",
                "Desk lamp",
                "Shelf strip",
                "Garage plug"
            ]
        );
    }

    #[test]
    fn devices_already_chosen_are_not_offered_again() {
        assert!(!names(&offered(&["LIGHT.DESK_LAMP"], "", 50)).contains(&"Desk lamp"));
    }

    #[test]
    fn names_that_start_with_the_query_come_first() {
        assert_eq!(
            names(&offered(&[], "po", 50)),
            ["Power strip", "Teapot warmer"]
        );
    }

    #[test]
    fn typing_a_room_finds_what_is_in_it() {
        assert_eq!(
            names(&offered(&[], "library", 50)),
            ["Desk lamp", "Shelf strip"]
        );
    }

    #[test]
    fn the_list_is_capped() {
        assert_eq!(offered(&[], "  ", 2).len(), 2);
    }

    #[test]
    fn each_suggestion_says_where_it_is() {
        let all = offered(&[], "", 50);
        assert_eq!(all[0].detail, "Cellar · switch.kettle_plug");
        assert_eq!(all[5].detail, "switch.garage_plug");
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Every tile on show, and the models the windows draw them from.
//!
//! One entity has one state machine however many places it is shown in, so dragging a lamp in the
//! panel moves the same lamp on the home page.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use fate_core::AppSettings;
use fate_core::browser::BrowserGroup;
use fate_core::tile::{Tile, TileKind, TileView};
use fate_ha::{EntityState, Hub, ServiceCall, domains, humanise};
use slint::{Model, ModelRc, SharedString, VecModel};

use crate::controls::level_name;
use crate::glyphs;
use crate::paint::px;
use crate::ui::{EntityRow, TileData, WidgetData};
use crate::widgets;

/// Where one tile of the browser is.
struct Spot {
    row: ModelRc<TileData>,
    index: usize,
}

/// One line of the browser, for telling whether it has changed.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Heading(String, usize),
    Tiles(Vec<String>),
}

/// More rows than this added or taken away and the list is simply built again, as for a new search.
/// Rows that merely changed do not count: one entity less in a big room moves every tile after it.
const WHOLESALE: usize = 48;

/// The tiles and their models.
pub(crate) struct Board {
    tiles: HashMap<String, Tile>,
    /// Tiles with something still to happen: a drag to send, or a guess to give up on.
    restless: HashSet<String>,
    pinned_ids: Vec<String>,
    pinned: Rc<VecModel<TileData>>,
    rows: Rc<VecModel<EntityRow>>,
    /// What `rows` was built from.
    plan: Vec<Line>,
    spots: HashMap<String, Spot>,
    /// The widgets of each window.
    widgets: Vec<Rc<VecModel<WidgetData>>>,
}

impl Board {
    pub(crate) fn new() -> Self {
        Self {
            tiles: HashMap::new(),
            restless: HashSet::new(),
            pinned_ids: Vec::new(),
            pinned: Rc::default(),
            rows: Rc::default(),
            plan: Vec::new(),
            spots: HashMap::new(),
            widgets: Vec::new(),
        }
    }

    /// Keeps the devices on these widgets up to date with the rest.
    pub(crate) fn also_show(&mut self, widgets: Rc<VecModel<WidgetData>>) {
        self.widgets.push(widgets);
    }

    /// Whether there is no house to show yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub(crate) fn pinned(&self) -> ModelRc<TileData> {
        self.pinned.clone().into()
    }

    pub(crate) fn rows(&self) -> ModelRc<EntityRow> {
        self.rows.clone().into()
    }

    /// How many devices there are.
    pub(crate) fn len(&self) -> usize {
        self.tiles.len()
    }

    pub(crate) fn tile(&self, id: &str) -> Option<&Tile> {
        self.tiles.get(id)
    }

    /// Takes in the whole house, keeping the state machine of every entity already known.
    pub(crate) fn reload(&mut self, hub: &Hub, settings: &AppSettings) {
        let states = hub.states();
        let known: HashSet<&str> = states
            .iter()
            .map(|state| state.entity_id.as_str())
            .collect();
        self.tiles.retain(|id, _| known.contains(id.as_str()));
        self.restless.retain(|id| known.contains(id.as_str()));
        for state in &states {
            self.take_in(state, hub, settings);
        }
        self.arrange_pins(settings);
    }

    /// Takes in one entity. Returns whether it was not known before.
    pub(crate) fn take_in(
        &mut self,
        state: &EntityState,
        hub: &Hub,
        settings: &AppSettings,
    ) -> bool {
        if !domains::is_supported(state.domain()) {
            return false;
        }
        let id = state.entity_id.as_str();
        let area = hub.area_for(id).map(|area| area.name);
        if let Some(tile) = self.tiles.get_mut(id) {
            tile.update(state.clone());
            tile.set_area(area);
            return false;
        }
        let label = settings.pin_label(id).map(str::to_owned);
        self.tiles
            .insert(id.to_owned(), Tile::new(state.clone(), label, area));
        true
    }

    /// Forgets an entity the server no longer has.
    pub(crate) fn remove(&mut self, id: &str) {
        self.tiles.remove(id);
        self.restless.remove(id);
    }

    /// Rebuilds the pinned tiles, in the user's order.
    pub(crate) fn arrange_pins(&mut self, settings: &AppSettings) {
        self.pinned_ids = settings
            .pinned
            .iter()
            .map(|pin| pin.entity_id.clone())
            .filter(|id| self.tiles.contains_key(id))
            .collect();
        let now = Instant::now();
        let data: Vec<TileData> = self
            .pinned_ids
            .iter()
            .filter_map(|id| self.data(id, now))
            .collect();
        rearrange(&self.pinned, data, |tile| &tile.id);
    }

    /// Lays the browser's groups out as headings and rows of `columns` tiles.
    ///
    /// Rows that have not changed are left standing. Built again, a slider being dragged would let
    /// go of the pointer and the keyboard would lose its place, and all because some sensor
    /// elsewhere went quiet.
    pub(crate) fn arrange_rows(&mut self, groups: &[BrowserGroup], columns: usize) {
        let mut plan = Vec::new();
        for group in groups {
            plan.push(Line::Heading(heading(&group.title), group.count()));
            for ids in group.entity_ids.chunks(columns.max(1)) {
                let ids = ids.iter().map(|id| AsRef::<str>::as_ref(id).to_owned());
                plan.push(Line::Tiles(
                    ids.filter(|id| self.tiles.contains_key(id)).collect(),
                ));
            }
        }

        // Whatever was added or taken away is somewhere between what the two still share at either
        // end. In between, a line is left alone when its neighbour merely changed its count.
        let shared = self.plan.len().min(plan.len());
        let head = (0..shared)
            .take_while(|&index| self.plan[index] == plan[index])
            .count();
        let tail = (0..shared - head)
            .take_while(|&back| {
                self.plan[self.plan.len() - 1 - back] == plan[plan.len() - 1 - back]
            })
            .count();
        let (old_end, new_end) = (self.plan.len() - tail, plan.len() - tail);
        let is_kept = |index: usize| {
            index < head || index >= new_end || index < old_end && self.plan[index] == plan[index]
        };

        let now = Instant::now();
        let changed: Vec<usize> = (0..plan.len()).filter(|&index| !is_kept(index)).collect();
        let kept: Vec<usize> = (0..plan.len()).filter(|&index| is_kept(index)).collect();
        if new_end.abs_diff(old_end) > WHOLESALE {
            let rows: Vec<EntityRow> = plan.iter().map(|line| self.row(line, now)).collect();
            self.rows.set_vec(rows);
        } else {
            for index in (new_end..old_end).rev() {
                self.rows.remove(index);
            }
            for index in changed {
                let row = self.row(&plan[index], now);
                if index < old_end {
                    self.rows.set_row_data(index, row);
                } else {
                    self.rows.insert(index, row);
                }
            }
        }
        self.plan = plan;

        self.spots.clear();
        for (line, row) in self.plan.iter().zip(self.rows.iter()) {
            let Line::Tiles(ids) = line else { continue };
            for (index, id) in ids.iter().enumerate() {
                let row = row.tiles.clone();
                self.spots.insert(id.clone(), Spot { row, index });
            }
        }
        // What was left standing may still have news.
        for index in kept {
            let Line::Tiles(ids) = &self.plan[index] else {
                continue;
            };
            for id in ids {
                if let (Some(spot), Some(data)) = (self.spots.get(id), self.data(id, now)) {
                    set(&spot.row, spot.index, &data);
                }
            }
        }
    }

    fn row(&self, line: &Line, now: Instant) -> EntityRow {
        match line {
            Line::Heading(title, count) => EntityRow {
                header: true,
                title: title.as_str().into(),
                count: count.to_string().into(),
                tiles: ModelRc::default(),
            },
            Line::Tiles(ids) => {
                let tiles: Vec<TileData> = ids.iter().filter_map(|id| self.data(id, now)).collect();
                EntityRow {
                    tiles: ModelRc::new(VecModel::from(tiles)),
                    ..EntityRow::default()
                }
            }
        }
    }

    /// Draws an entity again wherever it is on show.
    pub(crate) fn refresh(&mut self, id: &str) {
        let now = Instant::now();
        let Some(tile) = self.tiles.get(id) else {
            return;
        };
        if tile.next_wake(now).is_some() {
            self.restless.insert(id.to_owned());
        } else {
            self.restless.remove(id);
        }
        let Some(data) = self.data(id, now) else {
            return;
        };
        if let Some(index) = self.pinned_ids.iter().position(|pinned| pinned == id) {
            set(&*self.pinned, index, &data);
        }
        if let Some(spot) = self.spots.get(id) {
            set(&spot.row, spot.index, &data);
        }
        for widgets in &self.widgets {
            widgets::refresh(widgets, &data);
        }
    }

    /// What to draw for an entity now.
    pub(crate) fn data(&self, id: &str, now: Instant) -> Option<TileData> {
        let tile = self.tiles.get(id)?;
        Some(to_data(
            tile,
            &tile.view(now),
            self.pinned_ids.iter().any(|pinned| pinned == id),
        ))
    }

    pub(crate) fn view(&self, id: &str) -> Option<TileView> {
        self.tiles.get(id).map(|tile| tile.view(Instant::now()))
    }

    /// Changes one tile and draws it again.
    pub(crate) fn change<R>(&mut self, id: &str, change: impl FnOnce(&mut Tile) -> R) -> Option<R> {
        let result = change(self.tiles.get_mut(id)?);
        self.refresh(id);
        Some(result)
    }

    /// When something next needs doing.
    pub(crate) fn next_wake(&self) -> Option<Instant> {
        let now = Instant::now();
        self.restless
            .iter()
            .filter_map(|id| self.tiles.get(id)?.next_wake(now))
            .min()
    }

    /// Does whatever has come due, and returns the calls to send.
    pub(crate) fn wake(&mut self) -> Vec<(String, ServiceCall)> {
        let now = Instant::now();
        let restless: Vec<String> = self.restless.iter().cloned().collect();
        let mut calls = Vec::new();
        for id in restless {
            if let Some(call) = self.change(&id, |tile| tile.poll(now)).flatten() {
                calls.push((id, call));
            }
        }
        calls
    }
}

/// The browser groups by the domain as Home Assistant spells it, which is not a heading.
fn heading(title: &str) -> String {
    if title.contains('_') || title.starts_with(char::is_lowercase) {
        humanise(title)
    } else {
        title.to_owned()
    }
}

/// Swaps a model's rows, in place where the same things are still in the same order: what stays put
/// should not be built again, losing the press or the keyboard focus it had.
pub(crate) fn replace<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    data: Vec<T>,
    id: impl Fn(&T) -> &SharedString,
) {
    let same = model.row_count() == data.len()
        && model
            .iter()
            .zip(&data)
            .all(|(old, new)| id(&old) == id(new));
    if same {
        for (index, data) in data.iter().enumerate() {
            set(model, index, data);
        }
    } else {
        model.set_vec(data);
    }
}

/// Brings a model's rows into line with a list that has gained, lost or moved some, without building
/// again what is in both.
///
/// A row that moved is not taken out and put back: the rows stand still and hand their contents on.
fn rearrange<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    data: Vec<T>,
    id: impl Fn(&T) -> &SharedString,
) {
    for index in (0..model.row_count()).rev() {
        let kept = model
            .row_data(index)
            .is_some_and(|old| data.iter().any(|new| id(new) == id(&old)));
        if !kept {
            model.remove(index);
        }
    }
    let here: HashSet<SharedString> = model.iter().map(|row| id(&row).clone()).collect();
    for (index, row) in data.iter().enumerate() {
        if !here.contains(id(row)) {
            model.insert(index.min(model.row_count()), row.clone());
        }
    }
    for (index, row) in data.iter().enumerate() {
        set(model, index, row);
    }
}

pub(crate) fn set<T: Clone + PartialEq>(model: &impl Model<Data = T>, index: usize, data: &T) {
    if model.row_data(index).is_some_and(|old| old != *data) {
        model.set_row_data(index, data.clone());
    }
}

fn to_data(tile: &Tile, view: &TileView, pinned: bool) -> TileData {
    let momentary = view.kind == TileKind::Momentary;
    TileData {
        id: view.entity_id.as_str().into(),
        name: view.name.as_str().into(),
        place: view.area.as_str().into(),
        state: view.state_text.as_str().into(),
        glyph: glyphs::path(view.glyph).into(),
        on: view.is_on,
        unavailable: view.is_unavailable,
        busy: view.is_busy,
        interactive: view.kind != TileKind::Readout,
        momentary,
        slider: view.slider.is_some(),
        level: view.slider.map_or(0.0, |(_, value)| px(value)),
        level_name: level_name(view).into(),
        pinned,
        error: view.error.as_deref().unwrap_or_default().into(),
        verb: verb(view),
        // The sheet is where a pin is named and told how to behave.
        // Anything that can be pressed can be set to ask first, which is done in its sheet.
        more: pinned
            || view.slider.is_some()
            || !tile.secondary().is_empty()
            || is_numeric(tile)
            || view.kind != TileKind::Readout,
    }
}

/// Whether the entity has a history worth drawing.
pub(crate) fn is_numeric(tile: &Tile) -> bool {
    let entity = tile.entity();
    entity.domain() == domains::SENSOR && fate_ha::parse_finite(&entity.state).is_some()
}

/// What a press does now, in the words of the thing being pressed.
fn verb(view: &TileView) -> SharedString {
    match (view.domain.as_str(), view.is_on) {
        // A lock counts as on while it is open, because that is the state worth noticing.
        (domains::LOCK, true) => "Lock",
        (domains::LOCK, false) => "Unlock",
        (domains::COVER | domains::VALVE, true) => "Close",
        (domains::COVER | domains::VALVE, false) => "Open",
        (domains::SCENE, _) => "Set the scene",
        (domains::BUTTON | domains::INPUT_BUTTON, _) => "Press",
        _ if view.kind == TileKind::Momentary => "Run now",
        (_, true) => "Turn off",
        (_, false) => "Turn on",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(ids: &[&str]) -> Board {
        let mut board = Board::new();
        for id in ids {
            let state: EntityState =
                serde_json::from_value(serde_json::json!({ "entity_id": id, "state": "off" }))
                    .unwrap();
            board
                .tiles
                .insert((*id).to_owned(), Tile::new(state, None, None));
        }
        board
    }

    fn arrange(board: &mut Board, lines: &[(&str, &[&str])]) {
        let groups: Vec<BrowserGroup> = lines
            .iter()
            .map(|(title, ids)| BrowserGroup {
                title: (*title).to_owned(),
                entity_ids: ids.iter().map(|id| (*id).into()).collect(),
            })
            .collect();
        board.arrange_rows(&groups, 2);
    }

    /// Every row as text, read back from what the window is given.
    fn shown(board: &Board) -> Vec<String> {
        board
            .rows
            .iter()
            .map(|row| {
                if row.header {
                    return format!("{} {}", row.title, row.count);
                }
                let ids: Vec<String> = row.tiles.iter().map(|tile| tile.id.to_string()).collect();
                ids.join(" ")
            })
            .collect()
    }

    #[test]
    fn a_list_that_gains_loses_and_moves_rows_ends_up_as_asked() {
        let rows = |names: &str| -> Vec<SharedString> {
            names.chars().map(|name| name.to_string().into()).collect()
        };
        let model = VecModel::from(Vec::<SharedString>::new());
        for step in ["abc", "abcd", "dabc", "dxac", "c", "", "ba", "yabz"] {
            rearrange(&model, rows(step), |row| row);
            assert_eq!(model.iter().collect::<Vec<_>>(), rows(step), "{step}");
        }
    }

    #[test]
    fn a_scene_has_a_sheet_worth_opening_because_it_can_be_made_to_ask() {
        let mut board = board(&["scene.feast"]);
        let more = |board: &Board| board.data("scene.feast", Instant::now()).unwrap().more;
        assert!(more(&board));
        let mut settings = AppSettings::default();
        settings.set_pinned("scene.feast", true);
        board.arrange_pins(&settings);
        assert!(more(&board));
    }

    #[test]
    fn a_row_that_has_not_changed_is_never_built_again() {
        let ids = ["light.a", "light.b", "light.c", "light.d", "light.e"];
        let mut board = board(&ids);
        arrange(
            &mut board,
            &[
                ("Hall", &["light.a", "light.b"]),
                ("Yard", &["light.c", "light.d"]),
            ],
        );
        let first = board.rows.row_data(1).unwrap().tiles;
        let last = board.rows.row_data(3).unwrap().tiles;

        let steps: [&[(&str, &[&str])]; 5] = [
            &[
                ("Hall", &["light.a", "light.b"]),
                ("Yard", &["light.c", "light.d"]),
            ],
            &[
                ("Hall", &["light.a", "light.b", "light.e"]),
                ("Yard", &["light.c", "light.d"]),
            ],
            &[
                ("Hall", &["light.a", "light.b"]),
                ("Pond", &["light.e"]),
                ("Yard", &["light.c", "light.d"]),
            ],
            &[
                ("Hall", &["light.a", "light.b"]),
                ("Yard", &["light.c", "light.d"]),
            ],
            &[
                ("Hall", &["light.a", "light.b"]),
                ("Moat", &["light.c", "light.d"]),
            ],
        ];
        for step in steps {
            arrange(&mut board, step);
            let expected: Vec<String> = step
                .iter()
                .flat_map(|(title, ids)| {
                    std::iter::once(format!("{title} {}", ids.len()))
                        .chain(ids.chunks(2).map(|ids| ids.join(" ")))
                })
                .collect();
            assert_eq!(shown(&board), expected);
            // The same model is what makes Slint keep the same tiles.
            assert!(board.rows.row_data(1).unwrap().tiles == first);
            let end = board.rows.row_count() - 1;
            assert!(board.rows.row_data(end).unwrap().tiles == last);
            assert_eq!(board.spots["light.d"].index, 1);
        }
    }
}

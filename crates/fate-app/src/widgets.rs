// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the windows draw for a widget, and keeping their lists of them in step with the layout.

use fate_core::AppSettings;
use fate_core::layout::{GridCell, WidgetKind, WidgetSpec};
use slint::{Model, SharedString, VecModel};

use crate::board::{Board, set};
use crate::ui::{TileData, WidgetData, WidgetSort};

/// The id a widget's device has on the board.
pub(crate) fn device(spec: &WidgetSpec) -> Option<String> {
    spec.entity_id.as_deref().map(str::to_ascii_lowercase)
}

/// The name a widget would have without one of its own.
pub(crate) fn default_name(spec: &WidgetSpec, board: &Board, settings: &AppSettings) -> String {
    match spec.kind {
        WidgetKind::Rooms => "Rooms".to_owned(),
        WidgetKind::Activity => "Activity".to_owned(),
        WidgetKind::QuickAction if spec.is_all_lights_off() => "All lights off".to_owned(),
        WidgetKind::Tile | WidgetKind::QuickAction | WidgetKind::Sparkline => {
            let Some(id) = device(spec) else {
                return "No device".to_owned();
            };
            board
                .view(&id)
                .map(|view| view.name)
                .or_else(|| settings.pin_label(&id).map(str::to_owned))
                .unwrap_or(id)
        }
    }
}

/// What to draw for a widget at `cell`.
pub(crate) fn draw(
    spec: &WidgetSpec,
    cell: GridCell,
    board: &Board,
    settings: &AppSettings,
) -> WidgetData {
    let own = spec.label.as_deref().map(str::trim).unwrap_or_default();
    let name: SharedString = if own.is_empty() || !spec.kind.can_rename() {
        default_name(spec, board, settings).into()
    } else {
        own.into()
    };
    let id = device(spec);
    let mut tile = id
        .as_deref()
        .and_then(|id| board.data(id, std::time::Instant::now()))
        .unwrap_or_default();
    let has_device = !tile.id.is_empty();
    if has_device {
        tile.name = name.clone();
    }
    WidgetData {
        sort: match spec.kind {
            WidgetKind::Tile => WidgetSort::Tile,
            WidgetKind::QuickAction => WidgetSort::Action,
            WidgetKind::Rooms => WidgetSort::Rooms,
            WidgetKind::Activity => WidgetSort::Activity,
            WidgetKind::Sparkline => WidgetSort::Graph,
        },
        x: cell.x,
        y: cell.y,
        w: cell.w,
        h: cell.h,
        missing: !has_device && !spec.kind.is_summary() && !spec.is_all_lights_off(),
        renamed: !own.is_empty(),
        name,
        tile,
        ..WidgetData::default()
    }
}

/// Draws a device again on every widget of a list that shows it.
pub(crate) fn refresh(widgets: &VecModel<WidgetData>, data: &TileData) {
    for index in 0..widgets.row_count() {
        let Some(mut widget) = widgets.row_data(index) else {
            continue;
        };
        if widget.tile.id != data.id {
            continue;
        }
        widget.tile = data.clone();
        if widget.renamed {
            widget.tile.name = widget.name.clone();
        } else {
            widget.name = data.name.clone();
        }
        set(widgets, index, &widget);
    }
}

/// Which widget a row is, for telling whether it is still the same one.
fn identity(spec: &WidgetSpec) -> String {
    format!(
        "{:?} {} {}",
        spec.kind,
        device(spec).unwrap_or_default(),
        spec.action.as_deref().unwrap_or_default()
    )
}

/// The widgets one window shows.
#[derive(Default)]
pub(crate) struct Stage {
    pub(crate) rows: std::rc::Rc<VecModel<WidgetData>>,
    /// What each row was drawn from.
    who: std::cell::RefCell<Vec<String>>,
}

impl Stage {
    /// Shows these widgets, changing in place every row that is still the same one. What is built
    /// again loses the keyboard and lets go of the pointer, and cannot be seen to move.
    pub(crate) fn show(&self, widgets: Vec<(&WidgetSpec, WidgetData)>) {
        let mut who = self.who.borrow_mut();
        let now: Vec<String> = widgets.iter().map(|(spec, _)| identity(spec)).collect();
        // One step adds one or takes one away, so what differs lies between the two ends.
        let shared = who.len().min(now.len());
        let head = (0..shared).take_while(|&at| who[at] == now[at]).count();
        let tail = (0..shared - head)
            .take_while(|&back| who[who.len() - 1 - back] == now[now.len() - 1 - back])
            .count();
        for index in (head..who.len() - tail).rev() {
            self.rows.remove(index);
        }
        let fresh = head..now.len() - tail;
        for (index, (_, data)) in widgets.into_iter().enumerate() {
            if fresh.contains(&index) {
                self.rows.insert(index, data);
            } else {
                set(&*self.rows, index, &data);
            }
        }
        *who = now;
    }

    /// Moves the rows to these cells, as a drag does many times a second.
    pub(crate) fn place(&self, cells: &[GridCell]) {
        for (index, cell) in cells.iter().enumerate() {
            let Some(mut row) = self.rows.row_data(index) else {
                return;
            };
            (row.x, row.y, row.w, row.h) = (cell.x, cell.y, cell.w, cell.h);
            set(&*self.rows, index, &row);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use fate_core::layout::Surface;

    use super::*;

    fn tile(id: &str) -> WidgetSpec {
        WidgetSpec::for_surface(WidgetKind::Tile, Some(id), Surface::Home)
    }

    fn show(stage: &Stage, specs: &[WidgetSpec]) {
        let board = Board::new();
        let settings = AppSettings::default();
        stage.show(
            specs
                .iter()
                .map(|spec| (spec, draw(spec, spec.cell(), &board, &settings)))
                .collect(),
        );
    }

    fn names(stage: &Stage) -> Vec<String> {
        stage.rows.iter().map(|row| row.name.to_string()).collect()
    }

    #[test]
    fn a_widget_without_its_device_goes_by_its_id_until_it_is_named() {
        let mut spec = tile("light.Gone");
        let board = Board::new();
        let settings = AppSettings::default();
        let data = draw(&spec, spec.cell(), &board, &settings);
        assert!(data.missing);
        assert_eq!(data.name, "light.gone");
        spec.label = Some(" Lamp ".to_owned());
        assert_eq!(draw(&spec, spec.cell(), &board, &settings).name, "Lamp");

        let button = WidgetSpec::all_lights_off();
        assert!(!draw(&button, button.cell(), &board, &settings).missing);
    }

    #[test]
    fn the_rows_follow_whatever_is_added_or_taken_away() {
        let stage = Stage::default();
        let (a, b, c) = (tile("light.a"), tile("light.b"), tile("light.c"));
        for specs in [
            vec![a.clone(), b.clone()],
            vec![a.clone(), b.clone(), c.clone()],
            vec![a.clone(), c.clone()],
            vec![c.clone(), a.clone(), b.clone()],
            vec![],
            vec![b.clone(), b.clone()],
            vec![b.clone()],
        ] {
            show(&stage, &specs);
            let expected: Vec<String> = specs.iter().filter_map(device).collect();
            assert_eq!(names(&stage), expected);
        }
    }

    #[test]
    fn a_device_shown_twice_changes_in_both_places_and_keeps_the_name_given_to_one() {
        let rows = Rc::new(VecModel::default());
        for (name, renamed) in [("Lamp", false), ("Feast", true)] {
            rows.push(WidgetData {
                name: name.into(),
                renamed,
                tile: TileData {
                    id: "light.a".into(),
                    name: name.into(),
                    ..TileData::default()
                },
                ..WidgetData::default()
            });
        }
        let fresh = TileData {
            id: "light.a".into(),
            name: "Table lamp".into(),
            on: true,
            ..TileData::default()
        };
        refresh(&rows, &fresh);
        let shown: Vec<_> = rows
            .iter()
            .map(|row| (row.tile.name, row.tile.on))
            .collect();
        assert_eq!(shown, [("Table lamp".into(), true), ("Feast".into(), true)]);
    }
}

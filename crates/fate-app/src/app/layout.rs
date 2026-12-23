// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Home page and the tray panel as widgets, and arranging them.
//!
//! Arranging happens on the page itself, with the widgets that are really there. Everything done to
//! them is done to a [`LayoutEditor`], and reaches the settings only with Done.

mod picking;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fate_core::layout::{
    self, Direction, Drag, DragMode, GridCell, GridMetrics, LayoutEditor, Point, WidgetKind,
    WidgetSpec, fit,
};
use fate_core::sparkline::{Sparkline, window_text};
use fate_ha::HistoryPoint;
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};

use super::{App, Message, Page, details};
use crate::paint::px;
use crate::ui::{self, PickData, WidgetData, WidgetSort};
use crate::widgets::{self, Stage};

/// Which grid something is on. The app has a `Surface` of its own, which is a window.
use layout::Surface as Ground;

/// Longer than any widget takes to reach a new place.
const SETTLED: Duration = Duration::from_millis(700);

/// How long a graph is good for.
const STALE: Duration = Duration::from_secs(10 * 60);

/// How far back a graph can look, in hours, in the order offered.
const HOURS: [i32; 3] = [24, 72, 168];

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Layout {
    main: Stage,
    panel: Stage,
    /// How wide the grid is now, and how wide it is when it is the page's own.
    width: Cell<f32>,
    home_width: Cell<f32>,
    edit: RefCell<Option<Edit>>,
    /// The graphs on show, by sensor and how far back they look.
    graphs: RefCell<HashMap<(String, i32), Graph>>,
    picks: Rc<VecModel<PickData>>,
    settle_timer: Timer,
    graph_timer: Timer,
}

/// An arrangement in progress. Both grids have one, so going to look at the other loses nothing.
struct Edit {
    home: LayoutEditor,
    panel: LayoutEditor,
    of_panel: bool,
    selected: Option<usize>,
    drag: Option<Drag>,
    /// Where on the grid the pointer last was.
    pointer: Point,
}

impl Edit {
    fn editor(&self) -> &LayoutEditor {
        if self.of_panel {
            &self.panel
        } else {
            &self.home
        }
    }

    fn editor_mut(&mut self) -> &mut LayoutEditor {
        if self.of_panel {
            &mut self.panel
        } else {
            &mut self.home
        }
    }

    fn is_dirty(&self) -> bool {
        self.home.is_dirty() || self.panel.is_dirty()
    }

    fn metrics(&self, width: f32) -> GridMetrics {
        let ground = self.editor().surface();
        GridMetrics::new(
            ground.columns(),
            width.into(),
            ground.row_height(),
            ground.gap(),
        )
    }
}

/// A sensor's history as it is drawn.
#[derive(Default)]
struct Graph {
    line: SharedString,
    area: SharedString,
    range: SharedString,
    asked: Option<Instant>,
}

impl App {
    pub(super) fn wire_layout(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        let mut board = self.board.borrow_mut();
        board.also_show(self.layout.main.rows.clone());
        board.also_show(self.layout.panel.rows.clone());
        drop(board);
        self.panel
            .window
            .global::<ui::Layout>()
            .set_widgets(self.layout.panel.rows.clone().into());

        let page = self.main.global::<ui::Layout>();
        page.set_widgets(self.layout.main.rows.clone().into());
        page.set_picks(self.layout.picks.clone().into());
        page.on_measured(self.weakly_with(|app, width| app.measured(width)));
        page.on_arrange(self.weakly(|app| app.arrange_widgets()));
        page.on_done(self.weakly(|app| app.finish_arranging(true)));
        page.on_cancel(self.weakly(|app| app.finish_arranging(false)));
        page.on_undo(self.weakly(|app| {
            app.edit(|edit| {
                edit.editor_mut().undo();
                let left = edit.editor().widgets().len();
                edit.selected = edit
                    .selected
                    .and_then(|index| Some(index.min(left.checked_sub(1)?)));
            });
        }));
        page.on_reset(self.weakly(|app| {
            app.edit(|edit| {
                edit.selected = None;
                edit.editor_mut().reset(&app.settings().pinned);
            });
        }));
        page.on_choose_surface(self.weakly_with(|app, index| app.show_surface(index == 1)));
        page.on_set_summary(self.weakly_with(|app, on| {
            app.edit(|edit| edit.home.set_shows_summary(on));
        }));

        page.on_select(self.weakly_with(|app, index: i32| app.select(index)));
        page.on_commit_name(self.weakly(|app| app.commit_name()));
        page.on_revert_name(self.weakly(|app| app.show_widget_choice()));
        page.on_refocus(self.weakly(|app| app.summon()));
        page.on_set_hours(self.weakly_with(|app, choice| {
            let hours = usize::try_from(choice).ok().and_then(|at| HOURS.get(at));
            if let Some(&hours) = hours {
                app.edit(|edit| {
                    if let Some(index) = edit.selected {
                        edit.editor_mut().set_hours(index, hours);
                    }
                });
            }
        }));
        page.on_remove(self.weakly_with(|app, index: i32| app.remove_widget(index)));
        page.on_nudge({
            let app = app.clone();
            move |index, direction, stretch| {
                if let (Some(app), Ok(index)) = (app.upgrade(), usize::try_from(index)) {
                    app.nudge(index, direction, stretch);
                }
            }
        });

        page.on_press({
            let app = app.clone();
            move |index, by_corner, x, y| {
                if let (Some(app), Ok(index)) = (app.upgrade(), usize::try_from(index)) {
                    let pointer = Point {
                        x: x.into(),
                        y: y.into(),
                    };
                    app.pick_up(index, by_corner, pointer);
                }
            }
        });
        page.on_move({
            let app = app.clone();
            move |x, y| {
                if let Some(app) = app.upgrade() {
                    app.carry(Point {
                        x: x.into(),
                        y: y.into(),
                    });
                }
            }
        });
        page.on_release(self.weakly(|app| app.put_down(true)));
        page.on_abandon(self.weakly(|app| app.put_down(false)));
        page.on_edge({
            let app = app.clone();
            move |top, view| {
                app.upgrade().map_or(0.0, |app| {
                    let edit = app.layout.edit.borrow();
                    edit.as_ref().map_or(0.0, |edit| {
                        px(layout::auto_scroll_step(
                            f64::from(top) + edit.pointer.y,
                            view.into(),
                        ))
                    })
                })
            }
        });
        page.on_scrolled(self.weakly_with(|app, by: f32| {
            // The grid moved under a pointer that did not.
            let pointer = app.layout.edit.borrow_mut().as_mut().map(|edit| {
                if let Some(drag) = &mut edit.drag {
                    drag.scrolled(by.into());
                }
                Point {
                    y: edit.pointer.y + f64::from(by),
                    ..edit.pointer
                }
            });
            if let Some(pointer) = pointer {
                app.carry(pointer);
            }
        }));
        self.wire_picking();
        self.lay_out();
    }

    // ---------------------------------------------------------------- drawing

    /// Draws both windows' widgets again from the settings, or from the arrangement in progress.
    pub(super) fn lay_out(self: &Rc<Self>) {
        self.lay_out_again();
        self.fetch_graphs();
    }

    /// The same when there can be no new graph on them, as after a change to the pins.
    pub(super) fn lay_out_again(&self) {
        self.lay_out_main();
        self.lay_out_panel();
    }

    fn lay_out_panel(&self) {
        let settings = self.settings();
        let board = self.board.borrow();
        let ground = Ground::Flyout;
        // None saved is none here: the panel then shows the pins as it always has.
        let specs = ground
            .saved(&settings)
            .map(|_| ground.layout(&settings))
            .filter(|_| !board.is_empty())
            .unwrap_or_default();
        let shown = self.can_show(&specs, ground);
        let cells: Vec<GridCell> = shown.iter().map(|spec| spec.cell()).collect();
        let page = self.panel.window.global::<ui::Layout>();
        frame(&page, ground, ground.columns(), rows(&cells));
        self.layout.panel.show(self.draw(&shown, &cells));
    }

    fn lay_out_main(&self) {
        let page = self.main.global::<ui::Layout>();
        let edit = self.layout.edit.borrow();
        page.set_ready(!self.board.borrow().is_empty());
        page.set_arranging(edit.is_some());
        let settings = self.settings();
        let Some(edit) = &*edit else {
            let ground = Ground::Home;
            let columns = ground.columns_at(self.layout.home_width.get().into());
            let specs = if self.board.borrow().is_empty() {
                Vec::new()
            } else {
                ground.layout(&settings)
            };
            let shown = self.can_show(&specs, ground);
            let saved: Vec<GridCell> = shown.iter().map(|spec| spec.cell()).collect();
            let cells = fit(&saved, ground.columns(), columns);
            let has = |kind| shown.iter().any(|spec| spec.kind == kind);
            page.set_shows_rooms(has(WidgetKind::Rooms));
            page.set_shows_counts(has(WidgetKind::Activity));
            page.set_nothing_chosen(ground.saved(&settings).is_none() && !has(WidgetKind::Tile));
            page.set_summary(settings.show_home_summary);
            page.set_of_panel(false);
            page.set_picking(false);
            frame(&page, ground, columns, rows(&cells));
            self.layout.main.show(self.draw(&shown, &cells));
            return;
        };

        let editor = edit.editor();
        let ground = editor.surface();
        let shown: Vec<&WidgetSpec> = editor.widgets().iter().collect();
        let cells = match &edit.drag {
            Some(drag) => drag.cells().to_vec(),
            None => editor.cells(),
        };
        page.set_of_panel(edit.of_panel);
        page.set_explainer(ground.explainer().into());
        page.set_dirty(edit.is_dirty());
        page.set_can_undo(editor.can_undo());
        page.set_summary(edit.home.shows_summary());
        page.set_shows_counts(shown.iter().any(|spec| spec.kind == WidgetKind::Activity));
        // One more than are used, to show that there is somewhere to go.
        frame(&page, ground, ground.columns(), rows(&cells) + 1);
        self.layout.main.show(self.draw(&shown, &cells));
    }

    fn can_show<'a>(&self, specs: &'a [WidgetSpec], ground: Ground) -> Vec<&'a WidgetSpec> {
        let board = self.board.borrow();
        let exists =
            |spec: &WidgetSpec| widgets::device(spec).is_some_and(|id| board.tile(&id).is_some());
        specs
            .iter()
            .filter(|spec| spec.can_show(ground, exists(spec)))
            .collect()
    }

    fn draw<'a>(
        &self,
        shown: &[&'a WidgetSpec],
        cells: &[GridCell],
    ) -> Vec<(&'a WidgetSpec, WidgetData)> {
        let board = self.board.borrow();
        let settings = self.settings();
        let graphs = self.layout.graphs.borrow();
        shown
            .iter()
            .zip(cells)
            .map(|(&spec, &cell)| {
                let mut widget = widgets::draw(spec, cell, &board, &settings);
                if spec.kind == WidgetKind::Sparkline {
                    widget.graph_window = window_text(spec.hours).into();
                    widget.graph_hours = spec.hours;
                    widget.device = widgets::device(spec).unwrap_or_default().into();
                    let key = (widget.device.to_string(), spec.hours);
                    if let Some(graph) = graphs.get(&key) {
                        graph.draw(&mut widget);
                    }
                }
                (spec, widget)
            })
            .collect()
    }

    fn measured(self: &Rc<Self>, width: f32) {
        self.layout.width.set(width);
        if self.main.global::<ui::Layout>().get_of_panel() {
            return;
        }
        let before = Ground::Home.columns_at(self.layout.home_width.replace(width).into());
        if before != Ground::Home.columns_at(width.into()) {
            self.lay_out();
        }
    }

    /// Lets widgets glide to their places for a moment. The rest of the time they follow the
    /// window as it is resized, which would look drunk if they were late.
    fn glide(&self) {
        let page = self.main.global::<ui::Layout>();
        page.set_settling(true);
        let window = self.main.as_weak();
        self.layout
            .settle_timer
            .start(TimerMode::SingleShot, SETTLED, move || {
                if let Some(window) = window.upgrade() {
                    let page = window.global::<ui::Layout>();
                    page.set_settling(page.get_held() >= 0);
                    page.set_returning(false);
                }
            });
    }

    // ---------------------------------------------------------------- arranging

    fn arrange_widgets(self: &Rc<Self>) {
        let settings = self.settings();
        let edit = Edit {
            home: LayoutEditor::open(Ground::Home, &settings),
            panel: LayoutEditor::open(Ground::Flyout, &settings),
            of_panel: false,
            selected: None,
            drag: None,
            pointer: Point::default(),
        };
        drop(settings);
        self.layout.edit.replace(Some(edit));
        self.main.global::<ui::Layout>().set_returning(false);
        self.show_widget_choice();
        self.glide();
        self.lay_out();
    }

    /// Opens the window with the panel's own widgets ready to be moved.
    pub(super) fn arrange_panel(self: &Rc<Self>) {
        self.panel.close();
        self.open(Some(Page::Home));
        // Something with unsaved changes may have kept its page.
        if self.main.global::<ui::App>().get_page() != Page::Home as i32 {
            return;
        }
        if self.layout.edit.borrow().is_none() {
            self.arrange_widgets();
        }
        self.show_surface(true);
    }

    fn show_surface(self: &Rc<Self>, of_panel: bool) {
        self.edit(|edit| {
            edit.selected = None;
            edit.of_panel = of_panel;
        });
        // What the picker offers is for the grid it was opened on.
        let page = self.main.global::<ui::Layout>();
        if page.get_picking() {
            page.set_picking(false);
            self.summon();
        }
    }

    /// Whether there is an arrangement that closing the app would lose. A name still being typed
    /// counts.
    pub(super) fn has_unsaved_arrangement(self: &Rc<Self>) -> bool {
        self.commit_name();
        self.layout
            .edit
            .borrow()
            .as_ref()
            .is_some_and(Edit::is_dirty)
    }

    pub(super) fn finish_arranging(self: &Rc<Self>, keep: bool) {
        if keep {
            self.commit_name();
        }
        let Some(edit) = self.layout.edit.take() else {
            return;
        };
        let page = self.main.global::<ui::Layout>();
        page.set_held(-1);
        page.set_selected(-1);
        page.set_returning(true);
        self.glide();
        if keep && edit.is_dirty() {
            let for_panel = edit.panel.is_dirty();
            let saved = self.save_settings(|settings| {
                for mut editor in [edit.home, edit.panel] {
                    if editor.is_dirty() {
                        editor.save(settings);
                    }
                }
            });
            if saved && for_panel {
                self.toast("Saved. The tray panel opens like this now.", "", false);
            }
        }
        self.lay_out();
    }

    /// Changes the arrangement and shows what became of it.
    fn edit(self: &Rc<Self>, change: impl FnOnce(&mut Edit)) {
        // Showing the outcome fills the name in again, so one being typed has to be taken in first.
        self.commit_name();
        // A drag is about the widgets as they are now. Any left after the change would hand out
        // places by the old list.
        self.drop_widget();
        {
            let mut edit = self.layout.edit.borrow_mut();
            let Some(edit) = &mut *edit else {
                return;
            };
            change(edit);
        }
        self.glide();
        self.lay_out();
        self.show_widget_choice();
    }

    fn select(self: &Rc<Self>, index: i32) {
        let index = usize::try_from(index).ok();
        let same = {
            let edit = self.layout.edit.borrow();
            edit.as_ref().is_none_or(|edit| edit.selected == index)
        };
        if same {
            return;
        }
        // The name being typed belongs to the widget being left.
        self.commit_name();
        if let Some(edit) = &mut *self.layout.edit.borrow_mut() {
            edit.selected = index.filter(|&index| index < edit.editor().widgets().len());
        }
        self.show_widget_choice();
    }

    /// Fills in the bar about the selected widget.
    fn show_widget_choice(&self) {
        let page = self.main.global::<ui::Layout>();
        let edit = self.layout.edit.borrow();
        let chosen = edit.as_ref().and_then(|edit| {
            let index = edit.selected?;
            let settings = self.settings();
            let title = edit.editor().title(index, &settings, |id| {
                let id = id.to_ascii_lowercase();
                Some(self.board.borrow().tile(&id)?.entity().friendly_name())
            })?;
            Some((index, edit.editor().widgets().get(index)?, title))
        });
        let Some((index, widget, title)) = chosen else {
            page.set_selected(-1);
            page.set_name(SharedString::default());
            page.set_can_rename(false);
            page.set_hours(-1);
            return;
        };
        page.set_selected(i32::try_from(index).unwrap_or(-1));
        page.set_own_name(title.default_title.into());
        page.set_kind_name(title.subtitle.into());
        page.set_can_rename(widget.kind.can_rename());
        page.set_name(widget.label.as_deref().unwrap_or_default().into());
        page.set_hours(if widget.kind == WidgetKind::Sparkline {
            // One set by hand in the settings file shows as the nearest that covers it.
            let at = HOURS.iter().position(|&hours| widget.hours <= hours);
            i32::try_from(at.unwrap_or(HOURS.len() - 1)).unwrap_or(0)
        } else {
            -1
        });
    }

    /// Moves the keyboard to the selected widget.
    fn summon(&self) {
        let page = self.main.global::<ui::Layout>();
        page.set_summon(page.get_summon().wrapping_add(1));
    }

    /// Takes in the name as typed. Harmless when it has not changed.
    fn commit_name(self: &Rc<Self>) {
        let page = self.main.global::<ui::Layout>();
        let (typed, own) = (page.get_name(), page.get_own_name());
        let renamed = {
            let mut edit = self.layout.edit.borrow_mut();
            edit.as_mut().is_some_and(|edit| {
                edit.selected.is_some_and(|index| {
                    let editor = edit.editor_mut();
                    let can = editor
                        .widgets()
                        .get(index)
                        .is_some_and(|widget| widget.kind.can_rename());
                    can && editor.rename(index, &typed, &own)
                })
            })
        };
        if renamed {
            self.lay_out();
            self.show_widget_choice();
        }
    }

    fn remove_widget(self: &Rc<Self>, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        self.edit(|edit| {
            if edit.editor_mut().remove(index) {
                let left = edit.editor().widgets().len();
                edit.selected = left.checked_sub(1).map(|last| index.min(last));
            }
        });
        // Whatever had the keyboard has gone.
        self.summon();
    }

    fn nudge(self: &Rc<Self>, index: usize, direction: i32, stretch: bool) {
        let direction = match direction {
            0 => Direction::Left,
            1 => Direction::Right,
            2 => Direction::Up,
            _ => Direction::Down,
        };
        self.raise(index);
        self.edit(|edit| {
            let editor = edit.editor_mut();
            if stretch {
                editor.stretch(index, direction);
            } else {
                editor.nudge(index, direction);
            }
        });
    }

    fn raise(&self, index: usize) {
        let index = i32::try_from(index).unwrap_or(-1);
        self.main.global::<ui::Layout>().set_on_top(index);
    }

    // ---------------------------------------------------------------- dragging

    fn pick_up(self: &Rc<Self>, index: usize, by_corner: bool, pointer: Point) {
        // One whose end was never heard of must not outlive the next press.
        self.put_down(false);
        let mut edit = self.layout.edit.borrow_mut();
        let Some(edit) = &mut *edit else {
            return;
        };
        let mode = if by_corner {
            DragMode::Resize
        } else {
            DragMode::Move
        };
        let grid = edit.metrics(self.layout.width.get());
        edit.pointer = pointer;
        edit.drag = Drag::begin(edit.editor().cells(), index, mode, pointer, &grid);
    }

    fn carry(self: &Rc<Self>, pointer: Point) {
        let mut edit = self.layout.edit.borrow_mut();
        let Some(edit) = &mut *edit else {
            return;
        };
        let grid = edit.metrics(self.layout.width.get());
        edit.pointer = pointer;
        let Some(drag) = &mut edit.drag else {
            return;
        };
        let moved = drag.track(pointer, &grid);
        if !drag.has_started() {
            return;
        }
        let page = self.main.global::<ui::Layout>();
        if page.get_held() < 0 {
            self.raise(drag.moved());
            page.set_resizing(drag.mode() == DragMode::Resize);
        }
        page.set_held_x(px(moved.card.x));
        page.set_held_y(px(moved.card.y));
        page.set_held(i32::try_from(drag.moved()).unwrap_or(-1));
        if moved.rearranged {
            self.glide();
            // Never fewer while something is in hand: a grid that shrank would scroll by itself.
            page.set_rows(page.get_rows().max(rows(drag.cells()) + 1));
            self.layout.main.place(drag.cells());
        }
    }

    /// Takes whatever is in hand out of it, and changes nothing else.
    fn drop_widget(&self) -> Option<Drag> {
        let drag = {
            let mut edit = self.layout.edit.borrow_mut();
            edit.as_mut().and_then(|edit| edit.drag.take())
        }?;
        if drag.has_started() {
            // Before it is let go of, or it would be home at once and not glide there.
            self.glide();
            self.main.global::<ui::Layout>().set_held(-1);
        }
        Some(drag)
    }

    /// Lets go, where it is or where it came from.
    fn put_down(self: &Rc<Self>, keep: bool) {
        let Some(drag) = self.drop_widget().filter(Drag::has_started) else {
            return;
        };
        self.edit(|edit| {
            if keep && let Some(cells) = drag.finish() {
                edit.editor_mut().apply(&cells);
            }
        });
    }

    // ---------------------------------------------------------------- graphs

    /// Asks for the history of every graph on show that has none, or an old one.
    fn fetch_graphs(self: &Rc<Self>) {
        let mut wanted: Vec<(String, i32)> = Vec::new();
        for stage in [&self.layout.main, &self.layout.panel] {
            for widget in stage
                .rows
                .iter()
                .filter(|row| row.sort == WidgetSort::Graph)
            {
                let key = (widget.device.to_string(), widget.graph_hours);
                if !key.0.is_empty() && !wanted.contains(&key) {
                    wanted.push(key);
                }
            }
        }
        let mut graphs = self.layout.graphs.borrow_mut();
        graphs.retain(|key, _| wanted.contains(key));
        if wanted.is_empty() {
            self.layout.graph_timer.stop();
            return;
        }
        if !self.is_ready() {
            return;
        }
        let now = Instant::now();
        for key in wanted {
            let graph = graphs.entry(key.clone()).or_default();
            if graph.asked.is_some_and(|asked| now - asked < STALE) {
                continue;
            }
            graph.asked = Some(now);
            let (hub, outbox) = (self.hub.clone(), self.outbox.clone());
            self.setup.runtime.spawn(async move {
                let (entity_id, hours) = key;
                let window = Duration::from_secs(60 * 60 * u64::from(hours.unsigned_abs()));
                let points = hub.history(&entity_id, window).await;
                let _ = outbox.send(Message::Graph {
                    entity_id,
                    hours,
                    points,
                });
            });
        }
        if !self.layout.graph_timer.running() {
            let app = Rc::downgrade(self);
            self.layout
                .graph_timer
                .start(TimerMode::Repeated, STALE, move || {
                    if let Some(app) = app.upgrade() {
                        app.fetch_graphs();
                    }
                });
        }
    }

    /// Everything known about the past is from before the connection was lost.
    pub(super) fn forget_graphs(&self) {
        for graph in self.layout.graphs.borrow_mut().values_mut() {
            graph.asked = None;
        }
    }

    pub(super) fn draw_graph(&self, entity_id: &str, hours: i32, points: &[HistoryPoint]) {
        let mut graphs = self.layout.graphs.borrow_mut();
        let Some(graph) = graphs.get_mut(&(entity_id.to_owned(), hours)) else {
            return;
        };
        let unit = self
            .board
            .borrow()
            .tile(entity_id)
            .and_then(|tile| tile.entity().attr_string("unit_of_measurement"));
        // One that could not be had this time leaves the last one standing.
        let Some(line) = Sparkline::new(points, unit.as_deref()) else {
            return;
        };
        let (stroke, area) = details::outline(&line.points);
        graph.line = stroke.into();
        graph.area = area.into();
        graph.range = line.range.as_str().into();
        for stage in [&self.layout.main, &self.layout.panel] {
            for index in 0..stage.rows.row_count() {
                let Some(mut widget) = stage.rows.row_data(index) else {
                    continue;
                };
                if widget.sort == WidgetSort::Graph
                    && widget.device == entity_id
                    && widget.graph_hours == hours
                {
                    graph.draw(&mut widget);
                    stage.rows.set_row_data(index, widget);
                }
            }
        }
    }
}

impl Graph {
    fn draw(&self, widget: &mut WidgetData) {
        widget.graph = self.line.clone();
        widget.graph_area = self.area.clone();
        widget.graph_range = self.range.clone();
    }
}

/// Tells a window how its grid is measured.
fn frame(page: &ui::Layout<'_>, ground: Ground, columns: i32, rows: i32) {
    page.set_columns(columns);
    page.set_rows(rows);
    page.set_row_height(px(ground.row_height()));
    page.set_gap(px(ground.gap()));
}

/// How many rows these cells take up.
fn rows(cells: &[GridCell]) -> i32 {
    cells.iter().map(|cell| cell.bottom()).max().unwrap_or(0)
}

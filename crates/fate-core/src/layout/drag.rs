// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The arithmetic of dragging a card: from a pointer to cells, and back to where to draw it.

use super::{GridCell, GridMetrics, MAX_ROWS, arrange, deepest_row, has_overlap};

/// How close to the top or bottom of the editor, in pixels, dragging starts to scroll.
const SCROLL_EDGE: f64 = 48.0;

/// The fastest the editor scrolls, in pixels per tick of about 16 ms.
const MAX_SCROLL_STEP: f64 = 22.0;

/// How far the pointer moves, in pixels each way, before a press counts as a drag. Windows' own
/// distance.
const DRAG_DISTANCE: f64 = 4.0;

/// A position in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// From the left.
    pub x: f64,
    /// From the top.
    pub y: f64,
}

/// What a drag changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    /// Where the widget is.
    Move,
    /// How big it is, by its bottom right corner.
    Resize,
}

/// What to draw at one moment of a drag.
#[derive(Debug, Clone, PartialEq)]
pub struct DragFrame {
    /// The corner of the card in hand, held to where it could actually land.
    pub card: Point,
    /// Whether the grid has been rearranged since the last frame.
    pub rearranged: bool,
}

/// A drag in progress.
#[derive(Debug, Clone)]
pub struct Drag {
    mode: DragMode,
    moved: usize,
    start: Vec<GridCell>,
    cells: Vec<GridCell>,
    target: GridCell,
    press: Point,
    /// Whether the pointer has gone far enough. A click is not a drag, and must not close up the
    /// gaps in a layout as a drop does.
    started: bool,
    /// From the card's corner to where it was grabbed.
    grab: Point,
    floor: i32,
}

impl Drag {
    /// Picks up the widget at `moved`. `None` when there is no such widget.
    #[must_use]
    pub fn begin(
        cells: Vec<GridCell>,
        moved: usize,
        mode: DragMode,
        pointer: Point,
        grid: &GridMetrics,
    ) -> Option<Self> {
        let target = *cells.get(moved)?;
        let corner = grid.rect(target);
        Some(Self {
            mode,
            moved,
            target,
            press: pointer,
            started: false,
            grab: Point {
                x: pointer.x - corner.x,
                y: pointer.y - corner.y,
            },
            floor: deepest_row(&cells, moved),
            start: cells.clone(),
            cells,
        })
    }

    /// The widget in hand.
    #[must_use]
    pub const fn moved(&self) -> usize {
        self.moved
    }

    /// What this drag changes.
    #[must_use]
    pub const fn mode(&self) -> DragMode {
        self.mode
    }

    /// Whether the pointer has moved far enough for this to be a drag and not a click.
    #[must_use]
    pub const fn has_started(&self) -> bool {
        self.started
    }

    /// Where every widget sits right now. The moved one is where it would land.
    #[must_use]
    pub fn cells(&self) -> &[GridCell] {
        &self.cells
    }

    /// Follows the pointer to a position on the canvas. The card stays put until the drag has
    /// [started](Self::has_started).
    pub fn track(&mut self, pointer: Point, grid: &GridMetrics) -> DragFrame {
        self.started |= (pointer.x - self.press.x).abs() >= DRAG_DISTANCE
            || (pointer.y - self.press.y).abs() >= DRAG_DISTANCE;
        if !self.started {
            let corner = grid.rect(self.target);
            return DragFrame {
                card: Point {
                    x: corner.x,
                    y: corner.y,
                },
                rearranged: false,
            };
        }
        let (card, target) = match self.mode {
            DragMode::Move => self.move_to(pointer, grid),
            DragMode::Resize => self.resize_to(pointer, grid),
        };
        let rearranged = target != self.target;
        if rearranged {
            self.target = target;
            self.cells = arrange(&self.start, self.moved, target, false);
        }
        DragFrame { card, rearranged }
    }

    /// Takes in that the grid has scrolled this far under the pointer. That is not the hand moving,
    /// so it does not count towards the distance that makes a press into a drag.
    pub const fn scrolled(&mut self, by: f64) {
        if !self.started {
            self.press.y += by;
        }
    }

    fn move_to(&self, pointer: Point, grid: &GridMetrics) -> (Point, GridCell) {
        // A full-width card slides up and down and never sideways, and nothing is drawn above the
        // grid or past the row beneath the rest.
        let right = (grid.columns() - self.target.w).max(0);
        let card = Point {
            x: (pointer.x - self.grab.x).clamp(0.0, f64::from(right) * grid.column_width()),
            y: (pointer.y - self.grab.y).clamp(0.0, f64::from(self.floor) * grid.row_pitch()),
        };
        let (x, y) = grid.nearest_cell(card);
        let target = GridCell {
            x: x.clamp(0, right),
            y: y.clamp(0, self.floor),
            ..self.target
        };
        (card, target)
    }

    fn resize_to(&self, pointer: Point, grid: &GridMetrics) -> (Point, GridCell) {
        let (column, row) = grid.cell_at(pointer);
        let widest = (grid.columns() - self.target.x).max(1);
        let target = GridCell {
            w: (column - self.target.x + 1).clamp(1, widest),
            h: (row - self.target.y + 1).clamp(1, MAX_ROWS),
            ..self.target
        };
        let corner = grid.rect(target);
        let card = Point {
            x: corner.x,
            y: corner.y,
        };
        (card, target)
    }

    /// Lets go. Returns where everything ends up, or `None` when nothing has moved.
    ///
    /// A moved card may float up into a gap. A resized one stays on its row: its size was
    /// changed, not its place.
    #[must_use]
    pub fn finish(self) -> Option<Vec<GridCell>> {
        if !self.started {
            return None;
        }
        let settled = match self.mode {
            DragMode::Move => arrange(&self.start, self.moved, self.target, true),
            DragMode::Resize => self.cells,
        };
        // Only a grid that overlapped before the drag can overlap after it. Leave such a one as
        // it was rather than worse.
        (settled != self.start && !has_overlap(&settled)).then_some(settled)
    }
}

/// How far to scroll this tick for a pointer at this height in the viewport: nothing in the
/// middle, faster the deeper into an edge, and full speed once past it.
#[must_use]
pub fn auto_scroll_step(pointer_y: f64, viewport_height: f64) -> f64 {
    if viewport_height <= 0.0 {
        return 0.0;
    }
    // In a short editor the two bands would meet in the middle; keep a still zone between them.
    let edge = SCROLL_EDGE.min(viewport_height / 4.0);
    let above = edge - pointer_y;
    let below = pointer_y - (viewport_height - edge);
    if above > 0.0 {
        -MAX_SCROLL_STEP * (above / edge).min(1.0)
    } else if below > 0.0 {
        MAX_SCROLL_STEP * (below / edge).min(1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> GridMetrics {
        GridMetrics::new(6, 590.0, 84.0, 10.0)
    }

    fn cells() -> Vec<GridCell> {
        vec![
            GridCell::new(0, 0, 6, 1),
            GridCell::new(0, 1, 3, 1),
            GridCell::new(3, 1, 3, 1),
        ]
    }

    const fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn a_card_follows_the_pointer_from_where_it_was_grabbed() {
        let mut drag =
            Drag::begin(cells(), 1, DragMode::Move, point(20.0, 100.0), &grid()).unwrap();
        let frame = drag.track(point(50.0, 110.0), &grid());
        assert_eq!(frame.card, point(30.0, 104.0));
        assert!(!frame.rearranged);

        // Most of the way to its neighbour, which takes its place.
        let frame = drag.track(point(280.0, 100.0), &grid());
        assert!(frame.rearranged);
        assert_eq!(drag.cells()[1], cells()[2]);
        assert_eq!(drag.finish().unwrap()[2], cells()[1]);
    }

    #[test]
    fn a_card_is_never_drawn_where_it_could_not_land() {
        let mut drag =
            Drag::begin(cells(), 0, DragMode::Move, point(300.0, 40.0), &grid()).unwrap();
        let frame = drag.track(point(9000.0, 9000.0), &grid());
        assert_eq!(frame.card, point(0.0, 188.0));
        assert_eq!(drag.finish().unwrap()[0], GridCell::new(0, 1, 6, 1));
    }

    #[test]
    fn a_corner_pulled_past_the_edge_stops_at_the_grid() {
        let mut drag =
            Drag::begin(cells(), 2, DragMode::Resize, point(585.0, 180.0), &grid()).unwrap();
        drag.track(point(9000.0, 9000.0), &grid());
        assert_eq!(drag.cells()[2], GridCell::new(3, 1, 3, 6));
        drag.track(point(-50.0, -50.0), &grid());
        assert_eq!(drag.finish().unwrap()[2], GridCell::new(3, 1, 1, 1));
    }

    #[test]
    fn a_drag_that_goes_nowhere_changes_nothing() {
        for mode in [DragMode::Move, DragMode::Resize] {
            let mut drag = Drag::begin(cells(), 1, mode, point(290.0, 180.0), &grid()).unwrap();
            drag.track(point(284.0, 186.0), &grid());
            assert!(drag.has_started());
            assert_eq!(drag.finish(), None);
        }
        assert!(Drag::begin(cells(), 9, DragMode::Move, point(0.0, 0.0), &grid()).is_none());
    }

    #[test]
    fn a_click_is_not_a_drag_even_where_there_are_gaps_to_close() {
        // A saved layout may have a hole in it, which only a real drop should close.
        let gappy = vec![GridCell::new(0, 0, 3, 1), GridCell::new(0, 4, 3, 1)];
        for mode in [DragMode::Move, DragMode::Resize] {
            let press = point(20.0, 400.0);
            let untouched = Drag::begin(gappy.clone(), 1, mode, press, &grid()).unwrap();
            assert_eq!(untouched.finish(), None);

            let mut wobbled = Drag::begin(gappy.clone(), 1, mode, press, &grid()).unwrap();
            let frame = wobbled.track(point(23.0, 397.0), &grid());
            assert_eq!(frame.card, point(0.0, 376.0));
            assert_eq!(wobbled.finish(), None);
        }

        let mut dragged =
            Drag::begin(gappy, 1, DragMode::Move, point(20.0, 400.0), &grid()).unwrap();
        dragged.track(point(20.0, 410.0), &grid());
        assert_eq!(dragged.finish().unwrap()[1], GridCell::new(0, 1, 3, 1));
    }

    #[test]
    fn a_grid_that_scrolls_under_a_still_pointer_is_not_a_drag() {
        let press = point(20.0, 100.0);
        let mut drag = Drag::begin(cells(), 1, DragMode::Move, press, &grid()).unwrap();
        drag.scrolled(60.0);
        drag.track(point(20.0, 160.0), &grid());
        assert!(!drag.has_started());

        // The hand moving is one, and from then on scrolling carries the card along.
        drag.track(point(20.0, 165.0), &grid());
        assert!(drag.has_started());
        drag.scrolled(40.0);
        assert_eq!(drag.track(point(20.0, 205.0), &grid()).card.y, 188.0);
    }

    #[test]
    fn nothing_scrolls_while_the_pointer_is_in_the_middle() {
        assert_eq!(auto_scroll_step(300.0, 600.0), 0.0);
    }

    #[test]
    fn scrolling_speeds_up_towards_the_edge() {
        let near = auto_scroll_step(600.0 - SCROLL_EDGE * 0.25, 600.0);
        let nearer = auto_scroll_step(600.0 - SCROLL_EDGE * 0.1, 600.0);
        assert!(near > 0.0);
        assert!(nearer > near);
    }

    #[test]
    fn past_the_edge_scrolls_at_full_speed_in_the_right_direction() {
        assert_eq!(auto_scroll_step(900.0, 600.0), MAX_SCROLL_STEP);
        assert_eq!(auto_scroll_step(-200.0, 600.0), -MAX_SCROLL_STEP);
    }

    #[test]
    fn a_short_editor_still_has_somewhere_to_hold_still() {
        assert_eq!(auto_scroll_step(50.0, 100.0), 0.0);
        assert_eq!(auto_scroll_step(10.0, 0.0), 0.0);
    }
}

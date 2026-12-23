// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Making room on the grid for a widget being dragged or resized, as a phone's home screen does.
//!
//! The widget goes where it is dropped and the others make way: one of the same size swaps places
//! with it, anything else is pushed down, and then everything floats up to close the gaps. Every
//! arrangement is computed from where the widgets were when the drag began, never from the last
//! step of it, so dragging across the grid and back leaves no trail of shoved widgets.

/// Where one widget sits, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GridCell {
    /// Column of the left edge.
    pub x: i32,
    /// Row of the top edge.
    pub y: i32,
    /// Columns covered.
    pub w: i32,
    /// Rows covered.
    pub h: i32,
}

impl GridCell {
    /// A cell from its corner and size.
    #[must_use]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// Whether the two share any part of the grid.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// The first row beneath it.
    #[must_use]
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    const fn has_size_of(self, other: Self) -> bool {
        self.w == other.w && self.h == other.h
    }
}

/// Arranges `start` with the widget at `moved` put at `target`, index for index.
///
/// `settle_moved` is false while dragging, so the widget stays under the pointer and the others
/// arrange around it, and true on drop, so that it too floats up into any gap above it. An index
/// past the end changes nothing.
#[must_use]
pub fn arrange(
    start: &[GridCell],
    moved: usize,
    target: GridCell,
    settle_moved: bool,
) -> Vec<GridCell> {
    if moved >= start.len() {
        return start.to_vec();
    }
    if let Some(swapped) = swap(start, moved, target) {
        return swapped;
    }

    let mut cells = start.to_vec();
    cells[moved] = target;

    // Top to bottom, each placed only against those already settled, so that pushing one down
    // never has to look back at those after it.
    let mut settled = vec![target];
    for index in reading_order(start, Some(moved)) {
        let mut cell = cells[index];
        while let Some(blocker) = settled.iter().find(|other| other.overlaps(cell)) {
            cell.y = blocker.bottom();
        }
        cells[index] = cell;
        settled.push(cell);
    }

    compact(&mut cells, (!settle_moved).then_some(moved));
    cells
}

/// A drop onto exactly one widget of the same size trades their places.
///
/// The moved widget snaps onto the other's cells even if the drop was a little off: half a cell
/// of wobble should not turn the swap that was meant into a push.
fn swap(start: &[GridCell], moved: usize, target: GridCell) -> Option<Vec<GridCell>> {
    let mut under = start
        .iter()
        .enumerate()
        .filter(|&(index, cell)| index != moved && cell.overlaps(target));
    let (other, cell) = under.next()?;
    if under.next().is_some() || !cell.has_size_of(target) || !start[moved].has_size_of(target) {
        return None;
    }

    let mut cells = start.to_vec();
    cells.swap(moved, other);

    // This can only fail on a grid that overlapped before the drag began.
    (!has_overlap(&cells)).then_some(cells)
}

/// Whether any two widgets share a cell.
#[must_use]
pub fn has_overlap(cells: &[GridCell]) -> bool {
    cells
        .iter()
        .enumerate()
        .any(|(index, cell)| cells[index + 1..].iter().any(|other| cell.overlaps(*other)))
}

/// Floats every widget except `pinned` as far up as it will go.
fn compact(cells: &mut [GridCell], pinned: Option<usize>) {
    for index in reading_order(cells, pinned) {
        let mut cell = cells[index];
        while cell.y > 0 {
            let above = GridCell {
                y: cell.y - 1,
                ..cell
            };
            let blocked = cells
                .iter()
                .enumerate()
                .any(|(other, taken)| other != index && taken.overlaps(above));
            if blocked {
                break;
            }
            cell = above;
        }
        cells[index] = cell;
    }
}

/// Top to bottom, then left to right.
fn reading_order(cells: &[GridCell], except: Option<usize>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..cells.len())
        .filter(|index| Some(*index) != except)
        .collect();
    order.sort_by_key(|&index| (cells[index].y, cells[index].x));
    order
}

/// The topmost, leftmost place a widget of this size fits.
#[must_use]
pub fn first_free_slot(cells: &[GridCell], w: i32, h: i32, columns: i32) -> GridCell {
    // The row beneath everything is always free, so the search ends there.
    let beneath = cells.iter().map(|cell| cell.bottom()).max().unwrap_or(0);
    (0..beneath)
        .flat_map(|y| (0..=columns - w).map(move |x| GridCell::new(x, y, w, h)))
        .find(|slot| !cells.iter().any(|cell| cell.overlaps(*slot)))
        .unwrap_or(GridCell::new(0, beneath, w, h))
}

/// The same widgets on a grid with another number of columns, in the same reading order and with no
/// overlaps.
///
/// On a narrower grid each keeps its share of the row, rounded up, so a pair stays a pair. On a
/// wider one each keeps its width and more of them go side by side. What filled the row still does.
#[must_use]
pub fn fit(cells: &[GridCell], from: i32, to: i32) -> Vec<GridCell> {
    if from == to || from < 1 || to < 1 {
        return cells.to_vec();
    }
    let mut fitted = cells.to_vec();
    let mut placed = Vec::with_capacity(cells.len());
    for index in reading_order(cells, None) {
        let cell = cells[index];
        let w = if cell.w >= from {
            to
        } else if to > from {
            cell.w
        } else {
            (cell.w * to + from - 1) / from
        };
        let slot = first_free_slot(&placed, w.clamp(1, to), cell.h, to);
        fitted[index] = slot;
        placed.push(slot);
    }
    fitted
}

/// The lowest row a widget may be dragged to: directly beneath everything else.
///
/// The canvas grows to fit what it holds and scrolls near its edge. Without a floor, dragging to
/// the bottom would scroll, grow the canvas and scroll again for as long as the button was held.
#[must_use]
pub fn deepest_row(cells: &[GridCell], moved: usize) -> i32 {
    cells
        .iter()
        .enumerate()
        .filter(|&(index, _)| index != moved)
        .map(|(_, cell)| cell.bottom())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: i32, y: i32, w: i32, h: i32) -> GridCell {
        GridCell::new(x, y, w, h)
    }

    #[test]
    fn another_number_of_columns_keeps_the_order_and_what_filled_a_row() {
        let saved = [
            at(0, 0, 6, 1),
            at(3, 1, 3, 2),
            at(0, 1, 3, 1),
            at(0, 2, 1, 1),
            at(0, 3, 2, 1),
        ];
        let narrow = fit(&saved, 6, 4);
        assert_eq!(
            narrow,
            [
                at(0, 0, 4, 1),
                at(2, 1, 2, 2),
                at(0, 1, 2, 1),
                at(0, 2, 1, 1),
                at(0, 3, 2, 1),
            ]
        );
        let wide = fit(&saved, 6, 12);
        assert_eq!(wide[0], at(0, 0, 12, 1));
        assert_eq!((wide[2].y, wide[1].y), (1, 1));
        for cells in [&narrow, &wide] {
            assert!(!has_overlap(cells));
        }
        assert_eq!(fit(&saved, 6, 6), saved);
    }

    /// The standard home layout with every cell taken: Activity, four pins, Rooms.
    const HOME: [GridCell; 6] = [
        at(0, 0, 6, 1),
        at(0, 1, 3, 1),
        at(3, 1, 3, 1),
        at(0, 2, 3, 1),
        at(3, 2, 3, 1),
        at(0, 3, 6, 2),
    ];

    #[test]
    fn a_pin_dropped_on_another_pin_swaps_with_it() {
        let after = arrange(&HOME, 1, at(3, 2, 3, 1), true);
        assert_eq!(
            after,
            [HOME[0], HOME[4], HOME[2], HOME[3], HOME[1], HOME[5]]
        );
    }

    #[test]
    fn a_swap_snaps_onto_the_other_card() {
        let after = arrange(&HOME, 1, at(2, 1, 3, 1), false);
        assert_eq!(after[1], HOME[2]);
        assert_eq!(after[2], HOME[1]);
    }

    #[test]
    fn the_top_strip_can_move_below_the_first_row_of_pins() {
        assert_eq!(
            arrange(&HOME, 0, at(0, 2, 6, 1), true),
            [
                at(0, 1, 6, 1),
                at(0, 0, 3, 1),
                at(3, 0, 3, 1),
                at(0, 2, 3, 1),
                at(3, 2, 3, 1),
                at(0, 3, 6, 2),
            ]
        );
    }

    #[test]
    fn what_is_in_the_way_is_pushed_down_and_the_gap_closes() {
        let after = arrange(&HOME, 5, at(0, 0, 6, 2), true);
        assert_eq!(after[5], at(0, 0, 6, 2));
        assert_eq!((after[0].y, after[1].y, after[3].y), (2, 3, 4));
        assert_eq!(after.iter().map(|cell| cell.bottom()).max(), Some(5));
    }

    #[test]
    fn dragging_back_to_where_it_started_changes_nothing() {
        let _ = arrange(&HOME, 0, at(0, 3, 6, 1), false);
        assert_eq!(arrange(&HOME, 0, HOME[0], false), HOME);
    }

    #[test]
    fn while_dragging_the_card_stays_under_the_pointer() {
        let target = at(0, 9, 3, 1);
        assert_eq!(arrange(&HOME, 1, target, false)[1], target);
        assert!(arrange(&HOME, 1, target, true)[1].y < target.y);
    }

    #[test]
    fn growing_a_widget_pushes_its_neighbours_down() {
        let after = arrange(&HOME, 1, at(0, 1, 3, 2), true);
        assert_eq!(after[1], at(0, 1, 3, 2));
        assert_eq!(after[3].y, 3);
        assert!(!has_overlap(&after));
    }

    /// A small fixed-seed generator, so a failure reproduces.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, limit: i32) -> i32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            i32::try_from(self.0 % u64::from(limit.unsigned_abs())).unwrap()
        }

        fn layout(&mut self, columns: i32) -> Vec<GridCell> {
            let mut cells: Vec<GridCell> = Vec::new();
            for _ in 0..=self.below(9) {
                let (w, h) = (1 + self.below(columns), 1 + self.below(2));
                let mut candidate = at(self.below(columns - w + 1), 0, w, h);
                while cells.iter().any(|cell| cell.overlaps(candidate)) {
                    candidate.y += 1;
                }
                cells.push(candidate);
            }
            cells
        }
    }

    #[test]
    fn no_arrangement_ever_overlaps() {
        let mut dice = Dice(20_260_928);
        for round in 0..500 {
            let start = dice.layout(6);
            let moved = usize::try_from(dice.below(i32::try_from(start.len()).unwrap())).unwrap();
            let (w, h) = (1 + dice.below(6), 1 + dice.below(3));
            let target = at(dice.below(7 - w), dice.below(10), w, h);

            for settle in [false, true] {
                let after = arrange(&start, moved, target, settle);
                assert!(!has_overlap(&after), "round {round}: {after:?}");
                assert!(
                    after.iter().all(|c| c.x >= 0 && c.x + c.w <= 6 && c.y >= 0),
                    "round {round}: {after:?}"
                );
            }
        }
    }

    #[test]
    fn a_card_can_go_no_further_than_directly_beneath_the_others() {
        let cells = [at(0, 0, 2, 1), at(0, 1, 2, 2), at(2, 0, 2, 4)];
        assert_eq!(deepest_row(&cells, 0), 4);
    }

    #[test]
    fn the_dragged_card_does_not_hold_its_own_floor_down() {
        assert_eq!(deepest_row(&[at(0, 5, 2, 3), at(2, 0, 2, 1)], 0), 1);
        assert_eq!(deepest_row(&[at(0, 5, 2, 3)], 0), 0);
    }

    #[test]
    fn a_new_widget_takes_the_first_gap_it_fits() {
        let cells = [at(0, 0, 4, 1), at(0, 1, 6, 1)];
        assert_eq!(first_free_slot(&cells, 2, 1, 6), at(4, 0, 2, 1));
        assert_eq!(first_free_slot(&cells, 3, 1, 6), at(0, 2, 3, 1));
        assert_eq!(first_free_slot(&[], 6, 2, 6), at(0, 0, 6, 2));
    }
}

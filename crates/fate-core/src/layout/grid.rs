// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Between cells and pixels.

use super::{GridCell, Point};

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PixelRect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

/// The size of a grid's cells at the width it currently has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridMetrics {
    columns: i32,
    column_width: f64,
    row_pitch: f64,
    gap: f64,
}

impl GridMetrics {
    /// A grid of `columns` across `width` pixels, with rows this high and this gap between cells.
    #[must_use]
    pub fn new(columns: i32, width: f64, row_height: f64, gap: f64) -> Self {
        let columns = columns.max(1);
        Self {
            columns,
            column_width: ((width + gap) / f64::from(columns)).max(1.0),
            row_pitch: (row_height + gap).max(1.0),
            gap,
        }
    }

    /// The number of columns.
    #[must_use]
    pub const fn columns(&self) -> i32 {
        self.columns
    }

    /// The distance from one column's left edge to the next's.
    #[must_use]
    pub const fn column_width(&self) -> f64 {
        self.column_width
    }

    /// The distance from one row's top edge to the next's.
    #[must_use]
    pub const fn row_pitch(&self) -> f64 {
        self.row_pitch
    }

    /// Where a widget covering these cells is drawn.
    #[must_use]
    pub fn rect(&self, cell: GridCell) -> PixelRect {
        let size =
            |cells: i32, pitch: f64| f64::from(cells.max(1)).mul_add(pitch, -self.gap).max(1.0);
        PixelRect {
            x: f64::from(cell.x.max(0)) * self.column_width,
            y: f64::from(cell.y.max(0)) * self.row_pitch,
            w: size(cell.w, self.column_width),
            h: size(cell.h, self.row_pitch),
        }
    }

    /// The height that holds every widget.
    #[must_use]
    pub fn content_height(&self, cells: &[GridCell]) -> f64 {
        let rows = cells
            .iter()
            .map(|cell| cell.y + cell.h.max(1))
            .max()
            .unwrap_or(0);
        f64::from(rows).mul_add(self.row_pitch, -self.gap).max(0.0)
    }

    /// The column and row a card whose corner is here should settle into: the nearest, rather
    /// than the one the corner is inside.
    ///
    /// The card is drawn under the pointer while it moves. Truncating, one shown nine tenths of
    /// the way into the next column would still claim the last, and the outline of where it will
    /// land would lag visibly behind it.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    pub fn nearest_cell(&self, corner: Point) -> (i32, i32) {
        (
            (corner.x / self.column_width).round() as i32,
            (corner.y / self.row_pitch).round() as i32,
        )
    }

    /// The column and row under a point, held inside the grid.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    pub fn cell_at(&self, point: Point) -> (i32, i32) {
        (
            ((point.x / self.column_width).floor() as i32).clamp(0, self.columns - 1),
            ((point.y / self.row_pitch).floor() as i32).max(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Columns of 100 and rows of 94, gap included.
    fn grid() -> GridMetrics {
        GridMetrics::new(6, 590.0, 84.0, 10.0)
    }

    #[test]
    fn a_card_settles_into_the_nearest_cell() {
        for (x, y, cell) in [
            (0.0, 0.0, (0, 0)),
            (49.0, 46.0, (0, 0)),
            (50.0, 47.0, (1, 1)),
            (190.0, 180.0, (2, 2)),
            (-30.0, -40.0, (0, 0)),
        ] {
            assert_eq!(grid().nearest_cell(Point { x, y }), cell);
        }
    }

    #[test]
    fn a_card_fills_its_cells_less_the_gap() {
        let rect = grid().rect(GridCell::new(1, 2, 3, 2));
        assert_eq!(
            (rect.x, rect.y, rect.w, rect.h),
            (100.0, 188.0, 290.0, 178.0)
        );
        assert!((grid().content_height(&[GridCell::new(0, 1, 1, 2)]) - 272.0).abs() < 1e-9);
        assert!(grid().content_height(&[]).abs() < 1e-9);
    }

    #[test]
    fn a_point_off_the_side_is_in_the_last_column() {
        let far = Point { x: 9000.0, y: -5.0 };
        assert_eq!(grid().cell_at(far), (5, 0));
        assert_eq!(grid().cell_at(Point { x: 199.0, y: 95.0 }), (1, 1));
    }
}

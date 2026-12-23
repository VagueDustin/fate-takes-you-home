// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared value types: physical rectangles, logical sizes, colours.

use windows::Win32::Foundation::RECT;

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

impl Rect {
    /// A rectangle from its top-left corner and size.
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// One past the rightmost column.
    #[must_use]
    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    /// One past the lowest row.
    #[must_use]
    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// Whether the rectangle covers no pixels.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Whether a point is inside. The right and bottom edges are outside, as Win32 has it.
    #[must_use]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The rectangle grown by the same amount on every side.
    #[must_use]
    pub const fn inflated(self, by: i32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + by * 2,
            self.height + by * 2,
        )
    }
}

impl From<RECT> for Rect {
    fn from(rect: RECT) -> Self {
        Self::new(
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    }
}

impl From<Rect> for RECT {
    fn from(rect: Rect) -> Self {
        Self {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        }
    }
}

/// A size in device-independent pixels, before any display's scale is applied.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LogicalSize {
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

impl LogicalSize {
    /// A size from its width and height.
    #[must_use]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// An opaque colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_the_far_edge_is_outside() {
        let rect = Rect::new(10, 20, 30, 40);

        assert!(rect.contains(10, 20));
        assert!(rect.contains(39, 59));
        assert!(!rect.contains(40, 30));
        assert!(!rect.contains(20, 60));
        assert!(!rect.contains(9, 30));
    }

    #[test]
    fn a_rectangle_survives_the_trip_through_win32() {
        let rect = Rect::new(-1920, 12, 368, 400);

        assert_eq!(Rect::from(RECT::from(rect)), rect);
    }
}

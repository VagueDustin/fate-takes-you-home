// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A list while somebody is putting it in order.
//!
//! The rows never change places here. Each has a slot, which is where it is drawn, and moving one
//! only hands out the slots again. A window built on that can slide its rows about without ever
//! building one afresh, so the row being dragged keeps the pointer and the one being moved by
//! keyboard keeps the focus.

/// Which row is in which slot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Arrangement {
    rows: Vec<String>,
    /// Row numbers, by slot.
    order: Vec<usize>,
}

impl Arrangement {
    /// The rows in the order they are in now.
    pub fn new(ids: impl IntoIterator<Item = String>) -> Self {
        let rows: Vec<String> = ids.into_iter().collect();
        let order = (0..rows.len()).collect();
        Self { rows, order }
    }

    /// What each row is, by row number.
    #[must_use]
    pub fn rows(&self) -> &[String] {
        &self.rows
    }

    /// Where a row is drawn.
    #[must_use]
    pub fn slot(&self, row: usize) -> Option<usize> {
        self.order.iter().position(|&other| other == row)
    }

    /// What is in each slot, from the first to the last.
    pub fn in_order(&self) -> impl Iterator<Item = &str> {
        self.order
            .iter()
            .filter_map(|&row| self.rows.get(row).map(String::as_str))
    }

    /// Moves a row to a slot, or to the last one if there are not that many. The rows between make
    /// room. Returns whether anything moved.
    pub fn move_to(&mut self, row: usize, slot: usize) -> bool {
        let Some(from) = self.slot(row) else {
            return false;
        };
        let to = slot.min(self.order.len() - 1);
        if from == to {
            return false;
        }
        self.order.remove(from);
        self.order.insert(to, row);
        true
    }

    /// Takes in a list that has changed elsewhere, in its order. Rows that are still wanted keep
    /// their numbers relative to one another, and new ones come after them.
    pub fn follow(&mut self, ids: &[String]) {
        self.rows.retain(|row| ids.contains(row));
        for id in ids {
            if !self.rows.contains(id) {
                self.rows.push(id.clone());
            }
        }
        self.order = ids
            .iter()
            .filter_map(|id| self.rows.iter().position(|row| row == id))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    fn order(arrangement: &Arrangement) -> Vec<&str> {
        arrangement.in_order().collect()
    }

    #[test]
    fn the_rows_between_make_room_and_no_row_is_renumbered() {
        let mut list = Arrangement::new(of(&["a", "b", "c", "d"]));
        assert!(list.move_to(0, 2));
        assert_eq!(order(&list), ["b", "c", "a", "d"]);
        assert_eq!(list.rows(), of(&["a", "b", "c", "d"]));
        assert_eq!((list.slot(0), list.slot(1)), (Some(2), Some(0)));
        assert!(list.move_to(3, 0));
        assert_eq!(order(&list), ["d", "b", "c", "a"]);
    }

    #[test]
    fn past_the_end_is_the_end_and_nowhere_is_no_move() {
        let mut list = Arrangement::new(of(&["a", "b", "c"]));
        assert!(list.move_to(0, 99));
        assert_eq!(order(&list), ["b", "c", "a"]);
        assert!(!list.move_to(0, 99));
        assert!(!list.move_to(7, 0));
        assert!(!Arrangement::default().move_to(0, 0));
    }

    #[test]
    fn a_change_made_elsewhere_keeps_the_rows_that_are_still_there() {
        let mut list = Arrangement::new(of(&["a", "b", "c"]));
        list.move_to(2, 0);
        list.follow(&of(&["c", "new", "b"]));
        assert_eq!(list.rows(), of(&["b", "c", "new"]));
        assert_eq!(order(&list), ["c", "new", "b"]);
    }
}

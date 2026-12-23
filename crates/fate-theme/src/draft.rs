// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A theme being edited, and the way back.

use std::mem;

use crate::document::ThemeDocument;

/// More steps back than anybody takes, and still only a few hundred short documents.
const LONGEST_MEMORY: usize = 200;

/// A document with everything that has been done to it.
///
/// `W` says what an edit was made to. Edits to one thing that follow each other are one step, so a
/// colour dragged across the picker goes back in one press and not in three hundred.
#[derive(Debug, Clone)]
pub struct Draft<W> {
    original: ThemeDocument,
    current: ThemeDocument,
    past: Vec<ThemeDocument>,
    future: Vec<ThemeDocument>,
    run: Option<W>,
}

impl<W: PartialEq> Draft<W> {
    /// Starts from a document.
    #[must_use]
    pub fn new(mut document: ThemeDocument) -> Self {
        document.drop_empty_sections();
        Self {
            original: document.clone(),
            current: document,
            past: Vec::new(),
            future: Vec::new(),
            run: None,
        }
    }

    /// The document as it is now.
    #[must_use]
    pub const fn document(&self) -> &ThemeDocument {
        &self.current
    }

    /// The document as it was at the start.
    #[must_use]
    pub const fn original(&self) -> &ThemeDocument {
        &self.original
    }

    /// Whether there is anything to save.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.current != self.original
    }

    /// Changes something.
    pub fn edit(&mut self, what: W, change: impl FnOnce(&mut ThemeDocument)) {
        let before = self.current.clone();
        change(&mut self.current);
        self.current.drop_empty_sections();
        if self.run.as_ref() == Some(&what) {
            return;
        }
        // What changed nothing leaves nothing to go back to, and must not cost the way forward.
        if self.current == before {
            return;
        }
        self.run = Some(what);
        self.future.clear();
        self.past.push(before);
        if self.past.len() > LONGEST_MEMORY {
            self.past.remove(0);
        }
    }

    /// Ends the step, because the pointer was let go of. The next edit is a new one, even to the
    /// same thing.
    pub fn settle(&mut self) {
        if self.run.take().is_some() && self.past.last() == Some(&self.current) {
            self.past.pop();
        }
    }

    /// Whether there is a step to take back.
    #[must_use]
    pub const fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether a step that was taken back can be done again.
    #[must_use]
    pub const fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Takes back the last step. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        self.settle();
        let Some(before) = self.past.pop() else {
            return false;
        };
        self.future.push(mem::replace(&mut self.current, before));
        true
    }

    /// Does the last step taken back again. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        self.settle();
        let Some(after) = self.future.pop() else {
            return false;
        };
        self.past.push(mem::replace(&mut self.current, after));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft<&'static str> {
        Draft::new(ThemeDocument::default())
    }

    fn name<'a>(draft: &'a Draft<&'static str>) -> Option<&'a str> {
        draft.document().name.as_deref()
    }

    fn call(draft: &mut Draft<&'static str>, name: &str) {
        draft.edit("name", |document| document.name = Some(name.to_owned()));
    }

    #[test]
    fn a_drag_is_one_step_back() {
        let mut draft = draft();
        for step in ["B", "Br", "Brass"] {
            call(&mut draft, step);
        }
        draft.settle();
        call(&mut draft, "Bronze");
        assert!(draft.undo());
        assert_eq!(name(&draft), Some("Brass"));
        assert!(draft.undo());
        assert_eq!(name(&draft), None);
        assert!(!draft.undo());
        assert!(!draft.is_changed());
    }

    #[test]
    fn edits_to_two_things_are_two_steps() {
        let mut draft = draft();
        call(&mut draft, "Brass");
        draft.edit("author", |document| {
            document.author = Some("Somebody".to_owned());
        });
        draft.undo();
        assert_eq!(name(&draft), Some("Brass"));
        assert_eq!(draft.document().author, None);
    }

    #[test]
    fn what_was_taken_back_can_be_done_again_until_something_else_is() {
        let mut draft = draft();
        call(&mut draft, "Brass");
        draft.undo();
        assert!(draft.redo());
        assert_eq!(name(&draft), Some("Brass"));
        assert!(!draft.can_redo());

        draft.undo();
        call(&mut draft, "Bronze");
        assert!(!draft.can_redo());
    }

    #[test]
    fn a_press_that_changes_nothing_is_not_a_step() {
        let mut draft = draft();
        draft.edit("name", |_| {});
        draft.settle();
        assert!(!draft.can_undo());

        call(&mut draft, "Brass");
        draft.settle();
        // Dragged away and back again before letting go.
        call(&mut draft, "Bronze");
        call(&mut draft, "Brass");
        draft.settle();
        draft.undo();
        assert_eq!(name(&draft), None);
    }

    #[test]
    fn going_back_to_where_it_started_leaves_nothing_to_save() {
        let mut draft = draft();
        call(&mut draft, "Brass");
        assert!(draft.is_changed());
        draft.edit("name", |document| document.name = None);
        assert!(!draft.is_changed());
        assert_eq!(draft.original(), draft.document());
    }

    #[test]
    fn setting_something_and_putting_it_back_leaves_no_empty_section_behind() {
        use crate::knobs::{Knob, KnobValue};
        let mut draft = draft();
        draft.edit("pace", |document| {
            Knob::Pace.write(document, KnobValue::Number(2.0))
        });
        assert!(draft.is_changed());
        draft.edit("reset", |document| Knob::Pace.clear(document));
        assert!(!draft.is_changed());
    }

    #[test]
    fn the_memory_does_not_grow_for_ever() {
        let mut draft = draft();
        for step in 0..LONGEST_MEMORY + 20 {
            call(&mut draft, &step.to_string());
            draft.settle();
        }
        assert_eq!(draft.past.len(), LONGEST_MEMORY);
    }
}

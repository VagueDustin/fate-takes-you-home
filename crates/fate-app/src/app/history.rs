// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Going back to the page you came from, and forward again.

use std::rc::Rc;

use slint::{ComponentHandle, SharedString};

use super::actions::Surface;
use super::theme_tools::Leave;
use super::{App, Page};
use crate::ui;

/// Further back than anybody remembers having been.
const LIMIT: usize = 32;

/// A page as it was left. A room fills in the search on Everything, so the search is part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    page: Page,
    query: SharedString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Back,
    Forward,
}

/// The pages behind and ahead of this one, the nearest last.
#[derive(Debug, Default)]
pub(super) struct History {
    behind: Vec<Place>,
    ahead: Vec<Place>,
}

impl History {
    /// Somebody has gone on from a page by themselves, so there is nothing ahead any more.
    fn left(&mut self, from: Place) {
        self.ahead.clear();
        self.behind.push(from);
        if self.behind.len() > LIMIT {
            self.behind.remove(0);
        }
    }

    fn next(&self, way: Way) -> Option<&Place> {
        match way {
            Way::Back => self.behind.last(),
            Way::Forward => self.ahead.last(),
        }
    }

    /// Takes one step from `here`, and says where that leads.
    fn step(&mut self, here: Place, way: Way) -> Option<Place> {
        let (from, to) = match way {
            Way::Back => (&mut self.behind, &mut self.ahead),
            Way::Forward => (&mut self.ahead, &mut self.behind),
        };
        let place = from.pop()?;
        to.push(here);
        Some(place)
    }
}

impl App {
    /// The page on show.
    pub(super) fn page(&self) -> Page {
        Page::at(self.main.global::<ui::App>().get_page())
    }

    fn place(&self) -> Place {
        Place {
            page: self.page(),
            query: self.main.global::<ui::Browser>().get_query(),
        }
    }

    /// Remembers the page being left for another.
    pub(super) fn leaving_for(&self, page: Page) {
        let here = self.place();
        if here.page != page {
            self.history.borrow_mut().left(here);
        }
    }

    /// Alt and an arrow, or the buttons on the side of a mouse.
    pub(super) fn step_pages(self: &Rc<Self>, way: Way) {
        let welcome = self.main.global::<ui::Welcome>();
        // Whatever is on top of the page has to be dealt with first, and arranging has a Cancel of
        // its own.
        if self.main.global::<ui::Confirm>().get_open()
            || welcome.get_open()
            || welcome.get_touring()
            || (self.page() == Page::Home && self.main.global::<ui::Layout>().get_arranging())
        {
            return;
        }
        if way == Way::Back && self.main.global::<ui::Details>().get_open() {
            self.close_details();
            return;
        }
        let next = self.history.borrow().next(way).map(|place| place.page);
        let Some(page) = next else {
            return;
        };
        // The theme page is where the editor is, so a step there leaves nothing.
        if page != Page::Appearance && self.is_held_by_editor(Leave::Step(way)) {
            return;
        }
        let here = self.place();
        let Some(place) = self.history.borrow_mut().step(here, way) else {
            return;
        };
        self.main.global::<ui::Browser>().set_query(place.query);
        self.search();
        self.show_page(place.page);
        self.settle_focus(Surface::Main);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(page: Page, query: &str) -> Place {
        Place {
            page,
            query: query.into(),
        }
    }

    #[test]
    fn back_and_forward_go_over_the_same_pages_as_they_were_left() {
        let mut history = History::default();
        assert_eq!(history.step(place(Page::Home, ""), Way::Back), None);

        // Home, then a room, then Settings.
        history.left(place(Page::Home, ""));
        history.left(place(Page::Everything, "Kitchen"));
        let settings = place(Page::Settings, "Kitchen");

        let room = history.step(settings.clone(), Way::Back);
        assert_eq!(room, Some(place(Page::Everything, "Kitchen")));
        let home = history.step(place(Page::Everything, "Kit"), Way::Back);
        assert_eq!(home, Some(place(Page::Home, "")));
        assert_eq!(history.next(Way::Back), None);

        let room = history.step(place(Page::Home, ""), Way::Forward);
        assert_eq!(room, Some(place(Page::Everything, "Kit")));
        assert_eq!(history.next(Way::Forward), Some(&settings));
    }

    #[test]
    fn going_somewhere_new_leaves_nothing_to_go_forward_to() {
        let mut history = History::default();
        history.left(place(Page::Home, ""));
        history.step(place(Page::About, ""), Way::Back);
        assert!(history.next(Way::Forward).is_some());
        history.left(place(Page::Home, ""));
        assert_eq!(history.next(Way::Forward), None);
        assert!(history.next(Way::Back).is_some());
    }

    #[test]
    fn a_long_day_does_not_fill_the_memory() {
        let mut history = History::default();
        for step in 0..LIMIT * 3 {
            history.left(place(Page::Everything, &step.to_string()));
        }
        assert_eq!(history.behind.len(), LIMIT);
        let last = (LIMIT * 3 - 1).to_string();
        assert_eq!(
            history.next(Way::Back),
            Some(&place(Page::Everything, &last))
        );
    }
}

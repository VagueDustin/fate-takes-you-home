// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Turning what Explorer reports about the icon into what the user did.

use std::time::{Duration, Instant};

use windows::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_RBUTTONUP,
};

const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

/// How close together two reports have to be to be the same click.
///
/// Explorer describes one click both the old way and the new way, and opening the panel twice in a
/// row closes it again. Far shorter than two deliberate clicks, so clicking to close still works.
const SAME_CLICK: Duration = Duration::from_millis(120);

/// What the user did to the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gesture {
    Click,
    DoubleClick,
    MiddleClick,
    Menu,
}

/// Follows the reports about one icon.
#[derive(Debug, Default)]
pub(super) struct GestureReader {
    last_click: Option<Instant>,
    last_menu: Option<Instant>,
    /// Set between a double click and the release that ends it.
    awaiting_release: bool,
    pressed_at: Option<Instant>,
}

impl GestureReader {
    /// When the button went down for the click just read, if Explorer said. Good for one click: a
    /// choice made with Enter has no press, and must not be given the last one's.
    pub(super) fn take_press(&mut self) -> Option<Instant> {
        self.pressed_at.take()
    }

    /// What a report means, if anything new.
    pub(super) fn read(&mut self, notification: u32, now: Instant) -> Option<Gesture> {
        match notification {
            WM_LBUTTONDOWN => {
                self.awaiting_release = false;
                self.pressed_at = Some(now);
                None
            }
            WM_LBUTTONUP | NIN_SELECT => {
                // The release that ends a double click is not a click of its own. Taking it for
                // one would put the panel back over the window the double click just opened.
                if std::mem::take(&mut self.awaiting_release) {
                    self.last_click = Some(now);
                    return None;
                }

                is_new(&mut self.last_click, now).then_some(Gesture::Click)
            }
            NIN_KEYSELECT => {
                // A press that was dragged off the icon was never followed by a click.
                self.pressed_at = None;
                is_new(&mut self.last_click, now).then_some(Gesture::Click)
            }
            WM_LBUTTONDBLCLK => {
                self.awaiting_release = true;
                Some(Gesture::DoubleClick)
            }
            WM_MBUTTONUP => Some(Gesture::MiddleClick),
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                is_new(&mut self.last_menu, now).then_some(Gesture::Menu)
            }
            _ => None,
        }
    }
}

/// Whether this is a new click rather than another report of the last one, remembering it if so.
fn is_new(last: &mut Option<Instant>, now: Instant) -> bool {
    let repeated = last.is_some_and(|last| now.duration_since(last) < SAME_CLICK);

    if !repeated {
        *last = Some(now);
    }
    !repeated
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds reports to a reader, each with its time in milliseconds.
    fn read(reports: &[(u64, u32)]) -> Vec<Gesture> {
        let start = Instant::now();
        let mut reader = GestureReader::default();

        reports
            .iter()
            .filter_map(|&(at, report)| reader.read(report, start + Duration::from_millis(at)))
            .collect()
    }

    #[test]
    fn one_click_reported_both_ways_opens_the_panel_once() {
        let gestures = read(&[(0, WM_LBUTTONDOWN), (80, WM_LBUTTONUP), (81, NIN_SELECT)]);

        assert_eq!(gestures, [Gesture::Click]);
    }

    #[test]
    fn a_click_knows_when_it_was_pressed_and_enter_does_not_borrow_it() {
        let start = Instant::now();
        let mut reader = GestureReader::default();
        reader.read(WM_LBUTTONDOWN, start);
        reader.read(WM_LBUTTONUP, start + Duration::from_millis(900));
        assert_eq!(reader.take_press(), Some(start));

        reader.read(NIN_KEYSELECT, start + Duration::from_secs(5));
        assert_eq!(reader.take_press(), None);

        reader.read(WM_LBUTTONDOWN, start + Duration::from_secs(8));
        reader.read(NIN_KEYSELECT, start + Duration::from_secs(9));
        assert_eq!(reader.take_press(), None);
    }

    #[test]
    fn a_deliberate_second_click_still_closes_the_panel() {
        let gestures = read(&[(0, NIN_SELECT), (700, NIN_SELECT)]);

        assert_eq!(gestures, [Gesture::Click, Gesture::Click]);
    }

    #[test]
    fn a_double_click_is_a_click_at_once_and_then_only_the_double_click() {
        let gestures = read(&[
            (0, WM_LBUTTONDOWN),
            (70, WM_LBUTTONUP),
            (71, NIN_SELECT),
            (200, WM_LBUTTONDBLCLK),
            (290, WM_LBUTTONUP),
            (291, NIN_SELECT),
        ]);

        assert_eq!(gestures, [Gesture::Click, Gesture::DoubleClick]);
    }

    #[test]
    fn a_click_after_a_double_click_whose_release_was_lost_still_counts() {
        let gestures = read(&[
            (0, WM_LBUTTONDBLCLK),
            (900, WM_LBUTTONDOWN),
            (980, WM_LBUTTONUP),
        ]);

        assert_eq!(gestures, [Gesture::DoubleClick, Gesture::Click]);
    }

    #[test]
    fn enter_on_the_icon_is_a_click_however_often_it_is_reported() {
        let gestures = read(&[(0, NIN_KEYSELECT), (1, NIN_KEYSELECT)]);

        assert_eq!(gestures, [Gesture::Click]);
    }

    #[test]
    fn a_right_click_reported_both_ways_opens_one_menu() {
        let gestures = read(&[
            (0, WM_RBUTTONUP),
            (1, WM_CONTEXTMENU),
            (900, WM_CONTEXTMENU),
        ]);

        assert_eq!(gestures, [Gesture::Menu, Gesture::Menu]);
    }

    #[test]
    fn hovering_and_middle_clicking_are_told_apart() {
        assert_eq!(
            read(&[(0, 0x0200), (5, WM_MBUTTONUP)]),
            [Gesture::MiddleClick]
        );
    }
}

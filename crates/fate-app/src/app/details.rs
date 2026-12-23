// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The sheet with everything one device can do.

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fate_core::sparkline::Sparkline;
use fate_ha::HistoryPoint;
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};

use super::actions::{Surface, Wish};
use super::{App, Message};
use crate::board::is_numeric;
use crate::controls;
use crate::ui::{self, ControlData};

/// A slider has to rest this long before its value is sent.
const REST: Duration = Duration::from_millis(160);

/// How long after that the server's own idea of the value is ignored. A lamp fading to a new
/// colour reports every step on the way, and the thumb would chase them.
const HOLD: Duration = Duration::from_millis(1300);

/// Enough points for a smooth line this wide.
const GRAPH_POINTS: usize = 180;

/// The open sheet.
#[derive(Default)]
pub(super) struct Details {
    entity: RefCell<Option<String>>,
    controls: Rc<VecModel<ControlData>>,
    held: RefCell<Option<Held>>,
    /// What to do, in turn, once a device has answered the last thing it was asked, or somebody
    /// has answered the question about it.
    pub(super) waiting: RefCell<Vec<(String, Wish)>>,
    timer: Timer,
}

impl Details {
    /// Keeps a wish until its device is free. A value takes the place of an earlier one for the same
    /// control: nobody wants a lamp to visit every colour the slider passed through. A button is
    /// one more press each time.
    pub(super) fn wait(&self, id: &str, wish: Wish) {
        let mut waiting = self.waiting.borrow_mut();
        if wish.is_value() {
            waiting.retain(|(other, earlier)| other != id || earlier.control() != wish.control());
        }
        waiting.push((id.to_owned(), wish));
    }

    /// Gives up on everything that was waiting.
    pub(super) fn forget_waiting(&self) {
        self.waiting.take();
        // A value that waited is no longer on its way, and the slider goes back to the truth.
        self.held.take();
    }
}

/// A slider that belongs to the finger for the moment.
struct Held {
    control: SharedString,
    value: f32,
    /// When the server's word counts again. Not while the value has yet to be sent.
    until: Option<Instant>,
}

impl App {
    pub(super) fn open_details(self: &Rc<Self>, id: &str) {
        // Gone since the list was drawn. Opened anyway, the sheet would show the last device.
        if self.board.borrow().tile(id).is_none() {
            return;
        }
        self.settle_label();
        self.details.held.take();
        self.details.entity.replace(Some(id.to_owned()));
        self.details.controls.set_vec(Vec::new());
        let sheet = self.main.global::<ui::Details>();
        sheet.set_controls(self.details.controls.clone().into());
        for clear in [ui::Details::set_graph, ui::Details::set_graph_area] {
            clear(&sheet, SharedString::default());
        }
        self.refresh_details();
        self.show_pin();
        sheet.set_open(true);
        self.settle_focus(Surface::Main);

        if self.board.borrow().tile(id).is_some_and(is_numeric) {
            let (hub, outbox, entity_id) = (self.hub.clone(), self.outbox.clone(), id.to_owned());
            self.setup.runtime.spawn(async move {
                let points = hub
                    .history(&entity_id, Duration::from_secs(24 * 60 * 60))
                    .await;
                let _ = outbox.send(Message::History { entity_id, points });
            });
        }
    }

    pub(super) fn close_details(&self) {
        self.settle_label();
        let sheet = self.main.global::<ui::Details>();
        self.details.entity.take();
        if sheet.get_open() {
            sheet.set_open(false);
            self.settle_focus(Surface::Main);
        }
    }

    pub(super) fn details_entity(&self) -> Option<String> {
        self.details.entity.borrow().clone()
    }

    pub(super) fn refresh_details_of(&self, id: &str) {
        if self.details.entity.borrow().as_deref() == Some(id) {
            self.refresh_details();
        }
    }

    /// Draws the sheet again from the device as it is now.
    pub(super) fn refresh_details(&self) {
        let Some(id) = self.details_entity() else {
            return;
        };
        let now = Instant::now();
        let board = self.board.borrow();
        let (Some(tile), Some(data)) = (board.tile(&id), board.data(&id, now)) else {
            drop(board);
            self.close_details();
            return;
        };
        self.main.global::<ui::Details>().set_tile(data);

        let mut fresh = controls::build(tile, &tile.view(now));
        let mut held = self.details.held.borrow_mut();
        if held
            .as_ref()
            .is_some_and(|held| held.until.is_some_and(|until| now >= until))
        {
            held.take();
        }
        if let Some(held) = &*held
            && let Some(control) = fresh.iter_mut().find(|control| control.id == held.control)
        {
            control.value = held.value;
            if let Some(reading) = controls::reading(tile, &held.control, held.value.into()) {
                control.text = reading.into();
            }
        }
        let shown = &self.details.controls;
        // The ones at the top that are still there are kept, however the rest have changed. The one
        // just used is usually among them, and built again it would lose the keyboard.
        let kept = shown
            .iter()
            .zip(&fresh)
            .take_while(|(old, new)| old.id == new.id && old.kind == new.kind)
            .count();
        while shown.row_count() > kept {
            shown.remove(shown.row_count() - 1);
        }
        for (index, mut control) in fresh.into_iter().enumerate() {
            let old = shown.row_data(index);
            if let Some(old) = &old {
                keep_buttons(old, &mut control);
            }
            match old {
                Some(old) if same(&old, &control) => {}
                Some(_) => shown.set_row_data(index, control),
                None => shown.push(control),
            }
        }
    }

    /// A slider or stepper moved.
    pub(super) fn set_value(self: &Rc<Self>, control: SharedString, value: f32) {
        let Some(id) = self.details_entity() else {
            return;
        };
        if control == controls::LEVEL {
            self.drag(&id, value, Surface::Main);
            return;
        }
        self.slid_in(Surface::Main);
        self.moved_on();
        // Moving on to another control within a moment of the last must not lose the last.
        let left = self.details.held.take().filter(|held| {
            held.until.is_none() && held.control != control && self.details.timer.running()
        });
        if let Some(Held { control, value, .. }) = left {
            self.grant(&id, Wish::Number { control, value });
        }
        self.details.held.replace(Some(Held {
            control: control.clone(),
            value,
            until: None,
        }));
        self.refresh_details();
        let app = Rc::downgrade(self);
        self.details
            .timer
            .start(TimerMode::SingleShot, REST, move || {
                let Some(app) = app.upgrade() else {
                    return;
                };
                app.grant(
                    &id,
                    Wish::Number {
                        control: control.clone(),
                        value,
                    },
                );
            });
    }

    /// The held value is on its way. The truth goes up once the device has had time to act on it,
    /// whatever became of the command.
    pub(super) fn release_held(self: &Rc<Self>, id: &str) {
        if self.details_entity().as_deref() == Some(id)
            && let Some(held) = &mut *self.details.held.borrow_mut()
        {
            held.until = Some(Instant::now() + HOLD);
        }
        let app = Rc::downgrade(self);
        Timer::single_shot(HOLD, move || {
            if let Some(app) = app.upgrade() {
                app.refresh_details();
            }
        });
    }

    /// Does what was asked while the device was busy with something else, in the order it was
    /// asked, until the device is busy again or somebody has to be asked about it.
    ///
    /// Whatever needs no question goes past what is held up by one: Stop has to reach a gate that
    /// is closing whatever is being asked about it.
    ///
    /// A wish can turn out to have nothing to send. The next is taken at once then, or it would
    /// wait for an answer to something unrelated, and a door could be unlocked hours after the
    /// button was pressed.
    pub(super) fn grant_waiting(self: &Rc<Self>, id: &str) {
        loop {
            let has_gone = self.board.borrow().tile(id).is_none();
            let wish = {
                let mut waiting = self.details.waiting.borrow_mut();
                if has_gone {
                    waiting.retain(|(other, _)| other != id);
                    return;
                }
                let next = waiting
                    .iter()
                    .position(|(other, wish)| other == id && !self.has_to_wait(id, wish));
                let Some(place) = next else {
                    return;
                };
                waiting.remove(place).1
            };
            self.grant(id, wish);
        }
    }

    /// The same for every device, once a question that held some of them up has been answered.
    pub(super) fn grant_all_waiting(self: &Rc<Self>) {
        let waiting = self.details.waiting.borrow();
        let ids: Vec<String> = waiting.iter().map(|(id, _)| id.clone()).collect();
        drop(waiting);
        for id in ids {
            self.grant_waiting(&id);
        }
    }

    pub(super) fn choose(self: &Rc<Self>, control: &str, index: i32) {
        let Some(id) = self.details_entity() else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            let control = control.to_owned();
            self.grant(&id, Wish::Choice { control, index });
        }
    }

    pub(super) fn draw_history(&self, id: &str, points: &[HistoryPoint]) {
        if self.details_entity().as_deref() != Some(id) {
            return;
        }
        let unit = self
            .board
            .borrow()
            .tile(id)
            .and_then(|tile| tile.entity().attr_string("unit_of_measurement"));
        if let Some(line) = Sparkline::new(points, unit.as_deref()) {
            let (stroke, area) = outline(&line.points);
            let sheet = self.main.global::<ui::Details>();
            sheet.set_graph(stroke.into());
            sheet.set_graph_area(area.into());
            sheet.set_graph_range(line.range.as_str().into());
        }
    }
}

/// Carries a row of buttons over when it is still the same ones, changing only what is different
/// about each. A new model would have every button built again, and the one just pressed would lose
/// the keyboard.
fn keep_buttons(old: &ControlData, control: &mut ControlData) {
    let ids = |control: &ControlData| -> Vec<SharedString> {
        control.actions.iter().map(|action| action.id).collect()
    };
    if ids(old) != ids(control) {
        return;
    }
    for (row, action) in control.actions.iter().enumerate() {
        if old.actions.row_data(row).as_ref() != Some(&action) {
            old.actions.set_row_data(row, action);
        }
    }
    control.actions = old.actions.clone();
}

/// The line and the area under it, as path commands on a 100 by 100 grid.
pub(super) fn outline(points: &[(f64, f64)]) -> (String, String) {
    let every = points.len().div_ceil(GRAPH_POINTS).max(1);
    let mut stroke = String::new();
    // The last point is where the sensor is now, so it is kept whatever the thinning says.
    let kept = points
        .iter()
        .enumerate()
        .filter(|(index, _)| index % every == 0 || index + 1 == points.len());
    for (index, (along, up)) in kept {
        let command = if index == 0 { 'M' } else { 'L' };
        // Kept off the top and bottom edges, where half the line's width would be cut away.
        let _ = write!(
            stroke,
            "{command}{:.2},{:.2} ",
            along * 100.0,
            92.0 - up * 84.0
        );
    }
    let area = format!("{stroke}L100,100 L0,100 Z");
    (stroke, area)
}

/// Whether two controls look the same. Their models are always different objects, so comparing
/// the structs would call every refresh a change and rebuild what is under the pointer.
fn same(one: &ControlData, other: &ControlData) -> bool {
    one.kind == other.kind
        && one.id == other.id
        && one.label == other.label
        && one.text == other.text
        && one.value == other.value
        && one.minimum == other.minimum
        && one.maximum == other.maximum
        && one.current == other.current
        && one.options.iter().eq(other.options.iter())
        && one.actions.iter().eq(other.actions.iter())
        && one.swatches.iter().eq(other.swatches.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_history_is_thinned_but_still_ends_at_the_latest_reading() {
        let points: Vec<(f64, f64)> = (0..5000)
            .map(|index| (f64::from(index) / 4999.0, 0.5))
            .collect();
        let (stroke, area) = outline(&points);
        assert!(stroke.matches('L').count() <= GRAPH_POINTS);
        assert!(stroke.starts_with("M0.00,50.00"));
        assert!(stroke.trim_end().ends_with("L100.00,50.00"));
        assert!(area.ends_with("L100,100 L0,100 Z"));
    }
}

#[cfg(test)]
mod waiting_tests {
    use super::*;

    fn number(control: &str, value: f32) -> Wish {
        Wish::Number {
            control: control.into(),
            value,
        }
    }

    #[test]
    fn while_a_device_is_busy_only_the_last_value_waits_but_every_press_does() {
        let details = Details::default();
        details.wait("light.a", number("colour_temp", 2700.0));
        details.wait("light.a", Wish::Action("colour:1,2,3".into()));
        details.wait("light.b", number("colour_temp", 3000.0));
        details.wait("light.a", number("colour_temp", 4000.0));
        details.wait("light.a", Wish::Action("colour:4,5,6".into()));
        for _ in 0..3 {
            details.wait("climate.a", Wish::Action("warmer".into()));
        }

        let waiting: Vec<String> = details
            .waiting
            .borrow()
            .iter()
            .map(|(id, wish)| match wish {
                Wish::Number { value, .. } => format!("{id} {value}"),
                Wish::Action(action) => format!("{id} {action}"),
                Wish::Choice { index, .. } => format!("{id} {index}"),
            })
            .collect();
        assert_eq!(
            waiting,
            [
                "light.b 3000",
                "light.a 4000",
                "light.a colour:4,5,6",
                "climate.a warmer",
                "climate.a warmer",
                "climate.a warmer",
            ]
        );
    }
}

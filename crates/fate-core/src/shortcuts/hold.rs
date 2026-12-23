// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The timing of a held key: whether a stepping shortcut is due its next step.

use std::time::{Duration, Instant};

/// The pace of a held key: four steps a second, so that a 10% step crosses the whole range in two
/// and a half seconds, slow enough to let go where you meant to.
///
/// The keyboard's own repeat is up to thirty a second, more than a light can follow.
pub const STEP_INTERVAL: Duration = Duration::from_millis(250);

/// One key combination being held, told the time rather than asking for it.
#[derive(Debug, Clone)]
pub struct HoldRepeat {
    /// How long the keys stay down before a press counts as a hold.
    delay: Duration,
    interval: Duration,
    held: Option<Held>,
}

#[derive(Debug, Clone, Copy)]
struct Held {
    pressed: Instant,
    stepped: Instant,
}

impl HoldRepeat {
    /// A hold that starts repeating after `delay`, which should be Windows' own keyboard delay.
    #[must_use]
    pub const fn new(delay: Duration, interval: Duration) -> Self {
        Self {
            delay,
            interval,
            held: None,
        }
    }

    /// Whether the keys are still being held, as far as anybody has said.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.held.is_some()
    }

    /// The keys went down and the press took its step.
    ///
    /// Starts the hold over, so a second press before the first was noticed as let go waits out
    /// the delay again.
    pub const fn pressed(&mut self, now: Instant) {
        self.held = Some(Held {
            pressed: now,
            stepped: now,
        });
    }

    /// Whether to take another step now, counting it as taken if so. Letting go ends the hold;
    /// only a new press starts another.
    ///
    /// Never stepping over one still on its way means a slow connection slows the ramp down,
    /// rather than queueing steps that carry on after the keys are let go.
    pub fn should_step(&mut self, now: Instant, keys_down: bool, step_in_flight: bool) -> bool {
        if !keys_down {
            self.held = None;
        }
        let Some(held) = &mut self.held else {
            return false;
        };
        let due = !step_in_flight
            && now.saturating_duration_since(held.pressed) >= self.delay
            && now.saturating_duration_since(held.stepped) >= self.interval;
        if due {
            held.stepped = now;
        }
        due
    }

    /// Ends the hold, as a failed step does: stepping on into a failure only repeats it.
    pub const fn stop(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hold {
        start: Instant,
        repeat: HoldRepeat,
    }

    impl Hold {
        fn new() -> Self {
            let start = Instant::now();
            let mut repeat = HoldRepeat::new(Duration::from_millis(500), STEP_INTERVAL);
            repeat.pressed(start);
            Self { start, repeat }
        }

        fn at(&self, millis: u64) -> Instant {
            self.start + Duration::from_millis(millis)
        }

        fn down(&mut self, millis: u64) -> bool {
            self.repeat.should_step(self.at(millis), true, false)
        }

        fn in_flight(&mut self, millis: u64) -> bool {
            self.repeat.should_step(self.at(millis), true, true)
        }

        fn up(&mut self, millis: u64) -> bool {
            self.repeat.should_step(self.at(millis), false, false)
        }
    }

    #[test]
    fn a_tap_is_one_step() {
        let mut hold = Hold::new();
        assert!(!hold.up(120));
        assert!(!hold.repeat.is_active());
    }

    #[test]
    fn nothing_repeats_before_the_repeat_delay() {
        let mut hold = Hold::new();
        assert!(!hold.down(300));
        assert!(!hold.down(480));
        assert!(hold.down(500));
    }

    #[test]
    fn a_held_key_steps_at_its_own_pace() {
        let mut hold = Hold::new();
        let steps = [500, 540, 700, 750, 1000].map(|millis| hold.down(millis));
        assert_eq!(steps, [true, false, false, true, true]);
    }

    #[test]
    fn no_step_is_taken_over_one_still_on_its_way() {
        let mut hold = Hold::new();
        assert!(!hold.in_flight(500));
        assert!(!hold.in_flight(900));
        assert!(hold.down(940));

        // Spaced from the late step, not from when it was first due.
        assert!(!hold.down(1000));
        assert!(hold.down(1190));
    }

    #[test]
    fn letting_go_ends_the_hold() {
        let mut hold = Hold::new();
        assert!(hold.down(500));
        assert!(!hold.up(600));
        assert!(!hold.down(2000));
        assert!(!hold.repeat.is_active());
    }

    #[test]
    fn a_failed_step_ends_the_hold() {
        let mut hold = Hold::new();
        hold.repeat.stop();
        assert!(!hold.down(500));
    }

    #[test]
    fn a_second_press_starts_the_hold_over() {
        let mut hold = Hold::new();
        hold.repeat.pressed(hold.at(400));
        assert!(!hold.down(700));
        assert!(hold.down(900));
    }
}

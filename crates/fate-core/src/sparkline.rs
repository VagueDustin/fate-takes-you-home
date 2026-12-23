// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A small history graph of one numeric entity.

use fate_ha::HistoryPoint;

use crate::numbers::format_reading;

/// Below this, readings count as unchanged rather than as noise worth blowing up.
const FLAT: f64 = 0.0001;

/// A graph ready to be stretched over whatever space it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Sparkline {
    /// Along (0 is the oldest) and up (0 is the lowest), each from 0 to 1.
    pub points: Vec<(f64, f64)>,
    /// The latest reading.
    pub current: String,
    /// The lowest and highest.
    pub range: String,
}

impl Sparkline {
    /// The graph of a history in time order. `None` when there are too few readings to join up.
    #[must_use]
    pub fn new(history: &[HistoryPoint], unit: Option<&str>) -> Option<Self> {
        let (Some(first), Some(last)) = (history.first(), history.last()) else {
            return None;
        };
        if history.len() < 2 {
            return None;
        }

        let (low, high) = history
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
                (low.min(point.value), high.max(point.value))
            });
        let span = high - low;
        let since_first =
            |point: &HistoryPoint| point.time.duration_since(first.time).as_secs_f64();
        let duration = since_first(last).max(1.0);

        let points = history
            .iter()
            .map(|point| {
                // A flat line deserves to be seen in the middle rather than on the floor.
                let up = if span < FLAT {
                    0.5
                } else {
                    (point.value - low) / span
                };
                (since_first(point) / duration, up)
            })
            .collect();

        Some(Self {
            points,
            current: format_reading(last.value, unit),
            range: format!(
                "{} to {}",
                format_reading(low, unit),
                format_reading(high, unit)
            ),
        })
    }
}

/// How far back a graph looks, in words.
#[must_use]
pub fn window_text(hours: i32) -> String {
    if hours >= 48 {
        format!("{} days", hours / 24)
    } else {
        format!("{hours} h")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(readings: &[(&str, f64)]) -> Vec<HistoryPoint> {
        readings
            .iter()
            .map(|(time, value)| HistoryPoint {
                time: format!("2026-01-02T{time}:00Z").parse().unwrap(),
                value: *value,
            })
            .collect()
    }

    #[test]
    fn readings_fill_the_space_they_are_given() {
        let line = Sparkline::new(
            &history(&[("00:00", 20.0), ("01:00", 22.0), ("04:00", 21.0)]),
            Some("°C"),
        )
        .unwrap();
        assert_eq!(line.points, [(0.0, 0.0), (0.25, 1.0), (1.0, 0.5)]);
        assert_eq!(line.current, "21 °C");
        assert_eq!(line.range, "20 °C to 22 °C");
    }

    #[test]
    fn a_flat_line_sits_in_the_middle() {
        let line = Sparkline::new(&history(&[("00:00", 5.0), ("01:00", 5.0)]), None).unwrap();
        assert_eq!(line.points, [(0.0, 0.5), (1.0, 0.5)]);
    }

    #[test]
    fn one_reading_is_not_a_graph() {
        assert_eq!(Sparkline::new(&history(&[("00:00", 5.0)]), None), None);
        assert_eq!(Sparkline::new(&[], None), None);
    }

    #[test]
    fn a_long_window_is_told_in_days() {
        assert_eq!(window_text(24), "24 h");
        assert_eq!(window_text(168), "7 days");
    }
}

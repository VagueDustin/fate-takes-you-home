// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Writing numbers the way a person, and Home Assistant, expect to read them.

use serde_json::Value;

/// Pushes a decimal half that binary stored a hair low back up to the half it was written as.
const HALF_NUDGE: f64 = 1e-9;

/// The value to one decimal place, dropping a zero, with halves away from zero: `21.5`, `22`.
pub(crate) fn one_decimal(value: f64) -> String {
    let tenths = value.abs().mul_add(10.0, HALF_NUDGE).round();
    let text = if tenths % 10.0 == 0.0 {
        format!("{:.0}", tenths / 10.0)
    } else {
        format!("{:.1}", tenths / 10.0)
    };
    with_sign(value, tenths, text)
}

/// The value to the nearest whole number, with halves away from zero.
pub(crate) fn whole(value: f64) -> String {
    let rounded = (value.abs() + HALF_NUDGE).round();
    with_sign(value, rounded, format!("{rounded:.0}"))
}

fn with_sign(value: f64, rounded: f64, text: String) -> String {
    // A reading that rounds to nothing is "0", never "-0".
    if value < 0.0 && rounded != 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// A measurement rounded to something a person would say out loud, with its unit.
#[must_use]
pub fn format_reading(value: f64, unit: Option<&str>) -> String {
    let number = if value.abs() >= 100.0 {
        whole(value)
    } else {
        one_decimal(value)
    };
    match unit {
        Some(unit) if !unit.is_empty() => format!("{number} {unit}"),
        _ => number,
    }
}

/// A percentage held to 0-100 and rounded, halves away from zero.
#[expect(clippy::cast_possible_truncation, reason = "clamped to 0-100 first")]
pub(crate) fn percent(value: f64) -> i64 {
    value.clamp(0.0, 100.0).round() as i64
}

/// The number as JSON, without a decimal point when it is whole.
///
/// Some services insist on an integer, and the settings file has always stored `20`, not `20.0`.
pub(crate) fn json_number(value: f64) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    if value.fract() == 0.0 && value.abs() < EXACT {
        #[expect(clippy::cast_possible_truncation, reason = "whole and in range")]
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_rounded_to_what_a_person_would_say() {
        assert_eq!(format_reading(21.25, Some("°C")), "21.3 °C");
        assert_eq!(format_reading(0.15, None), "0.2");
        assert_eq!(format_reading(8.35, None), "8.4");
        assert_eq!(format_reading(21.0, Some("")), "21");
        assert_eq!(format_reading(99.96, None), "100");
        assert_eq!(format_reading(1234.5, Some("W")), "1235 W");
        assert_eq!(format_reading(-3.25, None), "-3.3");
        assert_eq!(format_reading(-150.5, None), "-151");
        assert_eq!(format_reading(-0.04, None), "0");
    }

    #[test]
    fn whole_numbers_are_sent_without_a_decimal_point() {
        assert_eq!(json_number(20.0).to_string(), "20");
        assert_eq!(json_number(-1.0).to_string(), "-1");
        assert_eq!(json_number(20.5).to_string(), "20.5");
        assert_eq!(json_number(1e300).to_string(), "1e+300");
    }
}

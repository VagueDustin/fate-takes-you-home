// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Cubic Bézier easing, defined and evaluated the way CSS does it.

use std::fmt;

use crate::colour::parse_finite;

const NEWTON_ITERATIONS: usize = 8;
const NEWTON_MIN_SLOPE: f64 = 1e-3;
const PRECISION: f64 = 1e-7;
const BISECTION_ITERATIONS: usize = 24;

/// A curve from (0, 0) to (1, 1) with two control points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Easing {
    /// First control point, along time.
    pub x1: f64,
    /// First control point, along progress. May leave 0 to 1, which is what overshoots.
    pub y1: f64,
    /// Second control point, along time.
    pub x2: f64,
    /// Second control point, along progress.
    pub y2: f64,
}

impl Easing {
    /// The brand's standard curve.
    pub const FATE_OUT: Self = Self::new(0.2, 0.7, 0.3, 1.0);
    /// The brand's overshoot, for things that settle rather than stop.
    pub const FATE_SPRING: Self = Self::new(0.3, 1.5, 0.4, 1.0);
    /// No easing.
    pub const LINEAR: Self = Self::new(0.0, 0.0, 1.0, 1.0);
    /// CSS `ease-out`.
    pub const EASE_OUT: Self = Self::new(0.0, 0.0, 0.58, 1.0);
    /// CSS `ease-in`.
    pub const EASE_IN: Self = Self::new(0.42, 0.0, 1.0, 1.0);
    /// CSS `ease-in-out`.
    pub const EASE_IN_OUT: Self = Self::new(0.42, 0.0, 0.58, 1.0);

    /// The preset names to offer in an editor.
    pub const PRESETS: &'static [&'static str] = &[
        "fate",
        "fate-spring",
        "linear",
        "ease-out",
        "ease-in",
        "ease-in-out",
    ];

    /// A curve from its control points.
    #[must_use]
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// Reads a preset name or a literal `cubic-bezier(x1, y1, x2, y2)`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        match text.as_str() {
            "fate" | "fate-out" | "standard" | "ease" => return Some(Self::FATE_OUT),
            "fate-spring" | "spring" | "overshoot" => return Some(Self::FATE_SPRING),
            "linear" => return Some(Self::LINEAR),
            "ease-out" => return Some(Self::EASE_OUT),
            "ease-in" => return Some(Self::EASE_IN),
            "ease-in-out" => return Some(Self::EASE_IN_OUT),
            _ => {}
        }

        let (_, rest) = text.strip_prefix("cubic-bezier")?.split_once('(')?;
        let (body, _) = rest.rsplit_once(')')?;
        let points = body
            .split(',')
            .filter(|part| !part.trim().is_empty())
            .map(parse_finite)
            .collect::<Option<Vec<f64>>>()?;
        let [x1, y1, x2, y2] = *points.as_slice() else {
            return None;
        };

        // Outside 0 to 1 the curve would run backwards in time, which CSS forbids too.
        Some(Self::new(x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2))
    }

    /// The eased progress at `progress` through the animation, which is clamped to 0 to 1.
    ///
    /// The result may pass 1 on the way: that is what a spring is.
    #[must_use]
    pub fn sample(self, progress: f64) -> f64 {
        if progress.is_nan() || progress <= 0.0 {
            return 0.0;
        }
        if progress >= 1.0 {
            return 1.0;
        }

        let (x1, x2) = (self.x1.clamp(0.0, 1.0), self.x2.clamp(0.0, 1.0));
        if x1 == self.y1 && x2 == self.y2 {
            return progress;
        }
        bezier(solve(progress, x1, x2), self.y1, self.y2)
    }
}

impl Default for Easing {
    /// The brand's standard curve, which is also what an unreadable easing becomes.
    fn default() -> Self {
        Self::FATE_OUT
    }
}

impl fmt::Display for Easing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x1, y1, x2, y2] = [self.x1, self.y1, self.x2, self.y2]
            // Adding zero turns a rounded -0 back into 0.
            .map(|point| (point * 1000.0).round() / 1000.0 + 0.0);
        write!(f, "cubic-bezier({x1}, {y1}, {x2}, {y2})")
    }
}

/// One axis of the curve at `t`. The ends are fixed at 0 and 1.
fn bezier(t: f64, c1: f64, c2: f64) -> f64 {
    let inverse = 1.0 - t;
    3.0 * inverse * inverse * t * c1 + 3.0 * inverse * t * t * c2 + t * t * t
}

fn slope(t: f64, c1: f64, c2: f64) -> f64 {
    let inverse = 1.0 - t;
    3.0 * inverse * inverse * c1 + 6.0 * inverse * t * (c2 - c1) + 3.0 * t * t * (1.0 - c2)
}

/// Finds the `t` at which the curve reaches `x` in time.
fn solve(x: f64, x1: f64, x2: f64) -> f64 {
    let mut t = x;
    for _ in 0..NEWTON_ITERATIONS {
        let error = bezier(t, x1, x2) - x;
        if error.abs() < PRECISION {
            return t;
        }
        let slope = slope(t, x1, x2);
        if slope.abs() < NEWTON_MIN_SLOPE {
            // Nearly flat, where Newton's next step would leap off the curve.
            break;
        }
        t -= error / slope;
    }

    // Slower, but it cannot diverge.
    let (mut low, mut high) = (0.0, 1.0);
    t = t.clamp(0.0, 1.0);
    for _ in 0..BISECTION_ITERATIONS {
        let error = bezier(t, x1, x2) - x;
        if error.abs() < PRECISION {
            break;
        }
        if error > 0.0 {
            high = t;
        } else {
            low = t;
        }
        t = f64::midpoint(low, high);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(count: u32) -> impl Iterator<Item = f64> {
        (0..=count).map(move |step| f64::from(step) / f64::from(count))
    }

    #[test]
    fn the_curve_starts_at_zero_and_ends_at_one() {
        for curve in [
            Easing::LINEAR,
            Easing::FATE_OUT,
            Easing::FATE_SPRING,
            Easing::EASE_IN_OUT,
        ] {
            assert_eq!(curve.sample(0.0), 0.0);
            assert_eq!(curve.sample(1.0), 1.0);
        }
    }

    #[test]
    fn a_linear_curve_is_the_identity() {
        for t in steps(20) {
            assert!((Easing::LINEAR.sample(t) - t).abs() < 1e-9);
        }
    }

    #[test]
    fn the_standard_curve_never_goes_backwards() {
        let values: Vec<f64> = steps(200).map(|t| Easing::FATE_OUT.sample(t)).collect();
        assert!(values.is_sorted(), "{values:?}");
    }

    #[test]
    fn the_standard_curve_front_loads_the_movement() {
        assert!(Easing::FATE_OUT.sample(0.5) > 0.5);
    }

    #[test]
    fn the_spring_curve_overshoots_past_one() {
        assert!(steps(200).any(|t| Easing::FATE_SPRING.sample(t) > 1.0));
    }

    #[test]
    fn a_known_curve_matches_its_published_midpoint() {
        // Symmetry pins ease-in-out to a half at a half, whatever the solver does.
        assert!((Easing::EASE_IN_OUT.sample(0.5) - 0.5).abs() < 1e-6);
        assert!((Easing::EASE_OUT.sample(0.5) - 0.684_64).abs() < 1e-4);
    }

    #[test]
    fn a_nearly_flat_curve_still_solves() {
        let flat = Easing::new(1.0, 0.0, 0.0, 1.0);
        for t in steps(100) {
            let value = flat.sample(t);
            assert!((-0.001..=1.001).contains(&value), "{value} at {t}");
        }
    }

    #[test]
    fn progress_outside_the_range_is_clamped() {
        assert_eq!(Easing::FATE_OUT.sample(-1.0), 0.0);
        assert_eq!(Easing::FATE_OUT.sample(2.0), 1.0);
        assert_eq!(Easing::LINEAR.sample(2.0), 1.0);
        assert_eq!(Easing::FATE_OUT.sample(f64::NAN), 0.0);
    }

    #[test]
    fn it_formats_as_css_for_round_tripping() {
        let css = Easing::FATE_OUT.to_string();
        assert_eq!(css, "cubic-bezier(0.2, 0.7, 0.3, 1)");
        assert_eq!(Easing::parse(&css), Some(Easing::FATE_OUT));
    }

    #[test]
    fn known_names_resolve_to_the_brand_curves() {
        for name in ["fate", "standard", " Ease "] {
            assert_eq!(Easing::parse(name), Some(Easing::FATE_OUT), "{name}");
        }
        assert_eq!(Easing::parse("fate-spring"), Some(Easing::FATE_SPRING));
        assert!(
            Easing::PRESETS
                .iter()
                .all(|name| Easing::parse(name).is_some())
        );
    }

    #[test]
    fn a_literal_cubic_bezier_is_parsed() {
        assert_eq!(
            Easing::parse("cubic-bezier(0.1, 0.2, 0.3, 0.4)"),
            Some(Easing::new(0.1, 0.2, 0.3, 0.4))
        );
    }

    #[test]
    fn x_control_points_are_clamped_but_y_is_not() {
        assert_eq!(
            Easing::parse("cubic-bezier(-2, 1.8, 5, -0.6)"),
            Some(Easing::new(0.0, 1.8, 1.0, -0.6))
        );
    }

    #[test]
    fn nonsense_is_not_an_easing() {
        for text in [
            "",
            "wobbly",
            "cubic-bezier",
            "cubic-bezier(1, 2)",
            "cubic-bezier(a, b, c, d)",
            "cubic-bezier(0, NaN, 1, 1)",
        ] {
            assert_eq!(Easing::parse(text), None, "{text}");
        }
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One colour: the notations it is written in, and the arithmetic themes need.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use crate::defaults;

/// An sRGB colour with straight (not premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Colour {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Opacity, 255 being solid.
    pub a: u8,
}

/// Why some text is not a colour, worded for whoever wrote the theme.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[allow(missing_docs, reason = "the message on each variant says what it is")]
pub enum ColourError {
    #[error("Colour value is empty.")]
    Empty,
    #[error("'{text}' contains '{digit}', which is not a hex digit.")]
    NotHex { text: String, digit: char },
    #[error("'{text}' has {count} hex digits. Expected 3, 4, 6 or 8.")]
    HexLength { text: String, count: usize },
    #[error("'{0}' is missing its parentheses.")]
    Parentheses(String),
    #[error("'{text}' has {count} components. Expected 3 or 4.")]
    ComponentCount { text: String, count: usize },
    #[error("'{part}' in '{text}' is not a value from 0 to 255 or a percentage.")]
    Channel { part: String, text: String },
    #[error("'{part}' in '{text}' is not an alpha between 0 and 1.")]
    Alpha { part: String, text: String },
    #[error("'{0}' is not a colour. Use #RRGGBB, #RRGGBBAA, rgb(...), rgba(...) or a colour name.")]
    Unknown(String),
}

impl Colour {
    /// Solid black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Solid white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Nothing at all.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    /// A solid colour from its channels.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    /// A colour from its channels and opacity.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// A solid colour written `0xRRGGBB`.
    #[must_use]
    pub(crate) const fn hex(value: u32) -> Self {
        let [_, r, g, b] = value.to_be_bytes();
        Self::rgb(r, g, b)
    }

    /// Reads any notation a theme author is likely to type.
    ///
    /// Eight digit hex is read in CSS order, alpha last, because the values people paste come out
    /// of stylesheets. Windows' own order would turn a faint gold into a near-black blue without
    /// complaint.
    pub fn parse(value: &str) -> Result<Self, ColourError> {
        let text = value.trim();
        if text.is_empty() {
            return Err(ColourError::Empty);
        }
        if text.eq_ignore_ascii_case("transparent") {
            return Ok(Self::TRANSPARENT);
        }
        if let Some(digits) = text.strip_prefix('#') {
            return parse_hex(text, digits);
        }
        if text
            .get(..3)
            .is_some_and(|start| start.eq_ignore_ascii_case("rgb"))
        {
            return parse_function(text);
        }
        defaults::named_colour(text).ok_or_else(|| ColourError::Unknown(value.to_owned()))
    }

    /// Writes the colour as CSS hex, leaving alpha out when it is solid.
    #[must_use]
    pub fn to_css(self) -> String {
        self.to_string()
    }

    /// The same colour at another opacity, 0 to 1.
    #[must_use]
    pub fn with_alpha(self, alpha: f64) -> Self {
        Self {
            a: to_byte(alpha * 255.0),
            ..self
        }
    }

    /// Blends towards `other`, with `t` running from 0 (this colour) to 1 (the other).
    ///
    /// Each side counts in proportion to its opacity, as CSS does it. Otherwise fading from
    /// transparent drags in whatever colour transparent happens to be stored as.
    #[must_use]
    pub fn mix(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        let (from, to) = (f64::from(self.a) * (1.0 - t), f64::from(other.a) * t);
        let alpha = from + to;
        if alpha <= 0.0 {
            return Self { a: 0, ..self };
        }
        let channel = |a: u8, b: u8| to_byte((f64::from(a) * from + f64::from(b) * to) / alpha);
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
            a: to_byte(alpha),
        }
    }

    /// Flattens this colour onto a solid background.
    #[must_use]
    pub fn over(self, background: Self) -> Self {
        let alpha = f64::from(self.a) / 255.0;
        let channel = |over: u8, under: u8| {
            to_byte(f64::from(over) * alpha + f64::from(under) * (1.0 - alpha))
        };
        Self::rgb(
            channel(self.r, background.r),
            channel(self.g, background.g),
            channel(self.b, background.b),
        )
    }

    /// WCAG 2.1 relative luminance, 0 for black to 1 for white.
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG 2.1 contrast of this colour on `background`, from 1 to 21.
    ///
    /// Translucent colours are flattened first: a ratio against a see-through colour means
    /// nothing.
    #[must_use]
    pub fn contrast_ratio(self, background: Self) -> f64 {
        let background = background.over(Self::BLACK);
        let foreground = self.over(background).relative_luminance();
        let background = background.relative_luminance();
        (foreground.max(background) + 0.05) / (foreground.min(background) + 0.05)
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { r, g, b, a } = self;
        write!(f, "#{r:02X}{g:02X}{b:02X}")?;
        if *a != 255 {
            write!(f, "{a:02X}")?;
        }
        Ok(())
    }
}

impl FromStr for Colour {
    type Err = ColourError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// Reads a number, refusing the `NaN` and `inf` that Rust would otherwise accept.
pub(crate) fn parse_finite(text: &str) -> Option<f64> {
    text.trim()
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
}

fn to_byte(value: f64) -> u8 {
    // The cast saturates, which is the clamp.
    value.round_ties_even() as u8
}

fn parse_hex(text: &str, digits: &str) -> Result<Colour, ColourError> {
    let mut values = Vec::with_capacity(8);
    for digit in digits.chars() {
        let value = digit.to_digit(16).ok_or_else(|| ColourError::NotHex {
            text: text.to_owned(),
            digit,
        })?;
        values.push(value as u8);
    }

    let pair = |high: u8, low: u8| (high << 4) | low;
    match *values.as_slice() {
        [r, g, b] => Ok(Colour::rgb(pair(r, r), pair(g, g), pair(b, b))),
        [r, g, b, a] => Ok(Colour::rgba(pair(r, r), pair(g, g), pair(b, b), pair(a, a))),
        [r1, r2, g1, g2, b1, b2] => Ok(Colour::rgb(pair(r1, r2), pair(g1, g2), pair(b1, b2))),
        [r1, r2, g1, g2, b1, b2, a1, a2] => Ok(Colour::rgba(
            pair(r1, r2),
            pair(g1, g2),
            pair(b1, b2),
            pair(a1, a2),
        )),
        _ => Err(ColourError::HexLength {
            text: text.to_owned(),
            count: values.len(),
        }),
    }
}

/// Reads `rgb()` and `rgba()` in both the comma form and the newer space and slash form.
fn parse_function(text: &str) -> Result<Colour, ColourError> {
    let body = text
        .split_once('(')
        .and_then(|(_, rest)| rest.rsplit_once(')'))
        .map(|(body, _)| body)
        .ok_or_else(|| ColourError::Parentheses(text.to_owned()))?;

    let parts: Vec<&str> = body
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();

    let channel = |part: &str| {
        scaled(part, 1.0).ok_or_else(|| ColourError::Channel {
            part: part.to_owned(),
            text: text.to_owned(),
        })
    };
    let (channels, alpha) = match *parts.as_slice() {
        [r, g, b] => ([r, g, b], None),
        [r, g, b, a] => ([r, g, b], Some(a)),
        _ => {
            return Err(ColourError::ComponentCount {
                text: text.to_owned(),
                count: parts.len(),
            });
        }
    };
    let [r, g, b] = channels;
    let solid = Colour::rgb(channel(r)?, channel(g)?, channel(b)?);
    let Some(alpha) = alpha else {
        return Ok(solid);
    };
    let a = scaled(alpha, 255.0).ok_or_else(|| ColourError::Alpha {
        part: alpha.to_owned(),
        text: text.to_owned(),
    })?;
    Ok(Colour { a, ..solid })
}

/// Reads a percentage of a byte, or a plain number times `unit`.
fn scaled(part: &str, unit: f64) -> Option<u8> {
    let value = match part.strip_suffix('%') {
        Some(percentage) => parse_finite(percentage)? * 255.0 / 100.0,
        None => parse_finite(part)? * unit,
    };
    Some(to_byte(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Colour {
        Colour::parse(text).unwrap()
    }

    #[test]
    fn parses_hex_without_alpha() {
        assert_eq!(parse("#D4AF37"), Colour::rgb(0xD4, 0xAF, 0x37));
        assert_eq!(parse("#d4af37"), Colour::rgb(0xD4, 0xAF, 0x37));
        assert_eq!(parse(" #FA0 "), Colour::rgb(0xFF, 0xAA, 0x00));
    }

    #[test]
    fn reads_hex_alpha_in_css_order_not_windows_order() {
        assert_eq!(parse("#D4AF3719"), Colour::rgba(0xD4, 0xAF, 0x37, 0x19));
        assert_eq!(parse("#FA08"), Colour::rgba(0xFF, 0xAA, 0x00, 0x88));
    }

    #[test]
    fn parses_rgb_functions() {
        for (text, alpha) in [
            ("rgb(212, 175, 55)", 255),
            ("RGBA(212, 175, 55, 1)", 255),
            ("rgba(212,175,55,0.5)", 128),
            ("rgb(212 175 55 / 0.5)", 128),
            ("rgb(212 175 55 / 50%)", 128),
        ] {
            assert_eq!(parse(text), Colour::rgba(212, 175, 55, alpha), "{text}");
        }
    }

    #[test]
    fn parses_percentage_channels() {
        assert_eq!(parse("rgb(100%, 0%, 50%)"), Colour::rgb(255, 0, 128));
    }

    #[test]
    fn out_of_range_channels_are_clamped() {
        assert_eq!(parse("rgba(300, -4, 0, 7)"), Colour::rgb(255, 0, 0));
    }

    #[test]
    fn parses_named_colours() {
        assert_eq!(parse("transparent"), Colour::TRANSPARENT);
        assert_eq!(parse("Red"), Colour::rgb(255, 0, 0));
        assert_eq!(parse("SlateGrey"), parse("slategray"));
        assert_eq!(parse("aliceblue"), Colour::rgb(240, 248, 255));
        assert_eq!(parse("yellowgreen"), Colour::rgb(154, 205, 50));
    }

    #[test]
    fn rejects_malformed_values_with_a_message() {
        for text in [
            "",
            "   ",
            "#GGGGGG",
            "#12345",
            "#é",
            "rgb(1, 2)",
            "rgb 1 2 3",
            "rgb(NaN, 0, 0)",
            "rgba(1, 2, 3, x)",
            "not a colour at all",
        ] {
            let error = Colour::parse(text).expect_err(text);
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn the_first_bad_component_is_the_one_reported() {
        let error = Colour::parse("rgba(1, x, 3, y)").unwrap_err();
        assert_eq!(
            error.to_string(),
            "'x' in 'rgba(1, x, 3, y)' is not a value from 0 to 255 or a percentage."
        );
    }

    #[test]
    fn round_trips_through_css_notation() {
        for (colour, css) in [
            (Colour::rgb(0xD4, 0xAF, 0x37), "#D4AF37"),
            (Colour::rgba(0xD4, 0xAF, 0x37, 0x19), "#D4AF3719"),
        ] {
            assert_eq!(colour.to_css(), css);
            assert_eq!(parse(css), colour);
        }
    }

    #[test]
    fn contrast_of_black_on_white_is_the_known_maximum() {
        let ratio = Colour::BLACK.contrast_ratio(Colour::WHITE);
        assert!((ratio - 21.0).abs() < 0.05, "{ratio}");
    }

    #[test]
    fn contrast_of_a_colour_with_itself_is_one() {
        let gold = parse("#D4AF37");
        assert!((gold.contrast_ratio(gold) - 1.0).abs() < 1e-9);
    }

    // The brand contract records this regression as having been made once already.
    #[test]
    fn the_faint_ink_fix_clears_aa_where_the_old_value_did_not() {
        let navy = parse("#070B1A");
        assert!(parse("#5C6B8A").contrast_ratio(navy) < 4.5);
        assert!(parse("#76849F").contrast_ratio(navy) >= 4.5);
    }

    #[test]
    fn contrast_flattens_a_translucent_foreground_onto_its_background() {
        let ghost = Colour::rgba(0, 0, 0, 0x10);
        assert!(ghost.contrast_ratio(Colour::WHITE) < 1.5);
    }

    #[test]
    fn flattening_blends_towards_the_underlying_colour() {
        let grey = Colour::rgba(255, 255, 255, 128).over(Colour::BLACK);
        assert_eq!(grey, Colour::rgb(128, 128, 128));
    }

    #[test]
    fn with_alpha_keeps_the_channels_and_replaces_opacity() {
        let faded = parse("#D4AF37").with_alpha(0.5);
        assert_eq!(faded, Colour::rgba(0xD4, 0xAF, 0x37, 128));
    }

    #[test]
    fn mixing_solid_colours_blends_each_channel() {
        assert_eq!(
            Colour::BLACK.mix(Colour::WHITE, 0.6),
            Colour::rgb(153, 153, 153)
        );
        assert_eq!(Colour::BLACK.mix(Colour::WHITE, 9.0), Colour::WHITE);
    }

    #[test]
    fn mixing_from_transparent_brings_no_colour_with_it() {
        let navy = parse("#070B1A");
        assert_eq!(Colour::TRANSPARENT.mix(navy, 0.6), navy.with_alpha(0.6));
        assert_eq!(Colour::TRANSPARENT.mix(Colour::TRANSPARENT, 0.5).a, 0);
    }
}

// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hue, saturation and value: the shape of a colour picker.

use crate::Colour;

/// A colour as a picker holds it, opacity aside.
///
/// A picker has to keep this and not work it out from the colour each time. Grey has no hue and
/// black no saturation either, so a trip through either would throw the hue away.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsv {
    /// Around the wheel, 0 to 360.
    pub hue: f64,
    /// From grey to vivid, 0 to 1.
    pub saturation: f64,
    /// From black to bright, 0 to 1.
    pub value: f64,
}

impl Hsv {
    /// The colour, at an opacity from 0 to 1.
    #[must_use]
    pub fn to_colour(self, alpha: f64) -> Colour {
        let hue = self.hue.rem_euclid(360.0) / 60.0;
        let (saturation, value) = (self.saturation.clamp(0.0, 1.0), self.value.clamp(0.0, 1.0));
        let channel = |turn: f64| {
            let k = (turn + hue).rem_euclid(6.0);
            let level = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
            (level * 255.0).round() as u8
        };
        Colour::rgb(channel(5.0), channel(3.0), channel(1.0)).with_alpha(alpha.clamp(0.0, 1.0))
    }

    /// Follows a colour that was typed or came from elsewhere, keeping whatever the colour itself
    /// does not say.
    pub fn follow(&mut self, colour: Colour) {
        let [r, g, b] = [colour.r, colour.g, colour.b].map(|channel| f64::from(channel) / 255.0);
        let brightest = r.max(g).max(b);
        let spread = brightest - r.min(g).min(b);
        self.value = brightest;
        if brightest > 0.0 {
            self.saturation = spread / brightest;
        }
        if spread > 0.0 {
            let sixth = if brightest == r {
                (g - b) / spread
            } else if brightest == g {
                (b - r) / spread + 2.0
            } else {
                (r - g) / spread + 4.0
            };
            self.hue = (sixth * 60.0).rem_euclid(360.0);
        }
    }
}

impl From<Colour> for Hsv {
    fn from(colour: Colour) -> Self {
        let mut hsv = Self::default();
        hsv.follow(colour);
        hsv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_colours_land_where_they_should() {
        for (hue, expected) in [
            (0.0, Colour::rgb(255, 0, 0)),
            (60.0, Colour::rgb(255, 255, 0)),
            (120.0, Colour::rgb(0, 255, 0)),
            (240.0, Colour::rgb(0, 0, 255)),
            (360.0, Colour::rgb(255, 0, 0)),
        ] {
            let hsv = Hsv {
                hue,
                saturation: 1.0,
                value: 1.0,
            };
            assert_eq!(hsv.to_colour(1.0), expected, "{hue}");
        }
    }

    #[test]
    fn every_colour_survives_the_picker() {
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(51) {
                    let colour = Colour::rgba(r, g, b, 77);
                    assert_eq!(Hsv::from(colour).to_colour(77.0 / 255.0), colour);
                }
            }
        }
    }

    #[test]
    fn going_through_grey_and_black_keeps_the_hue() {
        let mut hsv = Hsv::from(Colour::rgb(20, 60, 200));
        let hue = hsv.hue;
        hsv.follow(Colour::rgb(128, 128, 128));
        assert_eq!((hsv.hue, hsv.saturation), (hue, 0.0));
        hsv.follow(Colour::BLACK);
        assert_eq!((hsv.hue, hsv.value), (hue, 0.0));
    }

    #[test]
    fn nothing_outside_the_picker_can_get_in() {
        let wild = Hsv {
            hue: -120.0,
            saturation: 3.0,
            value: 9.0,
        };
        assert_eq!(wild.to_colour(-1.0), Colour::rgba(0, 0, 255, 0));
    }
}

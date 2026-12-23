// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The compiled baseline every theme inherits from: FATE, charted tier.
//!
//! This is the only home for a colour literal. `themes/fate.json` is the copy people read and
//! duplicate, and the tests below stop the two drifting apart.

mod named_colours;

use crate::Colour;
use crate::document::ThemeDocument;
use crate::easing::Easing;
use crate::options::{Appearance, OrnamentTier};
use crate::theme::RadialWash;

pub(crate) use named_colours::find as named_colour;

/// The id of the house theme, which every unknown id falls back to.
pub const FATE_THEME_ID: &str = "fate";

pub(crate) const SURFACE_BASE: Colour = Colour::hex(0x070B1A);
pub(crate) const SURFACE_RAISED: Colour = Colour::hex(0x101736);
pub(crate) const SURFACE_OVERLAY: Colour = Colour::hex(0x16213E);
pub(crate) const SURFACE_SUNKEN: Colour = Colour::hex(0x020617);
pub(crate) const SURFACE_HIGHEST: Colour = Colour::hex(0x1E2A4A);

pub(crate) const BORDER_SUBTLE: Colour = Colour::rgba(212, 175, 55, 26);
pub(crate) const BORDER_DEFAULT: Colour = Colour::hex(0x22325C);
pub(crate) const BORDER_EMPHASIS: Colour = Colour::hex(0xD4AF37);

pub(crate) const TEXT_PRIMARY: Colour = Colour::hex(0xE6EAF2);
pub(crate) const TEXT_MUTED: Colour = Colour::hex(0x94A0BB);
// Not the darker 5C6B8A: that fails WCAG AA on the base surface, and has shipped once already.
pub(crate) const TEXT_FAINT: Colour = Colour::hex(0x76849F);
pub(crate) const TEXT_INVERSE: Colour = Colour::hex(0x070B1A);
pub(crate) const TEXT_ACCENT: Colour = Colour::hex(0xF2C94C);

pub(crate) const ACCENT_DEFAULT: Colour = Colour::hex(0xD4AF37);
pub(crate) const ACCENT_HOVER: Colour = Colour::hex(0xF2C94C);
pub(crate) const ACCENT_PRESSED: Colour = Colour::hex(0xB8902B);
pub(crate) const ACCENT_SUBTLE: Colour = Colour::rgba(212, 175, 55, 31);
pub(crate) const ACCENT_GLOW: Colour = Colour::rgba(212, 175, 55, 115);

pub(crate) const STATUS_LIVE: Colour = Colour::hex(0xE8617A);
pub(crate) const STATUS_SUCCESS: Colour = Colour::hex(0xA6E26A);
pub(crate) const STATUS_WARNING: Colour = Colour::hex(0xFFD166);
pub(crate) const STATUS_DANGER: Colour = Colour::hex(0xE8617A);
pub(crate) const STATUS_INFO: Colour = Colour::hex(0x6FB1FF);

/// The lit inner edge of a gilded panel.
pub(crate) const PANEL_HIGHLIGHT: Colour = Colour::rgba(255, 233, 168, 20);
/// The gilding stroke of a panel.
pub(crate) const PANEL_GILD: Colour = Colour::rgba(212, 175, 55, 26);

// Fractions rather than the brand's pixels, which were written for a web page: the wash has to
// keep its character on a flyout 368 pixels wide.
pub(crate) const DEPTH_WASH: [RadialWash; 3] = [
    RadialWash {
        centre_x: 0.50,
        centre_y: -0.10,
        radius_x: 0.80,
        radius_y: 0.50,
        colour: Colour::rgba(212, 175, 55, 15),
        falloff: 1.00,
    },
    RadialWash {
        centre_x: 0.15,
        centre_y: -0.10,
        radius_x: 0.90,
        radius_y: 0.95,
        colour: Colour::rgba(42, 79, 150, 82),
        falloff: 0.60,
    },
    RadialWash {
        centre_x: 1.10,
        centre_y: 0.08,
        radius_x: 0.75,
        radius_y: 1.10,
        colour: Colour::rgba(20, 42, 92, 140),
        falloff: 0.55,
    },
];

pub(crate) const DISPLAY_FAMILY: &str = "Cinzel";
pub(crate) const BODY_FAMILY: &str = "Inter";
pub(crate) const PROSE_FAMILY: &str = "Crimson Pro";
pub(crate) const MONO_FAMILY: &str = "JetBrains Mono";
pub(crate) const TRACKING_WORDMARK: f64 = 0.14;
pub(crate) const TRACKING_LABEL: f64 = 0.34;
pub(crate) const TRACKING_DISPLAY: f64 = 0.02;
pub(crate) const SIZE_CAPTION: f64 = 11.0;
pub(crate) const SIZE_BODY: f64 = 13.0;
pub(crate) const SIZE_SUBTITLE: f64 = 15.0;
pub(crate) const SIZE_TITLE: f64 = 20.0;
pub(crate) const SIZE_DISPLAY: f64 = 28.0;

pub(crate) const RADIUS_SM: f64 = 6.0;
pub(crate) const RADIUS_MD: f64 = 10.0;
pub(crate) const RADIUS_LG: f64 = 16.0;
pub(crate) const RADIUS_PILL: f64 = 999.0;
pub(crate) const STROKE_THICKNESS: f64 = 1.0;
pub(crate) const FLYOUT_RADIUS: f64 = 12.0;
pub(crate) const FLYOUT_WIDTH: f64 = 368.0;
pub(crate) const FLYOUT_MAX_HEIGHT: f64 = 620.0;
pub(crate) const FLYOUT_MARGIN: f64 = 12.0;
pub(crate) const TILE_HEIGHT: f64 = 52.0;

pub(crate) const FLYOUT_OPEN_MS: f64 = 220.0;
pub(crate) const FLYOUT_CLOSE_MS: f64 = 140.0;
pub(crate) const HOVER_MS: f64 = 120.0;
pub(crate) const PRESS_MS: f64 = 70.0;
pub(crate) const PAGE_TRANSITION_MS: f64 = 240.0;
pub(crate) const STAGGER_STEP_MS: f64 = 24.0;
pub(crate) const STAGGER_MAX_ITEMS: i32 = 12;
pub(crate) const STANDARD_EASING: Easing = Easing::FATE_OUT;
pub(crate) const FLYOUT_EASING: Easing = Easing::FATE_SPRING;
pub(crate) const FLYOUT_TRAVEL: f64 = 14.0;
pub(crate) const FLYOUT_SCALE_FROM: f64 = 0.97;

pub(crate) const TINT_OPACITY: f64 = 0.86;
pub(crate) const FLYOUT_OPACITY: f64 = 1.0;
pub(crate) const SHADOW_BLUR: f64 = 34.0;
pub(crate) const SHADOW_OPACITY: f64 = 0.85;
pub(crate) const SHADOW_DEPTH: f64 = 10.0;

pub(crate) const BUTTON_HOVER_LIFT: f64 = 1.0;
pub(crate) const BUTTON_PRESS_SCALE: f64 = 0.985;
pub(crate) const BUTTON_PADDING: f64 = 10.0;

pub(crate) const FILM_GRAIN_OPACITY: f64 = 0.035;

/// FATE with nothing declared, so that all of it comes from the constants above.
pub(crate) fn fate_document() -> ThemeDocument {
    ThemeDocument {
        id: Some(FATE_THEME_ID.to_owned()),
        name: Some("FATE".to_owned()),
        author: Some("VagueDustin Enterprises".to_owned()),
        version: Some("1.0.0".to_owned()),
        description: Some("Navy and gold. Inscribed, not printed.".to_owned()),
        appearance: Some(Appearance::Dark),
        tier: Some(OrnamentTier::Charted),
        ..ThemeDocument::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{built_in, loader, resolver};

    #[test]
    fn the_shipped_fate_file_matches_the_compiled_baseline() {
        let (id, json) = built_in::THEMES[0];
        assert_eq!(id, FATE_THEME_ID);
        let shipped = loader::parse(json, None).unwrap().document;
        // Without its parent or its siblings, so only its own values are in play.
        let shipped = resolver::resolve(&shipped, |_| None);
        let compiled = resolver::resolve(&fate_document(), |_| None);

        assert_eq!(shipped.appearance, compiled.appearance);
        assert_eq!(shipped.tier, compiled.tier);
        assert_eq!(shipped.colours, compiled.colours);
        assert_eq!(shipped.typography, compiled.typography);
        assert_eq!(shipped.shape, compiled.shape);
        assert_eq!(shipped.motion, compiled.motion);
        assert_eq!(shipped.buttons, compiled.buttons);
        assert_eq!(shipped.backdrop, compiled.backdrop);
    }
}

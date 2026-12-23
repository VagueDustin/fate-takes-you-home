// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Colours worked out from a theme's roles rather than declared in it.

use crate::options::{ButtonStyle, PanelEdge};
use crate::theme::Theme;
use crate::validator::MINIMUM_BODY_CONTRAST;
use crate::{Colour, defaults};

/// One stop of a gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    /// Where it sits, 0 to 1.
    pub position: f64,
    /// The colour there.
    pub colour: Colour,
}

/// Every colour a button needs, whatever its style.
///
/// Settling the style here means one button component serves all six styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names are the documentation")]
pub struct ButtonPalette {
    pub face: Colour,
    pub face_hover: Colour,
    pub face_pressed: Colour,
    pub face_active: Colour,
    pub face_disabled: Colour,
    pub stroke: Colour,
    pub stroke_hover: Colour,
    pub stroke_active: Colour,
    pub text: Colour,
    pub text_hover: Colour,
    pub text_active: Colour,
    pub text_disabled: Colour,
    /// The lit top edge of an engraved face. Transparent for the others.
    pub top_light: Colour,
}

const fn stop(position: f64, colour: Colour) -> GradientStop {
    GradientStop { position, colour }
}

impl Theme {
    /// The raised surface let through a little, for panels over the depth wash.
    #[must_use]
    pub fn panel_wash(&self) -> Colour {
        let raised = self.colours.surface_raised;
        raised.with_alpha(f64::from(raised.a) / 255.0 * 0.8)
    }

    /// What dims the interface behind a dialogue.
    #[must_use]
    pub fn scrim(&self) -> Colour {
        self.colours.surface_base.with_alpha(0.6)
    }

    /// The lit inner edge of a panel.
    #[must_use]
    pub const fn panel_highlight(&self) -> Colour {
        defaults::PANEL_HIGHLIGHT
    }

    /// The gilding stroke of a panel.
    #[must_use]
    pub const fn panel_gild(&self) -> Colour {
        defaults::PANEL_GILD
    }

    /// The edge of a panel, from its top left to its bottom right.
    ///
    /// A hairline is the same three stops in one colour, so there is one way to draw both.
    #[must_use]
    pub fn panel_edge(&self) -> [GradientStop; 3] {
        let c = &self.colours;
        let [lit, middle, shaded] = match self.ornament.panel_edge {
            PanelEdge::Hairline => [c.border_default; 3],
            PanelEdge::Gradient => [
                c.accent_hover.with_alpha(0.55),
                c.border_default.with_alpha(0.65),
                c.accent_pressed.with_alpha(0.35),
            ],
        };
        [stop(0.0, lit), stop(0.45, middle), stop(1.0, shaded)]
    }

    /// The metallic gradient for display type, from top left to bottom right.
    ///
    /// Made from the accent, so a theme with a brass accent gets brass and not gold.
    #[must_use]
    pub fn display_gradient(&self) -> [GradientStop; 4] {
        let c = &self.colours;
        [
            stop(0.0, c.accent_hover.mix(Colour::WHITE, 0.45)),
            stop(0.45, c.accent_default),
            stop(0.7, c.accent_pressed),
            stop(1.0, c.accent_hover),
        ]
    }

    /// The band of light that sweeps across a button.
    #[must_use]
    pub fn sheen(&self) -> [GradientStop; 3] {
        let light = self.colours.accent_hover.mix(Colour::WHITE, 0.6);
        [
            stop(0.3, light.with_alpha(0.0)),
            stop(0.5, light.with_alpha(0.45)),
            stop(0.7, light.with_alpha(0.0)),
        ]
    }

    /// The radius of a button.
    #[must_use]
    pub fn button_radius(&self) -> f64 {
        match self.buttons.style {
            ButtonStyle::Pill => self.shape.radius_pill,
            _ => self.buttons.radius.unwrap_or(self.shape.radius_md),
        }
    }

    /// Text for a filled surface: the theme's own choice, unless nobody could read it there.
    ///
    /// The validator only warns about that pairing, and it says nothing of the hover shade.
    #[must_use]
    pub fn text_on(&self, fill: Colour) -> Colour {
        let c = &self.colours;
        let fill = fill.over(c.surface_raised);
        [c.text_inverse, c.text_primary, Colour::BLACK, Colour::WHITE]
            .into_iter()
            .find(|text| text.contrast_ratio(fill) >= MINIMUM_BODY_CONTRAST)
            // Never reached: black or white clears the bar on any colour there is.
            .unwrap_or(c.text_inverse)
    }

    /// The colours of a button in this theme's style.
    #[must_use]
    pub fn button_palette(&self) -> ButtonPalette {
        let c = &self.colours;
        let quiet = |face: Colour, pressed: f64| ButtonPalette {
            face,
            face_hover: c.accent_subtle,
            face_pressed: c.accent_pressed.with_alpha(pressed),
            face_active: c.accent_subtle,
            face_disabled: disabled(face, c.surface_base),
            stroke: Colour::TRANSPARENT,
            stroke_hover: Colour::TRANSPARENT,
            stroke_active: c.accent_default,
            text: c.text_primary,
            text_hover: c.text_accent,
            text_active: c.text_accent,
            text_disabled: c.text_faint,
            top_light: Colour::TRANSPARENT,
        };
        let filled = || {
            let on_hover = self.text_on(c.accent_hover);
            ButtonPalette {
                face: c.accent_default,
                face_hover: c.accent_hover,
                face_pressed: c.accent_pressed,
                face_active: c.accent_hover,
                face_disabled: disabled(c.accent_default, c.surface_base),
                stroke_active: Colour::TRANSPARENT,
                text: self.text_on(c.accent_default),
                text_hover: on_hover,
                text_active: on_hover,
                ..quiet(c.accent_default, 0.0)
            }
        };

        match self.buttons.style {
            ButtonStyle::Engraved => ButtonPalette {
                face_hover: c.surface_overlay,
                face_pressed: c.surface_sunken,
                stroke: c.border_default,
                stroke_hover: c.accent_default.with_alpha(0.5),
                text_hover: c.text_primary,
                top_light: defaults::PANEL_HIGHLIGHT,
                ..quiet(c.surface_raised, 0.0)
            },
            ButtonStyle::Foil => ButtonPalette {
                stroke: c.accent_pressed,
                stroke_hover: c.accent_hover,
                stroke_active: c.accent_hover,
                ..filled()
            },
            ButtonStyle::Pill => filled(),
            ButtonStyle::Glow => ButtonPalette {
                stroke: c.border_subtle,
                stroke_hover: c.accent_default.with_alpha(0.55),
                ..quiet(c.surface_raised, 0.24)
            },
            ButtonStyle::Ghost => ButtonPalette {
                stroke_active: c.accent_default.with_alpha(0.45),
                ..quiet(Colour::TRANSPARENT, 0.2)
            },
            ButtonStyle::Outline => ButtonPalette {
                stroke: c.border_default,
                stroke_hover: c.accent_default,
                ..quiet(Colour::TRANSPARENT, 0.2)
            },
        }
    }
}

/// Sinks a resting face towards the background, so a disabled button recedes in the same shape.
fn disabled(face: Colour, base: Colour) -> Colour {
    if face.a == 0 {
        return face;
    }
    face.mix(base, 0.6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loader, resolver};

    fn theme(text: &str) -> Theme {
        resolver::resolve(&loader::parse(text, None).unwrap().document, |_| None)
    }

    #[test]
    fn a_hairline_edge_is_one_colour_and_a_gradient_is_not() {
        let plain = theme(r#"{ "ornament": { "panelEdge": "hairline" } }"#).panel_edge();
        assert!(plain.iter().all(|stop| stop.colour == plain[0].colour));
        let lit = theme(r#"{ "ornament": { "panelEdge": "gradient" } }"#).panel_edge();
        assert_ne!(lit[0].colour, lit[2].colour);
    }

    #[test]
    fn a_button_follows_its_own_radius_then_the_medium_one() {
        assert_eq!(theme("{}").button_radius(), 10.0);
        assert_eq!(
            theme(r#"{ "buttons": { "radius": 3 } }"#).button_radius(),
            3.0
        );
        let pill = theme(r#"{ "buttons": { "radius": 3, "style": "pill" } }"#);
        assert_eq!(pill.button_radius(), 999.0);
    }

    #[test]
    fn text_on_the_accent_is_the_themes_own_when_that_can_be_read() {
        let theme = theme("{}");
        let accent = theme.colours.accent_default;
        assert_eq!(theme.text_on(accent), theme.colours.text_inverse);
    }

    #[test]
    fn text_on_the_accent_is_replaced_when_nobody_could_read_it() {
        let theme = theme(
            r##"{ "colors": { "accentDefault": "#777777", "textInverse": "#808080",
                 "textPrimary": "#888888" } }"##,
        );
        for fill in ["#777777", "#767676", "#000", "#FFF"] {
            let fill = Colour::parse(fill).unwrap();
            assert!(theme.text_on(fill).contrast_ratio(fill) >= MINIMUM_BODY_CONTRAST);
        }
    }

    #[test]
    fn every_button_style_has_readable_text_in_every_state() {
        for style in ButtonStyle::ALL {
            let theme = theme(&format!(r#"{{ "buttons": {{ "style": "{style}" }} }}"#));
            let p = theme.button_palette();
            for (text, face) in [
                (p.text, p.face),
                (p.text_hover, p.face_hover),
                (p.text_active, p.face_active),
            ] {
                let behind = face.over(theme.colours.surface_raised);
                assert!(
                    text.contrast_ratio(behind) >= MINIMUM_BODY_CONTRAST,
                    "{style}"
                );
            }
        }
    }

    #[test]
    fn a_button_with_no_face_does_not_grow_one_when_disabled() {
        let ghost = theme(r#"{ "buttons": { "style": "ghost" } }"#).button_palette();
        assert_eq!(ghost.face_disabled.a, 0);
        let foil = theme(r#"{ "buttons": { "style": "foil" } }"#).button_palette();
        assert_eq!(foil.face_disabled.a, 255);
    }
}

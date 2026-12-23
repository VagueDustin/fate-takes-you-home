// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Which colours have to be told apart, and the smallest change that makes them so.

use crate::Colour;
use crate::colours::{ColourRole, Colours};
use crate::validator::{MINIMUM_BODY_CONTRAST, MINIMUM_LARGE_TEXT_CONTRAST, Severity};

/// One colour that has to be readable on another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastRule {
    /// The colour on top.
    pub ink: ColourRole,
    /// What it sits on.
    pub ground: ColourRole,
    /// The least contrast that will do.
    pub minimum: f64,
    /// How much it matters when it does not.
    pub severity: Severity,
}

const fn rule(
    severity: Severity,
    ink: ColourRole,
    ground: ColourRole,
    minimum: f64,
) -> ContrastRule {
    ContrastRule {
        ink,
        ground,
        minimum,
        severity,
    }
}

/// What the validator holds every theme to: text against the page, then the accent, which as part
/// of a control needs less, then the text on a filled button. It is the list the C# app has. The
/// two give the same answer unless a surface lets something through, which that app measures over
/// black: see [`as_seen`].
pub(crate) const RULES: [ContrastRule; 6] = [
    rule(
        Severity::Error,
        ColourRole::TextPrimary,
        ColourRole::SurfaceBase,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Error,
        ColourRole::TextPrimary,
        ColourRole::SurfaceRaised,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::TextMuted,
        ColourRole::SurfaceBase,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::TextFaint,
        ColourRole::SurfaceBase,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::AccentDefault,
        ColourRole::SurfaceBase,
        MINIMUM_LARGE_TEXT_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::TextInverse,
        ColourRole::AccentDefault,
        MINIMUM_BODY_CONTRAST,
    ),
];

/// What the editor asks for besides. Most text sits on cards and tiles, and somebody who has just
/// painted those wants to hear that they cannot be read.
const MORE_RULES: [ContrastRule; 3] = [
    rule(
        Severity::Warning,
        ColourRole::TextPrimary,
        ColourRole::SurfaceOverlay,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::TextMuted,
        ColourRole::SurfaceRaised,
        MINIMUM_BODY_CONTRAST,
    ),
    rule(
        Severity::Warning,
        ColourRole::TextMuted,
        ColourRole::SurfaceOverlay,
        MINIMUM_BODY_CONTRAST,
    ),
];

/// A rule a theme breaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HardToRead {
    /// The rule.
    pub rule: ContrastRule,
    /// The contrast there is.
    pub ratio: f64,
}

/// A colour as it looks once it is on the page. A see-through card is as light as what is behind it,
/// and measured over black the text on a pale theme's cards would be called hard to read.
fn as_seen(colours: &Colours, ground: ColourRole) -> Colour {
    let page = colours.surface_base.over(Colour::BLACK);
    if ground == ColourRole::SurfaceBase {
        page
    } else {
        colours.get(ground).over(page)
    }
}

/// Every rule these colours break, the validator's first.
#[must_use]
pub fn hard_to_read(colours: &Colours) -> Vec<HardToRead> {
    broken(colours, RULES.into_iter().chain(MORE_RULES))
}

/// Those of `rules` that these colours break, in the order they are listed.
pub(crate) fn broken(
    colours: &Colours,
    rules: impl IntoIterator<Item = ContrastRule>,
) -> Vec<HardToRead> {
    rules
        .into_iter()
        .filter_map(|rule| {
            let ratio = colours
                .get(rule.ink)
                .contrast_ratio(as_seen(colours, rule.ground));
            (ratio < rule.minimum).then_some(HardToRead { rule, ratio })
        })
        .collect()
}

/// The nearest shade of a role that breaks none of its rules, or nothing when no shade could: text
/// that sits on a black surface and on a white one cannot be read on both.
#[must_use]
pub fn readable(colours: &Colours, ink: ColourRole) -> Option<Colour> {
    let grounds: Vec<(Colour, f64)> = RULES
        .iter()
        .chain(&MORE_RULES)
        .filter(|rule| rule.ink == ink)
        .map(|rule| (as_seen(colours, rule.ground), rule.minimum))
        .collect();
    let clears = |colour: Colour| {
        grounds
            .iter()
            .all(|(ground, minimum)| colour.contrast_ratio(*ground) >= *minimum)
    };

    let now = colours.get(ink);
    if clears(now) {
        return Some(now);
    }
    // Something see-through may only be too faint, and going solid keeps its hue exactly.
    let solid = Colour { a: 255, ..now };
    (0..=255_u8).find_map(|step| {
        [Colour::WHITE, Colour::BLACK]
            .into_iter()
            .map(|end| solid.mix(end, f64::from(step) / 255.0))
            .find(|colour| clears(*colour))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loader, resolver};

    fn colours(json: &str) -> Colours {
        let text = format!(r#"{{ "id": "t", "colors": {json} }}"#);
        resolver::resolve(&loader::parse(&text, None).unwrap().document, |_| None).colours
    }

    #[test]
    fn the_default_colours_can_all_be_read() {
        assert!(hard_to_read(&colours("{}")).is_empty());
    }

    #[test]
    fn a_fix_clears_every_rule_and_keeps_the_hue() {
        let colours = colours(r##"{ "textMuted": "#203060", "textPrimary": "#101010" }"##);
        let count = |ink| {
            let broken = hard_to_read(&colours);
            broken.iter().filter(|p| p.rule.ink == ink).count()
        };
        assert_eq!(count(ColourRole::TextPrimary), 3);
        assert_eq!(count(ColourRole::TextMuted), 3);

        let fixed = readable(&colours, ColourRole::TextMuted).unwrap();
        for ground in [
            colours.surface_base,
            colours.surface_raised,
            colours.surface_overlay,
        ] {
            assert!(fixed.contrast_ratio(ground) >= MINIMUM_BODY_CONTRAST);
        }
        assert!(
            fixed.b > fixed.g && fixed.g > fixed.r,
            "{fixed} lost its hue"
        );
    }

    #[test]
    fn the_shipped_themes_meet_what_the_editor_asks_for_besides() {
        let repository = crate::ThemeRepository::new("nowhere");
        // One Dark's quiet text is a little faint on its tiles, and the editor is right to say so.
        for entry in repository.list().iter().filter(|e| e.id != "one-dark") {
            let found = broken(&repository.resolve(&entry.id).colours, MORE_RULES);
            assert!(found.is_empty(), "{}: {found:?}", entry.id);
        }
    }

    #[test]
    fn a_see_through_card_is_measured_over_the_page_it_sits_on() {
        let repository = crate::ThemeRepository::new("nowhere");
        for (id, text) in [("daybreak", "#FFFFFF"), ("fate", "#000000")] {
            let mut colours = repository.resolve(id).colours;
            // Hardly there, so what is on it is as readable as it was on the page.
            colours.surface_raised = Colour::parse(text).unwrap().with_alpha(0.05);
            colours.surface_overlay = colours.surface_raised;
            assert_eq!(hard_to_read(&colours), [], "{id}");
            let ink = readable(&colours, ColourRole::TextPrimary);
            assert_eq!(ink, Some(colours.text_primary), "{id}");
        }
        // The page itself has only the window behind it.
        let mut colours = repository.resolve("daybreak").colours;
        colours.surface_base = colours.surface_base.with_alpha(0.1);
        assert!(!hard_to_read(&colours).is_empty());
    }

    #[test]
    fn a_fix_goes_no_further_than_it_has_to() {
        let colours = colours(r##"{ "textFaint": "#6B7993" }"##);
        let fixed = readable(&colours, ColourRole::TextFaint).unwrap();
        let ratio = fixed.contrast_ratio(colours.surface_base);
        assert!((4.5..4.7).contains(&ratio), "{ratio}");
    }

    #[test]
    fn a_colour_that_can_already_be_read_is_left_alone() {
        let colours = colours("{}");
        let faint = readable(&colours, ColourRole::TextFaint);
        assert_eq!(faint, Some(colours.text_faint));
    }

    #[test]
    fn text_that_no_shade_could_save_has_no_fix() {
        let colours = colours(r##"{ "surfaceBase": "#000000", "surfaceRaised": "#FFFFFF" }"##);
        let grounds = [colours.surface_base, colours.surface_raised];
        // Mid grey just about manages both, so the surfaces are moved until nothing does.
        let grey = readable(&colours, ColourRole::TextPrimary);
        assert!(grey.is_none_or(|grey| grounds.iter().all(|g| grey.contrast_ratio(*g) >= 4.5)));

        let closer = Colours {
            surface_base: Colour::rgb(60, 60, 60),
            surface_raised: Colour::rgb(200, 200, 200),
            ..colours
        };
        assert_eq!(readable(&closer, ColourRole::TextPrimary), None);
    }

    #[test]
    fn translucent_text_is_made_solid_before_its_shade_is_changed() {
        let colours = colours(r##"{ "textMuted": "#94A0BB40" }"##);
        let fixed = readable(&colours, ColourRole::TextMuted).unwrap();
        assert_eq!(fixed, Colour::rgb(0x94, 0xA0, 0xBB));
    }
}

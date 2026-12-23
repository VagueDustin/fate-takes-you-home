// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the validator finds, said to somebody looking at the theme and not at its file, with
//! something to do about it.

use crate::Colour;
use crate::colours::ColourRole;
use crate::contrast::{hard_to_read, readable};
use crate::document::ThemeDocument;
use crate::options::{Appearance, BackdropMode};
use crate::theme::Theme;
use crate::validator::{Severity, validate_document, validate_resolved};

/// One thing worth changing about a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// How much it matters.
    pub severity: Severity,
    /// The colour it is about, when it is about one.
    pub role: Option<ColourRole>,
    /// What is wrong, in a few words.
    pub title: String,
    /// Why, and what it would take.
    pub detail: String,
    /// What would put it right, when that can be worked out.
    pub remedy: Option<Remedy>,
}

/// A change that settles a piece of advice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Remedy {
    /// Give a role another colour.
    Colour(ColourRole, Colour),
    /// Say whether the theme is dark or light.
    Appearance(Appearance),
    /// Honour the Windows animation setting.
    HonourReducedMotion,
}

impl Remedy {
    /// Makes the change.
    pub fn apply(self, document: &mut ThemeDocument) {
        match self {
            Self::Colour(role, colour) => document
                .colours
                .get_or_insert_default()
                .set(role, Some(colour.to_css())),
            Self::Appearance(appearance) => document.appearance = Some(appearance),
            Self::HonourReducedMotion => {
                document
                    .motion
                    .get_or_insert_default()
                    .respect_system_reduced_motion = Some(true);
            }
        }
    }
}

/// Everything worth changing about a theme, the worst first. `document` is what was written and
/// `theme` what it comes to.
#[must_use]
pub fn advise(document: &ThemeDocument, theme: &Theme) -> Vec<Advice> {
    let mut found: Vec<Advice> = Vec::new();

    for problem in hard_to_read(&theme.colours) {
        let ink = problem.rule.ink;
        // Fixing a colour clears all of its rules, so it is mentioned once.
        if found.iter().any(|advice| advice.role == Some(ink)) {
            continue;
        }
        let remedy = readable(&theme.colours, ink).map(|colour| Remedy::Colour(ink, colour));
        let otherwise = if remedy.is_none() {
            " No shade of it would do on every background it has, so bring those closer together."
        } else {
            ""
        };
        found.push(Advice {
            severity: problem.rule.severity,
            role: Some(ink),
            title: if ink == ColourRole::AccentDefault {
                "The accent is hard to make out".to_owned()
            } else {
                format!("{} is hard to read", ink.name())
            },
            detail: format!(
                "Contrast with \"{}\" is {:.1} to 1 and should be at least {}.{otherwise}",
                problem.rule.ground.name(),
                // Rounded down, or 4.49 would be told it is not 4.5.
                (problem.ratio * 10.0).floor() / 10.0,
                problem.rule.minimum
            ),
            remedy,
        });
    }

    let mut diagnostics = validate_document(document).diagnostics;
    // The contrast findings are above, in better words.
    diagnostics.extend(
        validate_resolved(theme)
            .diagnostics
            .into_iter()
            .filter(|finding| !finding.message.starts_with("Contrast ")),
    );
    for finding in diagnostics {
        // The editor asks for a name in its own way, and an aside is not advice.
        if finding.severity == Severity::Info || matches!(finding.field.as_str(), "id" | "name") {
            continue;
        }
        let role = finding.field.strip_prefix("colors.").and_then(|key| {
            ColourRole::ALL
                .iter()
                .copied()
                .find(|role| role.key() == key)
        });
        let (title, remedy) = match (finding.field.as_str(), role) {
            ("appearance", _) => {
                let (title, other) = match theme.appearance {
                    Appearance::Dark => ("The page is light", Appearance::Light),
                    Appearance::Light => ("The page is dark", Appearance::Dark),
                };
                (title.to_owned(), Some(Remedy::Appearance(other)))
            }
            ("motion.respectSystemReducedMotion", _) => (
                "It ignores the Windows animation setting".to_owned(),
                Some(Remedy::HonourReducedMotion),
            ),
            (_, Some(role @ (ColourRole::StatusWarning | ColourRole::StatusSuccess)))
                if finding.severity == Severity::Warning =>
            {
                (format!("{} looks like the accent", role.name()), None)
            }
            (_, Some(role)) => (format!("{} is not a colour", role.name()), None),
            _ => ("Something in the file needs a look".to_owned(), None),
        };
        found.push(Advice {
            severity: finding.severity,
            role,
            title,
            detail: match remedy {
                Some(Remedy::Appearance(other)) => {
                    format!(
                        "It says it is {}. Say {other} so the rest can follow.",
                        theme.appearance
                    )
                }
                Some(Remedy::HonourReducedMotion) => {
                    "Somebody who has turned animations off in Windows still gets them.".to_owned()
                }
                _ => finding.message,
            },
            remedy,
        });
    }

    found.extend(not_drawn(document));
    found.sort_by_key(|advice| std::cmp::Reverse(advice.severity));
    found
}

/// The C# app draws four things this one does not. A theme works in both, so they stay in the file,
/// but somebody who asked for one should not be left looking for it.
///
/// Only what the theme itself asks for counts. Two of them come with most tiers, and hearing about
/// those would be a nuisance to everybody.
fn not_drawn(document: &ThemeDocument) -> Option<Advice> {
    let ornament = document.ornament.clone().unwrap_or_default();
    let mode = document.backdrop.as_ref().and_then(|b| b.mode);
    let asked: Vec<&str> = [
        (ornament.corner_brackets == Some(true), "corner brackets"),
        (ornament.film_grain == Some(true), "film grain"),
        (ornament.ambient_motion == Some(true), "ambient motion"),
        (
            matches!(mode, Some(BackdropMode::Acrylic | BackdropMode::Mica)),
            "the acrylic and mica backdrops",
        ),
    ]
    .into_iter()
    .filter_map(|(asked, name)| asked.then_some(name))
    .collect();
    let (last, others) = asked.split_last()?;
    let list = if others.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} or {last}", others.join(", "))
    };
    Some(Advice {
        severity: Severity::Info,
        role: None,
        title: "Some of this is not drawn".to_owned(),
        detail: format!(
            "This version of the app does not draw {list}. What the theme says about that stays in \
             its file."
        ),
        remedy: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loader, resolver};

    fn advice(text: &str) -> (ThemeDocument, Vec<Advice>) {
        let document = loader::parse(text, None).unwrap().document;
        let found = advise(&document, &resolver::resolve(&document, |_| None));
        (document, found)
    }

    #[test]
    fn a_sound_theme_gets_no_advice() {
        assert_eq!(advice(r#"{ "id": "t" }"#).1, []);
    }

    #[test]
    fn text_that_is_hard_to_read_is_named_and_can_be_fixed() {
        let (mut document, found) = advice(
            r##"{ "id": "t", "colors": { "textMuted": "#303A50", "textPrimary": "#202020" } }"##,
        );
        let titles: Vec<&str> = found.iter().map(|advice| advice.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Main text is hard to read", "Quiet text is hard to read"]
        );
        assert!(
            found[1].detail.starts_with("Contrast with \"Page\" is "),
            "{}",
            found[1].detail
        );
        for advice in found {
            advice.remedy.unwrap().apply(&mut document);
        }
        assert_eq!(
            advise(&document, &resolver::resolve(&document, |_| None)),
            []
        );
    }

    #[test]
    fn a_theme_that_calls_a_light_page_dark_is_offered_the_other_word() {
        let (mut document, found) = advice(
            r##"{ "id": "t", "colors": { "surfaceBase": "#FFFFFF", "surfaceRaised": "#FFFFFF",
                 "surfaceOverlay": "#FFFFFF", "textPrimary": "#101010", "textMuted": "#303030", "textFaint": "#404040",
                 "accentDefault": "#4A3A10", "textInverse": "#FFFFFF" } }"##,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].title, "The page is light");
        found[0].remedy.unwrap().apply(&mut document);
        assert_eq!(document.appearance, Some(Appearance::Light));
    }

    #[test]
    fn what_cannot_be_put_right_for_somebody_is_still_said() {
        let (_, found) = advice(
            r##"{ "id": "t", "colors": { "statusWarning": "#D6B139", "accentGlow": "goldish" } }"##,
        );
        let titles: Vec<&str> = found.iter().map(|advice| advice.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Glow is not a colour", "Warning looks like the accent"]
        );
        assert!(found.iter().all(|advice| advice.remedy.is_none()));
    }

    #[test]
    fn what_this_app_does_not_draw_is_said_to_whoever_asked_for_it() {
        let (_, found) = advice(
            r#"{ "id": "t", "tier": "ceremonial", "backdrop": { "mode": "mica" },
                 "ornament": { "cornerBrackets": true, "filmGrain": true, "ambientMotion": true } }"#,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].severity, Severity::Info);
        assert_eq!(
            found[0].detail,
            "This version of the app does not draw corner brackets, film grain, ambient motion or \
             the acrylic and mica backdrops. What the theme says about that stays in its file."
        );
        // Neither the tier nor turning one off is asking for it.
        let (_, found) = advice(
            r#"{ "id": "t", "tier": "charted", "backdrop": { "mode": "solid" },
                 "ornament": { "cornerBrackets": false } }"#,
        );
        assert_eq!(found, []);
    }

    #[test]
    fn text_on_a_tile_is_looked_at_as_well_as_text_on_the_page() {
        let repository = crate::ThemeRepository::new("nowhere");
        let mut document = ThemeDocument::default();
        document
            .colours
            .get_or_insert_default()
            .set(ColourRole::SurfaceOverlay, Some("#008080".to_owned()));
        let found = advise(&document, &repository.resolve_draft(&document));
        let muted = found
            .iter()
            .find(|advice| advice.role == Some(ColourRole::TextMuted))
            .unwrap();
        assert!(
            muted.detail.contains("Tiles and buttons"),
            "{}",
            muted.detail
        );
    }
}

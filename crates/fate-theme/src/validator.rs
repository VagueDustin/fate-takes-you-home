// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The mistakes that are easy to make in a theme and hard to spot.

use std::fmt;

use crate::Colour;
use crate::colours::{ColourRole, ColoursDocument};
use crate::contrast::{RULES, broken};
use crate::document::ThemeDocument;
use crate::options::{Appearance, OrnamentTier};
use crate::theme::Theme;

/// WCAG 2.1 AA for text of a normal size.
pub const MINIMUM_BODY_CONTRAST: f64 = 4.5;

/// WCAG 2.1 AA for large text and for the parts of controls.
pub const MINIMUM_LARGE_TEXT_CONTRAST: f64 = 3.0;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Worth knowing, but the theme is fine.
    Info,
    /// The theme works, but this is probably a mistake.
    Warning,
    /// The theme cannot be used as written.
    Error,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Info => "Info",
            Self::Warning => "Warning",
            Self::Error => "Error",
        })
    }
}

/// One finding, addressed to whoever wrote the theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// How serious it is.
    pub severity: Severity,
    /// Where it is, as a path of keys such as `colors.textPrimary`.
    pub field: String,
    /// What is wrong.
    pub message: String,
}

impl Diagnostic {
    pub(crate) fn new(
        severity: Severity,
        field: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} in {}: {}", self.severity, self.field, self.message)
    }
}

/// Everything found in one theme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validation {
    /// The findings, in the order they were found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Validation {
    /// Whether there are no errors. Warnings do not count.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors().next().is_none()
    }

    /// What stops the theme being used.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.of(Severity::Error)
    }

    /// What is probably a mistake.
    pub fn warnings(&self) -> impl Iterator<Item = &Diagnostic> {
        self.of(Severity::Warning)
    }

    /// The messages of every error, joined for a single line.
    pub(crate) fn error_text(&self, separator: &str) -> String {
        let messages: Vec<&str> = self.errors().map(|e| e.message.as_str()).collect();
        messages.join(separator)
    }

    fn of(&self, severity: Severity) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(move |diagnostic| diagnostic.severity == severity)
    }

    fn info(&mut self, field: &str, message: impl Into<String>) {
        self.add(Severity::Info, field, message);
    }

    fn warn(&mut self, field: &str, message: impl Into<String>) {
        self.add(Severity::Warning, field, message);
    }

    fn error(&mut self, field: &str, message: impl Into<String>) {
        self.add(Severity::Error, field, message);
    }

    fn add(&mut self, severity: Severity, field: &str, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::new(severity, field, message));
    }
}

/// Whether an id is lower-case words and digits joined by single hyphens.
///
/// Ids become file names, so this is also what keeps a path out of them.
#[must_use]
pub fn is_valid_id(id: &str) -> bool {
    id.split('-').all(|word| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

/// Checks a document by itself, before inheritance.
#[must_use]
pub fn validate_document(document: &ThemeDocument) -> Validation {
    let mut found = Validation::default();
    let id = document.id.as_deref().unwrap_or_default();

    if id.trim().is_empty() {
        found.error(
            "id",
            "Every theme needs an id. Use lower-case words joined by hyphens, \
             e.g. \"midnight-brass\".",
        );
    } else if !is_valid_id(id) {
        found.error(
            "id",
            format!(
                "\"{id}\" is not a valid id. Use lower-case letters, digits and single hyphens."
            ),
        );
    }

    if document
        .name
        .as_deref()
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        found.warn(
            "name",
            "No display name. The picker will fall back to the id.",
        );
    }

    if let Some(parent) = document.based_on.as_deref()
        && !parent.is_empty()
        && parent.eq_ignore_ascii_case(id)
    {
        found.error("basedOn", "A theme cannot inherit from itself.");
    }

    if let Some(colours) = &document.colours {
        check_colours(&mut found, colours);
    }

    if let Some(scale) = document.motion.as_ref().and_then(|m| m.speed_scale)
        && !(0.1..=4.0).contains(&scale)
    {
        found.warn(
            "motion.speedScale",
            format!("{scale} is outside the usable range of 0.1 to 4 and will be clamped."),
        );
    }

    if let Some(scale) = document.typography.as_ref().and_then(|t| t.scale)
        && !(0.75..=2.0).contains(&scale)
    {
        found.warn(
            "typography.scale",
            format!("{scale} is outside the usable range of 0.75 to 2 and will be clamped."),
        );
    }

    found
}

fn check_colours(found: &mut Validation, colours: &ColoursDocument) {
    for role in ColourRole::ALL {
        if let Some(Err(problem)) = colours.get(*role).map(Colour::parse) {
            found.error(&format!("colors.{}", role.key()), problem.to_string());
        }
    }

    for (index, layer) in colours.depth_wash.iter().flatten().enumerate() {
        let field = format!("colors.depthWash[{index}]");
        match layer.color.as_deref().map(Colour::parse) {
            None => found.error(
                &format!("{field}.color"),
                "Each depth wash layer needs a colour.",
            ),
            Some(Err(problem)) => found.error(&format!("{field}.color"), problem.to_string()),
            Some(Ok(_)) => {}
        }
        if let Some(falloff) = layer.falloff
            && !(falloff > 0.0 && falloff <= 1.0)
        {
            found.warn(
                &format!("{field}.falloff"),
                format!("{falloff} is outside 0 to 1 and will be clamped."),
            );
        }
    }
}

/// Checks a resolved theme: contrast, whether its tier hangs together, and the brand's rules.
#[must_use]
pub fn validate_resolved(theme: &Theme) -> Validation {
    let mut found = Validation::default();
    let c = &theme.colours;

    for problem in broken(c, RULES) {
        let rule = problem.rule;
        found.add(
            rule.severity,
            &format!("colors.{}", rule.ink.key()),
            format!(
                "Contrast against {} is {:.1}:1, below the {:.1}:1 needed for WCAG AA.",
                c.get(rule.ground),
                problem.ratio,
                rule.minimum
            ),
        );
    }

    for role in [ColourRole::StatusWarning, ColourRole::StatusSuccess] {
        let status = c.get(role);
        if looks_alike(status, c.accent_default) {
            found.warn(
                &format!("colors.{}", role.key()),
                format!(
                    "{status} is nearly identical to the accent colour. The accent means \"you \
                     can press this\"; a status that looks the same will be misread as \
                     interactive."
                ),
            );
        }
    }

    let lightness = c.surface_base.relative_luminance();
    if theme.appearance == Appearance::Dark && lightness > 0.5 {
        found.warn(
            "appearance",
            "Declared as a dark theme but the base surface is light. Window chrome will not \
             match.",
        );
    }
    if theme.appearance == Appearance::Light && lightness < 0.5 {
        found.warn(
            "appearance",
            "Declared as a light theme but the base surface is dark. Window chrome will not \
             match.",
        );
    }

    if theme.tier == OrnamentTier::Utility && theme.ornament.ambient_motion {
        found.warn(
            "ornament.ambientMotion",
            "Ambient motion is a ceremonial-tier device. In a utility theme it reads as noise.",
        );
    }
    if theme.tier == OrnamentTier::Utility && theme.ornament.ornate_dividers {
        found.warn(
            "ornament.ornateDividers",
            "Ornate dividers are a ceremonial-tier device and will look out of place here.",
        );
    }
    if theme.tier != OrnamentTier::Ceremonial && theme.ornament.max_concurrent_animations > 5 {
        found.info(
            "ornament.maxConcurrentAnimations",
            "Above five simultaneous animations, even the ceremonial tier starts to feel busy.",
        );
    }

    if !theme.motion.respect_system_reduced_motion {
        found.warn(
            "motion.respectSystemReducedMotion",
            "Ignoring the system reduced-motion setting. Every animation here is decorative, so \
             this will affect people who disabled animations for a reason.",
        );
    }

    if theme.ornament.depth_wash && c.depth_wash.is_empty() {
        found.info(
            "colors.depthWash",
            "Depth wash is enabled but no layers are defined, so the background will be a flat \
             fill.",
        );
    }

    found
}

/// Whether two colours would pass for the same swatch at 12 pixels on a dark panel.
fn looks_alike(a: Colour, b: Colour) -> bool {
    let distance = [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
        .into_iter()
        .map(|(a, b)| u16::from(a.abs_diff(b)))
        .sum::<u16>();
    distance < 60
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{built_in, loader, resolver};

    fn read(text: &str) -> ThemeDocument {
        loader::parse(text, None).unwrap().document
    }

    fn document_findings(text: &str) -> Validation {
        validate_document(&read(text))
    }

    fn resolved_findings(text: &str) -> Validation {
        validate_resolved(&resolver::resolve(&read(text), |_| None))
    }

    fn has(found: &Validation, severity: Severity, field: &str) -> bool {
        found
            .diagnostics
            .iter()
            .any(|d| d.severity == severity && d.field == field)
    }

    #[test]
    fn a_missing_id_is_an_error() {
        let found = document_findings("{}");
        assert!(!found.is_valid());
        assert!(has(&found, Severity::Error, "id"));
    }

    #[test]
    fn an_id_that_is_not_kebab_case_is_an_error() {
        for id in [
            "Midnight Brass",
            "midnight_brass",
            "-leading",
            "trailing-",
            "double--hyphen",
            "../fate",
            "c:fate",
            "",
        ] {
            assert!(!is_valid_id(id), "{id}");
        }
        for id in ["fate", "midnight-brass", "theme2"] {
            assert!(is_valid_id(id), "{id}");
        }
    }

    #[test]
    fn self_inheritance_is_an_error() {
        let found = document_findings(r#"{ "id": "loop", "basedOn": "Loop" }"#);
        assert!(has(&found, Severity::Error, "basedOn"));
    }

    #[test]
    fn a_malformed_colour_is_reported_against_its_own_field() {
        let found = document_findings(
            r##"{ "id": "bad", "colors": { "accentDefault": "#ZZZZZZ",
                 "depthWash": [{ "color": "#FFF" }, { "falloff": 3 }] } }"##,
        );
        assert!(has(&found, Severity::Error, "colors.accentDefault"));
        assert!(has(&found, Severity::Error, "colors.depthWash[1].color"));
        assert!(has(
            &found,
            Severity::Warning,
            "colors.depthWash[1].falloff"
        ));
    }

    #[test]
    fn a_scale_that_will_be_clamped_is_warned_about() {
        let found = document_findings(
            r#"{ "id": "t", "motion": { "speedScale": 5 }, "typography": { "scale": 0.5 } }"#,
        );
        let messages: Vec<&str> = found.warnings().map(|d| d.message.as_str()).collect();
        assert!(
            messages.contains(&"5 is outside the usable range of 0.1 to 4 and will be clamped.")
        );
        assert!(has(&found, Severity::Warning, "typography.scale"));
    }

    #[test]
    fn unreadable_body_text_is_an_error() {
        let found = resolved_findings(
            r##"{ "id": "unreadable", "colors": { "surfaceBase": "#101010",
                 "surfaceRaised": "#141414", "textPrimary": "#181818" } }"##,
        );
        assert!(!found.is_valid());
        let message = &found.errors().next().unwrap().message;
        assert_eq!(
            message,
            "Contrast against #101010 is 1.1:1, below the 4.5:1 needed for WCAG AA."
        );
    }

    #[test]
    fn the_default_theme_has_nothing_wrong_with_it() {
        let found = resolved_findings(r#"{ "id": "fate" }"#);
        assert_eq!(found, Validation::default());
    }

    #[test]
    fn a_status_colour_indistinguishable_from_the_accent_is_warned_about() {
        let found = resolved_findings(
            r##"{ "id": "confusing", "colors": { "accentDefault": "#D4AF37",
                 "statusWarning": "#D6B139" } }"##,
        );
        assert!(has(&found, Severity::Warning, "colors.statusWarning"));
        assert!(!has(&found, Severity::Warning, "colors.statusSuccess"));
    }

    #[test]
    fn a_dark_theme_with_a_light_surface_is_warned_about() {
        let light = r##""colors": { "surfaceBase": "#FFFFFF" }"##;
        let found = resolved_findings(&format!(r#"{{ "appearance": "dark", {light} }}"#));
        assert!(has(&found, Severity::Warning, "appearance"));
        let found = resolved_findings(&format!(r#"{{ "appearance": "light", {light} }}"#));
        assert!(!has(&found, Severity::Warning, "appearance"));
    }

    #[test]
    fn ceremonial_devices_in_a_utility_theme_are_warned_about() {
        let found = resolved_findings(
            r#"{ "tier": "utility", "ornament": { "ambientMotion": true, "ornateDividers": true,
                 "maxConcurrentAnimations": 9 } }"#,
        );
        assert!(has(&found, Severity::Warning, "ornament.ambientMotion"));
        assert!(has(&found, Severity::Warning, "ornament.ornateDividers"));
        assert!(has(
            &found,
            Severity::Info,
            "ornament.maxConcurrentAnimations"
        ));
    }

    #[test]
    fn ignoring_the_system_reduced_motion_setting_is_warned_about() {
        let found = resolved_findings(r#"{ "motion": { "respectSystemReducedMotion": false } }"#);
        assert!(has(
            &found,
            Severity::Warning,
            "motion.respectSystemReducedMotion"
        ));
    }

    #[test]
    fn every_shipped_theme_resolves_and_validates_with_no_errors() {
        let shipped: Vec<ThemeDocument> = built_in::THEMES
            .iter()
            .map(|(id, json)| {
                let loaded = loader::parse(json, None).unwrap();
                assert_eq!(loaded.document.id.as_deref(), Some(*id));
                assert_eq!(loaded.validation, Validation::default(), "{id}");
                loaded.document
            })
            .collect();

        for document in &shipped {
            let theme = resolver::resolve(document, |id| {
                shipped.iter().find(|d| d.id.as_deref() == Some(id))
            });
            let found = validate_resolved(&theme);
            assert!(found.is_valid(), "{}: {}", theme.id, found.error_text("; "));
        }
    }
}

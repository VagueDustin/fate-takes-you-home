// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the user's own settings do to whichever theme is on.

use crate::theme::Theme;

/// Typefaces the user picked for themselves. `None` keeps the theme's.
///
/// These are a setting and not a theme, so that somebody who needs one typeface gets it in every
/// theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FontOverrides<'a> {
    /// For page titles and the wordmark.
    pub display: Option<&'a str>,
    /// For interface text and long prose alike.
    pub body: Option<&'a str>,
    /// For paths, entity ids and hex values.
    pub mono: Option<&'a str>,
}

/// Applies the user's typefaces, and stills all motion when they or Windows asked for that.
///
/// A theme may opt out of the Windows setting, but nothing opts out of the user's own.
#[must_use]
pub fn apply_user_overrides(
    mut theme: Theme,
    fonts: FontOverrides<'_>,
    disable_animations: bool,
    system_reduced_motion: bool,
) -> Theme {
    let typography = &mut theme.typography;
    for (family, chosen) in [
        (&mut typography.display_family, fonts.display),
        (&mut typography.body_family, fonts.body),
        (&mut typography.prose_family, fonts.body),
        (&mut typography.mono_family, fonts.mono),
    ] {
        if let Some(chosen) = chosen {
            chosen.clone_into(family);
        }
    }

    let motion = theme.motion;
    let windows_says_no = system_reduced_motion && motion.respect_system_reduced_motion;
    if disable_animations || windows_says_no || !motion.enabled {
        theme.motion = motion.stilled();
    }
    theme
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{loader, resolver};

    fn theme(motion: &str) -> Theme {
        let text = format!(r#"{{ "id": "t", "motion": {motion} }}"#);
        resolver::resolve(&loader::parse(&text, None).unwrap().document, |_| None)
    }

    fn assert_still(theme: &Theme) {
        assert!(!theme.motion.enabled);
        assert_eq!(theme.motion.flyout_open, Duration::ZERO);
        assert_eq!(theme.motion.stagger_max_items, 0);
        assert_eq!(theme.motion.flyout_travel, 0.0);
        assert_eq!(theme.motion.flyout_scale_from, 1.0);
    }

    #[test]
    fn with_nothing_overridden_the_theme_is_untouched() {
        let theme = theme("{}");
        let same = apply_user_overrides(theme.clone(), FontOverrides::default(), false, false);
        assert_eq!(same, theme);
    }

    #[test]
    fn a_chosen_body_face_is_used_for_prose_too() {
        let fonts = FontOverrides {
            body: Some("Atkinson Hyperlegible"),
            ..FontOverrides::default()
        };
        let typography = apply_user_overrides(theme("{}"), fonts, false, false).typography;
        assert_eq!(typography.body_family, "Atkinson Hyperlegible");
        assert_eq!(typography.prose_family, "Atkinson Hyperlegible");
        assert_eq!(typography.display_family, "Cinzel");
        assert_eq!(typography.mono_family, "JetBrains Mono");
    }

    #[test]
    fn disabling_animations_stills_even_a_theme_that_ignores_windows() {
        let stubborn = theme(r#"{ "respectSystemReducedMotion": false }"#);
        let fonts = FontOverrides::default();
        assert_still(&apply_user_overrides(stubborn.clone(), fonts, true, false));
        assert!(
            apply_user_overrides(stubborn, fonts, false, true)
                .motion
                .enabled
        );
    }

    #[test]
    fn reduced_motion_in_windows_stills_a_theme() {
        let fonts = FontOverrides::default();
        assert_still(&apply_user_overrides(theme("{}"), fonts, false, true));
    }

    #[test]
    fn a_theme_with_motion_switched_off_has_no_durations_left() {
        let off = theme(r#"{ "enabled": false }"#);
        assert_still(&apply_user_overrides(
            off,
            FontOverrides::default(),
            false,
            false,
        ));
    }
}

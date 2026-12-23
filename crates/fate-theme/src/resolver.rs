// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Collapsing a theme and its ancestry into something complete.

use std::ops::RangeInclusive;
use std::time::Duration;

use crate::colours::Colours;
use crate::defaults as fallback;
use crate::document::{
    BackdropDocument, ButtonsDocument, MotionDocument, OrnamentDocument, ShapeDocument,
    ThemeDocument, TypographyDocument,
};
use crate::easing::Easing;
use crate::options::OrnamentTier;
use crate::patch::PatchValue;
use crate::theme::{Backdrop, Buttons, Motion, Ornament, Shape, Theme, Typography};

/// The most documents one theme may be built from, itself included.
pub const MAX_INHERITANCE_DEPTH: usize = 16;

/// Nobody means an animation longer than this, and converting an absurd one would overflow.
const LONGEST_MS: f64 = 60_000.0;

// The most of each measurement a theme can have. Past these the window can no longer be read or
// pressed, and the theme that did it could not be changed for another from inside the app. All of
// them are beyond what the shipped themes and the editor use. The C# app and `theme.schema.json`
// have no such limits, so a theme that goes past one is drawn differently there.

/// The most a kind of text grows to, with the theme's scale in it, next to its size in FATE. It is
/// what the largest scale makes of FATE.
const LARGEST_TEXT: f64 = 2.0;
/// In ems, either way. Letters closer than this lie on top of each other.
const TRACKING: RangeInclusive<f64> = -0.1..=0.5;
/// For everything but a pill, which is as round as it can be.
const RADIUS: RangeInclusive<f64> = 0.0..=40.0;
const PILL: RangeInclusive<f64> = 0.0..=999.0;
const STROKE: RangeInclusive<f64> = 0.0..=4.0;
const MARGIN: RangeInclusive<f64> = 0.0..=100.0;
const TRAVEL: RangeInclusive<f64> = -200.0..=200.0;
const LIFT: RangeInclusive<f64> = -20.0..=20.0;
const PADDING: RangeInclusive<f64> = 0.0..=40.0;
const SHADOW_BLUR: RangeInclusive<f64> = 0.0..=100.0;
const SHADOW_DEPTH: RangeInclusive<f64> = -100.0..=100.0;

/// What a file says, or the default, brought into `range`.
fn within(declared: Option<f64>, default: f64, range: RangeInclusive<f64>) -> f64 {
    let number = declared.unwrap_or(default);
    // A NaN goes through a clamp unchanged.
    if number.is_nan() {
        return default;
    }
    number.clamp(*range.start(), *range.end())
}

/// Resolves a document against its ancestry. The nearest declared value wins.
///
/// `lookup` finds a parent by id. An unknown parent ends the chain there, as does a parent already
/// in it: two files pointing at each other is an easy mistake and must not hang the app.
pub fn resolve<'a>(
    document: &'a ThemeDocument,
    lookup: impl Fn(&str) -> Option<&'a ThemeDocument>,
) -> Theme {
    let (merged, inheritance_chain) = merge(document, lookup);
    let tier = merged.tier.unwrap_or_default();
    let id = document.id.clone();

    Theme {
        name: merged
            .name
            .or_else(|| id.clone())
            .unwrap_or_else(|| "Unnamed theme".to_owned()),
        id: id.unwrap_or_else(|| "unnamed".to_owned()),
        author: merged.author.unwrap_or_else(|| "Unknown".to_owned()),
        version: merged.version.unwrap_or_else(|| "1.0.0".to_owned()),
        description: merged.description.unwrap_or_default(),
        homepage: merged.homepage,
        built_in: false,
        source_path: None,
        inheritance_chain,
        appearance: merged.appearance.unwrap_or_default(),
        tier,
        colours: Colours::from_document(&merged.colours.unwrap_or_default()),
        typography: typography(merged.typography.unwrap_or_default()),
        shape: shape(&merged.shape.unwrap_or_default()),
        motion: motion(&merged.motion.unwrap_or_default()),
        ornament: ornament(&merged.ornament.unwrap_or_default(), tier),
        buttons: buttons(&merged.buttons.unwrap_or_default(), tier),
        backdrop: backdrop(&merged.backdrop.unwrap_or_default()),
    }
}

/// The document with every ancestor that `is_shared` says others lack written into it, based on the
/// first one they have.
pub(crate) fn flatten<'a>(
    document: &'a ThemeDocument,
    lookup: impl Fn(&str) -> Option<&'a ThemeDocument>,
    is_shared: impl Fn(&str) -> bool,
) -> ThemeDocument {
    let (_, chain) = merge(document, &lookup);
    let own = chain.iter().position(|id| is_shared(id));
    let parent = own.map(|place| chain[place].clone()).or_else(|| {
        // The chain leaves out a parent nobody here has either. Its name is still worth keeping.
        chain
            .is_empty()
            .then(|| document.based_on.clone())
            .flatten()
    });
    let reach = own.unwrap_or(chain.len());
    let (mut flat, _) = merge(document, |id| {
        chain[..reach]
            .iter()
            .any(|own| own.eq_ignore_ascii_case(id))
            .then(|| lookup(id))
            .flatten()
    });
    flat.based_on = parent;
    flat
}

/// Follows `basedOn` to the root, filling in what each document leaves out.
fn merge<'a>(
    document: &'a ThemeDocument,
    lookup: impl Fn(&str) -> Option<&'a ThemeDocument>,
) -> (ThemeDocument, Vec<String>) {
    let own_id = document.id.as_deref().unwrap_or_default();
    let mut merged = document.clone();
    let mut ancestry: Vec<String> = Vec::new();
    let mut current = document;

    while ancestry.len() + 1 < MAX_INHERITANCE_DEPTH
        && let Some(parent_id) = current.based_on.as_deref().filter(|id| !id.is_empty())
        && !parent_id.eq_ignore_ascii_case(own_id)
        && !ancestry
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(parent_id))
        && let Some(parent) = lookup(parent_id)
    {
        // Declaring a tier discards the ornament switches above it. Without this, a deliberately
        // plain light theme inherited its ornate parent's star field.
        let settled = merged.tier.is_some().then(|| merged.ornament.take());
        merged.inherit(parent);
        if let Some(ornament) = settled {
            merged.ornament = ornament;
        }

        ancestry.push(parent_id.to_owned());
        current = parent;
    }
    (merged, ancestry)
}

fn typography(d: TypographyDocument) -> Typography {
    let family = |declared: Option<String>, default: &str| declared.unwrap_or(default.to_owned());
    let scale = d.scale.unwrap_or(1.0).clamp(0.75, 2.0);
    let size = |declared: Option<f64>, default: f64| {
        within(declared, default, 1.0..=default * LARGEST_TEXT / scale)
    };
    Typography {
        display_family: family(d.display_family, fallback::DISPLAY_FAMILY),
        body_family: family(d.body_family, fallback::BODY_FAMILY),
        prose_family: family(d.prose_family, fallback::PROSE_FAMILY),
        mono_family: family(d.mono_family, fallback::MONO_FAMILY),
        tracking_wordmark: within(d.tracking_wordmark, fallback::TRACKING_WORDMARK, TRACKING),
        tracking_label: within(d.tracking_label, fallback::TRACKING_LABEL, TRACKING),
        tracking_display: within(d.tracking_display, fallback::TRACKING_DISPLAY, TRACKING),
        scale,
        size_caption: size(d.size_caption, fallback::SIZE_CAPTION),
        size_body: size(d.size_body, fallback::SIZE_BODY),
        size_subtitle: size(d.size_subtitle, fallback::SIZE_SUBTITLE),
        size_title: size(d.size_title, fallback::SIZE_TITLE),
        size_display: size(d.size_display, fallback::SIZE_DISPLAY),
    }
}

fn shape(d: &ShapeDocument) -> Shape {
    let radius = |declared, default| within(declared, default, RADIUS);
    Shape {
        radius_sm: radius(d.radius_sm, fallback::RADIUS_SM),
        radius_md: radius(d.radius_md, fallback::RADIUS_MD),
        radius_lg: radius(d.radius_lg, fallback::RADIUS_LG),
        radius_pill: within(d.radius_pill, fallback::RADIUS_PILL, PILL),
        stroke_thickness: within(d.stroke_thickness, fallback::STROKE_THICKNESS, STROKE),
        flyout_radius: radius(d.flyout_radius, fallback::FLYOUT_RADIUS),
        flyout_width: within(d.flyout_width, fallback::FLYOUT_WIDTH, 240.0..=900.0),
        flyout_max_height: within(
            d.flyout_max_height,
            fallback::FLYOUT_MAX_HEIGHT,
            200.0..=1600.0,
        ),
        flyout_margin: within(d.flyout_margin, fallback::FLYOUT_MARGIN, MARGIN),
        tile_height: within(d.tile_height, fallback::TILE_HEIGHT, 32.0..=120.0),
    }
}

fn motion(d: &MotionDocument) -> Motion {
    let speed_scale = d.speed_scale.unwrap_or(1.0).clamp(0.1, 4.0);
    let duration = |declared: Option<f64>, default: f64| {
        let ms = declared.unwrap_or(default) * speed_scale;
        // A NaN survives being clamped, and converting it would panic.
        if ms.is_nan() {
            return Duration::ZERO;
        }
        Duration::from_secs_f64(ms.clamp(0.0, LONGEST_MS) / 1000.0)
    };
    // A typo in a curve should cost the curve, not the theme.
    let easing = |declared: &Option<String>, default: Easing| {
        declared
            .as_deref()
            .map_or(default, |text| Easing::parse(text).unwrap_or_default())
    };
    Motion {
        enabled: d.enabled.unwrap_or(true),
        speed_scale,
        flyout_open: duration(d.flyout_open_ms, fallback::FLYOUT_OPEN_MS),
        flyout_close: duration(d.flyout_close_ms, fallback::FLYOUT_CLOSE_MS),
        hover: duration(d.hover_ms, fallback::HOVER_MS),
        press: duration(d.press_ms, fallback::PRESS_MS),
        page_transition: duration(d.page_transition_ms, fallback::PAGE_TRANSITION_MS),
        stagger_step: duration(d.stagger_step_ms, fallback::STAGGER_STEP_MS),
        stagger_max_items: d
            .stagger_max_items
            .unwrap_or(fallback::STAGGER_MAX_ITEMS)
            .clamp(0, 200)
            .unsigned_abs(),
        flyout_easing: easing(&d.flyout_easing, fallback::FLYOUT_EASING),
        standard_easing: easing(&d.standard_easing, fallback::STANDARD_EASING),
        flyout_travel: within(d.flyout_travel, fallback::FLYOUT_TRAVEL, TRAVEL),
        flyout_scale_from: d
            .flyout_scale_from
            .unwrap_or(fallback::FLYOUT_SCALE_FROM)
            .clamp(0.5, 1.5),
        respect_system_reduced_motion: d.respect_system_reduced_motion.unwrap_or(true),
    }
}

fn ornament(d: &OrnamentDocument, tier: OrnamentTier) -> Ornament {
    let tier = Ornament::for_tier(tier);
    Ornament {
        corner_brackets: d.corner_brackets.unwrap_or(tier.corner_brackets),
        film_grain: d.film_grain.unwrap_or(tier.film_grain),
        film_grain_opacity: d
            .film_grain_opacity
            .unwrap_or(tier.film_grain_opacity)
            .clamp(0.0, 0.4),
        glassmorphism: d.glassmorphism.unwrap_or(tier.glassmorphism),
        ornate_dividers: d.ornate_dividers.unwrap_or(tier.ornate_dividers),
        ambient_motion: d.ambient_motion.unwrap_or(tier.ambient_motion),
        stagger_entrances: d.stagger_entrances.unwrap_or(tier.stagger_entrances),
        gradient_display_fill: d
            .gradient_display_fill
            .unwrap_or(tier.gradient_display_fill),
        depth_wash: d.depth_wash.unwrap_or(tier.depth_wash),
        starfield: d.starfield.unwrap_or(tier.starfield),
        panel_edge: d.panel_edge.unwrap_or(tier.panel_edge),
        max_concurrent_animations: d
            .max_concurrent_animations
            .map_or(tier.max_concurrent_animations, |count| {
                count.clamp(1, 32).unsigned_abs()
            }),
    }
}

fn buttons(d: &ButtonsDocument, tier: OrnamentTier) -> Buttons {
    Buttons {
        style: d.style.unwrap_or_default(),
        radius: d
            .radius
            .map(|radius| within(Some(radius), fallback::RADIUS_MD, PILL)),
        hover_lift: within(d.hover_lift, fallback::BUTTON_HOVER_LIFT, LIFT),
        press_scale: d
            .press_scale
            .unwrap_or(fallback::BUTTON_PRESS_SCALE)
            .clamp(0.5, 1.5),
        active_glow: d.active_glow.unwrap_or(tier != OrnamentTier::Utility),
        hover_sheen: d.hover_sheen.unwrap_or(tier == OrnamentTier::Ceremonial),
        padding: within(d.padding, fallback::BUTTON_PADDING, PADDING),
    }
}

fn backdrop(d: &BackdropDocument) -> Backdrop {
    Backdrop {
        mode: d.mode.unwrap_or_default(),
        tint_opacity: d
            .tint_opacity
            .unwrap_or(fallback::TINT_OPACITY)
            .clamp(0.0, 1.0),
        flyout_opacity: d
            .flyout_opacity
            .unwrap_or(fallback::FLYOUT_OPACITY)
            .clamp(0.2, 1.0),
        shadow_blur: within(d.shadow_blur, fallback::SHADOW_BLUR, SHADOW_BLUR),
        shadow_opacity: d
            .shadow_opacity
            .unwrap_or(fallback::SHADOW_OPACITY)
            .clamp(0.0, 1.0),
        shadow_depth: within(d.shadow_depth, fallback::SHADOW_DEPTH, SHADOW_DEPTH),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Colour, loader};

    fn read(text: &str) -> ThemeDocument {
        loader::parse(text, None).unwrap().document
    }

    /// Resolves the last of several themes, with the rest there to inherit from.
    fn resolve_last(themes: &[&str]) -> Theme {
        let documents: Vec<ThemeDocument> = themes.iter().map(|text| read(text)).collect();
        resolve(documents.last().unwrap(), |id| {
            documents.iter().find(|d| d.id.as_deref() == Some(id))
        })
    }

    fn hex(text: &str) -> Colour {
        Colour::parse(text).unwrap()
    }

    #[test]
    fn an_empty_document_resolves_to_the_compiled_baseline() {
        let theme = resolve_last(&[r#"{ "id": "bare" }"#]);
        assert_eq!(theme.name, "bare");
        assert_eq!(theme.colours.accent_default, fallback::ACCENT_DEFAULT);
        assert_eq!(theme.shape.flyout_width, fallback::FLYOUT_WIDTH);
        assert_eq!(theme.tier, OrnamentTier::Charted);
        assert_eq!(theme.colours.depth_wash.len(), 3);
    }

    #[test]
    fn child_values_override_the_parent_and_omissions_inherit() {
        let theme = resolve_last(&[
            r##"{ "id": "parent", "colors": { "accentDefault": "#112233", "textPrimary": "#EEEEEE" },
                 "shape": { "radiusMd": 20 } }"##,
            r##"{ "id": "child", "basedOn": "parent", "colors": { "accentDefault": "#445566" } }"##,
        ]);
        assert_eq!(theme.colours.accent_default, hex("#445566"));
        assert_eq!(theme.colours.text_primary, hex("#EEEEEE"));
        assert_eq!(theme.shape.radius_md, 20.0);
    }

    #[test]
    fn inheritance_follows_a_chain_more_than_one_deep() {
        let theme = resolve_last(&[
            r##"{ "id": "root", "colors": { "surfaceBase": "#010203" } }"##,
            r##"{ "id": "middle", "basedOn": "root", "colors": { "accentDefault": "#0A0B0C" } }"##,
            r#"{ "id": "leaf", "basedOn": "middle" }"#,
        ]);
        assert_eq!(theme.colours.surface_base, hex("#010203"));
        assert_eq!(theme.colours.accent_default, hex("#0A0B0C"));
        assert_eq!(theme.inheritance_chain, ["middle", "root"]);
    }

    #[test]
    fn a_cycle_is_broken_rather_than_followed() {
        let theme = resolve_last(&[
            r##"{ "id": "b", "basedOn": "a", "colors": { "textPrimary": "#BBBBBB" } }"##,
            r##"{ "id": "a", "basedOn": "b", "colors": { "accentDefault": "#AAAAAA" } }"##,
        ]);
        assert_eq!(theme.colours.accent_default, hex("#AAAAAA"));
        assert_eq!(theme.colours.text_primary, hex("#BBBBBB"));
        assert_eq!(theme.inheritance_chain, ["b"]);
    }

    #[test]
    fn a_very_long_chain_is_cut_off() {
        let documents: Vec<ThemeDocument> = (0..40)
            .map(|n| read(&format!(r#"{{ "id": "t{n}", "basedOn": "t{}" }}"#, n + 1)))
            .collect();
        let theme = resolve(&documents[0], |id| {
            documents.iter().find(|d| d.id.as_deref() == Some(id))
        });
        assert_eq!(theme.inheritance_chain.len(), MAX_INHERITANCE_DEPTH - 1);
    }

    #[test]
    fn a_missing_parent_stops_the_chain_without_failing() {
        let theme = resolve_last(&[
            r##"{ "id": "orphan", "basedOn": "nobody", "colors": { "accentDefault": "#123456" } }"##,
        ]);
        assert_eq!(theme.colours.accent_default, hex("#123456"));
        assert_eq!(theme.colours.text_primary, fallback::TEXT_PRIMARY);
        assert!(theme.inheritance_chain.is_empty());
    }

    #[test]
    fn a_malformed_colour_takes_the_baseline() {
        let theme = resolve_last(&[r#"{ "id": "t", "colors": { "accentDefault": "gold-ish" } }"#]);
        assert_eq!(theme.colours.accent_default, fallback::ACCENT_DEFAULT);
    }

    #[test]
    fn the_tier_sets_the_ornament_defaults() {
        for (tier, brackets, dividers, starfield, animations) in [
            ("ceremonial", true, true, true, 5),
            ("charted", true, false, true, 3),
            ("utility", false, false, false, 1),
        ] {
            let ornament =
                resolve_last(&[&format!(r#"{{ "id": "t", "tier": "{tier}" }}"#)]).ornament;
            assert_eq!(ornament.corner_brackets, brackets, "{tier}");
            assert_eq!(ornament.ornate_dividers, dividers, "{tier}");
            assert_eq!(ornament.starfield, starfield, "{tier}");
            assert_eq!(ornament.max_concurrent_animations, animations, "{tier}");
        }
    }

    #[test]
    fn an_explicit_ornament_switch_beats_the_tier_default() {
        let theme = resolve_last(&[
            r#"{ "id": "t", "tier": "utility", "ornament": { "cornerBrackets": true } }"#,
        ]);
        assert!(theme.ornament.corner_brackets);
        assert!(!theme.ornament.film_grain);
    }

    const ORNATE: &str = r#"{ "id": "ornate", "tier": "ceremonial",
        "ornament": { "starfield": true, "filmGrain": true, "cornerBrackets": true } }"#;

    #[test]
    fn declaring_a_tier_discards_an_ancestors_ornament_switches() {
        let theme = resolve_last(&[
            ORNATE,
            r#"{ "id": "plain", "basedOn": "ornate", "tier": "utility" }"#,
        ]);
        assert_eq!(theme.tier, OrnamentTier::Utility);
        assert_eq!(theme.ornament, Ornament::for_tier(OrnamentTier::Utility));
    }

    #[test]
    fn a_tier_declared_partway_up_shields_everything_below_it() {
        let theme = resolve_last(&[
            ORNATE,
            r#"{ "id": "plain", "basedOn": "ornate", "tier": "utility",
                 "ornament": { "ornateDividers": true } }"#,
            r#"{ "id": "leaf", "basedOn": "plain" }"#,
        ]);
        assert!(theme.ornament.ornate_dividers);
        assert!(!theme.ornament.starfield);
    }

    #[test]
    fn a_tier_reset_keeps_switches_the_theme_sets_itself() {
        let theme = resolve_last(&[
            ORNATE,
            r#"{ "id": "mostly-plain", "basedOn": "ornate", "tier": "utility",
                 "ornament": { "cornerBrackets": true } }"#,
        ]);
        assert!(theme.ornament.corner_brackets);
        assert!(!theme.ornament.starfield);
        assert!(!theme.ornament.film_grain);
    }

    #[test]
    fn a_theme_with_no_tier_still_inherits_ornament() {
        let theme = resolve_last(&[
            r#"{ "id": "quiet", "tier": "ceremonial", "ornament": { "starfield": false } }"#,
            r#"{ "id": "follower", "basedOn": "quiet" }"#,
        ]);
        assert!(!theme.ornament.starfield);
        assert_eq!(theme.tier, OrnamentTier::Ceremonial);
    }

    #[test]
    fn a_declared_depth_wash_replaces_the_inherited_one() {
        let theme = resolve_last(&[
            r##"{ "id": "parent", "colors": { "depthWash": [
                 { "color": "#111111" }, { "color": "#222222" }, { "color": "#333333" } ] } }"##,
            r##"{ "id": "child", "basedOn": "parent",
                 "colors": { "depthWash": [{ "color": "#444444" }] } }"##,
        ]);
        let colours: Vec<Colour> = theme.colours.depth_wash.iter().map(|w| w.colour).collect();
        assert_eq!(colours, [hex("#444444")]);
    }

    #[test]
    fn only_the_first_few_of_thousands_of_lights_are_drawn() {
        let layers = r##"{ "color": "#FFF1" },"##.repeat(5_000);
        let theme = resolve_last(&[&format!(
            r##"{{ "colors": {{ "depthWash": [{{ "color": "#123456" }}, {layers}] }} }}"##
        )]);
        assert_eq!(theme.colours.depth_wash.len(), 8);
        assert_eq!(theme.colours.depth_wash[0].colour, hex("#123456"));
    }

    #[test]
    fn an_empty_depth_wash_array_means_a_flat_fill() {
        let theme = resolve_last(&[r#"{ "id": "flat", "colors": { "depthWash": [] } }"#]);
        assert!(theme.colours.depth_wash.is_empty());
    }

    #[test]
    fn speed_scale_multiplies_every_duration() {
        let motion = resolve_last(&[
            r#"{ "id": "fast", "motion": { "speedScale": 0.5, "flyoutOpenMs": 200 } }"#,
        ])
        .motion;
        assert_eq!(motion.flyout_open, Duration::from_millis(100));
        assert_eq!(motion.hover, Duration::from_millis(60));
    }

    #[test]
    fn numbers_nobody_could_mean_are_brought_into_range() {
        let theme = resolve_last(&[r#"{ "id": "t",
            "motion": { "speedScale": 99, "flyoutOpenMs": 1e300, "hoverMs": -5,
                        "staggerMaxItems": -1 },
            "shape": { "flyoutWidth": 5000, "radiusSm": -4 },
            "typography": { "scale": 0, "sizeBody": 0 } }"#]);
        assert_eq!(theme.motion.speed_scale, 4.0);
        assert_eq!(theme.motion.flyout_open, Duration::from_secs(60));
        assert_eq!(theme.motion.hover, Duration::ZERO);
        assert_eq!(theme.motion.stagger_max_items, 0);
        assert_eq!(theme.shape.flyout_width, 900.0);
        assert_eq!(theme.shape.radius_sm, 0.0);
        assert_eq!(theme.typography.scale, 0.75);
        assert_eq!(theme.typography.size_body, 1.0);
        let slow = resolve_last(&[r#"{ "id": "t", "motion": { "speedScale": 0.001 } }"#]);
        assert_eq!(slow.motion.speed_scale, 0.1);
    }

    #[test]
    fn a_theme_cannot_make_the_window_too_big_to_use() {
        let huge = resolve_last(&[r#"{ "id": "huge",
            "typography": { "sizeCaption": 700, "sizeBody": 700, "sizeSubtitle": 700,
                "sizeTitle": 700, "sizeDisplay": 700, "trackingLabel": 90,
                "trackingWordmark": -90, "trackingDisplay": 90 },
            "shape": { "strokeThickness": 400, "radiusSm": 400, "radiusMd": 400, "radiusLg": 400,
                "flyoutRadius": 400, "flyoutMargin": 4000 },
            "motion": { "flyoutTravel": 9000 },
            "buttons": { "radius": 1e9, "hoverLift": 900, "padding": 900 },
            "backdrop": { "shadowBlur": 9000, "shadowDepth": -9000 } }"#]);
        let t = &huge.typography;
        assert_eq!((t.size_caption, t.size_body), (22.0, 26.0));
        assert_eq!((t.tracking_label, t.tracking_wordmark), (0.5, -0.1));
        let s = &huge.shape;
        assert_eq!((s.stroke_thickness, s.flyout_margin), (4.0, 100.0));
        for radius in [s.radius_sm, s.radius_md, s.radius_lg, s.flyout_radius] {
            assert_eq!(radius, 40.0);
        }
        assert_eq!(huge.motion.flyout_travel, 200.0);
        assert_eq!(huge.buttons.radius, Some(999.0));
        assert_eq!(
            (huge.buttons.hover_lift, huge.buttons.padding),
            (20.0, 40.0)
        );
        assert_eq!(huge.backdrop.shadow_blur, 100.0);
        assert_eq!(huge.backdrop.shadow_depth, -100.0);

        // Neither can the size and the scale between them.
        let both = resolve_last(&[r#"{ "typography": { "scale": 2, "sizeBody": 700 } }"#]);
        assert_eq!(both.typography.scaled(both.typography.size_body), 26.0);
    }

    /// Every number a shipped theme declares has to come out as it went in.
    #[test]
    fn no_shipped_theme_reaches_a_limit() {
        for (id, json) in crate::built_in::THEMES {
            let document = read(json);
            let theme = resolve(&document, |_| None);
            let same = |what: &str, declared: Option<f64>, resolved: f64| {
                assert_eq!(declared.unwrap_or(resolved), resolved, "{id}: {what}");
            };
            let (d, t) = (document.typography.unwrap_or_default(), &theme.typography);
            same("tracking", d.tracking_wordmark, t.tracking_wordmark);
            same("tracking", d.tracking_label, t.tracking_label);
            same("tracking", d.tracking_display, t.tracking_display);
            same("caption", d.size_caption, t.size_caption);
            same("body", d.size_body, t.size_body);
            same("subtitle", d.size_subtitle, t.size_subtitle);
            same("title", d.size_title, t.size_title);
            same("display", d.size_display, t.size_display);
            let (d, s) = (document.shape.unwrap_or_default(), &theme.shape);
            same("small radius", d.radius_sm, s.radius_sm);
            same("radius", d.radius_md, s.radius_md);
            same("large radius", d.radius_lg, s.radius_lg);
            same("pill", d.radius_pill, s.radius_pill);
            same("stroke", d.stroke_thickness, s.stroke_thickness);
            same("panel radius", d.flyout_radius, s.flyout_radius);
            same("margin", d.flyout_margin, s.flyout_margin);
            let d = document.motion.unwrap_or_default();
            same("travel", d.flyout_travel, theme.motion.flyout_travel);
            let (d, b) = (document.buttons.unwrap_or_default(), &theme.buttons);
            same("button radius", d.radius, b.radius.unwrap_or_default());
            same("lift", d.hover_lift, b.hover_lift);
            same("padding", d.padding, b.padding);
            let (d, b) = (document.backdrop.unwrap_or_default(), &theme.backdrop);
            same("blur", d.shadow_blur, b.shadow_blur);
            same("depth", d.shadow_depth, b.shadow_depth);
            let layers = document.colours.and_then(|colours| colours.depth_wash);
            if let Some(layers) = layers {
                assert_eq!(layers.len(), theme.colours.depth_wash.len(), "{id}: lights");
            }
        }
    }

    // No file can hold one, but a number box in the editor can: "nan" parses.
    #[test]
    fn a_draft_holding_a_number_that_is_not_one_still_resolves() {
        let mut draft = read(r#"{ "id": "t", "motion": { "hoverMs": 0 } }"#);
        for field in ["hover", "scale"] {
            let motion = draft.motion.get_or_insert_default();
            match field {
                "hover" => motion.hover_ms = Some(f64::NAN),
                _ => motion.speed_scale = Some(f64::NAN),
            }
            assert_eq!(resolve(&draft, |_| None).motion.hover, Duration::ZERO);
        }
    }

    #[test]
    fn an_unparseable_easing_falls_back_rather_than_failing() {
        let motion =
            resolve_last(&[r#"{ "id": "t", "motion": { "flyoutEasing": "wobbly" } }"#]).motion;
        assert_eq!(motion.flyout_easing, Easing::FATE_OUT);
    }
}

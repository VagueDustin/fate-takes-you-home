// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The shape of a theme file. Everything is optional, because a theme is a patch on its parent.

use crate::colours::ColoursDocument;
use crate::options::{Appearance, BackdropMode, ButtonStyle, OrnamentTier, PanelEdge};
use crate::patch::section;

section! {
    /// A theme as somebody wrote it: only what it changes.
    ThemeDocument {
        /// The JSON Schema an editor should check the file against.
        schema: String = "$schema",
        /// Kebab-case and unique.
        id: String = "id",
        /// The name to show.
        name: String = "name",
        /// Who made it.
        author: String = "author",
        /// The theme's own version.
        version: String = "version",
        /// One line about it.
        description: String = "description",
        /// Where it lives on the web.
        homepage: String = "homepage",
        /// The id of the theme to inherit from.
        based_on: String = "basedOn",
        /// Dark or light, for the parts Windows draws.
        appearance: Appearance = "appearance",
        /// Sets the default for every ornament switch.
        tier: OrnamentTier = "tier",
        /// Colour roles.
        colours: ColoursDocument = "colors",
        /// Typefaces and sizes.
        typography: TypographyDocument = "typography",
        /// Radii and measurements.
        shape: ShapeDocument = "shape",
        /// Durations and easing.
        motion: MotionDocument = "motion",
        /// Ornament switches.
        ornament: OrnamentDocument = "ornament",
        /// How buttons look and move.
        buttons: ButtonsDocument = "buttons",
        /// The window background and shadow.
        backdrop: BackdropDocument = "backdrop",
    }
}

impl ThemeDocument {
    /// Whether anything in it is about how something looks, or says that this is a theme. Every
    /// key is optional and an unknown one is passed over, so any JSON at all reads as a document.
    pub(crate) fn looks_like_a_theme(&self) -> bool {
        let named = |text: &Option<String>| text.as_deref().is_some_and(|text| !text.is_empty());
        let mut said = self.clone();
        said.drop_empty_sections();
        named(&said.based_on)
            || said.appearance.is_some()
            || said.tier.is_some()
            || said.colours.is_some()
            || said.typography.is_some()
            || said.shape.is_some()
            || said.motion.is_some()
            || said.ornament.is_some()
            || said.buttons.is_some()
            || said.backdrop.is_some()
            // Every theme the app writes says so here, even one that changes nothing yet.
            || said
                .schema
                .as_deref()
                .is_some_and(|schema| schema.ends_with("theme.schema.json"))
    }

    /// Leaves out sections with nothing in them, which say nothing and would look like a change.
    pub(crate) fn drop_empty_sections(&mut self) {
        fn tidy<T: Default + PartialEq>(section: &mut Option<T>) {
            if *section == Some(T::default()) {
                *section = None;
            }
        }
        tidy(&mut self.colours);
        tidy(&mut self.typography);
        tidy(&mut self.shape);
        tidy(&mut self.motion);
        tidy(&mut self.ornament);
        tidy(&mut self.buttons);
        tidy(&mut self.backdrop);
    }
}

section! {
    /// Typefaces, letter spacing in ems, and sizes in pixels.
    TypographyDocument {
        /// Page titles and the wordmark.
        display_family: String = "displayFamily",
        /// Interface text.
        body_family: String = "bodyFamily",
        /// Long prose, at the ceremonial tier only.
        prose_family: String = "proseFamily",
        /// Paths, entity ids and hex values.
        mono_family: String = "monoFamily",
        /// Letter spacing of the wordmark.
        tracking_wordmark: f64 = "trackingWordmark",
        /// Letter spacing of small capital labels.
        tracking_label: f64 = "trackingLabel",
        /// Letter spacing of display type.
        tracking_display: f64 = "trackingDisplay",
        /// Multiplies every size.
        scale: f64 = "scale",
        /// Caption size.
        size_caption: f64 = "sizeCaption",
        /// Body size.
        size_body: f64 = "sizeBody",
        /// Subtitle size.
        size_subtitle: f64 = "sizeSubtitle",
        /// Title size.
        size_title: f64 = "sizeTitle",
        /// Display size.
        size_display: f64 = "sizeDisplay",
    }
}

section! {
    /// Radii and measurements, in device-independent pixels.
    ShapeDocument {
        /// Small radius.
        radius_sm: f64 = "radiusSm",
        /// Medium radius, which buttons follow.
        radius_md: f64 = "radiusMd",
        /// Large radius.
        radius_lg: f64 = "radiusLg",
        /// The radius of a pill.
        radius_pill: f64 = "radiusPill",
        /// Hairline width. Fractions are fine on a high-DPI display.
        stroke_thickness: f64 = "strokeThickness",
        /// The flyout's corners.
        flyout_radius: f64 = "flyoutRadius",
        /// The flyout's width.
        flyout_width: f64 = "flyoutWidth",
        /// How tall the flyout grows before it scrolls.
        flyout_max_height: f64 = "flyoutMaxHeight",
        /// The gap between the flyout and the taskbar.
        flyout_margin: f64 = "flyoutMargin",
        /// The height of one row in the flyout.
        tile_height: f64 = "tileHeight",
    }
}

section! {
    /// Durations in milliseconds, and easing.
    MotionDocument {
        /// The master switch.
        enabled: bool = "enabled",
        /// Multiplies every duration.
        speed_scale: f64 = "speedScale",
        /// The flyout arriving.
        flyout_open_ms: f64 = "flyoutOpenMs",
        /// The flyout leaving.
        flyout_close_ms: f64 = "flyoutCloseMs",
        /// Hover changes.
        hover_ms: f64 = "hoverMs",
        /// Press changes.
        press_ms: f64 = "pressMs",
        /// One page giving way to another.
        page_transition_ms: f64 = "pageTransitionMs",
        /// The delay between consecutive items appearing.
        stagger_step_ms: f64 = "staggerStepMs",
        /// How many items are delayed before the rest arrive together.
        stagger_max_items: i32 = "staggerMaxItems",
        /// A preset name or a `cubic-bezier(...)`, for the flyout.
        flyout_easing: String = "flyoutEasing",
        /// The same, for everything else.
        standard_easing: String = "standardEasing",
        /// How far the flyout slides out of the taskbar.
        flyout_travel: f64 = "flyoutTravel",
        /// The scale the flyout grows from.
        flyout_scale_from: f64 = "flyoutScaleFrom",
        /// Whether to honour the Windows animation setting.
        respect_system_reduced_motion: bool = "respectSystemReducedMotion",
    }
}

section! {
    /// Exceptions to what the tier prescribes.
    OrnamentDocument {
        /// Short rules at the corners of panels.
        corner_brackets: bool = "cornerBrackets",
        /// Faint noise over large surfaces.
        film_grain: bool = "filmGrain",
        /// How strong the noise is.
        film_grain_opacity: f64 = "filmGrainOpacity",
        /// Translucent panels.
        glassmorphism: bool = "glassmorphism",
        /// Decorated dividers.
        ornate_dividers: bool = "ornateDividers",
        /// Slow movement in the background.
        ambient_motion: bool = "ambientMotion",
        /// Items appearing one after another.
        stagger_entrances: bool = "staggerEntrances",
        /// A metallic gradient through page titles.
        gradient_display_fill: bool = "gradientDisplayFill",
        /// Radial light over the base surface.
        depth_wash: bool = "depthWash",
        /// Stars behind the full window.
        starfield: bool = "starfield",
        /// How panel edges are drawn.
        panel_edge: PanelEdge = "panelEdge",
        /// How many animations may run at once.
        max_concurrent_animations: i32 = "maxConcurrentAnimations",
    }
}

section! {
    /// How buttons look and move.
    ButtonsDocument {
        /// The drawing style.
        style: ButtonStyle = "style",
        /// A radius for buttons alone. Left out, they follow the medium radius.
        radius: f64 = "radius",
        /// How far a button rises under the pointer.
        hover_lift: f64 = "hoverLift",
        /// The scale of a pressed button.
        press_scale: f64 = "pressScale",
        /// Whether an active button glows.
        active_glow: bool = "activeGlow",
        /// Whether a highlight sweeps across on hover.
        hover_sheen: bool = "hoverSheen",
        /// Space around the label.
        padding: f64 = "padding",
    }
}

section! {
    /// The window background and shadow.
    BackdropDocument {
        /// Who paints the background.
        mode: BackdropMode = "mode",
        /// Opacity of the theme's tint over a system backdrop.
        tint_opacity: f64 = "tintOpacity",
        /// Opacity of the open flyout as a whole.
        flyout_opacity: f64 = "flyoutOpacity",
        /// Shadow blur radius.
        shadow_blur: f64 = "shadowBlur",
        /// Shadow opacity.
        shadow_opacity: f64 = "shadowOpacity",
        /// How far the shadow falls.
        shadow_depth: f64 = "shadowDepth",
    }
}

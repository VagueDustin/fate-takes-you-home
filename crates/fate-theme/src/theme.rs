// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A theme ready to draw: inheritance collapsed, every value present and in range.

use std::path::PathBuf;
use std::time::Duration;

use crate::colours::Colours;
use crate::easing::Easing;
use crate::options::{Appearance, BackdropMode, ButtonStyle, OrnamentTier, PanelEdge};
use crate::{Colour, defaults};

/// A complete theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Kebab-case identifier.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// Who made it.
    pub author: String,
    /// The theme's own version.
    pub version: String,
    /// One line about it.
    pub description: String,
    /// Where it lives on the web.
    pub homepage: Option<String>,
    /// Whether it ships with the app, and so cannot be edited in place.
    pub built_in: bool,
    /// The file it came from, when it came from one.
    pub source_path: Option<PathBuf>,
    /// The ids it inherited from, nearest first.
    pub inheritance_chain: Vec<String>,
    /// Dark or light, for the parts Windows draws.
    pub appearance: Appearance,
    /// How ornate it is.
    pub tier: OrnamentTier,
    /// Colour roles.
    pub colours: Colours,
    /// Typefaces and sizes.
    pub typography: Typography,
    /// Radii and measurements.
    pub shape: Shape,
    /// Durations and easing.
    pub motion: Motion,
    /// Ornament switches.
    pub ornament: Ornament,
    /// How buttons look and move.
    pub buttons: Buttons,
    /// The window background and shadow.
    pub backdrop: Backdrop,
}

/// One radial layer of the background, in fractions of the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialWash {
    /// Centre across the surface. May sit outside it.
    pub centre_x: f64,
    /// Centre down the surface. May sit outside it.
    pub centre_y: f64,
    /// Radius across.
    pub radius_x: f64,
    /// Radius down.
    pub radius_y: f64,
    /// Colour at the centre.
    pub colour: Colour,
    /// Where along the radius the colour has faded to nothing.
    pub falloff: f64,
}

/// Typefaces, letter spacing in ems, and sizes in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Typography {
    /// Page titles and the wordmark.
    pub display_family: String,
    /// Interface text.
    pub body_family: String,
    /// Long prose.
    pub prose_family: String,
    /// Paths, entity ids and hex values.
    pub mono_family: String,
    /// Letter spacing of the wordmark.
    pub tracking_wordmark: f64,
    /// Letter spacing of small capital labels.
    pub tracking_label: f64,
    /// Letter spacing of display type.
    pub tracking_display: f64,
    /// Multiplies every size. The sizes here do not include it: see [`Typography::scaled`].
    pub scale: f64,
    /// Caption size.
    pub size_caption: f64,
    /// Body size.
    pub size_body: f64,
    /// Subtitle size.
    pub size_subtitle: f64,
    /// Title size.
    pub size_title: f64,
    /// Display size.
    pub size_display: f64,
}

impl Typography {
    /// A size with the theme's scale applied, to a hundredth of a pixel.
    #[must_use]
    pub fn scaled(&self, size: f64) -> f64 {
        (size * self.scale * 100.0).round_ties_even() / 100.0
    }
}

/// Radii and measurements, in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Small radius.
    pub radius_sm: f64,
    /// Medium radius.
    pub radius_md: f64,
    /// Large radius.
    pub radius_lg: f64,
    /// The radius of a pill.
    pub radius_pill: f64,
    /// Hairline width.
    pub stroke_thickness: f64,
    /// The flyout's corners.
    pub flyout_radius: f64,
    /// The flyout's width.
    pub flyout_width: f64,
    /// How tall the flyout grows before it scrolls.
    pub flyout_max_height: f64,
    /// The gap between the flyout and the taskbar.
    pub flyout_margin: f64,
    /// The height of one row in the flyout.
    pub tile_height: f64,
}

/// Durations, with the speed scale already applied, and easing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// The master switch.
    pub enabled: bool,
    /// What the durations were multiplied by.
    pub speed_scale: f64,
    /// The flyout arriving.
    pub flyout_open: Duration,
    /// The flyout leaving.
    pub flyout_close: Duration,
    /// Hover changes.
    pub hover: Duration,
    /// Press changes.
    pub press: Duration,
    /// One page giving way to another.
    pub page_transition: Duration,
    /// The delay between consecutive items appearing.
    pub stagger_step: Duration,
    /// How many items are delayed before the rest arrive together.
    pub stagger_max_items: u32,
    /// The flyout's curve.
    pub flyout_easing: Easing,
    /// Everything else's curve.
    pub standard_easing: Easing,
    /// How far the flyout slides out of the taskbar.
    pub flyout_travel: f64,
    /// The scale the flyout grows from.
    pub flyout_scale_from: f64,
    /// Whether to honour the Windows animation setting.
    pub respect_system_reduced_motion: bool,
}

impl Motion {
    /// The same motion standing still.
    ///
    /// Zeroing the values, rather than testing a flag wherever something animates, means no
    /// animation can be forgotten. The travel and scale go too: with no time to undo them, they
    /// would leave the flyout where it started.
    #[must_use]
    pub const fn stilled(self) -> Self {
        Self {
            enabled: false,
            flyout_open: Duration::ZERO,
            flyout_close: Duration::ZERO,
            hover: Duration::ZERO,
            press: Duration::ZERO,
            page_transition: Duration::ZERO,
            stagger_step: Duration::ZERO,
            stagger_max_items: 0,
            flyout_travel: 0.0,
            flyout_scale_from: 1.0,
            ..self
        }
    }
}

/// Ornament switches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ornament {
    /// Short rules at the corners of panels. Only the C# app draws these, the noise and the
    /// ambient motion. `advise` says so to somebody whose theme asks for them.
    pub corner_brackets: bool,
    /// Faint noise over large surfaces.
    pub film_grain: bool,
    /// How strong the noise is.
    pub film_grain_opacity: f64,
    /// Translucent panels.
    pub glassmorphism: bool,
    /// Decorated dividers.
    pub ornate_dividers: bool,
    /// Slow movement in the background.
    pub ambient_motion: bool,
    /// Items appearing one after another.
    pub stagger_entrances: bool,
    /// A metallic gradient through page titles.
    pub gradient_display_fill: bool,
    /// Radial light over the base surface.
    pub depth_wash: bool,
    /// Stars behind the full window.
    pub starfield: bool,
    /// How panel edges are drawn.
    pub panel_edge: PanelEdge,
    /// How many animations may run at once.
    pub max_concurrent_animations: u32,
}

impl Ornament {
    /// What the brand prescribes for a tier.
    #[must_use]
    pub const fn for_tier(tier: OrnamentTier) -> Self {
        let plain = Self {
            corner_brackets: false,
            film_grain: false,
            film_grain_opacity: defaults::FILM_GRAIN_OPACITY,
            glassmorphism: false,
            ornate_dividers: false,
            ambient_motion: false,
            stagger_entrances: false,
            gradient_display_fill: false,
            depth_wash: true,
            starfield: false,
            panel_edge: PanelEdge::Hairline,
            max_concurrent_animations: 1,
        };
        let engraved = Self {
            corner_brackets: true,
            film_grain: true,
            glassmorphism: true,
            stagger_entrances: true,
            starfield: true,
            max_concurrent_animations: 3,
            ..plain
        };
        match tier {
            OrnamentTier::Utility => plain,
            OrnamentTier::Charted => engraved,
            OrnamentTier::Ceremonial => Self {
                ornate_dividers: true,
                ambient_motion: true,
                gradient_display_fill: true,
                panel_edge: PanelEdge::Gradient,
                max_concurrent_animations: 5,
                ..engraved
            },
        }
    }
}

/// How buttons look and move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buttons {
    /// The drawing style.
    pub style: ButtonStyle,
    /// A radius for buttons alone. See [`Theme::button_radius`].
    pub radius: Option<f64>,
    /// How far a button rises under the pointer.
    pub hover_lift: f64,
    /// The scale of a pressed button.
    pub press_scale: f64,
    /// Whether an active button glows.
    pub active_glow: bool,
    /// Whether a highlight sweeps across on hover.
    pub hover_sheen: bool,
    /// Space around the label.
    pub padding: f64,
}

/// The window background and shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    /// Who paints the background. For the C# app: here the app always does.
    pub mode: BackdropMode,
    /// Opacity of the theme's tint over a system backdrop.
    pub tint_opacity: f64,
    /// Opacity of the open flyout as a whole.
    pub flyout_opacity: f64,
    /// Shadow blur radius.
    pub shadow_blur: f64,
    /// Shadow opacity.
    pub shadow_opacity: f64,
    /// How far the shadow falls.
    pub shadow_depth: f64,
}

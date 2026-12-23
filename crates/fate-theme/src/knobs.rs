// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Everything about a theme that can be set and is not a colour or a typeface.
//!
//! One list, so that the editor, the way back to the parent's value and the test that a saved theme
//! passes the schema cannot disagree about what there is.

use crate::document::ThemeDocument;
use crate::easing::Easing;
use crate::options::{Appearance, ButtonStyle, OrnamentTier, PanelEdge};
use crate::theme::Theme;

/// Where a knob belongs in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnobSection {
    /// Corners, buttons and sizes.
    Shape,
    /// The size and spacing of words.
    Type,
    /// How things move.
    Motion,
    /// Decoration.
    Ornament,
}

/// How a knob is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobKind {
    /// Along a line.
    Range {
        /// The least the editor offers.
        minimum: f64,
        /// The most.
        maximum: f64,
        /// How far one press of an arrow key goes.
        step: f64,
    },
    /// One of a few.
    Choice(&'static [&'static str]),
    /// A curve: one of the presets, or one written out.
    Curve,
    /// On or off.
    Switch,
}

/// What a knob is set to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobValue {
    /// A position along a range.
    Number(f64),
    /// A place in the list of choices.
    Choice(usize),
    /// A curve.
    Curve(Easing),
    /// On or off.
    Switch(bool),
}

/// Something about a theme that can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs, reason = "the title and detail of each say what it is")]
pub enum Knob {
    Corners,
    ButtonStyle,
    ButtonCorners,
    ButtonGlow,
    RowHeight,
    PanelWidth,
    PanelHeight,
    LineWidth,
    ShadowSize,
    ShadowStrength,
    TextSize,
    TitleSpacing,
    Moves,
    Pace,
    Curve,
    PressDepth,
    InTurn,
    PanelOpen,
    PanelCurve,
    PanelTravel,
    PanelScale,
    Appearance,
    Tier,
    Stars,
    Wash,
    LitEdges,
    GildedTitles,
}

/// The preset curves in words, in the order of [`Easing::PRESETS`], and one written out.
pub const CURVE_NAMES: &[&str] = &[
    "Smooth",
    "Springy",
    "Even",
    "Slowing down",
    "Speeding up",
    "Slow at both ends",
    "Your own",
];

const BUTTON_STYLES: &[&str] = &["Engraved", "Foil", "Glow", "Ghost", "Outline", "Pill"];
const APPEARANCES: &[&str] = &["Dark", "Light"];
const TIERS: &[&str] = &["Ornate", "Measured", "Plain"];

const fn range(minimum: f64, maximum: f64, step: f64) -> KnobKind {
    KnobKind::Range {
        minimum,
        maximum,
        step,
    }
}

impl Knob {
    /// Every knob, in the order to show them.
    pub const ALL: &'static [Self] = &[
        Self::Corners,
        Self::LineWidth,
        Self::ButtonStyle,
        Self::ButtonCorners,
        Self::ButtonGlow,
        Self::RowHeight,
        Self::PanelWidth,
        Self::PanelHeight,
        Self::ShadowSize,
        Self::ShadowStrength,
        Self::TextSize,
        Self::TitleSpacing,
        Self::Moves,
        Self::Pace,
        Self::Curve,
        Self::PressDepth,
        Self::InTurn,
        Self::PanelOpen,
        Self::PanelCurve,
        Self::PanelTravel,
        Self::PanelScale,
        Self::Appearance,
        Self::Tier,
        Self::Stars,
        Self::Wash,
        Self::LitEdges,
        Self::GildedTitles,
    ];

    /// The knobs of one section.
    pub fn of(section: KnobSection) -> impl Iterator<Item = Self> {
        Self::ALL
            .iter()
            .copied()
            .filter(move |knob| knob.section() == section)
    }

    /// Where it belongs.
    #[must_use]
    pub const fn section(self) -> KnobSection {
        match self {
            Self::Corners
            | Self::ButtonStyle
            | Self::ButtonCorners
            | Self::ButtonGlow
            | Self::RowHeight
            | Self::PanelWidth
            | Self::PanelHeight
            | Self::LineWidth
            | Self::ShadowSize
            | Self::ShadowStrength => KnobSection::Shape,
            Self::TextSize | Self::TitleSpacing => KnobSection::Type,
            Self::Moves
            | Self::Pace
            | Self::Curve
            | Self::PressDepth
            | Self::InTurn
            | Self::PanelOpen
            | Self::PanelCurve
            | Self::PanelTravel
            | Self::PanelScale => KnobSection::Motion,
            Self::Appearance
            | Self::Tier
            | Self::Stars
            | Self::Wash
            | Self::LitEdges
            | Self::GildedTitles => KnobSection::Ornament,
        }
    }

    /// What to call it.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Corners => "Corners",
            Self::ButtonStyle => "Buttons",
            Self::ButtonCorners => "Button corners",
            Self::ButtonGlow => "Glow on what is on",
            Self::RowHeight => "Rows in the panel",
            Self::PanelWidth => "Panel width",
            Self::PanelHeight => "Tallest the panel gets",
            Self::LineWidth => "Lines",
            Self::ShadowSize => "Shadow size",
            Self::ShadowStrength => "Shadow strength",
            Self::TextSize => "Text size",
            Self::TitleSpacing => "Space between letters in titles",
            Self::Moves => "Movement",
            Self::Pace => "How long movements take",
            Self::Curve => "Feel",
            Self::PressDepth => "How far things give when pressed",
            Self::InTurn => "Arrive one after another",
            Self::PanelOpen => "Panel opening",
            Self::PanelCurve => "Panel feel",
            Self::PanelTravel => "How far the panel slides",
            Self::PanelScale => "Size the panel grows from",
            Self::Appearance => "Made for",
            Self::Tier => "Decoration",
            Self::Stars => "Stars",
            Self::Wash => "Light behind the page",
            Self::LitEdges => "Edges that catch the light",
            Self::GildedTitles => "Gilded titles",
        }
    }

    /// What it does, in a line. Empty where the title says it all.
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Corners => "Cards, tiles, fields and the panel, each in proportion.",
            Self::ButtonStyle => "Ordinary buttons. The main one on a page is always filled.",
            Self::ButtonCorners => "On their own. Pill buttons are always round.",
            Self::RowHeight => "Lower fits more in.",
            Self::PanelHeight => "It scrolls past this.",
            Self::TextSize => "Every size at once.",
            Self::Moves => "Off makes every change happen at once.",
            Self::Pace => "Everything at once, the panel included.",
            Self::Curve => "How a movement speeds up and settles.",
            Self::InTurn => "Tiles, when a page or the panel opens.",
            Self::PanelCurve => "Springy goes a little too far and comes back.",
            Self::PanelScale => "100% means it only slides.",
            Self::Appearance => "Say light if the page is light, so the rest can follow.",
            Self::Tier => "Sets everything below. Change one of those only to make an exception.",
            Self::Stars => "Behind the full window and the panel.",
            Self::Wash => "Its colours are at the end of the Colours tab.",
            Self::LitEdges => "Lighter at one corner of a card and darker at the other.",
            Self::ButtonGlow
            | Self::PanelWidth
            | Self::LineWidth
            | Self::ShadowSize
            | Self::ShadowStrength
            | Self::TitleSpacing
            | Self::PressDepth
            | Self::PanelOpen
            | Self::PanelTravel
            | Self::GildedTitles => "",
        }
    }

    /// How it is turned. A file may hold more than a range offers; that is kept until it is moved.
    #[must_use]
    pub const fn kind(self) -> KnobKind {
        match self {
            Self::Corners => range(0.0, 24.0, 1.0),
            Self::ButtonCorners => range(0.0, 18.0, 1.0),
            Self::RowHeight => range(44.0, 72.0, 2.0),
            Self::PanelWidth => range(300.0, 560.0, 4.0),
            Self::PanelHeight => range(320.0, 1000.0, 20.0),
            Self::LineWidth => range(0.5, 3.0, 0.5),
            Self::ShadowSize => range(0.0, 60.0, 1.0),
            Self::ShadowStrength => range(0.0, 1.0, 0.05),
            Self::TextSize => range(0.8, 1.4, 0.05),
            Self::TitleSpacing => range(0.0, 0.2, 0.01),
            Self::Pace => range(0.25, 3.0, 0.05),
            Self::PressDepth => range(0.9, 1.0, 0.005),
            Self::PanelOpen => range(0.0, 600.0, 10.0),
            Self::PanelTravel => range(0.0, 60.0, 1.0),
            Self::PanelScale => range(0.8, 1.0, 0.01),
            Self::ButtonStyle => KnobKind::Choice(BUTTON_STYLES),
            Self::Appearance => KnobKind::Choice(APPEARANCES),
            Self::Tier => KnobKind::Choice(TIERS),
            Self::Curve | Self::PanelCurve => KnobKind::Curve,
            Self::ButtonGlow
            | Self::Moves
            | Self::InTurn
            | Self::Stars
            | Self::Wash
            | Self::LitEdges
            | Self::GildedTitles => KnobKind::Switch,
        }
    }

    /// What a theme has it set to.
    #[must_use]
    pub fn read(self, theme: &Theme) -> KnobValue {
        use KnobValue::{Choice, Curve, Number, Switch};
        let place = |found: Option<usize>| Choice(found.unwrap_or_default());
        match self {
            Self::Corners => Number(theme.shape.radius_md),
            Self::ButtonCorners => Number(theme.buttons.radius.unwrap_or(theme.shape.radius_md)),
            Self::RowHeight => Number(theme.shape.tile_height),
            Self::PanelWidth => Number(theme.shape.flyout_width),
            Self::PanelHeight => Number(theme.shape.flyout_max_height),
            Self::LineWidth => Number(theme.shape.stroke_thickness),
            Self::ShadowSize => Number(theme.backdrop.shadow_blur),
            Self::ShadowStrength => Number(theme.backdrop.shadow_opacity),
            Self::TextSize => Number(theme.typography.scale),
            Self::TitleSpacing => Number(theme.typography.tracking_display),
            Self::Pace => Number(theme.motion.speed_scale),
            Self::PressDepth => Number(theme.buttons.press_scale),
            // A resolved duration has the pace in it already.
            Self::PanelOpen => Number(
                (theme.motion.flyout_open.as_secs_f64() * 1000.0 / theme.motion.speed_scale)
                    .round(),
            ),
            Self::PanelTravel => Number(theme.motion.flyout_travel),
            Self::PanelScale => Number(theme.motion.flyout_scale_from),
            Self::ButtonStyle => place(
                ButtonStyle::ALL
                    .iter()
                    .position(|style| *style == theme.buttons.style),
            ),
            Self::Appearance => place(
                Appearance::ALL
                    .iter()
                    .position(|appearance| *appearance == theme.appearance),
            ),
            Self::Tier => place(
                OrnamentTier::ALL
                    .iter()
                    .position(|tier| *tier == theme.tier),
            ),
            Self::Curve => Curve(theme.motion.standard_easing),
            Self::PanelCurve => Curve(theme.motion.flyout_easing),
            Self::ButtonGlow => Switch(theme.buttons.active_glow),
            Self::Moves => Switch(theme.motion.enabled),
            Self::InTurn => Switch(theme.ornament.stagger_entrances),
            Self::Stars => Switch(theme.ornament.starfield),
            Self::Wash => Switch(theme.ornament.depth_wash),
            Self::LitEdges => Switch(theme.ornament.panel_edge == PanelEdge::Gradient),
            Self::GildedTitles => Switch(theme.ornament.gradient_display_fill),
        }
    }

    /// Sets it. A value of the wrong kind, or a number that is not one, changes nothing.
    pub fn write(self, document: &mut ThemeDocument, value: KnobValue) {
        match value {
            KnobValue::Number(number) if number.is_finite() => {
                if let KnobKind::Range {
                    minimum, maximum, ..
                } = self.kind()
                {
                    // To a thousandth, so that nobody finds 0.15000000000000002 in their file.
                    let tidy = (number.clamp(minimum, maximum) * 1000.0).round() / 1000.0;
                    self.put_number(document, Some(tidy));
                }
            }
            KnobValue::Number(_) => {}
            KnobValue::Choice(index) => match self {
                Self::ButtonStyle => {
                    if let Some(style) = ButtonStyle::ALL.get(index) {
                        document.buttons.get_or_insert_default().style = Some(*style);
                    }
                }
                Self::Appearance => {
                    if let Some(appearance) = Appearance::ALL.get(index) {
                        document.appearance = Some(*appearance);
                    }
                }
                Self::Tier => {
                    if let Some(tier) = OrnamentTier::ALL.get(index) {
                        document.tier = Some(*tier);
                    }
                }
                _ => {}
            },
            KnobValue::Curve(curve) => self.put_curve(document, Some(curve_text(curve))),
            KnobValue::Switch(on) => self.put_switch(document, Some(on)),
        }
    }

    /// Whether the document sets it itself, so that there is something to go back from.
    #[must_use]
    pub fn is_declared(self, document: &ThemeDocument) -> bool {
        let mut without = document.clone();
        self.clear(&mut without);
        without != *document
    }

    /// Goes back to whatever the theme is based on.
    pub fn clear(self, document: &mut ThemeDocument) {
        match self.kind() {
            KnobKind::Range { .. } => self.put_number(document, None),
            KnobKind::Curve => self.put_curve(document, None),
            KnobKind::Switch => self.put_switch(document, None),
            KnobKind::Choice(_) => match self {
                Self::ButtonStyle => {
                    if let Some(buttons) = &mut document.buttons {
                        buttons.style = None;
                    }
                }
                Self::Appearance => document.appearance = None,
                Self::Tier => document.tier = None,
                _ => {}
            },
        }
    }

    /// The value as it should be read out beside the control.
    #[must_use]
    pub fn say(self, value: KnobValue) -> String {
        match (self, value) {
            (Self::ShadowStrength | Self::TextSize | Self::PanelScale, KnobValue::Number(n)) => {
                format!("{:.0}%", n * 100.0)
            }
            (Self::PressDepth, KnobValue::Number(n)) => format!("{:.1}%", (1.0 - n) * 100.0),
            (Self::TitleSpacing, KnobValue::Number(n)) => format!("{:.0}%", n * 100.0),
            (Self::Pace, KnobValue::Number(n)) => match n {
                n if (n - 1.0).abs() < 0.001 => "As designed".to_owned(),
                n => format!("{n:.2} times"),
            },
            (Self::PanelOpen, KnobValue::Number(n)) => format!("{n:.0} ms"),
            (_, KnobValue::Number(n)) => format!("{} px", (n * 10.0).round() / 10.0),
            (_, KnobValue::Choice(index)) => match self.kind() {
                KnobKind::Choice(names) => names.get(index).copied().unwrap_or_default(),
                _ => "",
            }
            .to_owned(),
            (_, KnobValue::Curve(curve)) => curve.to_string(),
            (_, KnobValue::Switch(on)) => if on { "On" } else { "Off" }.to_owned(),
        }
    }

    fn put_number(self, document: &mut ThemeDocument, value: Option<f64>) {
        let whole = |factor: f64| value.map(|value| (value * factor).round());
        // A section that would hold nothing is not worth making.
        macro_rules! put {
            ($section:ident, $($field:ident = $value:expr),*) => {
                if value.is_some() || document.$section.is_some() {
                    let section = document.$section.get_or_insert_default();
                    $(section.$field = $value;)*
                }
            };
        }
        match self {
            // The proportions FATE has, so its own corners come out as they went in.
            Self::Corners => put!(
                shape,
                radius_sm = whole(0.6),
                radius_md = value,
                radius_lg = whole(1.6),
                flyout_radius = whole(1.2)
            ),
            Self::ButtonCorners => put!(buttons, radius = value),
            Self::RowHeight => put!(shape, tile_height = value),
            Self::PanelWidth => put!(shape, flyout_width = value),
            Self::PanelHeight => put!(shape, flyout_max_height = value),
            Self::LineWidth => put!(shape, stroke_thickness = value),
            Self::ShadowSize => put!(backdrop, shadow_blur = value),
            Self::ShadowStrength => put!(backdrop, shadow_opacity = value),
            Self::TextSize => put!(typography, scale = value),
            Self::TitleSpacing => put!(typography, tracking_display = value),
            Self::Pace => put!(motion, speed_scale = value),
            Self::PressDepth => put!(buttons, press_scale = value),
            Self::PanelOpen => put!(motion, flyout_open_ms = value),
            Self::PanelTravel => put!(motion, flyout_travel = value),
            Self::PanelScale => put!(motion, flyout_scale_from = value),
            _ => {}
        }
    }

    fn put_curve(self, document: &mut ThemeDocument, value: Option<String>) {
        if value.is_none() && document.motion.is_none() {
            return;
        }
        let motion = document.motion.get_or_insert_default();
        match self {
            Self::Curve => motion.standard_easing = value,
            Self::PanelCurve => motion.flyout_easing = value,
            _ => {}
        }
    }

    fn put_switch(self, document: &mut ThemeDocument, value: Option<bool>) {
        macro_rules! put {
            ($section:ident, $field:ident = $value:expr) => {
                if value.is_some() || document.$section.is_some() {
                    document.$section.get_or_insert_default().$field = $value;
                }
            };
        }
        match self {
            Self::ButtonGlow => put!(buttons, active_glow = value),
            Self::Moves => put!(motion, enabled = value),
            Self::InTurn => put!(ornament, stagger_entrances = value),
            Self::Stars => put!(ornament, starfield = value),
            Self::Wash => put!(ornament, depth_wash = value),
            Self::GildedTitles => put!(ornament, gradient_display_fill = value),
            Self::LitEdges => put!(
                ornament,
                panel_edge = value.map(|lit| {
                    if lit {
                        PanelEdge::Gradient
                    } else {
                        PanelEdge::Hairline
                    }
                })
            ),
            _ => {}
        }
    }
}

/// Which preset a curve is, or the place after the last for one written out.
#[must_use]
pub fn curve_place(curve: Easing) -> usize {
    Easing::PRESETS
        .iter()
        .position(|name| Easing::parse(name) == Some(curve))
        .unwrap_or(Easing::PRESETS.len())
}

/// The name of a preset where there is one, since that is what somebody reading the file wants.
fn curve_text(curve: Easing) -> String {
    Easing::PRESETS
        .get(curve_place(curve))
        .map_or_else(|| curve.to_string(), |name| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{loader, resolver};

    fn read(text: &str) -> ThemeDocument {
        loader::parse(text, None).unwrap().document
    }

    fn resolve(document: &ThemeDocument) -> Theme {
        resolver::resolve(document, |_| None)
    }

    /// A value the knob does not have in FATE.
    fn other(knob: Knob) -> KnobValue {
        match knob.kind() {
            KnobKind::Range {
                minimum, maximum, ..
            } => match knob.read(&resolve(&read("{}"))) {
                KnobValue::Number(now) if now == maximum => KnobValue::Number(minimum),
                _ => KnobValue::Number(maximum),
            },
            KnobKind::Choice(names) => KnobValue::Choice(names.len() - 1),
            KnobKind::Curve => KnobValue::Curve(Easing::new(0.1, 0.9, 0.4, 1.1)),
            KnobKind::Switch => match knob.read(&resolve(&read("{}"))) {
                KnobValue::Switch(on) => KnobValue::Switch(!on),
                _ => unreachable!(),
            },
        }
    }

    #[test]
    fn every_knob_reads_back_what_was_set_and_can_be_put_back() {
        assert_eq!(BUTTON_STYLES.len(), ButtonStyle::ALL.len());
        assert_eq!(TIERS.len(), OrnamentTier::ALL.len());
        assert_eq!(CURVE_NAMES.len(), Easing::PRESETS.len() + 1);
        for knob in Knob::ALL.iter().copied() {
            let mut document = read(r#"{ "id": "t" }"#);
            let was = knob.read(&resolve(&document));
            assert!(!knob.is_declared(&document), "{knob:?}");
            let value = other(knob);
            knob.write(&mut document, value);
            assert!(knob.is_declared(&document), "{knob:?}");
            assert_eq!(knob.read(&resolve(&document)), value, "{knob:?}");
            assert_ne!(knob.say(value), "", "{knob:?}");
            knob.clear(&mut document);
            assert_eq!(knob.read(&resolve(&document)), was, "{knob:?}");
        }
    }

    #[test]
    fn corners_move_together_and_fates_own_come_out_as_they_went_in() {
        let mut document = read("{}");
        Knob::Corners.write(&mut document, KnobValue::Number(10.0));
        assert_eq!(resolve(&document).shape, resolve(&read("{}")).shape);
        Knob::Corners.write(&mut document, KnobValue::Number(0.0));
        let shape = resolve(&document).shape;
        assert_eq!((shape.radius_sm, shape.radius_lg), (0.0, 0.0));
    }

    #[test]
    fn a_number_that_is_out_of_range_or_not_one_cannot_get_in() {
        let mut document = read("{}");
        Knob::Pace.write(&mut document, KnobValue::Number(f64::NAN));
        assert!(!Knob::Pace.is_declared(&document));
        Knob::Pace.write(&mut document, KnobValue::Number(99.0));
        assert_eq!(Knob::Pace.read(&resolve(&document)), KnobValue::Number(3.0));
        Knob::Pace.write(&mut document, KnobValue::Switch(true));
        assert_eq!(document.motion.unwrap().enabled, None);
    }

    #[test]
    fn the_pace_does_not_change_how_long_the_panel_says_it_takes() {
        let document = read(r#"{ "motion": { "speedScale": 0.5, "flyoutOpenMs": 300 } }"#);
        assert_eq!(
            Knob::PanelOpen.read(&resolve(&document)),
            KnobValue::Number(300.0)
        );
    }

    #[test]
    fn a_preset_curve_is_saved_by_its_name_and_any_other_is_written_out() {
        let mut document = read("{}");
        Knob::Curve.write(&mut document, KnobValue::Curve(Easing::FATE_SPRING));
        Knob::PanelCurve.write(
            &mut document,
            KnobValue::Curve(Easing::new(0.1, 0.2, 0.3, 0.4)),
        );
        let motion = document.motion.unwrap();
        assert_eq!(motion.standard_easing.as_deref(), Some("fate-spring"));
        assert_eq!(
            motion.flyout_easing.as_deref(),
            Some("cubic-bezier(0.1, 0.2, 0.3, 0.4)")
        );
    }

    #[test]
    fn choosing_how_decorated_a_theme_is_keeps_its_own_exceptions() {
        let mut document = read(r#"{ "tier": "charted", "ornament": { "starfield": false } }"#);
        Knob::Tier.write(&mut document, KnobValue::Choice(0));
        let theme = resolve(&document);
        assert_eq!(theme.tier, OrnamentTier::Ceremonial);
        assert!(!theme.ornament.starfield);
        assert!(theme.ornament.gradient_display_fill);
    }
}

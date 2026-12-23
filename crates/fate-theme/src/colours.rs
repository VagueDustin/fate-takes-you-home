// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The semantic colour roles, listed once for the file, the resolved theme and the editor.

use crate::Colour;
use crate::defaults;
use crate::patch::{plain, section};
use crate::theme::RadialWash;

section! {
    /// One radial layer of the background, as written in a file.
    RadialWashDocument {
        /// Centre as a fraction of the surface width. May sit outside 0 to 1.
        center_x: f64 = "centerX",
        /// Centre as a fraction of the surface height. May sit outside 0 to 1.
        center_y: f64 = "centerY",
        /// Horizontal radius as a fraction of the surface width.
        radius_x: f64 = "radiusX",
        /// Vertical radius as a fraction of the surface height.
        radius_y: f64 = "radiusY",
        /// Colour at the centre, fading to nothing.
        color: String = "color",
        /// Where the fade reaches nothing, 0 to 1 along the radius.
        falloff: f64 = "falloff",
    }
}

// Not a section of its own: stacks of different lengths cannot be merged layer by layer into
// anything sensible, so a declared stack replaces the inherited one.
plain!(Vec<RadialWashDocument>);

macro_rules! colour_roles {
    ($($(#[$meta:meta])* $variant:ident, $field:ident, $key:literal, $label:literal, $default:ident;)*) => {
        /// One of the jobs a colour does in the interface.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ColourRole {
            $($(#[$meta])* $variant,)*
        }

        impl ColourRole {
            /// Every role, in the order the editor shows them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The key a theme file uses for it.
            #[must_use]
            pub const fn key(self) -> &'static str {
                match self { $(Self::$variant => $key,)* }
            }

            /// The name to show for it.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self { $(Self::$variant => $label,)* }
            }
        }

        section! {
            /// The colours a theme file declares, still as text.
            ColoursDocument {
                $($(#[$meta])* $field: String = $key,)*
                /// Radial layers painted over the base surface, back to front.
                depth_wash: Vec<RadialWashDocument> = "depthWash",
            }
        }

        impl ColoursDocument {
            /// What the file says for a role.
            #[must_use]
            pub fn get(&self, role: ColourRole) -> Option<&str> {
                match role { $(ColourRole::$variant => self.$field.as_deref(),)* }
            }

            /// Declares a role, or goes back to inheriting it.
            pub fn set(&mut self, role: ColourRole, value: Option<String>) {
                match role { $(ColourRole::$variant => self.$field = value,)* }
            }
        }

        /// Every colour of a resolved theme.
        #[derive(Debug, Clone, PartialEq)]
        pub struct Colours {
            $($(#[$meta])* pub $field: Colour,)*
            /// Radial layers painted over the base surface, back to front.
            pub depth_wash: Vec<RadialWash>,
        }

        impl Colours {
            /// The colour doing a given job.
            #[must_use]
            pub const fn get(&self, role: ColourRole) -> Colour {
                match role { $(ColourRole::$variant => self.$field,)* }
            }

            /// Reads the declared colours. One that is missing or malformed takes FATE's.
            pub(crate) fn from_document(document: &ColoursDocument) -> Self {
                let or_default = |declared: &Option<String>, default| {
                    declared.as_deref().and_then(|text| Colour::parse(text).ok()).unwrap_or(default)
                };
                Self {
                    $($field: or_default(&document.$field, defaults::$default),)*
                    depth_wash: document
                        .depth_wash
                        .as_deref()
                        .map_or_else(|| defaults::DEPTH_WASH.to_vec(), read_washes),
                }
            }
        }
    };
}

colour_roles! {
    /// The window background, under the depth wash.
    SurfaceBase, surface_base, "surfaceBase", "Surface · base", SURFACE_BASE;
    /// Panels sitting on the background.
    SurfaceRaised, surface_raised, "surfaceRaised", "Surface · raised", SURFACE_RAISED;
    /// Cards and rows inside a panel.
    SurfaceOverlay, surface_overlay, "surfaceOverlay", "Surface · overlay", SURFACE_OVERLAY;
    /// Recessed things: fields, icon wells, slider tracks.
    SurfaceSunken, surface_sunken, "surfaceSunken", "Surface · sunken", SURFACE_SUNKEN;
    /// Hover states, tooltips, the topmost layer.
    SurfaceHighest, surface_highest, "surfaceHighest", "Surface · highest", SURFACE_HIGHEST;

    /// Hairlines inside a panel.
    BorderSubtle, border_subtle, "borderSubtle", "Border · subtle", BORDER_SUBTLE;
    /// The normal visible edge.
    BorderDefault, border_default, "borderDefault", "Border · default", BORDER_DEFAULT;
    /// Corner brackets and focused fields.
    BorderEmphasis, border_emphasis, "borderEmphasis", "Border · emphasis", BORDER_EMPHASIS;

    /// Body text.
    TextPrimary, text_primary, "textPrimary", "Text · primary", TEXT_PRIMARY;
    /// Secondary lines and captions.
    TextMuted, text_muted, "textMuted", "Text · muted", TEXT_MUTED;
    /// Metadata, footers and hints.
    TextFaint, text_faint, "textFaint", "Text · faint", TEXT_FAINT;
    /// Text on a filled accent surface.
    TextInverse, text_inverse, "textInverse", "Text · inverse", TEXT_INVERSE;
    /// Text that carries the accent.
    TextAccent, text_accent, "textAccent", "Text · accent", TEXT_ACCENT;

    /// The resting accent.
    AccentDefault, accent_default, "accentDefault", "Accent · default", ACCENT_DEFAULT;
    /// The accent under the pointer.
    AccentHover, accent_hover, "accentHover", "Accent · hover", ACCENT_HOVER;
    /// The accent while pressed.
    AccentPressed, accent_pressed, "accentPressed", "Accent · pressed", ACCENT_PRESSED;
    /// A translucent accent for active fills.
    AccentSubtle, accent_subtle, "accentSubtle", "Accent · subtle", ACCENT_SUBTLE;
    /// The halo behind an active control.
    AccentGlow, accent_glow, "accentGlow", "Accent · glow", ACCENT_GLOW;

    /// Live, which is red everywhere.
    StatusLive, status_live, "statusLive", "Status · live", STATUS_LIVE;
    /// Something is well.
    StatusSuccess, status_success, "statusSuccess", "Status · success", STATUS_SUCCESS;
    /// Something needs a look.
    StatusWarning, status_warning, "statusWarning", "Status · warning", STATUS_WARNING;
    /// Something is wrong.
    StatusDanger, status_danger, "statusDanger", "Status · danger", STATUS_DANGER;
    /// Something worth knowing.
    StatusInfo, status_info, "statusInfo", "Status · info", STATUS_INFO;
}

impl ColoursDocument {
    /// Gives one layer of the depth wash another colour.
    ///
    /// A declared stack replaces the inherited one, so all of `layers` is written out with it.
    pub fn set_wash_colour(&mut self, layers: &[RadialWash], index: usize, colour: Colour) {
        let mut layers = layers.to_vec();
        if let Some(layer) = layers.get_mut(index) {
            layer.colour = colour;
        }
        self.put_washes(&layers);
    }

    /// Puts one of `layers` back to what it is in `inherited`, which is what the theme would have
    /// if it declared none.
    ///
    /// The others stay as they are, but once all of them are back nothing is declared. When the
    /// two stacks do not match layer for layer (see [`washes_match`]) no layer has one to go back
    /// to, and the whole stack does.
    pub fn reset_wash(&mut self, layers: &[RadialWash], inherited: &[RadialWash], index: usize) {
        let mut layers = layers.to_vec();
        if washes_match(&layers, inherited)
            && let (Some(layer), Some(was)) = (layers.get_mut(index), inherited.get(index))
        {
            *layer = *was;
            if layers != inherited {
                self.put_washes(&layers);
                return;
            }
        }
        self.depth_wash = None;
    }

    fn put_washes(&mut self, layers: &[RadialWash]) {
        self.depth_wash = Some(
            layers
                .iter()
                .map(|layer| RadialWashDocument {
                    center_x: Some(layer.centre_x),
                    center_y: Some(layer.centre_y),
                    radius_x: Some(layer.radius_x),
                    radius_y: Some(layer.radius_y),
                    color: Some(layer.colour.to_css()),
                    falloff: Some(layer.falloff),
                })
                .collect(),
        );
    }
}

/// Whether each layer of a theme's depth wash stands for the one in the same place in `inherited`,
/// so that it can be put back by itself.
#[must_use]
pub fn washes_match(layers: &[RadialWash], inherited: &[RadialWash]) -> bool {
    layers.len() == inherited.len()
}

/// The most layers of light that are drawn. Each is painted over the whole window, so a file with
/// thousands of them would stop the app for half a minute every time it started. The C# app has no
/// such limit.
const MOST_LAYERS: usize = 8;

/// Reads the declared layers, dropping any whose colour makes no sense and any past
/// [`MOST_LAYERS`].
fn read_washes(layers: &[RadialWashDocument]) -> Vec<RadialWash> {
    layers
        .iter()
        .filter_map(|layer| {
            Some(RadialWash {
                centre_x: layer.center_x.unwrap_or(0.5),
                centre_y: layer.center_y.unwrap_or(0.5),
                radius_x: layer.radius_x.unwrap_or(0.8).max(0.01),
                radius_y: layer.radius_y.unwrap_or(0.8).max(0.01),
                colour: Colour::parse(layer.color.as_deref()?).ok()?,
                falloff: layer.falloff.unwrap_or(1.0).clamp(0.01, 1.0),
            })
        })
        .take(MOST_LAYERS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_light_goes_back_and_the_others_stay_until_all_are_back() {
        let inherited = defaults::DEPTH_WASH;
        let mut colours = ColoursDocument::default();
        let now =
            |colours: &ColoursDocument| colours.depth_wash.as_deref().map(read_washes).unwrap();
        let [red, green] = [Colour::rgb(0x99, 0, 0), Colour::rgb(0, 0x99, 0)];
        colours.set_wash_colour(&inherited, 0, red);
        colours.set_wash_colour(&now(&colours), 1, green);

        colours.reset_wash(&now(&colours), &inherited, 1);
        let layers = now(&colours);
        assert_eq!(layers[0].colour, red);
        assert_eq!(layers[1..], inherited[1..]);

        colours.reset_wash(&layers, &inherited, 0);
        assert_eq!(colours.depth_wash, None);
    }

    #[test]
    fn a_stack_unlike_the_one_it_replaced_goes_back_as_a_whole() {
        let inherited = defaults::DEPTH_WASH;
        let mut colours = ColoursDocument::default();
        colours.set_wash_colour(&inherited[..2], 0, Colour::rgb(0x99, 0, 0));
        let layers = read_washes(colours.depth_wash.as_deref().unwrap());
        assert!(!washes_match(&layers, &inherited));
        colours.reset_wash(&layers, &inherited, 1);
        assert_eq!(colours.depth_wash, None);
    }
}

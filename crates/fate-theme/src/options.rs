// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The named choices a theme can make.

use std::fmt;

use serde::de::{Deserializer, Error, Unexpected, Visitor};
use serde::ser::{Serialize, Serializer};

use crate::patch::PatchValue;

struct KeywordVisitor<T: 'static>(&'static [(&'static str, T)]);

impl<T: Copy> Visitor<'_> for KeywordVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("one of ")?;
        for (index, (word, _)) in self.0.iter().enumerate() {
            let separator = if index == 0 { "" } else { ", " };
            write!(f, "{separator}\"{word}\"")?;
        }
        Ok(())
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<T, E> {
        let word = value.trim();
        self.0
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(word))
            .map(|(_, choice)| *choice)
            .ok_or_else(|| E::invalid_value(Unexpected::Str(value), &self))
    }
}

macro_rules! choice {
    (
        $(#[$meta:meta])*
        $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident = $word:literal,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)*
        }

        impl $name {
            const WORDS: &'static [(&'static str, Self)] = &[$(($word, Self::$variant)),*];

            /// Every choice, in the order to offer them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The word a theme file uses for it.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word,)*
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl PatchValue for $name {
            fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                deserializer.deserialize_str(KeywordVisitor(Self::WORDS))
            }
        }
    };
}

choice! {
    /// Whether a theme reads as dark or light to Windows.
    Appearance {
        /// Light text on a dark surface.
        #[default]
        Dark = "dark",
        /// Dark text on a light surface.
        Light = "light",
    }
}

choice! {
    /// How ornate a theme is. Picking a tier sets the default for every ornament switch.
    OrnamentTier {
        /// Gold as light: gradients, ornate dividers, ambient motion.
        Ceremonial = "ceremonial",
        /// Gold as engraving: brackets and grain, no ornate dividers.
        #[default]
        Charted = "charted",
        /// Gold as flat material: no brackets, grain or glass.
        Utility = "utility",
    }
}

choice! {
    /// How the edge of a panel is drawn.
    PanelEdge {
        /// One flat line.
        #[default]
        Hairline = "hairline",
        /// A line that catches the light along one diagonal.
        Gradient = "gradient",
    }
}

choice! {
    /// How interactive surfaces are drawn.
    ButtonStyle {
        /// A recessed face with a lit top edge.
        #[default]
        Engraved = "engraved",
        /// A solid accent slab.
        Foil = "foil",
        /// A dark face with an accent halo.
        Glow = "glow",
        /// Nothing until you approach it.
        Ghost = "ghost",
        /// An outline and no fill.
        Outline = "outline",
        /// Filled, with fully rounded ends.
        Pill = "pill",
    }
}

choice! {
    /// How the window background is produced.
    BackdropMode {
        /// The app paints everything itself, so it looks the same on every Windows build.
        #[default]
        Composited = "composited",
        /// Windows 11 acrylic behind a translucent tint.
        Acrylic = "acrylic",
        /// Windows 11 mica, which is quieter and cheaper.
        Mica = "mica",
        /// An opaque fill.
        Solid = "solid",
    }
}

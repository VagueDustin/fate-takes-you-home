// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Enums that the settings file stores by name.

/// An enum whose values are written to the settings file by name.
pub(crate) trait Named: Copy + 'static {
    /// Every value, in declaration order, which is also its number.
    const VALUES: &'static [Self];

    /// The name in the file.
    fn stored_name(self) -> &'static str;

    /// Reads a name whatever its case, or a number in place of one.
    ///
    /// Older versions accepted both, and a file edited by hand may lean on either.
    fn read(value: &serde_json::Value) -> Option<Self> {
        match value {
            serde_json::Value::String(text) => Self::VALUES
                .iter()
                .copied()
                .find(|known| known.stored_name().eq_ignore_ascii_case(text)),
            serde_json::Value::Number(number) => {
                let index = usize::try_from(number.as_u64()?).ok()?;
                Self::VALUES.get(index).copied()
            }
            _ => None,
        }
    }
}

/// Declares an enum with its list of values and the name each is stored under.
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            /// Every value, in the order a list shows them.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The name the settings file stores.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)+
                }
            }
        }

        impl $crate::named::Named for $name {
            const VALUES: &'static [Self] = Self::ALL;

            fn stored_name(self) -> &'static str {
                self.name()
            }
        }
    };
}

pub(crate) use named_enum;

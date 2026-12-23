// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What makes a theme file a patch: every value optional, leniently read, and inheritable.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{Deserialize, Deserializer, Error, Unexpected, Visitor};

use crate::colour::parse_finite;

/// A value that can appear in a theme file.
pub(crate) trait PatchValue: Clone + Sized {
    /// Reads the value, accepting what a person might reasonably have typed.
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>;

    /// Takes whatever this leaves unsaid from `parent`. A plain value leaves nothing unsaid.
    fn inherit(&mut self, _parent: &Self) {}
}

/// Fills `child` from `parent`, going inside when both are sections.
pub(crate) fn inherit<T: PatchValue>(child: &mut Option<T>, parent: &Option<T>) {
    match (child, parent) {
        (Some(child), Some(parent)) => child.inherit(parent),
        (child @ None, Some(parent)) => *child = Some(parent.clone()),
        (_, None) => {}
    }
}

/// An optional value on its way in. A `null` counts as leaving it out.
pub(crate) struct Slot<T>(pub(crate) Option<T>);

impl<'de, T: PatchValue> Deserialize<'de> for Slot<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SlotVisitor<T>(PhantomData<T>);

        impl<'de, T: PatchValue> Visitor<'de> for SlotVisitor<T> {
            type Value = Slot<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a value or null")
            }

            fn visit_none<E: Error>(self) -> Result<Self::Value, E> {
                Ok(Slot(None))
            }

            fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
                Ok(Slot(None))
            }

            fn visit_some<D: Deserializer<'de>>(self, inner: D) -> Result<Self::Value, D::Error> {
                T::read(inner).map(|value| Slot(Some(value)))
            }
        }

        deserializer.deserialize_option(SlotVisitor(PhantomData))
    }
}

/// Values serde already reads the way we want.
macro_rules! plain {
    ($($ty:ty),* $(,)?) => {
        $(impl $crate::patch::PatchValue for $ty {
            fn read<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                serde::Deserialize::deserialize(deserializer)
            }
        })*
    };
}
pub(crate) use plain;

plain!(String, bool);

/// Reads a number written bare or, as people do, in quotes.
struct NumberVisitor<T> {
    expected: &'static str,
    convert: fn(f64) -> Option<T>,
}

impl<T> Visitor<'_> for NumberVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.expected)
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<T, E> {
        (self.convert)(value)
            .ok_or_else(|| E::invalid_value(Unexpected::Float(value), &self.expected))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<T, E> {
        self.visit_f64(value as f64)
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<T, E> {
        self.visit_f64(value as f64)
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<T, E> {
        parse_finite(value)
            .and_then(self.convert)
            .ok_or_else(|| E::invalid_value(Unexpected::Str(value), &self.expected))
    }
}

impl PatchValue for f64 {
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NumberVisitor {
            expected: "a number",
            convert: Some,
        })
    }
}

impl PatchValue for i32 {
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NumberVisitor {
            expected: "a whole number",
            // The cast saturates, and every count is clamped to something sensible later.
            convert: |value| (value.fract() == 0.0).then_some(value as Self),
        })
    }
}

/// Defines one object of a theme file.
///
/// Keys match whatever their case and the last of a repeated key wins, which is how the C# app
/// has always read these files; serde's own derive does neither. Unknown keys are ignored, so a
/// theme written for a newer version still loads.
macro_rules! section {
    (
        $(#[$meta:meta])*
        $name:ident {
            $($(#[$field_meta:meta])* $field:ident: $ty:ty = $key:literal,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
        pub struct $name {
            $(
                $(#[$field_meta])*
                #[serde(rename = $key, skip_serializing_if = "Option::is_none")]
                pub $field: Option<$ty>,
            )*
        }

        impl $crate::patch::PatchValue for $name {
            fn read<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct SectionVisitor;

                impl<'de> serde::de::Visitor<'de> for SectionVisitor {
                    type Value = $name;

                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str("an object")
                    }

                    fn visit_map<A: serde::de::MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> Result<$name, A::Error> {
                        let mut section = $name::default();
                        while let Some(key) = map.next_key::<String>()? {
                            $(
                                if key.eq_ignore_ascii_case($key) {
                                    let slot: $crate::patch::Slot<$ty> = map.next_value()?;
                                    section.$field = slot.0;
                                    continue;
                                }
                            )*
                            map.next_value::<serde::de::IgnoredAny>()?;
                        }
                        Ok(section)
                    }
                }

                deserializer.deserialize_map(SectionVisitor)
            }

            fn inherit(&mut self, parent: &Self) {
                $($crate::patch::inherit(&mut self.$field, &parent.$field);)*
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                $crate::patch::PatchValue::read(deserializer)
            }
        }
    };
}
pub(crate) use section;

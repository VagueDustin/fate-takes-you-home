// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The colours a lamp can be. They are what the light looks like and not how the app looks, so no
//! theme has a say in them.

use slint::Color;

/// The warm end of a white lamp's range, for the track of its slider.
pub(crate) const WARM: Color = Color::from_rgb_u8(255, 176, 92);
/// The middle of it.
pub(crate) const NEUTRAL: Color = Color::from_rgb_u8(255, 241, 224);
/// The cool end.
pub(crate) const COOL: Color = Color::from_rgb_u8(158, 200, 255);

/// Colours worth one press, warm to cool.
pub(crate) const SWATCHES: [(&str, [u8; 3]); 7] = [
    ("Ember", [255, 112, 48]),
    ("Amber", [255, 176, 64]),
    ("Rose", [255, 92, 138]),
    ("Violet", [152, 92, 255]),
    ("Deep blue", [48, 96, 255]),
    ("Sea", [48, 208, 224]),
    ("Fern", [80, 216, 112]),
];

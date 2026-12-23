// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Themes: the file format, inheritance, validation, storage and easing. No UI dependency.

mod advice;
mod built_in;
mod colour;
mod colours;
mod contrast;
mod defaults;
mod derived;
mod document;
mod draft;
mod easing;
mod files;
mod hsv;
mod json;
mod knobs;
mod loader;
mod options;
mod overrides;
mod patch;
mod repository;
mod resolver;
mod roles;
mod theme;
mod validator;

pub use advice::{Advice, Remedy, advise};
pub use colour::{Colour, ColourError};
pub use colours::{ColourRole, Colours, ColoursDocument, RadialWashDocument, washes_match};
pub use contrast::{ContrastRule, HardToRead, hard_to_read, readable};
pub use defaults::FATE_THEME_ID;
pub use derived::{ButtonPalette, GradientStop};
pub use document::{
    BackdropDocument, ButtonsDocument, MotionDocument, OrnamentDocument, ShapeDocument,
    ThemeDocument, TypographyDocument,
};
pub use draft::Draft;
pub use easing::Easing;
pub use hsv::Hsv;
pub use knobs::{CURVE_NAMES, Knob, KnobKind, KnobSection, KnobValue, curve_place};
pub use loader::{LoadedTheme, SCHEMA_URL, load, parse, serialise};
pub use options::{Appearance, BackdropMode, ButtonStyle, OrnamentTier, PanelEdge};
pub use overrides::{FontOverrides, apply_user_overrides};
pub use repository::{
    Incoming, RepositoryError, ThemeEntry, ThemeOrigin, ThemeRepository, UnreadableTheme,
    sanitise_id,
};
pub use resolver::{MAX_INHERITANCE_DEPTH, resolve};
pub use roles::RoleGroup;
pub use theme::{Backdrop, Buttons, Motion, Ornament, RadialWash, Shape, Theme, Typography};
pub use validator::{
    Diagnostic, MINIMUM_BODY_CONTRAST, MINIMUM_LARGE_TEXT_CONTRAST, Severity, Validation,
    is_valid_id, validate_document, validate_resolved,
};

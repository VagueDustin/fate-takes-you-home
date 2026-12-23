// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Why a theme could not be stored, worded for the person looking at the theme list.

use std::io;

use thiserror::Error;

use crate::validator::Validation;

/// Why a theme could not be saved, copied or deleted.
#[derive(Debug, Error)]
pub enum RepositoryError {
    /// The document has no id.
    #[error("A theme needs an id before it can be saved.")]
    MissingId,
    /// The id could not safely become a file name.
    #[error("\"{0}\" is not a valid id. Use lower-case letters, digits and single hyphens.")]
    InvalidId(String),
    /// The theme ships with the app.
    #[error("\"{0}\" ships with the app and cannot be changed. Duplicate it instead.")]
    BuiltIn(String),
    /// There is no such theme.
    #[error("No theme with id '{0}'.")]
    NotFound(String),
    /// The file belongs to some other theme, or to one that does not parse.
    #[error("{0} already holds something else.")]
    FileTaken(String),
    /// The file being imported has errors.
    #[error("That file is not a valid theme: {}", .0.error_text(" "))]
    NotATheme(Validation),
    /// The file being imported is JSON, and nothing in it is about how something looks.
    #[error("That file does not look like a theme.")]
    NothingInIt,
    /// The file could not be written.
    #[error("Could not write the theme file: {0}")]
    Write(#[source] io::Error),
    /// The file could not be deleted.
    #[error("Could not delete the theme file: {0}")]
    Delete(#[source] io::Error),
    /// The document could not be turned into JSON.
    #[error("Could not write the theme as JSON: {0}")]
    Serialise(#[from] serde_json::Error),
}

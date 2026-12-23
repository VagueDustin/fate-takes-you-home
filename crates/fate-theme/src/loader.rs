// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Turning theme files into documents and back.

use std::path::Path;

use crate::document::ThemeDocument;
use crate::files;
use crate::json;
use crate::validator::{Diagnostic, Severity, Validation, validate_document};

/// The published JSON Schema, which saved themes refer to for editor support.
pub const SCHEMA_URL: &str = "https://raw.githubusercontent.com/VagueDustin/fate-takes-you-home/main/themes/theme.schema.json";

/// A theme file that could be read, which does not mean it is free of mistakes.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedTheme {
    /// What it says.
    pub document: ThemeDocument,
    /// What is wrong with it.
    pub validation: Validation,
}

/// Parses a theme, allowing comments and trailing commas.
///
/// `path` is where the text came from. A file that forgot its id is named after it.
pub fn parse(text: &str, path: Option<&Path>) -> Result<LoadedTheme, Diagnostic> {
    let empty = || Diagnostic::new(Severity::Error, "(document)", "The file is empty.");
    if text.trim().is_empty() {
        return Err(empty());
    }

    let mut document = serde_json::from_str::<Option<ThemeDocument>>(&json::relax(text))
        .map_err(|error| Diagnostic::new(Severity::Error, "(document)", describe(&error)))?
        .ok_or_else(empty)?;

    if document.id.as_deref().is_none_or(|id| id.trim().is_empty())
        && let Some(stem) = path.and_then(Path::file_stem)
    {
        document.id = Some(stem.to_string_lossy().to_lowercase());
    }

    Ok(LoadedTheme {
        validation: validate_document(&document),
        document,
    })
}

/// Reads a theme from disk.
pub fn load(path: &Path) -> Result<LoadedTheme, Diagnostic> {
    let text = files::read_text(path).map_err(|error| {
        Diagnostic::new(
            Severity::Error,
            "(file)",
            format!("Could not read the file: {error}"),
        )
    })?;
    parse(&text, Some(path))
}

/// Writes a theme as JSON a person can go on to edit, holding only what it declares.
pub fn serialise(document: &ThemeDocument) -> serde_json::Result<String> {
    let mut document = document.clone();
    document.schema.get_or_insert_with(|| SCHEMA_URL.to_owned());
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    Ok(text)
}

/// Whether writing over a theme's file would lose something the person put in it: a note, or a key
/// this version does not know. Text that is not a theme just now has everything to lose.
pub(crate) fn would_lose(text: &str) -> bool {
    let relaxed = json::relax(text);
    // The same length, with spaces for whatever was taken out. A comma on its own says nothing.
    let has_notes = text
        .bytes()
        .zip(relaxed.bytes())
        .any(|(was, is)| was != is && was != b',');
    let written = || -> serde_json::Result<bool> {
        let before: serde_json::Value = serde_json::from_str(&relaxed)?;
        let document: ThemeDocument = serde_json::from_str(&relaxed)?;
        Ok(!is_kept(&before, &serde_json::to_value(document)?))
    };
    has_notes || written().unwrap_or(true)
}

/// Whether every key in `before` is still there in `after`. Case does not count, as it does not on
/// the way in, and nor does a key with nothing in it.
fn is_kept(before: &serde_json::Value, after: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (before, after) {
        (Value::Object(before), Value::Object(after)) => before.iter().all(|(key, value)| {
            let says_nothing =
                value.is_null() || value.as_object().is_some_and(serde_json::Map::is_empty);
            says_nothing
                || after
                    .iter()
                    .find(|(other, _)| other.eq_ignore_ascii_case(key))
                    .is_some_and(|(_, after)| is_kept(value, after))
        }),
        (Value::Array(before), Value::Array(after)) => {
            before.len() == after.len()
                && before
                    .iter()
                    .zip(after)
                    .all(|(before, after)| is_kept(before, after))
        }
        // The same value can be written in more than one way: 14, 14.0 and "14".
        _ => true,
    }
}

/// Puts the position first, where somebody looking for the mistake wants it.
fn describe(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let message = text
        .rsplit_once(" at line ")
        .map_or(text.as_str(), |(message, _)| message);
    format!(
        "Line {}, position {}: {message}.",
        error.line(),
        error.column()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::built_in;
    use crate::options::OrnamentTier;

    fn document(text: &str) -> ThemeDocument {
        parse(text, None).unwrap().document
    }

    #[test]
    fn comments_and_trailing_commas_are_accepted() {
        let document = document(
            r##"{
              // A hand-written theme.
              "id": "lenient",
              "colors": { "accentDefault": "#123456", },
            }"##,
        );
        let accent = document.colours.unwrap().accent_default;
        assert_eq!(accent.as_deref(), Some("#123456"));
    }

    #[test]
    fn notes_and_unknown_keys_are_what_a_rewrite_would_lose() {
        for text in [
            "{ \"id\": \"t\" } // mine",
            "{ /* mine */ \"id\": \"t\" }",
            r#"{ "id": "t", "futureThing": 3 }"#,
            r#"{ "id": "t", "shape": { "wobble": 1, "radiusMd": 2 } }"#,
            r##"{ "colors": { "depthWash": [{ "color": "#111", "spin": 2 }] } }"##,
            "{ half a theme",
            "",
        ] {
            assert!(would_lose(text), "{text}");
        }
        for text in [
            r##"{ "ID": "t", "Shape": { "RadiusMd": "14", }, "motion": {}, "buttons": null,
                 "colors": { "depthWash": [{ "color": "#111", "radiusX": 1 }], }, }"##,
            built_in::THEMES[0].1,
        ] {
            assert!(!would_lose(text), "{text}");
        }
    }

    #[test]
    fn keys_words_and_numbers_are_read_generously() {
        let document = document(
            r#"{
              "ID": "generous", "Tier": "Ceremonial", "name": null, "unheardOf": { "a": [1] },
              "Shape": { "RadiusMd": "14", "tileHeight": 60 },
              "motion": { "staggerMaxItems": "3", "speedScale": 1, "SPEEDSCALE": 2 }
            }"#,
        );
        assert_eq!(document.id.as_deref(), Some("generous"));
        assert_eq!(document.tier, Some(OrnamentTier::Ceremonial));
        assert_eq!(document.name, None);
        let shape = document.shape.unwrap();
        assert_eq!(
            (shape.radius_md, shape.tile_height),
            (Some(14.0), Some(60.0))
        );
        let motion = document.motion.unwrap();
        assert_eq!(motion.stagger_max_items, Some(3));
        assert_eq!(
            motion.speed_scale,
            Some(2.0),
            "the last of a repeated key wins"
        );
    }

    #[test]
    fn a_malformed_file_reports_the_line_it_failed_on() {
        let problem = parse("{ \"id\": \"x\",\n  \"name\": }", None).unwrap_err();
        assert!(
            problem.message.starts_with("Line 2, position "),
            "{problem}"
        );
        assert!(!problem.message.contains(" at line "), "{problem}");
    }

    #[test]
    fn a_value_of_the_wrong_kind_reports_its_line_and_what_was_expected() {
        for (text, expected) in [
            ("{\n\"tier\": \"fancy\" }", "\"utility\""),
            ("{\n\"shape\": { \"radiusMd\": \"wide\" } }", "a number"),
            ("{\n\"shape\": 4 }", "an object"),
            (
                "{\n\"motion\": { \"staggerMaxItems\": 1.5 } }",
                "a whole number",
            ),
        ] {
            let problem = parse(text, None).unwrap_err();
            assert!(problem.message.starts_with("Line 2,"), "{problem}");
            assert!(problem.message.contains(expected), "{problem}");
        }
    }

    #[test]
    fn an_empty_document_is_rejected_with_a_plain_message() {
        for text in ["null", "", "  \n"] {
            let problem = parse(text, None).unwrap_err();
            assert_eq!(problem.message, "The file is empty.");
        }
    }

    #[test]
    fn a_file_with_no_id_takes_its_id_from_the_file_name() {
        let path = Path::new("themes/Midnight-Brass.json");
        let loaded = parse(r#"{ "name": "Nameless" }"#, Some(path)).unwrap();
        assert_eq!(loaded.document.id.as_deref(), Some("midnight-brass"));
        assert!(loaded.validation.is_valid());
    }

    #[test]
    fn serialising_adds_the_schema_and_omits_everything_not_declared() {
        let json = serialise(&document(r#"{ "id": "tiny", "tier": "UTILITY" }"#)).unwrap();
        assert_eq!(
            json,
            format!(
                "{{\n  \"$schema\": \"{SCHEMA_URL}\",\n  \"id\": \"tiny\",\n  \"tier\": \"utility\"\n}}\n"
            )
        );
    }

    #[test]
    fn a_shipped_theme_survives_a_round_trip() {
        for (id, json) in built_in::THEMES {
            let original = document(json);
            assert_eq!(document(&serialise(&original).unwrap()), original, "{id}");
        }
    }

    /// The schema is what people's editors complete against, so anything it offers must be read.
    #[test]
    fn every_key_the_schema_offers_is_understood() {
        let schema: serde_json::Value = serde_json::from_str(built_in::SCHEMA).unwrap();
        let sample = |property: &serde_json::Value| {
            let reference = property["$ref"].as_str().unwrap_or_default();
            if let Some(choices) = property["enum"].as_array() {
                choices[0].clone()
            } else if reference.ends_with("milliseconds") {
                1.into()
            } else {
                match property["type"].as_str() {
                    Some("number" | "integer") => 1.into(),
                    Some("boolean") => true.into(),
                    Some("array") => serde_json::json!([]),
                    _ => "text".into(),
                }
            }
        };

        for (key, property) in schema["properties"].as_object().unwrap() {
            let sections = property["properties"].as_object();
            let theme = match sections {
                None => serde_json::json!({ key: sample(property) }),
                Some(fields) => {
                    let fields: serde_json::Map<_, _> = fields
                        .iter()
                        .map(|(name, field)| (name.clone(), sample(field)))
                        .collect();
                    serde_json::json!({ key: fields })
                }
            };
            let read = document(&theme.to_string());
            let written = serde_json::to_value(&read).unwrap();
            let kept =
                |value: &serde_json::Value| value[key].as_object().map_or(1, serde_json::Map::len);
            assert!(written.get(key).is_some(), "{key} was ignored");
            assert_eq!(kept(&written), kept(&theme), "{key} lost a field");
        }
    }
}

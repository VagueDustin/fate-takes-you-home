// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Accepting the comments and trailing commas that a hand-edited file may have.

/// Removes comments and trailing commas, leaving strings alone.
///
/// The settings file has always been read this way, so one somebody annotated has to keep
/// loading.
pub(super) fn to_strict(text: &str) -> String {
    let mut strict = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(next) = chars.next() {
        match next {
            '"' => {
                strict.push('"');
                let mut escaped = false;
                for inner in chars.by_ref() {
                    strict.push(inner);
                    match inner {
                        '"' if !escaped => break,
                        '\\' => escaped = !escaped,
                        _ => escaped = false,
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|&c| c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = ' ';
                for inner in chars.by_ref() {
                    if previous == '*' && inner == '/' {
                        break;
                    }
                    previous = inner;
                }
                strict.push(' ');
            }
            '}' | ']' => {
                let kept = strict.trim_end();
                if let Some(without_comma) = kept.strip_suffix(',') {
                    strict.truncate(without_comma.len());
                }
                strict.push(next);
            }
            other => strict.push(other),
        }
    }

    strict
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn comments_and_trailing_commas_are_read_past() {
        let text = r#"{
            // The house, "quoted".
            "url": "http://long.table:8123//x", /* not , ] this */
            "path": "a\\", "quote": "\",]",
            "list": [1, 2, /* last */ ],
        }"#;

        assert_eq!(
            serde_json::from_str::<Value>(&to_strict(text)).unwrap(),
            json!({
                "url": "http://long.table:8123//x", "path": "a\\", "quote": "\",]", "list": [1, 2],
            })
        );
    }

    #[test]
    fn damage_is_still_damage() {
        assert!(serde_json::from_str::<Value>(&to_strict("{ \"a\": /* ")).is_err());
    }
}

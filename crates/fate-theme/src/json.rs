// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Forgiving JSON: comments and trailing commas are allowed, because people write these files.

/// Blanks out comments and trailing commas so that a strict parser accepts the rest.
///
/// Everything removed becomes spaces, so an error still points at the right line and column.
pub(crate) fn relax(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut previous = None;
    let mut trailing_comma = None;

    while let Some(first) = rest.chars().next() {
        let comment = comment_length(rest);
        let length = match first {
            '"' => string_length(rest),
            // A stray slash or an unclosed comment. Nothing after it can make this valid, and
            // looking for the end again at every later one would take forever.
            '/' if comment.is_none() => {
                out.push_str(rest);
                break;
            }
            _ => comment.unwrap_or(first.len_utf8()),
        };
        let (token, tail) = rest.split_at(length);
        rest = tail;

        if comment.is_some() {
            out.extend(token.chars().flat_map(|c| {
                let keep = matches!(c, '\r' | '\n');
                std::iter::repeat_n(if keep { c } else { ' ' }, c.len_utf8())
            }));
            continue;
        }
        if !first.is_whitespace() {
            if let (Some(at), '}' | ']') = (trailing_comma, first) {
                out.replace_range(at..=at, " ");
            }
            // A comma after nothing is a mistake rather than a trailing comma. It stays, and the
            // parser reports it.
            let follows_a_value = !matches!(previous, None | Some('{' | '[' | ',' | ':'));
            trailing_comma = (first == ',' && follows_a_value).then_some(out.len());
            previous = Some(first);
        }
        out.push_str(token);
    }
    out
}

/// How long the comment at the start of `text` is, if there is one.
///
/// An unclosed block comment is not one: left in place, the parser says where it starts.
fn comment_length(text: &str) -> Option<usize> {
    if text.starts_with("//") {
        return Some(text.find(['\r', '\n']).unwrap_or(text.len()));
    }
    let body = text.strip_prefix("/*")?;
    body.find("*/").map(|end| end + 4)
}

/// How long the string at the start of `text` is, quotes included.
fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return index + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> serde_json::Result<serde_json::Value> {
        serde_json::from_str(&relax(text))
    }

    #[test]
    fn comments_and_trailing_commas_are_removed() {
        let text = "{ // one\n \"a\": [1, 2, /* two */ ], /* é\n */ }\n// end";
        assert_eq!(value(text).unwrap(), serde_json::json!({ "a": [1, 2] }));
    }

    #[test]
    fn strings_are_left_alone() {
        let text = r#"{ "url": "https://example.test/*x*/", "tricky": "\",}", "end": "\\", }"#;
        assert_eq!(
            value(text).unwrap(),
            serde_json::json!({
                "url": "https://example.test/*x*/",
                "tricky": "\",}",
                "end": "\\",
            })
        );
    }

    #[test]
    fn positions_survive() {
        let text = "{ /* é */ \"a\": ! }";
        let relaxed = relax(text);
        assert_eq!(relaxed.len(), text.len());
        assert_eq!(relaxed.find('!'), text.find('!'));
    }

    #[test]
    fn commas_with_nothing_before_them_are_still_mistakes() {
        for text in ["{,}", "[,]", "[1,,]", "[1,,2]", "{\"a\":,}"] {
            assert!(value(text).is_err(), "{text}");
        }
    }

    // Searching the rest of the file again at each one took over a minute on this much, and the
    // app reads every theme as it starts.
    #[test]
    fn a_file_full_of_unclosed_comments_is_given_up_on_at_the_first() {
        let text = "/* ".repeat(100_000);
        let started = std::time::Instant::now();
        assert_eq!(relax(&text), text);
        assert_eq!(value(&text).unwrap_err().column(), 1);
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn unfinished_comments_and_strings_are_still_mistakes() {
        for text in ["{} /* never closed", "{ \"a", "/", "{ \"a\\"] {
            assert!(value(text).is_err(), "{text}");
        }
    }
}

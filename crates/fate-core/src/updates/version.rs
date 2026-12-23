// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Which of two versions is the newer.

use std::cmp::Ordering;
use std::fmt;

/// A version such as `0.7.0` or `0.7.0-dev`, ordered as semantic versioning orders them: a version
/// with a suffix comes before the same one without.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Version {
    numbers: [u32; 3],
    /// What follows the hyphen, or nothing.
    suffix: String,
}

impl Version {
    /// Reads a version, with or without a leading `v`. Parts left out are nought.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        // What follows a plus sign says how it was built, and never which is newer.
        let text = text.split_once('+').map_or(text, |(version, _)| version);
        let (numbers, suffix) = match text.split_once('-') {
            Some((_, "")) => return None,
            Some((numbers, suffix)) => (numbers, suffix),
            None => (text, ""),
        };
        let in_suffix = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
        if !suffix.chars().all(in_suffix) {
            return None;
        }
        let mut read = [0; 3];
        for (index, part) in numbers.split('.').enumerate() {
            if !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *read.get_mut(index)? = part.parse().ok()?;
        }
        Some(Self {
            numbers: read,
            suffix: suffix.to_owned(),
        })
    }

    /// Whether this came out before the version it is named after, as `0.7.0-dev` did.
    #[must_use]
    pub fn is_early(&self) -> bool {
        !self.suffix.is_empty()
    }

    /// The version without its suffix.
    #[must_use]
    pub fn finished(&self) -> Self {
        Self {
            numbers: self.numbers,
            suffix: String::new(),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.numbers;
        write!(f, "{major}.{minor}.{patch}")?;
        if self.is_early() {
            write!(f, "-{}", self.suffix)?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers
            .cmp(&other.numbers)
            .then_with(|| match (self.is_early(), other.is_early()) {
                (false, false) => Ordering::Equal,
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                (true, true) => compare_suffixes(&self.suffix, &other.suffix),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Part by part: numbers by value and before words, and the longer last when the rest is the same.
fn compare_suffixes(one: &str, other: &str) -> Ordering {
    let key = |part: &str| {
        (part.parse::<u64>().map_err(|_| part.to_owned()))
            .map_or_else(|word| (1, 0, word), |number| (0, number, String::new()))
    };
    one.split('.').map(key).cmp(other.split('.').map(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_are_ordered_by_value_and_not_by_spelling() {
        let rising = [
            "0.6.1",
            "0.7.0-alpha",
            "0.7.0-dev",
            "0.7.0-rc.2",
            "0.7.0-rc.10",
            "0.7.0-rc.10.1",
            "0.7.0",
            "0.7.1",
            "0.10.0",
            "1.0.0",
        ];
        for pair in rising.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
    }

    #[test]
    fn a_tag_and_what_it_was_built_from_do_not_change_the_version() {
        assert_eq!(version(" v0.7.0 "), version("0.7.0+abc123"));
        assert_eq!(version("v1.2"), version("1.2.0"));
        assert_eq!(version("0.7.0-dev+abc").to_string(), "0.7.0-dev");
    }

    #[test]
    fn the_finished_version_is_newer_than_the_one_in_development() {
        let dev = version("0.7.0-dev");
        assert!(dev.is_early());
        assert!(dev.finished() > dev);
        assert_eq!(dev.finished().to_string(), "0.7.0");
    }

    #[test]
    fn what_is_not_a_version_is_not_guessed_at() {
        for text in [
            "",
            "v",
            "latest",
            "1.2.3.4",
            "1..2",
            "1.-2",
            "1.2.3-",
            "1.2.3-a b",
            "+1.2",
            "99999999999.0",
        ] {
            assert_eq!(Version::parse(text), None, "{text:?}");
        }
    }
}

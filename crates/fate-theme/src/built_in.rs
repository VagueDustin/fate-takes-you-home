// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The themes that ship with the app, carried inside the binary so they cannot go missing.

use crate::defaults::FATE_THEME_ID;

macro_rules! themes {
    ($($id:expr => $file:literal,)*) => {
        &[$(($id, include_str!(concat!("../../../themes/", $file, ".json"))),)*]
    };
}

/// Every shipped theme's id and its file.
pub(crate) const THEMES: &[(&str, &str)] = themes! {
    FATE_THEME_ID => "fate",
    "midnight" => "midnight",
    "daybreak" => "daybreak",
    "mono" => "mono",
    "light" => "light",
    "crimson" => "crimson",
    "terminal" => "terminal",
    "cyberpunk" => "cyberpunk",
    "dracula" => "dracula",
    "nord" => "nord",
    "gruvbox" => "gruvbox",
    "one-dark" => "one-dark",
    "rose-pine" => "rose-pine",
};

/// The JSON Schema, for the user's editor to check their files against.
pub(crate) const SCHEMA: &str = include_str!("../../../themes/theme.schema.json");

/// The note left in the user's themes folder.
pub(crate) const README: &str = include_str!("user_themes_readme.txt");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_in_the_themes_folder_is_in_the_binary() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes");
        let mut on_disk: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|item| item.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
            .filter(|name| name != "theme.schema")
            .collect();
        let mut embedded: Vec<&str> = THEMES.iter().map(|(id, _)| *id).collect();
        on_disk.sort();
        embedded.sort_unstable();
        assert_eq!(embedded, on_disk);
    }
}

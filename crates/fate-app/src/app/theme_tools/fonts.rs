// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Choosing typefaces: the user's own, which win over every theme, and those of a theme being
//! edited.

use std::rc::Rc;

use fate_theme::{ThemeDocument, Typography};
use fate_win::fonts::{self, FontFamily};
use slint::{ComponentHandle, SharedString};

use super::{App, Message, News, Surface, renew};
use crate::ui::{self, FontData, FontSlotData};

/// How many typefaces there are to choose, for the user and for a theme each.
const SLOTS: usize = 3;
const CODES: usize = 2;
/// The ones inside the app, which no list from Windows has unless they are installed as well.
const BUNDLED: [&str; 2] = ["Cinzel", "Inter"];

const WORDS: [(&str, &str); SLOTS] = [
    ("Titles", "Page titles and the wordmark"),
    ("Text", "Everything you read and press"),
    ("Codes", "Colour codes, ids and file names"),
];

impl App {
    pub(super) fn wire_fonts(self: &Rc<Self>) {
        let tools = self.main.global::<ui::ThemeTools>();
        tools.on_choose_font(self.weakly_with(|app, slot| {
            app.choose_font_slot(slot);
            if slot < 0 {
                // The list has gone, and the keyboard was in it.
                app.settle_focus(Surface::Main);
            }
        }));
        tools.on_search_fonts(self.weakly_with(|app, _: SharedString| app.list_fonts()));
        tools.on_use_font(self.weakly_with(|app, name: SharedString| {
            let slot = app.main.global::<ui::ThemeTools>().get_choosing();
            app.set_font(slot, Some(name.into()));
            app.choose_font_slot(-1);
            app.settle_focus(Surface::Main);
        }));
        tools.on_reset_font(self.weakly_with(|app, slot| app.set_font(slot, None)));
    }

    /// Opens the list for one of the typefaces, or shuts it. Windows is asked for the list the
    /// first time and not before.
    pub(super) fn choose_font_slot(&self, slot: i32) {
        let tools = self.main.global::<ui::ThemeTools>();
        if tools.get_choosing() == slot {
            return;
        }
        tools.set_font_query("".into());
        tools.set_choosing(slot);
        self.list_fonts();
        if slot < 0 || self.theme_tools.installed.borrow().is_some() || tools.get_reading_fonts() {
            return;
        }
        tools.set_reading_fonts(true);
        let outbox = self.outbox();
        let started = std::thread::Builder::new()
            .name("fonts".to_owned())
            .spawn(move || {
                let read = fonts::families().map_err(|error| error.message());
                let _ = outbox.send(Message::ThemeTools(News::Fonts(read)));
            });
        if let Err(error) = started {
            self.fonts_read(Err(error.to_string()));
        }
    }

    pub(super) fn fonts_read(&self, read: Result<Vec<FontFamily>, String>) {
        let tools = self.main.global::<ui::ThemeTools>();
        tools.set_reading_fonts(false);
        match read {
            Ok(families) => {
                tools.set_font_problem("".into());
                self.theme_tools.installed.replace(Some(families));
            }
            Err(error) => {
                log::warn!("The installed typefaces could not be listed: {error}");
                tools.set_font_problem(
                    "Windows could not list your typefaces. Close this and open it again.".into(),
                );
            }
        }
        self.list_fonts();
    }

    fn list_fonts(&self) {
        let tools = self.main.global::<ui::ThemeTools>();
        let installed = self.theme_tools.installed.borrow();
        let slot = usize::try_from(tools.get_choosing()).ok();
        let (Some(slot), Some(installed)) = (slot, &*installed) else {
            // Nothing is on show, or nothing is known yet.
            self.theme_tools.families.clear();
            return;
        };
        let query = tools.get_font_query();
        let found = matching(installed, &query, slot % SLOTS == CODES);
        // The one in use is where somebody looking through the list starts from.
        let current = self
            .slots()
            .get(slot)
            .and_then(|slot| found.iter().position(|family| family.name == slot.family));
        self.theme_tools.families.set_vec(found);
        if query.is_empty() {
            tools.set_marked(current.and_then(|at| i32::try_from(at).ok()).unwrap_or(0));
        }
    }

    fn slots(&self) -> Vec<FontSlotData> {
        use slint::Model;
        self.theme_tools
            .own_fonts
            .iter()
            .chain(self.theme_tools.theme_fonts.iter())
            .collect()
    }

    /// Sets a typeface, or goes back to the theme's or its parent's.
    fn set_font(self: &Rc<Self>, slot: i32, family: Option<String>) {
        let Ok(slot) = usize::try_from(slot) else {
            return;
        };
        if let Some(slot) = slot.checked_sub(SLOTS) {
            self.press(|document| {
                if family.is_some() || document.typography.is_some() {
                    let typography = document.typography.get_or_insert_default();
                    match slot {
                        0 => typography.display_family = family,
                        1 => typography.body_family = family,
                        _ => typography.mono_family = family,
                    }
                }
            });
            return;
        }
        self.update_settings(|settings| {
            let fonts = &mut settings.font_overrides;
            match slot {
                0 => fonts.display = family,
                1 => fonts.body = family,
                _ => fonts.mono = family,
            }
        });
        self.repaint();
    }

    /// Shows the user's own typefaces, and what the theme has where they chose none.
    pub(super) fn show_fonts(&self) {
        let theme = self.theme();
        let settings = self.settings();
        let fonts = &settings.font_overrides;
        let own = [&fonts.display, &fonts.body, &fonts.mono].map(Option::is_some);
        renew(&self.theme_tools.own_fonts, rows(&theme.typography, own));
    }

    /// Shows the typefaces of the theme being edited.
    pub(super) fn show_theme_fonts(&self) {
        let Some(theme) = self.drafted_theme() else {
            return;
        };
        let own = self.with_document(declared).unwrap_or_default();
        renew(&self.theme_tools.theme_fonts, rows(&theme.typography, own));
    }
}

fn declared(document: &ThemeDocument) -> [bool; SLOTS] {
    document
        .typography
        .as_ref()
        .map_or([false; SLOTS], |fonts| {
            [
                &fonts.display_family,
                &fonts.body_family,
                &fonts.mono_family,
            ]
            .map(Option::is_some)
        })
}

fn rows(fonts: &Typography, own: [bool; SLOTS]) -> Vec<FontSlotData> {
    [
        &fonts.display_family,
        &fonts.body_family,
        &fonts.mono_family,
    ]
    .into_iter()
    .zip(WORDS)
    .zip(own)
    .map(|((family, (title, detail)), own)| FontSlotData {
        title: title.into(),
        detail: detail.into(),
        family: family.as_str().into(),
        own,
    })
    .collect()
}

/// The typefaces with every word of the query in their names, the app's own first.
fn matching(installed: &[FontFamily], query: &str, even_only: bool) -> Vec<FontData> {
    let query = query.to_lowercase();
    let is_wanted = |name: &str| {
        let name = name.to_lowercase();
        query.split_whitespace().all(|word| name.contains(word))
    };
    let is_bundled = |name: &str| BUNDLED.iter().any(|ours| ours.eq_ignore_ascii_case(name));
    let bundled = BUNDLED
        .iter()
        .filter(|name| !even_only && is_wanted(name))
        .map(|name| FontData {
            name: (*name).into(),
            note: "Comes with the app".into(),
        });
    let installed = installed
        .iter()
        .filter(|family| {
            (family.monospaced || !even_only)
                && !is_bundled(&family.name)
                && is_wanted(&family.name)
        })
        .map(|family| FontData {
            name: family.name.as_str().into(),
            note: SharedString::default(),
        });
    bundled.chain(installed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(query: &str, even_only: bool) -> Vec<String> {
        let installed = [
            ("Consolas", true),
            ("Inter", false),
            ("Segoe UI", false),
            ("Segoe UI Semibold", false),
        ]
        .map(|(name, monospaced)| FontFamily {
            name: name.to_owned(),
            monospaced,
        });
        matching(&installed, query, even_only)
            .into_iter()
            .map(|family| family.name.into())
            .collect()
    }

    #[test]
    fn the_apps_own_typefaces_lead_the_list_once_each() {
        assert_eq!(
            names("", false),
            [
                "Cinzel",
                "Inter",
                "Consolas",
                "Segoe UI",
                "Segoe UI Semibold"
            ]
        );
    }

    #[test]
    fn every_word_of_a_search_has_to_be_there_in_any_order() {
        assert_eq!(names("semi segoe", false), ["Segoe UI Semibold"]);
        assert_eq!(names("nothing like it", false), [""; 0]);
    }

    #[test]
    fn codes_are_only_offered_typefaces_whose_letters_line_up() {
        assert_eq!(names("", true), ["Consolas"]);
    }
}

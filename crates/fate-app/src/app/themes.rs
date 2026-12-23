// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The theme in use, the ones to choose from, and the folder they are watched in.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use fate_theme::{
    FontOverrides, Severity, Theme, ThemeEntry, ThemeRepository, UnreadableTheme,
    apply_user_overrides,
};
use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, Debouncer, new_debouncer};
use slint::{ComponentHandle, SharedString};

use super::connection::model;
use super::{App, Message, reduced_motion};
use crate::paint::{self, colour, px};
use crate::ui::{self, ThemeCard};

pub(super) type ThemeWatcher = Debouncer<RecommendedWatcher>;

/// Editors save in several steps, and half a theme is worse than a moment's wait.
const SETTLE: Duration = Duration::from_millis(250);

/// How long after a theme turned out unreadable to look again. Some editors empty a file, think,
/// and then fill it.
const SECOND_LOOK: Duration = Duration::from_millis(500);

/// The theme last painted from a file, before the user's own preferences.
pub(super) struct LastTheme {
    id: String,
    /// Its file and those of the user's other themes that it is built on, each with the id it had.
    files: Vec<(String, PathBuf)>,
    theme: Theme,
}

impl LastTheme {
    /// Remembers a theme, if any of it came from a file.
    fn new(id: &str, theme: &Theme, themes: &ThemeRepository) -> Option<Self> {
        let files: Vec<(String, PathBuf)> = std::iter::once(id)
            .chain(theme.inheritance_chain.iter().map(String::as_str))
            .filter_map(|id| Some((id.to_owned(), themes.find(id)?.source_path.clone()?)))
            .collect();
        (!files.is_empty()).then(|| Self {
            id: id.to_owned(),
            files,
            theme: theme.clone(),
        })
    }

    /// The first of its files that makes no sense just now, unless another file has taken over the
    /// id.
    fn broken_file<'a>(&self, themes: &'a ThemeRepository) -> Option<&'a UnreadableTheme> {
        self.files
            .iter()
            .filter(|(id, _)| {
                themes
                    .find(id)
                    .is_none_or(|entry| entry.source_path.is_none())
            })
            .find_map(|(_, path)| themes.unreadable().iter().find(|file| file.path == *path))
    }
}

impl App {
    /// The id of the theme in use.
    pub(super) fn theme_id(&self) -> String {
        // The one on the command line is for starting with, until another is picked.
        let started_with = self
            .setup
            .theme
            .as_ref()
            .filter(|_| !self.has_picked_theme());
        started_with.unwrap_or(&self.settings().theme_id).to_owned()
    }

    /// The theme as its author wrote it. One whose file has stopped making sense stays as it last
    /// looked, so that a slip in an editor does not throw the whole app back to the default. The
    /// same goes for the files of the themes it is based on.
    ///
    /// While one is being edited it is the draft.
    fn written_theme(&self) -> Theme {
        if let Some(draft) = self.drafted_theme() {
            return draft;
        }
        let id = self.theme_id();
        let themes = self.themes.borrow();
        let mut last = self.last_theme.borrow_mut();
        if let Some(last) = &*last
            && last.id.eq_ignore_ascii_case(&id)
            && last.broken_file(&themes).is_some()
        {
            return last.theme.clone();
        }
        let theme = themes.resolve(&id);
        *last = LastTheme::new(&id, &theme, &themes);
        theme
    }

    /// The theme as the user will see it, with their own preferences applied.
    pub(super) fn theme(&self) -> Theme {
        let settings = self.settings();
        let fonts = &settings.font_overrides;
        apply_user_overrides(
            self.written_theme(),
            FontOverrides {
                display: fonts.display.as_deref(),
                body: fonts.body.as_deref(),
                mono: fonts.mono.as_deref(),
            },
            settings.disable_animations,
            reduced_motion(),
        )
    }

    /// Paints both windows in the current theme.
    pub(super) fn paint(&self) {
        let theme = self.theme();
        let sky = self.sky_for(&theme);
        for to in self.both::<ui::Theme>() {
            paint::apply(&to, &theme, &sky);
        }
        self.panel.set_theme(&theme);
    }

    pub(super) fn list_themes(&self) {
        let current = self.theme().id;
        let themes = self.themes.borrow();
        let cards: Vec<ThemeCard> = themes
            .list()
            .into_iter()
            .map(|entry| {
                let theme = themes.resolve(&entry.id);
                let c = &theme.colours;
                ThemeCard {
                    id: entry.id.as_str().into(),
                    name: entry.display_name().into(),
                    detail: theme.description.as_str().into(),
                    base: colour(c.surface_base),
                    raised: colour(c.surface_raised),
                    overlay: colour(c.surface_overlay),
                    accent: colour(c.accent_default),
                    ink: colour(c.text_primary),
                    muted: colour(c.text_muted),
                    border: colour(c.border_default),
                    radius: px(theme.shape.radius_md),
                    problem: first_error(entry).unwrap_or_default().into(),
                }
            })
            .collect();
        let page = self.main.global::<ui::Appearance>();
        let chosen = cards
            .iter()
            .position(|card| card.id.eq_ignore_ascii_case(&current))
            .and_then(|index| i32::try_from(index).ok());
        let broken = themes
            .list()
            .into_iter()
            .filter_map(|entry| Some(format!("{}: {}", entry.display_name(), first_error(entry)?)));
        let unreadable = themes
            .unreadable()
            .iter()
            .map(|file| format!("{}: {}", file_name(&file.path), file.problem.message));
        page.set_problems(model(
            broken.chain(unreadable).map(SharedString::from).collect(),
        ));
        page.set_themes(model(cards));
        page.set_current(chosen.unwrap_or(-1));
        page.set_animations(!self.settings().disable_animations);
        page.set_system_reduced(reduced_motion());
        self.show_chosen_theme();
    }

    pub(super) fn choose_theme(&self, index: i32) {
        let id = usize::try_from(index)
            .ok()
            .and_then(|index| Some(self.themes.borrow().list().get(index)?.id.clone()));
        if let Some(id) = id {
            self.theme_was_picked();
            self.update_settings(|settings| settings.theme_id = id);
            self.main.global::<ui::Appearance>().set_current(index);
            self.paint();
            self.show_chosen_theme();
        }
    }

    pub(super) fn set_animations(&self, on: bool) {
        self.update_settings(|settings| settings.disable_animations = !on);
        self.repaint();
    }

    /// Paints and lists again, after something outside a theme changed how it looks.
    pub(super) fn repaint(&self) {
        self.paint();
        self.list_themes();
    }

    /// Reads the themes again. `asked` is whether the user pressed Reload and is waiting to hear;
    /// otherwise only trouble with the theme in use is worth interrupting for.
    pub(super) fn reload_themes(self: &Rc<Self>, asked: bool) {
        self.themes.borrow_mut().reload();
        self.repaint();
        self.check_edited_file();
        if self.theme_trouble().is_none() {
            if asked {
                self.say_reloaded();
            }
            return;
        }
        let app = Rc::downgrade(self);
        self.theme_timer
            .start(slint::TimerMode::SingleShot, SECOND_LOOK, move || {
                let Some(app) = app.upgrade() else {
                    return;
                };
                app.themes.borrow_mut().reload();
                app.repaint();
                match app.theme_trouble() {
                    Some(trouble) => app.toast(
                        "Your theme cannot be read, so it stays as it was",
                        &trouble,
                        true,
                    ),
                    None if asked => app.say_reloaded(),
                    None => {}
                }
            });
    }

    fn say_reloaded(&self) {
        let themes = self.themes.borrow();
        match themes.unreadable() {
            [] => self.toast("Themes reloaded", "", false),
            [file, ..] => self.toast(
                &format!("{} is not a theme", file_name(&file.path)),
                &file.problem.message,
                true,
            ),
        }
    }

    /// What is wrong with the file of the theme in use, or of one it is based on, if it cannot be
    /// read.
    fn theme_trouble(&self) -> Option<String> {
        let last = self.last_theme.borrow();
        let themes = self.themes.borrow();
        let file = last.as_ref()?.broken_file(&themes)?;
        Some(format!(
            "{}: {}",
            file_name(&file.path),
            file.problem.message
        ))
    }

    pub(super) fn open_themes_folder(self: &Rc<Self>) {
        let folder = self.setup.folders.themes();
        if let Err(error) = self.themes.borrow().prepare_user_folder() {
            log::warn!("The themes folder could not be prepared: {error}");
        }
        // There may have been nothing to watch until now.
        self.watch_themes();
        self.open_path(&folder);
    }

    /// Repaints within a moment of a theme file being saved.
    pub(super) fn watch_themes(&self) {
        let folder = self.setup.folders.themes();
        if self.watcher.borrow().is_some() || !folder.is_dir() {
            return;
        }
        let outbox = self.outbox();
        let watcher = new_debouncer(SETTLE, move |change: DebounceEventResult| {
            if change.is_ok() {
                let _ = outbox.send(Message::ThemesChanged);
            }
        })
        .and_then(|mut watcher| {
            watcher
                .watcher()
                .watch(&folder, RecursiveMode::NonRecursive)?;
            Ok(watcher)
        });
        match watcher {
            Ok(watcher) => {
                self.watcher.replace(Some(watcher));
            }
            // Themes still work; an edit just needs the app restarting.
            Err(error) => log::warn!("The themes folder is not being watched: {error}"),
        }
    }
}

fn first_error(entry: &ThemeEntry) -> Option<&str> {
    entry
        .validation
        .diagnostics
        .iter()
        .find(|problem| problem.severity == Severity::Error)
        .map(|problem| problem.message.as_str())
}

fn file_name(path: &Path) -> Cow<'_, str> {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_in_the_file_of_a_parent_is_noticed_as_well_as_one_in_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            std::fs::write(folder.path().join(name), text).unwrap();
        };
        let (parent, child) = (
            r#"{ "id": "parent", "basedOn": "nord" }"#,
            r#"{ "id": "child", "basedOn": "parent" }"#,
        );
        write("parent.json", parent);
        write("child.json", child);
        let mut themes = ThemeRepository::new(folder.path());
        let last = LastTheme::new("child", &themes.resolve("child"), &themes).unwrap();
        assert!(last.broken_file(&themes).is_none());

        for (name, text) in [("parent.json", parent), ("child.json", child)] {
            write(name, "{ oops");
            themes.reload();
            let broken = last.broken_file(&themes).unwrap();
            assert_eq!(broken.path, folder.path().join(name));
            write(name, text);
        }

        // Somebody who starts again in another file is using that one.
        write("parent.json", "{ oops");
        write("second.json", parent);
        themes.reload();
        assert!(last.broken_file(&themes).is_none());

        let shipped = themes.resolve("nord");
        assert!(LastTheme::new("nord", &shipped, &themes).is_none());
    }
}

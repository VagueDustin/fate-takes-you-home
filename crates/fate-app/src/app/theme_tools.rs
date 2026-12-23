// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Bringing themes in, sending them out, and editing them.
//!
//! This file is what can be done with the theme in use. The editor and the typefaces are in files
//! of their own.

mod editor;
mod fonts;
mod rows;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use fate_theme::{FATE_THEME_ID, Incoming, RepositoryError, ThemeEntry};
use fate_win::dialogs::{DialogError, FileDialog};
use fate_win::fonts::FontFamily;
use fate_win::recycle::{Gone, recycle};
use slint::{
    ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel,
};

use super::actions::Surface;
use super::history::Way;
use super::{App, Message, Page};
use crate::hwnd;
use crate::sky::SkyOf;
use crate::ui::{self, AdviceData, FontData, FontSlotData, KnobData, RoleData};

use editor::Editor;

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct ThemeTools {
    editor: RefCell<Option<Editor>>,
    question: RefCell<Option<ThemeQuestion>>,
    /// The device whose sheet was asked for when unsaved changes had a question first.
    sheet: RefCell<Option<String>>,
    /// Files dropped together, taken one at a time because each may have something to ask.
    waiting: RefCell<VecDeque<PathBuf>>,
    /// A second press while one is open would put another behind it.
    dialog_open: Cell<bool>,
    /// Whether a theme has been picked since the app started, which outranks `--theme`.
    picked: Cell<bool>,
    /// The last few skies. Going back to one is then free, and Cancel always goes back to one.
    skies: RefCell<Vec<(SkyOf, Image)>>,
    installed: RefCell<Option<Vec<FontFamily>>>,

    roles: Rc<VecModel<RoleData>>,
    knobs: Rc<VecModel<KnobData>>,
    advice: Rc<VecModel<AdviceData>>,
    own_fonts: Rc<VecModel<FontSlotData>>,
    theme_fonts: Rc<VecModel<FontSlotData>>,
    families: Rc<VecModel<FontData>>,

    /// Gathers the moves of a drag into one repaint a frame. A mouse reports a thousand a second.
    paint_timer: Timer,
    /// Waits for a drag to stop before the sky is painted again.
    sky_timer: Timer,
    question_timer: Timer,
}

/// Something that came from another thread.
#[derive(Debug)]
pub(crate) enum News {
    /// The Import dialog closed.
    Import(Result<Option<PathBuf>, DialogError>),
    /// The Export dialog closed.
    Export {
        id: String,
        answer: Result<Option<PathBuf>, DialogError>,
    },
    /// Windows deleted the file of a theme, or did not.
    Deleted(Box<ThemeEntry>, io::Result<Gone>),
    /// The installed typefaces were read.
    Fonts(Result<Vec<FontFamily>, String>),
    /// A sky was painted.
    Sky(SkyOf, SharedPixelBuffer<Rgba8Pixel>),
}

/// Something waiting for an answer in the main window.
enum ThemeQuestion {
    /// Whether a theme being brought in goes over one that is here.
    Replace(Box<Incoming>),
    Delete(String),
    /// What to do with unsaved changes, and where the user was going.
    Unsaved(Leave),
    /// The same for an arrangement of widgets, which only closing the app would lose.
    Arrangement(Leave),
}

/// Where somebody is going when they leave something unsaved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leave {
    /// Back to the list of themes.
    Editor,
    Page(Page),
    /// A step back or forward. Taken as a visit to that page, it would be remembered as one, and
    /// the next step back would lead here again.
    Step(Way),
    Window,
    App,
    /// Out of the way of an installer.
    Update,
}

/// How a question was answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    Other,
    No,
}

/// The words of a question.
struct Words<'a> {
    title: &'a str,
    detail: &'a str,
    action: &'a str,
    other: &'a str,
    harmless: bool,
}

fn theme_file_dialog(title: &str) -> FileDialog {
    FileDialog {
        title: title.to_owned(),
        kind: "Theme files".to_owned(),
        extension: "json".to_owned(),
    }
}

impl App {
    pub(super) fn wire_theme_tools(self: &Rc<Self>) {
        let tools = self.main.global::<ui::ThemeTools>();
        tools.set_roles(self.theme_tools.roles.clone().into());
        tools.set_knobs(self.theme_tools.knobs.clone().into());
        tools.set_advice(self.theme_tools.advice.clone().into());
        tools.set_own_fonts(self.theme_tools.own_fonts.clone().into());
        tools.set_theme_fonts(self.theme_tools.theme_fonts.clone().into());
        tools.set_families(self.theme_tools.families.clone().into());

        tools.on_import(self.weakly(|app| app.pick_import()));
        tools.on_export(self.weakly(|app| app.pick_export()));
        tools.on_duplicate(self.weakly(|app| app.duplicate_theme()));
        tools.on_start_renaming(self.weakly(|app| {
            let tools = app.main.global::<ui::ThemeTools>();
            tools.set_new_name(tools.get_name());
            tools.set_renaming(true);
        }));
        tools.on_rename(self.weakly_with(|app, name: slint::SharedString| app.rename_theme(&name)));
        tools.on_stop_renaming(self.weakly(|app| app.stop_renaming()));
        tools.on_delete(self.weakly(|app| app.ask_to_delete()));
        self.main
            .global::<ui::Confirm>()
            .on_answer_other(self.weakly(|app| {
                app.answer_theme_question(Surface::Main, Answer::Other);
            }));
        self.wire_editor();
        self.wire_fonts();
    }

    pub(super) fn theme_news(self: &Rc<Self>, news: News) {
        match news {
            News::Import(answer) => {
                self.theme_tools.dialog_open.set(false);
                match answer {
                    Ok(Some(path)) => self.bring_in([path]),
                    Ok(None) => {}
                    Err(error) => self.toast(&error.to_string(), "Try again.", true),
                }
            }
            News::Export { id, answer } => {
                self.theme_tools.dialog_open.set(false);
                match answer {
                    Ok(Some(path)) => self.export_theme(&id, &path),
                    Ok(None) => {}
                    Err(error) => self.toast(&error.to_string(), "Try again.", true),
                }
            }
            News::Deleted(entry, answer) => {
                self.theme_tools.dialog_open.set(false);
                self.theme_deleted(&entry, what_became_of_it(answer));
            }
            News::Fonts(read) => self.fonts_read(read),
            News::Sky(of, pixels) => self.sky_painted(of, pixels),
        }
    }

    // ---------------------------------------------------------------- the theme in use

    /// The theme in use as it is in the list, or nothing while its file cannot be read.
    fn chosen_theme(&self) -> Option<ThemeEntry> {
        let id = self.theme().id;
        self.themes.borrow().find(&id).cloned()
    }

    /// Whether the user has picked a theme since the app was started with one.
    pub(super) fn has_picked_theme(&self) -> bool {
        self.theme_tools.picked.get()
    }

    pub(super) fn theme_was_picked(&self) {
        self.theme_tools.picked.set(true);
    }

    /// Says on the page which theme is in use and whose it is.
    pub(super) fn show_chosen_theme(&self) {
        let theme = self.theme();
        let tools = self.main.global::<ui::ThemeTools>();
        tools.set_name(theme.name.as_str().into());
        tools.set_detail(theme.description.as_str().into());
        let own = self.chosen_theme().is_some_and(|entry| entry.is_editable());
        tools.set_own(own);
        if !own {
            tools.set_renaming(false);
        }
        self.show_fonts();
    }

    /// Uses a theme from now on, and paints it.
    fn use_theme(&self, id: &str) {
        self.theme_was_picked();
        self.update_settings(|settings| settings.theme_id = id.to_owned());
        self.repaint();
    }

    /// Gets the folder ready for a first theme and starts watching it.
    fn prepare_themes_folder(&self) {
        if let Err(error) = self.themes.borrow().prepare_user_folder() {
            log::warn!("The themes folder could not be prepared: {error}");
        }
        self.watch_themes();
    }

    /// Whose name goes in a theme made here. It can be changed in the file.
    fn author(&self) -> String {
        if self.is_demo() {
            return "Somebody".to_owned();
        }
        std::env::var("USERNAME").unwrap_or_default()
    }

    fn duplicate_theme(&self) {
        let Some(entry) = self.chosen_theme() else {
            self.toast_unreadable();
            return;
        };
        self.prepare_themes_folder();
        let made = self
            .themes
            .borrow_mut()
            .duplicate(&entry.id, &self.author());
        match made {
            Ok(id) => {
                self.use_theme(&id);
                self.toast(
                    &format!("Made a copy of {}", entry.display_name()),
                    "It is in use now, and yours to change.",
                    false,
                );
            }
            Err(error) => self.toast("The theme was not copied", &error.to_string(), true),
        }
    }

    fn rename_theme(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let Some(entry) = self.chosen_theme() else {
            self.toast_unreadable();
            return;
        };
        let renamed = self.themes.borrow_mut().rename(&entry.id, name);
        match renamed {
            Ok(()) => {
                self.stop_renaming();
                self.repaint();
            }
            Err(error) => self.toast("The theme was not renamed", &error.to_string(), true),
        }
    }

    fn stop_renaming(&self) {
        self.main.global::<ui::ThemeTools>().set_renaming(false);
        self.settle_focus(Surface::Main);
    }

    fn ask_to_delete(&self) {
        let Some(entry) = self.chosen_theme().filter(ThemeEntry::is_editable) else {
            return;
        };
        let themes = self.themes.borrow();
        let children = themes
            .list()
            .into_iter()
            .filter(|other| {
                other
                    .document
                    .based_on
                    .as_deref()
                    .is_some_and(|parent| parent.eq_ignore_ascii_case(&entry.id))
            })
            .count();
        drop(themes);
        let goes = if self.is_demo() {
            "Its file goes for good, because this is the demo."
        } else {
            "Its file goes to the Recycle Bin. Windows asks first if there is none for it."
        };
        let detail = match children {
            0 => goes.to_owned(),
            1 => format!("{goes} Another of your themes is based on it and will change."),
            n => format!("{goes} {n} of your themes are based on it and will change."),
        };
        self.ask_about_theme(
            ThemeQuestion::Delete(entry.id.clone()),
            &Words {
                title: &format!("Delete {}?", entry.display_name()),
                detail: &detail,
                action: "Delete",
                other: "",
                harmless: false,
            },
        );
    }

    fn delete_theme(&self, id: &str) {
        let Some(entry) = self.themes.borrow().find(id).cloned() else {
            return;
        };
        // A demo leaves nothing behind, and that goes for the Recycle Bin too.
        if self.is_demo() {
            let deleted = self.themes.borrow_mut().delete(id);
            self.theme_deleted(&entry, deleted.map(|()| "It was only in the demo."));
            return;
        }
        // Windows may have a question of its own, and holds this window until it is answered.
        let Some(path) = entry.source_path.clone() else {
            return;
        };
        if self.theme_tools.dialog_open.replace(true) {
            return;
        }
        let outbox = self.outbox();
        let deleted = Box::new(entry.clone());
        let started = recycle(path, hwnd::of(self.main.window()), move |answer| {
            let _ = outbox.send(Message::ThemeTools(News::Deleted(deleted, answer)));
        });
        if let Err(error) = started {
            self.theme_tools.dialog_open.set(false);
            self.theme_deleted(&entry, Err(RepositoryError::Delete(error)));
        }
    }

    /// Goes on from a theme whose file has gone, or says why it has not. `became` says where the
    /// file went.
    fn theme_deleted(&self, entry: &ThemeEntry, became: Result<&str, RepositoryError>) {
        let detail = match became {
            Ok(detail) => detail,
            Err(error) => {
                self.toast(
                    &format!("{} was not deleted", entry.display_name()),
                    &error.to_string(),
                    true,
                );
                return;
            }
        };
        self.themes.borrow_mut().reload();
        // The nearest thing to what they were looking at. One that was hiding a shipped theme
        // leaves that one in its place.
        let next = {
            let themes = self.themes.borrow();
            [Some(entry.id.as_str()), entry.document.based_on.as_deref()]
                .into_iter()
                .flatten()
                .find_map(|id| Some(themes.find(id)?.id.clone()))
                .unwrap_or_else(|| FATE_THEME_ID.to_owned())
        };
        // Another may have been picked while Windows was busy.
        if self.theme_id().eq_ignore_ascii_case(&entry.id) {
            self.use_theme(&next);
        } else {
            self.repaint();
        }
        self.toast(&format!("Deleted {}", entry.display_name()), detail, false);
        // The buttons for a theme of one's own may have gone with it.
        self.settle_focus(Surface::Main);
    }

    fn toast_unreadable(&self) {
        self.toast(
            "This theme's file cannot be read just now",
            "Put the file right, or pick another theme first.",
            true,
        );
    }

    // ---------------------------------------------------------------- in and out

    fn pick_import(&self) {
        if self.theme_tools.dialog_open.replace(true) {
            return;
        }
        let outbox = self.outbox();
        let started =
            theme_file_dialog("Import a theme").open(hwnd::of(self.main.window()), move |answer| {
                let _ = outbox.send(Message::ThemeTools(News::Import(answer)));
            });
        self.dialog_started(started);
    }

    fn pick_export(&self) {
        let Some(entry) = self.chosen_theme() else {
            self.toast_unreadable();
            return;
        };
        if self.theme_tools.dialog_open.replace(true) {
            return;
        }
        let outbox = self.outbox();
        let id = entry.id.clone();
        let started = theme_file_dialog("Export a theme").save(
            hwnd::of(self.main.window()),
            &format!("{}.json", entry.id),
            move |answer| {
                let _ = outbox.send(Message::ThemeTools(News::Export { id, answer }));
            },
        );
        self.dialog_started(started);
    }

    fn dialog_started(&self, started: Result<(), DialogError>) {
        if let Err(error) = started {
            self.theme_tools.dialog_open.set(false);
            self.toast(&error.to_string(), "Try again.", true);
        }
    }

    pub(super) fn export_theme(&self, id: &str, path: &Path) {
        let exported = self.themes.borrow().export(id, path);
        match exported {
            Ok(()) => self.toast("Theme exported", &path.display().to_string(), false),
            Err(error) => self.toast("The theme was not exported", &error.to_string(), true),
        }
    }

    /// Shows that a file held over the window would be taken.
    pub(super) fn theme_file_near(&self, near: bool) {
        self.main.global::<ui::ThemeTools>().set_dropping(near);
    }

    /// Files were let go of over the window.
    pub(super) fn theme_dropped(self: &Rc<Self>, path: PathBuf) {
        self.theme_file_near(false);
        self.bring_in([path]);
    }

    /// Takes in theme files, asking first about any that would go over one that is here.
    pub(super) fn bring_in(self: &Rc<Self>, paths: impl IntoIterator<Item = PathBuf>) {
        if self.has_unsaved_theme() {
            self.toast(
                "Finish with this theme first",
                "Save or cancel your changes, then bring the other one in.",
                true,
            );
            return;
        }
        self.close_editor();
        self.visit(Page::Appearance);
        self.theme_tools.waiting.borrow_mut().extend(paths);
        self.bring_in_next();
    }

    fn bring_in_next(self: &Rc<Self>) {
        while self.theme_tools.question.borrow().is_none() {
            let Some(path) = self.theme_tools.waiting.borrow_mut().pop_front() else {
                return;
            };
            let read = self.themes.borrow().read_import(&path);
            match read {
                Ok(incoming) => match incoming.replaces.clone() {
                    Some(name) => self.ask_about_theme(
                        ThemeQuestion::Replace(Box::new(incoming)),
                        &Words {
                            title: &format!("Replace {name}?"),
                            detail: "You already have a theme with the same id. Replacing it writes over your file. Keeping both gives the new one an id of its own.",
                            action: "Replace",
                            other: "Keep both",
                            harmless: false,
                        },
                    ),
                    None => self.take_in(incoming, false),
                },
                Err(error) => {
                    let name = path.file_name().unwrap_or(path.as_os_str());
                    self.toast(
                        &format!("{} was not added", name.to_string_lossy()),
                        &error.to_string(),
                        true,
                    );
                }
            }
        }
    }

    fn take_in(&self, incoming: Incoming, replace: bool) {
        self.prepare_themes_folder();
        let name = incoming.display_name().to_owned();
        let detail = match (&incoming.missing_parent, incoming.hard_to_read) {
            (Some(parent), _) => format!(
                "It is based on \"{parent}\", which you do not have, so FATE fills in the rest."
            ),
            (None, true) => {
                "Some of its text is hard to read. The editor can put that right.".to_owned()
            }
            (None, false) => "It is in use now.".to_owned(),
        };
        let taken = self.themes.borrow_mut().take_in(incoming, replace);
        match taken {
            Ok(id) => {
                self.use_theme(&id);
                // Not always the name it came with.
                self.toast(&format!("Added {}", self.theme().name), &detail, false);
            }
            Err(error) => self.toast(&format!("{name} was not added"), &error.to_string(), true),
        }
    }

    // ---------------------------------------------------------------- asking first

    /// Uses the same dialog as everything else that asks. A file can be dropped while that is open
    /// about something else, whose question then goes unanswered, as Cancel would leave it.
    fn ask_about_theme(&self, question: ThemeQuestion, words: &Words<'_>) {
        self.forget_question();
        self.theme_tools.sheet.take();
        self.theme_tools.question_timer.stop();
        self.theme_tools.question.replace(Some(question));
        let confirm = self.main.global::<ui::Confirm>();
        confirm.set_title(words.title.into());
        confirm.set_detail(words.detail.into());
        confirm.set_action(words.action.into());
        confirm.set_other(words.other.into());
        confirm.set_harmless(words.harmless);
        confirm.set_open(true);
        self.settle_focus(Surface::Main);
    }

    /// Whether the main window's dialog is open about one of these.
    pub(super) fn is_asking_about_theme(&self) -> bool {
        self.theme_tools.question.borrow().is_some()
    }

    /// Takes the answer to a theme question. Returns false when the question was about something
    /// else.
    pub(super) fn theme_question_answered(self: &Rc<Self>, surface: Surface, yes: bool) -> bool {
        self.answer_theme_question(surface, if yes { Answer::Yes } else { Answer::No })
    }

    fn answer_theme_question(self: &Rc<Self>, surface: Surface, answer: Answer) -> bool {
        if surface != Surface::Main {
            return false;
        }
        let Some(question) = self.theme_tools.question.take() else {
            return false;
        };
        let sheet = self.theme_tools.sheet.take();
        self.main.global::<ui::Confirm>().set_open(false);
        // The words stay while the dialog fades, and must be gone before anything else asks.
        let window = self.main.as_weak();
        self.theme_tools.question_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(400),
            move || {
                if let Some(window) = window.upgrade() {
                    let confirm = window.global::<ui::Confirm>();
                    confirm.set_other("".into());
                    confirm.set_harmless(false);
                }
            },
        );

        match (question, answer) {
            (ThemeQuestion::Replace(incoming), Answer::Yes) => self.take_in(*incoming, true),
            (ThemeQuestion::Replace(incoming), Answer::Other) => self.take_in(*incoming, false),
            (ThemeQuestion::Delete(id), Answer::Yes) => self.delete_theme(&id),
            (ThemeQuestion::Unsaved(to), Answer::Yes) => {
                if self.save_theme(false) {
                    self.go_on(to, sheet);
                }
            }
            (ThemeQuestion::Unsaved(to), Answer::Other) => {
                self.cancel_editing();
                self.go_on(to, sheet);
            }
            (ThemeQuestion::Arrangement(to), Answer::Yes) => {
                self.finish_arranging(true);
                // Not written to disk, it would be gone with the app all the same.
                if self.settings.borrow().problem().is_none() {
                    self.go_on(to, sheet);
                }
            }
            (ThemeQuestion::Arrangement(to), Answer::Other) => {
                self.finish_arranging(false);
                self.go_on(to, sheet);
            }
            _ => {}
        }
        self.settle_focus(Surface::Main);
        self.bring_in_next();
        true
    }

    /// Whether there are changes that leaving would lose. When there are, asks what to do with
    /// them, and goes on once that is answered. With nothing to lose the editor just closes.
    pub(super) fn is_held_by_editor(&self, to: Leave) -> bool {
        if self.theme_tools.editor.borrow().is_none() || to == Leave::Page(Page::Appearance) {
            return false;
        }
        if !self.has_unsaved_theme() {
            self.close_editor();
            self.repaint();
            return false;
        }
        let name = self.main.global::<ui::ThemeTools>().get_title();
        self.ask_about_theme(
            ThemeQuestion::Unsaved(to),
            &Words {
                title: "Keep your changes?",
                detail: &format!("{} has changes that are not saved yet.", name.trim()),
                action: "Save",
                other: "Discard",
                harmless: true,
            },
        );
        true
    }

    /// Whether closing the app would lose anything, for whatever reason it is closing. When it
    /// would, asks about it in the window, one thing at a time, and goes on from the last answer.
    ///
    /// Only Windows shutting down does not ask: it does not wait for an answer.
    pub(super) fn is_held_by_unsaved(self: &Rc<Self>, to: Leave) -> bool {
        if !self.is_held_by_editor(to) {
            if !self.has_unsaved_arrangement() {
                return false;
            }
            self.ask_about_theme(
                ThemeQuestion::Arrangement(to),
                &Words {
                    title: "Keep your changes?",
                    detail: "Your widgets are arranged in a way that is not saved yet.",
                    action: "Save",
                    other: "Discard",
                    harmless: true,
                },
            );
        }
        // The question needs a window to be asked in.
        self.open(None);
        true
    }

    /// Goes where somebody was going before they were asked, and opens the sheet they wanted there.
    fn go_on(self: &Rc<Self>, to: Leave, sheet: Option<String>) {
        match to {
            Leave::Editor => {}
            Leave::Page(page) => {
                self.visit(page);
                if let Some(id) = sheet {
                    self.open_details(&id);
                }
            }
            Leave::Step(way) => self.step_pages(way),
            Leave::Window => self.dismiss(),
            Leave::App => self.exit(),
            Leave::Update => self.install_ready(),
        }
    }

    /// Opens a device's sheet once the question that is open has been answered, unless the answer
    /// is to stay.
    pub(super) fn open_details_after_question(&self, id: &str) {
        self.theme_tools.sheet.replace(Some(id.to_owned()));
    }

    /// Closes the app because somebody asked it to.
    pub(super) fn exit(self: &Rc<Self>) {
        if !self.is_held_by_unsaved(Leave::App) {
            self.quit();
        }
    }
}

/// What Windows did with the file of a theme, in words for afterwards.
fn what_became_of_it(answer: io::Result<Gone>) -> Result<&'static str, RepositoryError> {
    match answer {
        Ok(Gone::Recycled) => Ok("Its file is in the Recycle Bin."),
        Ok(Gone::ForGood) => Ok("There was no Recycle Bin for its file, so that is gone for good."),
        // Already gone is what was asked for.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok("Its file had already gone."),
        Err(error) => Err(RepositoryError::Delete(error)),
    }
}

/// Brings a model up to date a row at a time. A new model would rebuild every row, and whatever
/// is being dragged in one would let go of the pointer.
fn renew<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (index, row) in rows.into_iter().enumerate() {
        if model.row_data(index).as_ref() != Some(&row) {
            model.set_row_data(index, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_is_only_said_to_be_in_the_recycle_bin_when_it_is() {
        let said = |answer| what_became_of_it(answer).map_err(|error| error.to_string());
        assert_eq!(
            said(Ok(Gone::Recycled)).unwrap(),
            "Its file is in the Recycle Bin."
        );
        assert!(said(Ok(Gone::ForGood)).unwrap().contains("gone for good"));
        assert!(said(Err(io::ErrorKind::NotFound.into())).is_ok());
        let refused = said(Err(io::Error::other("Windows left the file where it was.")));
        assert_eq!(
            refused.unwrap_err(),
            "Could not delete the theme file: Windows left the file where it was."
        );
    }
}

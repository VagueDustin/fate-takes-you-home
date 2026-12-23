// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Whether there is a newer version, and what is in it.
//!
//! GitHub is asked at most once a day, unless the user asks, and is told nothing but the app's
//! name and version. Its last answer is kept in a file, whose age says when to ask again, so
//! starting the app twice a day does not ask twice. Nothing is downloaded or run until the user
//! presses the button for it.

mod fetching;
mod invented;
#[cfg(feature = "shots")]
pub(super) mod pictures;

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use fate_core::updates::notes::{Note, NoteKind};
use fate_core::updates::{self, RELEASES_PAGE, Release, Version};
use fate_win::installer::{self, Checked};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use slint::{ComponentHandle, ModelRc, SharedString, StyledText, Timer, TimerMode, VecModel};

use super::actions::Surface;
use super::theme_tools::Leave;
use super::{App, Message};
use crate::folders;
use crate::ui::{self, NoteData, NoteStyle, UpdateStage};
use fetching::Trouble;

/// What changed in each version, written into the app so that an update can say what it brought
/// without asking anybody.
const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

/// How long after GitHub could not be reached it is tried again, when nobody asked.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// Got somewhere on another thread. `turn` says which check or download it belongs to.
#[derive(Debug)]
pub(crate) enum Event {
    /// GitHub answered, or did not.
    Answered {
        turn: u32,
        result: Result<String, Trouble>,
    },
    /// This many bytes of the installer are here.
    Progress { turn: u32, got: u64 },
    /// The installer is here and is the right one, or is not.
    Fetched {
        turn: u32,
        result: Result<Checked, Trouble>,
    },
}

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Updates {
    /// The newer release, once there is known to be one.
    offer: RefCell<Option<Release>>,
    /// Counts checks and downloads, so that an answer to one given up on is ignored.
    turn: Cell<u32>,
    /// Tells the download to stop.
    stop: RefCell<Arc<AtomicBool>>,
    /// An update that waits for unsaved work.
    ready: RefCell<Option<Ready>>,
    /// The installer that is running, held so that it stays the one that was checked. The installer
    /// holds it as well, because the app is gone long before Windows has asked for permission.
    running: RefCell<Option<Checked>>,
    /// Whether what changed in this version has still to be seen.
    unseen: Cell<bool>,
    /// The next time to ask unasked.
    next: Timer,
    /// Pretends to download, in a demo.
    pretence: Timer,
}

/// An update that could be installed at once.
struct Ready {
    version: Version,
    /// The installer, still the one that was checked. The demo has none.
    installer: Option<Checked>,
}

impl App {
    pub(super) fn wire_updates(self: &Rc<Self>) {
        let page = self.main.global::<ui::Updates>();
        page.on_check(self.weakly(|app| app.check_for_update(true)));
        page.on_install(self.weakly(|app| app.fetch_update()));
        page.on_cancel(self.weakly(|app| app.cancel_update()));
        page.on_open_page(self.weakly(|app| app.open_release_page()));
        page.on_looked(self.weakly(|app| app.changes_seen()));
        page.on_dismiss_changes(self.weakly(|app| {
            app.main.global::<ui::Updates>().set_updated(false);
            // The button that was pressed has gone with the rest of it.
            app.settle_focus(Surface::Main);
        }));
        page.on_set_automatic(self.weakly_with(|app, on| {
            app.update_settings(|settings| settings.check_for_updates = on);
            app.main.global::<ui::Updates>().set_automatic(on);
            if app.stage() == UpdateStage::Idle {
                app.show_stage(UpdateStage::Idle);
            }
            app.plan_check();
        }));

        self.clear_downloads();
        self.show_changes_once();
        self.show_stage(UpdateStage::Idle);
        if self.settings().check_for_updates
            && let Some((when, answer)) = self.last_answer()
            && updates::is_fresh(when, SystemTime::now())
        {
            self.take_answer(&answer, when);
        }
        self.plan_check();
    }

    // ---------------------------------------------------------------- checking

    /// Sets the clock for the next check nobody asked for, or stops it.
    fn plan_check(self: &Rc<Self>) {
        let wait = if self.is_demo() {
            if self.updates.offer.borrow().is_some() {
                return;
            }
            Duration::from_secs(2)
        } else {
            let last = fs::metadata(self.answer_file()).and_then(|file| file.modified());
            updates::next_check(last.ok(), SystemTime::now())
        };
        self.plan_check_in(wait);
    }

    fn plan_check_in(self: &Rc<Self>, wait: Duration) {
        if !self.settings().check_for_updates {
            self.updates.next.stop();
            return;
        }
        self.updates.next.start(
            TimerMode::SingleShot,
            wait,
            self.weakly(|app| app.check_for_update(false)),
        );
    }

    pub(super) fn check_for_update(self: &Rc<Self>, asked: bool) {
        if self.is_updating() || self.stage() == UpdateStage::Checking {
            if !asked {
                self.plan_check_in(RETRY);
            }
            return;
        }
        let turn = self.next_turn();
        if asked {
            self.show_stage(UpdateStage::Checking);
        }
        if self.is_demo() {
            self.updates.pretence.start(
                TimerMode::SingleShot,
                Duration::from_millis(700),
                self.weakly(move |app| {
                    app.update_event(Event::Answered {
                        turn,
                        result: Ok(invented::releases()),
                    });
                }),
            );
            return;
        }
        let outbox = self.outbox();
        self.setup.runtime.spawn_blocking(move || {
            let result = fetching::releases();
            // Fails only once the app has gone.
            let _ = outbox.send(Message::Update(Event::Answered { turn, result }));
        });
    }

    pub(super) fn update_event(self: &Rc<Self>, event: Event) {
        match event {
            Event::Answered { turn, .. }
            | Event::Progress { turn, .. }
            | Event::Fetched { turn, .. }
                if turn != self.updates.turn.get() => {}
            Event::Answered { result, .. } => self.answered_about_updates(result),
            Event::Progress { got, .. } => self.show_progress(got),
            Event::Fetched { result, .. } => self.fetched(result),
        }
    }

    fn answered_about_updates(self: &Rc<Self>, result: Result<String, Trouble>) {
        let asked = self.stage() == UpdateStage::Checking;
        match result {
            Ok(answer) => {
                let now = SystemTime::now();
                if self.take_answer(&answer, now) {
                    self.keep_answer(&answer);
                    self.plan_check();
                    return;
                }
                if asked {
                    self.show_failure(
                        "GitHub's answer could not be read",
                        "Try again later, or look at the releases in your browser.",
                    );
                }
            }
            Err(trouble) => {
                log::warn!("The check for updates failed: {trouble}");
                // Being offline is nobody's fault, so it is only mentioned to somebody who asked.
                if asked {
                    self.show_failure("GitHub could not be asked", &trouble.advice());
                }
            }
        }
        self.plan_check_in(RETRY);
    }

    /// Shows what a list of releases comes to. Returns whether it was one.
    fn take_answer(&self, answer: &str, when: SystemTime) -> bool {
        let offer = match updates::offered(answer, &current()) {
            Ok(offer) => offer,
            Err(error) => {
                log::warn!("The list of releases makes no sense: {error}");
                return false;
            }
        };
        let page = self.main.global::<ui::Updates>();
        let changed = *self.updates.offer.borrow() != offer;
        if let Some(offer) = offer.as_ref().filter(|_| changed) {
            log::info!("Version {} can be downloaded.", offer.version);
            page.set_notes(to_model(&offer.notes()));
        }
        let withdrawn = changed && offer.is_none();
        let version = offer.as_ref().map(|offer| offer.version.to_string());
        page.set_offered(version.unwrap_or_default().into());
        self.updates.offer.replace(offer);
        self.mark_page();
        if withdrawn && self.main.window().is_visible() {
            self.settle_focus(Surface::Main);
        }
        if page.get_offered().is_empty() {
            self.show_stage(UpdateStage::Current);
            page.set_detail(checked_at(when));
        } else {
            self.show_stage(UpdateStage::Offered);
        }
        true
    }

    // ---------------------------------------------------------------- downloading

    fn fetch_update(self: &Rc<Self>) {
        let Some(offer) = self.updates.offer.borrow().clone() else {
            return;
        };
        if self.is_updating() {
            return;
        }
        if self.is_ready_to_install(&offer.version) {
            self.install_ready();
            return;
        }
        self.updates.ready.take();
        let turn = self.next_turn();
        self.show_stage(UpdateStage::Downloading);
        self.show_progress(0);
        if self.is_demo() {
            self.pretend_to_fetch(turn, offer.installer.size);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.updates.stop.replace(stop.clone());
        let outbox = self.outbox();
        let folder = self.setup.folders.updates();
        self.setup.runtime.spawn_blocking(move || {
            let progress = |got| {
                let _ = outbox.send(Message::Update(Event::Progress { turn, got }));
            };
            let result = fetching::installer(&offer, &folder, turn, &stop, progress);
            let _ = outbox.send(Message::Update(Event::Fetched { turn, result }));
        });
    }

    /// The demo gets as far as a real one can without anything being downloaded or run.
    fn pretend_to_fetch(self: &Rc<Self>, turn: u32, size: u64) {
        let got = Cell::new(0);
        self.updates.pretence.start(
            TimerMode::Repeated,
            Duration::from_millis(100),
            self.weakly(move |app| {
                got.set(size.min(got.get() + size / 30));
                app.update_event(Event::Progress {
                    turn,
                    got: got.get(),
                });
                if got.get() == size {
                    app.updates.pretence.stop();
                    app.pretend_to_install();
                }
            }),
        );
    }

    fn pretend_to_install(self: &Rc<Self>) {
        if self.is_held_by_unsaved(Leave::Update) {
            self.keep_for_later(None);
            return;
        }
        self.show_stage(UpdateStage::Offered);
        self.main.global::<ui::Updates>().set_detail(
            "This is the demo, so nothing was downloaded and nothing will be installed.".into(),
        );
    }

    fn cancel_update(&self) {
        if self.stage() != UpdateStage::Downloading {
            return;
        }
        self.updates.stop.borrow().store(true, Ordering::Relaxed);
        self.updates.pretence.stop();
        // Whatever it still has to say is about a download nobody wants.
        self.next_turn();
        self.show_stage(UpdateStage::Offered);
    }

    fn fetched(self: &Rc<Self>, result: Result<Checked, Trouble>) {
        let checked = match result {
            Ok(checked) => checked,
            Err(trouble) => {
                log::warn!("The update was not installed: {trouble}");
                self.show_failure(trouble.title(), &trouble.advice());
                return;
            }
        };
        // Before the installer starts: it asks the app to close, and that cannot wait.
        if self.is_held_by_unsaved(Leave::Update) {
            self.keep_for_later(Some(checked));
            return;
        }
        self.show_stage(UpdateStage::Starting);
        let started = std::env::current_exe().and_then(|running| {
            let installed = folders::installed().unwrap_or_else(|| running.clone());
            installer::hand_over(&checked, &installed, &running)
        });
        match started {
            Ok(()) => {
                log::info!("The installer has started, so the app is closing.");
                self.updates.running.replace(Some(checked));
                self.quit();
            }
            // The app must not close for an installer that never started. The file is kept, to be
            // run by hand.
            Err(error) => {
                log::warn!("The installer could not be started: {error}");
                self.show_failure(
                    "Windows would not start the installer",
                    &format!(
                        "You can run it yourself. It is in {}.",
                        self.setup.folders.updates().display()
                    ),
                );
            }
        }
    }

    fn keep_for_later(&self, installer: Option<Checked>) {
        let version = self
            .updates
            .offer
            .borrow()
            .as_ref()
            .map(|offer| offer.version.clone());
        self.updates
            .ready
            .replace(version.map(|version| Ready { version, installer }));
        self.show_stage(UpdateStage::Offered);
    }

    /// Whether this version has been downloaded and is waiting.
    fn is_ready_to_install(&self, version: &Version) -> bool {
        let ready = self.updates.ready.borrow();
        ready
            .as_ref()
            .is_some_and(|ready| ready.version == *version)
    }

    /// Installs what was kept back, now that nothing would be lost.
    pub(super) fn install_ready(self: &Rc<Self>) {
        let ready = self.updates.ready.take();
        match ready.map(|ready| ready.installer) {
            Some(Some(checked)) => self.fetched(Ok(checked)),
            Some(None) => self.pretend_to_install(),
            None => {}
        }
    }

    // ---------------------------------------------------------------- after an update

    /// Says what an update brought, the first time it runs.
    fn show_changes_once(&self) {
        let last_run = self.settings().last_run_version.clone();
        if updates::is_updated(last_run.as_deref(), &current()) {
            self.show_changes(&updates::changes(CHANGELOG, &current()));
            self.toast(
                &format!("This is version {}", env!("CARGO_PKG_VERSION")),
                "What changed is on the About page.",
                false,
            );
        } else if last_run.as_deref() != Some(env!("CARGO_PKG_VERSION"))
            // Saving is what ends the warning about a file that could not be read, and the app is
            // still starting: nobody has seen it, and the setup would greet its owner as somebody
            // new. The version can wait for the next start.
            && self.settings.borrow().problem().is_none()
        {
            self.remember_version();
        }
    }

    pub(super) fn show_changes(&self, changes: &[Note]) {
        self.updates.unseen.set(true);
        let page = self.main.global::<ui::Updates>();
        page.set_updated_title(
            format!("What changed in version {}", env!("CARGO_PKG_VERSION")).into(),
        );
        page.set_changes(to_model(changes));
        page.set_updated(true);
        self.mark_page();
    }

    /// The page has been looked at. What changed stays there until the app closes, but it will not
    /// come back.
    fn changes_seen(&self) {
        if self.updates.unseen.replace(false) {
            self.remember_version();
            self.mark_page();
        }
    }

    fn remember_version(&self) {
        self.update_settings(|settings| {
            settings.last_run_version = Some(env!("CARGO_PKG_VERSION").to_owned());
        });
    }

    // ---------------------------------------------------------------- the page

    fn stage(&self) -> UpdateStage {
        self.main.global::<ui::Updates>().get_stage()
    }

    fn is_updating(&self) -> bool {
        matches!(
            self.stage(),
            UpdateStage::Downloading | UpdateStage::Starting
        )
    }

    fn next_turn(&self) -> u32 {
        let turn = self.updates.turn.get().wrapping_add(1);
        self.updates.turn.set(turn);
        turn
    }

    fn mark_page(&self) {
        let marked = self.updates.unseen.get() || self.updates.offer.borrow().is_some();
        self.main.global::<ui::Updates>().set_marked(marked);
    }

    /// Shows a stage in the words that usually go with it. Without anything going on, that is
    /// whatever is known already.
    fn show_stage(&self, stage: UpdateStage) {
        let offer = self.updates.offer.borrow();
        let stage = match stage {
            UpdateStage::Idle if offer.is_some() => UpdateStage::Offered,
            other => other,
        };
        let version = offer.as_ref().map(|offer| offer.version.to_string());
        let version = version.unwrap_or_default();
        let (title, detail) = match stage {
            UpdateStage::Idle if self.settings().check_for_updates => (
                "Checked once a day".to_owned(),
                "Or check now, if you would rather not wait.".to_owned(),
            ),
            UpdateStage::Idle => (
                "Only checked when you ask".to_owned(),
                "You can turn the daily check on in Settings.".to_owned(),
            ),
            UpdateStage::Checking => ("Looking for a newer version".to_owned(), String::new()),
            UpdateStage::Current => ("You have the newest version".to_owned(), String::new()),
            UpdateStage::Offered
                if offer
                    .as_ref()
                    .is_some_and(|offer| self.is_ready_to_install(&offer.version)) =>
            {
                (
                    format!("Version {version} is downloaded"),
                    "You have changes that are not saved. The update waits until you press the button again."
                        .to_owned(),
                )
            }
            UpdateStage::Offered => (
                format!("Version {version} is here"),
                "The app closes while it is installed, then starts again. Windows will ask for permission."
                    .to_owned(),
            ),
            UpdateStage::Downloading => (format!("Downloading version {version}"), String::new()),
            UpdateStage::Starting => (
                format!("Installing version {version}"),
                "The app is closing. It will be back in a moment.".to_owned(),
            ),
            // Only `show_failure` knows the words for it.
            UpdateStage::Failed => return,
        };
        let page = self.main.global::<ui::Updates>();
        page.set_title(title.into());
        page.set_detail(detail.into());
        page.set_stage(stage);
    }

    fn show_failure(&self, title: &str, detail: &str) {
        let page = self.main.global::<ui::Updates>();
        page.set_title(title.into());
        page.set_detail(detail.into());
        page.set_stage(UpdateStage::Failed);
    }

    #[expect(clippy::cast_precision_loss, reason = "a few megabytes")]
    fn show_progress(&self, got: u64) {
        let Some(size) = self
            .updates
            .offer
            .borrow()
            .as_ref()
            .map(|offer| offer.installer.size)
        else {
            return;
        };
        let page = self.main.global::<ui::Updates>();
        page.set_progress(got as f32 / size as f32);
        page.set_detail(if got == size {
            "Making sure it is the right file.".into()
        } else {
            let megabytes = |bytes: u64| bytes as f64 / 1_000_000.0;
            let text = format!("{:.1} of {:.1} MB", megabytes(got), megabytes(size));
            SharedString::from(text)
        });
    }

    fn open_release_page(&self) {
        let offer = self.updates.offer.borrow();
        let page = offer
            .as_ref()
            .map_or(RELEASES_PAGE, |offer| offer.page.as_str());
        self.main.global::<ui::App>().invoke_open_link(page.into());
    }

    // ---------------------------------------------------------------- files

    /// What GitHub last said. When it was written is when the last check was.
    fn answer_file(&self) -> PathBuf {
        self.setup.folders.updates().join("releases.json")
    }

    fn last_answer(&self) -> Option<(SystemTime, String)> {
        let path = self.answer_file();
        let when = fs::metadata(&path).ok()?.modified().ok()?;
        Some((when, fs::read_to_string(path).ok()?))
    }

    fn keep_answer(&self, answer: &str) {
        let path = self.answer_file();
        let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
        // Without it the app only asks again sooner than it had to.
        if let Err(error) = folder.and_then(|()| fs::write(&path, answer)) {
            log::warn!("The answer about updates could not be kept: {error}");
        }
    }

    /// Clears away the installer that brought this version, or one that was never finished.
    fn clear_downloads(&self) {
        let Ok(files) = fs::read_dir(self.setup.folders.updates()) else {
            return;
        };
        for path in files.filter_map(|file| Some(file.ok()?.path())) {
            let is_download = path
                .extension()
                .is_some_and(|extension| extension == "msi" || extension == "part");
            if is_download && let Err(error) = fs::remove_file(&path) {
                log::debug!("An old installer is still in use: {error}");
            }
        }
    }
}

/// The version that is running.
fn current() -> Version {
    // Cargo does not build a package whose version it cannot read, so this never falls back.
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

fn checked_at(when: SystemTime) -> SharedString {
    Timestamp::try_from(when)
        .map(|when| {
            when.to_zoned(TimeZone::system())
                .strftime("Last checked on %-d %B at %H:%M.")
                .to_string()
        })
        .unwrap_or_default()
        .into()
}

fn to_model(notes: &[Note]) -> ModelRc<NoteData> {
    ModelRc::new(VecModel::from_iter(notes.iter().map(to_data)))
}

fn to_data(note: &Note) -> NoteData {
    let (style, level, marker) = match note.kind {
        NoteKind::Heading(level) => (NoteStyle::Heading, level, String::new()),
        NoteKind::Text => (NoteStyle::Text, 0, String::new()),
        NoteKind::Code => (NoteStyle::Code, 0, String::new()),
        NoteKind::Item { depth, number } => (
            NoteStyle::Item,
            depth,
            number.map_or_else(|| "•".to_owned(), |number| format!("{number}.")),
        ),
    };
    let plain = note.plain();
    NoteData {
        style,
        level: level.into(),
        marker: marker.into(),
        body: StyledText::from_markdown(&note.inline_markdown())
            .unwrap_or_else(|_| StyledText::from_plain_text(&plain)),
        plain: plain.into(),
        link: note.link().unwrap_or_default().into(),
    }
}

#[cfg(test)]
mod tests {
    use fate_core::updates::notes;

    use super::*;

    #[test]
    fn the_demo_has_something_newer_to_offer() {
        let offer = updates::offered(&invented::releases(), &current())
            .unwrap()
            .unwrap();
        assert!(offer.version > current());
        assert!(offer.notes().len() > 5);
    }

    /// The window understands less Markdown than people write, and refuses a whole paragraph over
    /// one mark it does not know.
    #[test]
    fn every_note_i_have_ever_written_can_be_shown_with_its_styles() {
        let odd =
            "- 1. # **a**b *c***d** `x` <u>y</u> &amp; ![z](https://example.invalid) \\ ~~s~~";
        for note in notes::read(CHANGELOG).iter().chain(&notes::read(odd)) {
            let markdown = note.inline_markdown();
            assert!(StyledText::from_markdown(&markdown).is_ok(), "{markdown}");
        }
    }
}

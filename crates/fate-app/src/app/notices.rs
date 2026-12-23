// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What is wrong for as long as it is wrong: the strips above the pages.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fate_core::SettingsStore;
use fate_ha::HubStatus;
use slint::{ComponentHandle, Timer, TimerMode};

use super::App;
use super::actions::Surface;
use crate::ui::{self, Link};

/// How long an outage lasts before it is worth a strip. Most are a server restarting an add-on or a
/// computer finding its network again, and are over before anybody could have read about them.
const PATIENCE: Duration = Duration::from_secs(5);

/// What this part of the app keeps to itself.
#[derive(Default)]
pub(super) struct Notices {
    outage: RefCell<Outage>,
    patience: Timer,
}

/// Time without a house, from the first sign of trouble until everything is there again. Every
/// attempt in between passes through the same states, and a strip that followed them would blink.
#[derive(Debug, Default)]
struct Outage {
    since: Option<Instant>,
    /// Nothing more is being tried.
    refused: bool,
    reason: String,
}

impl Outage {
    fn follow(&mut self, status: &HubStatus, link: Link, now: Instant) {
        match link {
            Link::Ready | Link::Idle => *self = Self::default(),
            Link::Busy => {}
            Link::Trouble | Link::Failed => {
                // Between the status that ends the reading of the house and the house itself there
                // is no trouble, only a moment.
                let Some(reason) = &status.trouble else {
                    return;
                };
                self.since.get_or_insert(now);
                self.refused = link == Link::Failed;
                self.reason.clone_from(reason);
            }
        }
    }

    /// How long until it should be on show. `None` while there is nothing wrong.
    fn due(&self, now: Instant) -> Option<Duration> {
        let since = self.since?;
        Some(if self.refused {
            Duration::ZERO
        } else {
            (since + PATIENCE).saturating_duration_since(now)
        })
    }

    fn title(&self) -> &'static str {
        if self.refused {
            "Could not connect"
        } else {
            "Waiting for Home Assistant"
        }
    }

    fn detail(&self) -> String {
        let reason = sentence(&self.reason);
        if self.refused {
            reason
        } else {
            format!("{reason} The app keeps trying by itself.")
        }
    }
}

/// What is wrong with the settings file, in words for whoever is about to lose something.
#[derive(Debug, PartialEq, Eq)]
struct FileTrouble {
    title: &'static str,
    detail: String,
    /// Whether saving again could put it right.
    can_save_again: bool,
}

impl FileTrouble {
    fn of(store: &SettingsStore) -> Option<Self> {
        let problem = store.problem()?;
        Some(if store.is_read_only() {
            Self {
                title: "Nothing you change is being saved",
                detail: problem.to_owned(),
                can_save_again: false,
            }
        } else if store.has_unsaved() {
            Self {
                title: "Your changes are not being saved",
                detail: format!(
                    "Windows says: {} What you change is lost when the app closes.",
                    sentence(problem)
                ),
                can_save_again: true,
            }
        } else {
            // Over as soon as anything new has been saved.
            Self {
                title: "Your settings could not be read",
                detail: problem.to_owned(),
                can_save_again: false,
            }
        })
    }
}

/// Text from somewhere else, ended so that another sentence can follow it.
fn sentence(text: &str) -> String {
    // Windows ends its own sentence before the number that Rust adds.
    let text = text.trim().replace(". (os error ", " (os error ");
    if text.ends_with(['.', '!', '?', '…']) {
        text
    } else {
        format!("{text}.")
    }
}

impl App {
    pub(super) fn wire_notices(self: &Rc<Self>) {
        let notices = self.main.global::<ui::Notices>();
        notices.on_reconnect(self.weakly(|app| app.connect()));
        notices.on_save_again(self.weakly(|app| app.save_again()));
    }

    /// Keeps the strip about the connection in step with the connection.
    pub(super) fn follow_outage(&self, status: &HubStatus, link: Link) {
        let mut outage = self.notices.outage.borrow_mut();
        let now = Instant::now();
        outage.follow(status, link, now);
        let strip = self.main.global::<ui::Notices>();
        let Some(due) = outage.due(now) else {
            self.notices.patience.stop();
            // Its words stay, or it would be seen to empty as it goes.
            let had_keyboard = strip.get_cut_off() && self.main.get_on_house_notice();
            strip.set_cut_off(false);
            if had_keyboard {
                self.settle_focus(Surface::Main);
            }
            return;
        };
        strip.set_outage(outage.title().into());
        strip.set_outage_reason(outage.detail().into());
        strip.set_refused(outage.refused);
        if due.is_zero() {
            self.notices.patience.stop();
            strip.set_cut_off(true);
        } else if !self.notices.patience.running() {
            let window = self.main.as_weak();
            self.notices
                .patience
                .start(TimerMode::SingleShot, due, move || {
                    if let Some(window) = window.upgrade() {
                        window.global::<ui::Notices>().set_cut_off(true);
                    }
                });
        }
    }

    /// Shows whether the settings are being saved, for as long as they are not.
    pub(super) fn follow_saving(&self) {
        let trouble = FileTrouble::of(&self.settings.borrow());
        let strip = self.main.global::<ui::Notices>();
        let Some(trouble) = trouble else {
            let had_keyboard = strip.get_unsaved() && self.main.get_on_file_notice();
            strip.set_unsaved(false);
            if had_keyboard {
                self.settle_focus(Surface::Main);
            }
            return;
        };
        strip.set_file(trouble.title.into());
        strip.set_file_reason(trouble.detail.into());
        strip.set_can_save_again(trouble.can_save_again);
        strip.set_unsaved(true);
    }

    /// Says once that something was not saved, where it will be seen.
    pub(super) fn tell_unsaved(&self) {
        let Some(trouble) = FileTrouble::of(&self.settings.borrow()) else {
            return;
        };
        if self.is_window_seen() {
            self.toast(trouble.title, &trouble.detail, true);
        } else {
            self.notify(&format!("{}. {}", trouble.title, trouble.detail));
        }
    }

    fn save_again(&self) {
        self.settings.borrow_mut().save();
        self.follow_saving();
        if self.settings.borrow().problem().is_some() {
            // The strip looks the same as before, and somebody who pressed something wants to know.
            self.tell_unsaved();
        } else {
            self.toast("Your changes are saved", "", false);
        }
    }

    /// Whether something said in the main window would be read.
    pub(super) fn is_window_seen(&self) -> bool {
        let window = self.main.window();
        window.is_visible() && !window.is_minimized()
    }
}

#[cfg(test)]
mod tests {
    use fate_ha::ConnectionState;

    use super::*;

    fn status(state: ConnectionState, trouble: Option<&str>) -> HubStatus {
        HubStatus {
            state,
            message: "Retrying in 2s.".to_owned(),
            trouble: trouble.map(str::to_owned),
            server_version: None,
            location_name: None,
            loading: false,
        }
    }

    #[test]
    fn an_ordinary_reconnect_is_over_before_anything_is_said_about_it() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let lost = status(ConnectionState::Reconnecting, Some("It dropped"));
        let mut outage = Outage::default();
        assert_eq!(outage.due(start), None);

        outage.follow(&lost, Link::Trouble, start);
        assert_eq!(outage.due(after(1)), Some(Duration::from_secs(4)));
        outage.follow(
            &status(ConnectionState::Connected, None),
            Link::Ready,
            after(2),
        );
        assert_eq!(outage.due(after(9)), None);
    }

    #[test]
    fn a_long_outage_is_counted_from_its_start_however_many_attempts_it_takes() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut outage = Outage::default();
        let lost = status(ConnectionState::Reconnecting, Some("Nobody answered"));
        outage.follow(&lost, Link::Trouble, start);
        let trying = status(ConnectionState::Connecting, Some("Nobody answered"));
        outage.follow(&trying, Link::Busy, after(3));
        outage.follow(&lost, Link::Trouble, after(4));
        assert_eq!(outage.due(after(5)), Some(Duration::ZERO));
        outage.follow(&trying, Link::Busy, after(6));
        assert_eq!(outage.due(after(6)), Some(Duration::ZERO));
        // The countdown to the next attempt is not in it, or it would be read out every time.
        assert_eq!(
            outage.detail(),
            "Nobody answered. The app keeps trying by itself."
        );
    }

    #[test]
    fn a_rejected_token_is_said_at_once_and_in_full() {
        let now = Instant::now();
        let mut outage = Outage::default();
        let refused = status(ConnectionState::Failed, Some("The token was rejected."));
        outage.follow(&refused, Link::Failed, now);
        assert_eq!(outage.due(now), Some(Duration::ZERO));
        assert_eq!(outage.detail(), "The token was rejected.");
        // The settings were cleared, so there is nothing left to be wrong.
        outage.follow(
            &status(ConnectionState::Disconnected, None),
            Link::Idle,
            now,
        );
        assert_eq!(outage.due(now), None);
    }

    #[test]
    fn the_moment_before_the_house_is_there_is_no_trouble() {
        let now = Instant::now();
        let mut outage = Outage::default();
        outage.follow(
            &status(ConnectionState::Connected, None),
            Link::Trouble,
            now,
        );
        assert_eq!(outage.due(now), None);
    }

    #[test]
    fn what_windows_says_reads_as_a_sentence() {
        let denied = std::io::Error::from_raw_os_error(5).to_string();
        assert!(sentence(&denied).ends_with(" (os error 5)."));
        assert!(!sentence(&denied).contains(". ("));
        assert_eq!(sentence("It dropped."), "It dropped.");
    }

    #[test]
    fn a_save_that_fails_says_what_will_be_lost_until_one_succeeds() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = SettingsStore::open(folder.path().join("settings.json"));
        assert_eq!(FileTrouble::of(&store), None);

        let blocker = folder.path().join("settings.json.tmp");
        std::fs::create_dir(&blocker).unwrap();
        for id in ["light.library", "light.long_table"] {
            store.update(|settings| settings.set_pinned(id, true));
            let trouble = FileTrouble::of(&store).unwrap();
            assert!(trouble.can_save_again);
            assert!(trouble.detail.ends_with("lost when the app closes."));
        }

        std::fs::remove_dir(&blocker).unwrap();
        store.save();
        assert_eq!(FileTrouble::of(&store), None);
    }

    #[test]
    fn saving_again_is_not_offered_where_it_could_not_help() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(&path, "damaged").unwrap();
        let damaged = SettingsStore::open(&path);
        let trouble = FileTrouble::of(&damaged).unwrap();
        assert_eq!(trouble.title, "Your settings could not be read");
        assert!(!trouble.can_save_again);

        // Neither readable nor put aside, so it is left alone.
        std::fs::remove_file(folder.path().join("settings.json.invalid")).unwrap();
        std::fs::create_dir(folder.path().join("settings.json.invalid")).unwrap();
        let mut kept = SettingsStore::open(&path);
        kept.update(|settings| settings.set_pinned("light.library", true));
        let trouble = FileTrouble::of(&kept).unwrap();
        assert_eq!(trouble.title, "Nothing you change is being saved");
        assert!(!trouble.can_save_again);
        assert!(trouble.detail.contains("Restart the app"));
    }
}

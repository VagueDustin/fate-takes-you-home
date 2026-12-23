// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::cell::RefCell;

use super::*;

/// Stands in for Windows, where `taken` belongs to somebody else.
#[derive(Default)]
struct Desk {
    taken: RefCell<Vec<HotkeySpec>>,
    calls: RefCell<Vec<String>>,
}

impl Desk {
    fn calls(&self) -> Vec<String> {
        self.calls.take()
    }
}

impl HotkeyRegistrar for Desk {
    fn register(&self, _: u32, spec: HotkeySpec) -> Result<(), HotkeyError> {
        self.calls.borrow_mut().push(format!("claim {spec}"));

        if self.taken.borrow().contains(&spec) {
            return Err(HotkeyError::Taken(spec));
        }
        Ok(())
    }

    fn unregister(&self, id: u32) {
        self.calls.borrow_mut().push(format!("release {id}"));
    }
}

fn map(pairs: &[(&str, &str)]) -> HashMap<String, HotkeySpec> {
    pairs
        .iter()
        .map(|&(key, gesture)| (key.to_owned(), HotkeySpec::parse(gesture).unwrap()))
        .collect()
}

fn request(key: &str, gesture: &str, name: &str) -> HotkeyRequest {
    HotkeyRequest {
        key: key.to_owned(),
        gesture: Some(gesture.to_owned()),
        name: name.to_owned(),
    }
}

#[test]
fn an_unchanged_set_touches_nothing() {
    let plan = plan_changes(
        &map(&[("OpenPanel", "Ctrl+Alt+H"), ("device:a", "Alt+1")]),
        &map(&[("OpenPanel", "Ctrl+Alt+H"), ("device:a", "alt+1")]),
    );

    assert_eq!(plan, HotkeyPlan::default());
}

#[test]
fn a_new_combination_replaces_only_its_own_registration() {
    let plan = plan_changes(
        &map(&[("OpenPanel", "Ctrl+Alt+H"), ("device:a", "Alt+1")]),
        &map(&[("OpenPanel", "Ctrl+Alt+H"), ("device:a", "Alt+2")]),
    );

    assert_eq!(plan.release, ["device:a"]);
    assert_eq!(plan.claim, ["device:a"]);
}

#[test]
fn a_combination_moving_between_shortcuts_is_released_before_it_is_claimed() {
    let desk = Desk::default();
    let mut set = HotkeySet::new();
    set.apply(&desk, vec![request("device:a", "Alt+1", "Library")]);
    set.apply(&desk, vec![request("device:b", "Alt+1", "Cellar")]);

    assert_eq!(desk.calls(), ["claim Alt+1", "release 1", "claim Alt+1"]);
    assert_eq!(set.key_for(1), None, "a late press must not run its heir");
    assert_eq!(set.key_for(2), Some("device:b"));
}

#[test]
fn a_shortcut_that_failed_is_tried_again() {
    let desk = Desk::default();
    let mut set = HotkeySet::new();
    let wanted = vec![request("device:a", "Alt+1", "Library")];

    desk.taken
        .replace(vec![HotkeySpec::parse("Alt+1").unwrap()]);
    set.apply(&desk, wanted.clone());
    assert_eq!(
        set.failure_for("device:a"),
        Some("Alt+1 is already in use by another program.")
    );

    desk.taken.take();
    set.apply(&desk, wanted);
    assert_eq!(set.failure_for("device:a"), None);
    assert!(set.key_for(2).is_some());
}

#[test]
fn a_clash_inside_the_application_names_the_shortcut_that_keeps_the_keys() {
    let desk = Desk::default();
    let mut set = HotkeySet::new();

    set.apply(
        &desk,
        vec![
            request("OpenPanel", "Ctrl+Alt+L", "Open the tray panel"),
            request("device:a", "ctrl+alt+l", "Library"),
        ],
    );

    assert_eq!(
        set.failure_for("device:a"),
        Some("Ctrl+Alt+L is already the shortcut for Open the tray panel.")
    );
    assert_eq!(desk.calls(), ["claim Ctrl+Alt+L"]);
}

#[test]
fn recording_lets_go_of_every_combination_and_takes_them_back() {
    let desk = Desk::default();
    let mut set = HotkeySet::new();
    let mut wanted = vec![request("device:a", "Alt+1", "Library")];
    set.apply(&desk, wanted.clone());
    desk.calls();

    set.suspend(&desk);
    set.suspend(&desk);
    assert_eq!(desk.calls(), ["release 1"]);

    wanted.push(request("device:b", "Alt+1", "Cellar"));
    set.apply(&desk, wanted);
    assert!(desk.calls().is_empty());
    assert!(
        set.failure_for("device:b").is_some(),
        "shown while recording"
    );

    set.resume(&desk);
    assert_eq!(desk.calls(), ["claim Alt+1"]);
}

#[test]
fn a_combination_another_program_has_is_waited_for_until_it_is_free() {
    let desk = Desk::default();
    let mut set = HotkeySet::new();
    let theirs = HotkeySpec::parse("Alt+1").unwrap();
    desk.taken.borrow_mut().push(theirs);
    // A clash among our own is nothing to wait for: nobody else can end it.
    let wanted = vec![
        request("device:a", "Alt+1", "Library"),
        request("device:b", "Alt+2", "Cellar"),
        request("device:c", "Alt+2", "Kitchen"),
    ];
    set.apply(&desk, wanted.clone());
    assert!(set.is_waiting());

    set.suspend(&desk);
    assert!(!set.is_waiting(), "nothing is wanted while one is recorded");
    set.resume(&desk);
    assert!(set.is_waiting());

    desk.taken.borrow_mut().clear();
    set.apply(&desk, wanted);
    assert!(!set.is_waiting());
    assert_eq!(set.failure_for("device:a"), None);
    assert!(set.failure_for("device:c").is_some());
}

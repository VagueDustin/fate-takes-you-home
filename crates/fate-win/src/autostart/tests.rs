// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The repair runs on every launch and fails silently both ways: too eager and a debug build takes
//! the installed application's entry, too timid and an entry for a deleted copy stays dead.

use super::*;

const INSTALLED: &str = r"C:\Program Files\Long Table\LongTable.exe";
const DEV_BUILD: &str = r"C:\Source\long-table\target\debug\LongTable.exe";

fn on_disk(executables: &'static [&'static str]) -> impl FnOnce(&Path) -> bool {
    move |path| {
        executables
            .iter()
            .any(|known| is_same_path(Path::new(known), path))
    }
}

/// A key of its own under `HKEY_CURRENT_USER`, deleted again however the test ends.
struct Scratch(String);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = format!(r"Software\LongTableTests-{}-{name}", std::process::id());
        CURRENT_USER.create(&path).unwrap();
        Self(path)
    }

    fn autostart(&self, executable: &str) -> Autostart {
        Autostart::with_keys(
            &AppIdentity::new("LongTable", "Long Table"),
            executable.into(),
            AutostartKeys {
                run: format!(r"{}\Run", self.0),
                approved: format!(r"{}\Approved", self.0),
            },
        )
    }

    fn set_approved(&self, state: u8) {
        CURRENT_USER
            .create(format!(r"{}\Approved", self.0))
            .unwrap()
            .set_bytes("LongTable", Type::Bytes, &[state, 0, 0, 0])
            .unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = CURRENT_USER.remove_tree(&self.0);
    }
}

#[test]
fn an_entry_whose_executable_is_gone_is_repaired() {
    let registered = command_line_for(Path::new(INSTALLED));

    assert!(should_repair(
        &registered,
        Path::new(DEV_BUILD),
        on_disk(&[DEV_BUILD])
    ));
}

#[test]
fn an_entry_for_another_copy_that_still_exists_is_left_alone() {
    let registered = command_line_for(Path::new(INSTALLED));

    assert!(!should_repair(
        &registered,
        Path::new(DEV_BUILD),
        on_disk(&[INSTALLED, DEV_BUILD])
    ));
}

#[test]
fn an_entry_for_this_copy_is_left_alone() {
    let registered = command_line_for(Path::new(&INSTALLED.to_lowercase()));

    assert!(!should_repair(
        &registered,
        Path::new(INSTALLED),
        on_disk(&[])
    ));
}

#[test]
fn an_entry_that_does_not_clearly_name_an_executable_is_left_alone() {
    for registered in [
        "",
        r"C:\Tools\LongTable.exe --tray",
        r#""C:\Tools\LongTable.exe --tray"#,
        r#""" --tray"#,
        r#""LongTable.exe" --tray"#,
        r#""%LOCALAPPDATA%\LongTable\LongTable.exe" --tray"#,
    ] {
        assert!(
            !should_repair(registered, Path::new(DEV_BUILD), on_disk(&[])),
            "{registered}"
        );
    }
}

#[test]
fn switching_it_on_and_off_shows_in_the_registry() {
    let scratch = Scratch::new("switch");
    let autostart = scratch.autostart(INSTALLED);
    assert!(!autostart.is_enabled());

    autostart.set_enabled(true).unwrap();
    assert!(autostart.is_enabled());
    assert_eq!(
        autostart.registered().unwrap(),
        format!("\"{INSTALLED}\" --tray")
    );

    autostart.set_enabled(false).unwrap();
    autostart.set_enabled(false).expect("already off is off");
    assert!(!autostart.is_enabled());
}

#[test]
fn an_entry_windows_has_switched_off_does_not_count_as_on() {
    let scratch = Scratch::new("approved");
    let autostart = scratch.autostart(INSTALLED);

    scratch.set_approved(3);
    assert!(matches!(
        autostart.set_enabled(true),
        Err(AutostartError::SwitchedOffInWindows)
    ));
    assert!(!autostart.is_enabled());

    scratch.set_approved(2);
    assert!(autostart.is_enabled());
}

#[test]
fn only_the_record_windows_keeps_can_switch_an_entry_off() {
    let scratch = Scratch::new("record");
    let autostart = scratch.autostart(INSTALLED);
    let approved = CURRENT_USER
        .create(format!(r"{}\Approved", scratch.0))
        .unwrap();

    approved.set_u32("LongTable", 3).unwrap();
    autostart.set_enabled(true).unwrap();
    assert!(autostart.is_enabled());

    approved.set_bytes("LongTable", Type::Bytes, &[]).unwrap();
    assert!(autostart.is_enabled());
}

#[test]
fn a_dead_entry_is_moved_to_this_copy_and_a_missing_one_is_not_created() {
    let scratch = Scratch::new("repair");
    let gone = scratch.autostart(r"C:\Nowhere\At All\LongTable.exe");
    let here = scratch.autostart(DEV_BUILD);

    here.repair_if_stale();
    assert_eq!(here.registered(), None);

    gone.set_enabled(true).unwrap();
    here.repair_if_stale();
    assert_eq!(
        here.registered(),
        Some(command_line_for(Path::new(DEV_BUILD)))
    );
}

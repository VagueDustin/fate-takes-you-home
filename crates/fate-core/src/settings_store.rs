// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Loading and saving the settings file without ever losing it.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::settings::{self, AppSettings};
use crate::updates::Version;

/// How long to wait before each further attempt at a file something else has open.
const READ_RETRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
];

const UNREADABLE: &str = "The settings file could not be read, so it is being kept as it is rather \
                          than replaced. Restart the app to load it.";

/// The settings, and the file they live in.
#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
    current: AppSettings,
    problem: Option<String>,
    /// The file may be the only copy of settings that are not in memory, so it is left alone.
    read_only: bool,
    unsaved: bool,
}

impl SettingsStore {
    /// Loads the file, or starts with defaults when there is none.
    ///
    /// Blocks for up to 0.7 s while something else has the file open. Never fails: see
    /// [`problem`](Self::problem).
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self::open_waiting(path.into(), std::thread::sleep)
    }

    fn open_waiting(path: PathBuf, wait: impl FnMut(Duration)) -> Self {
        let mut store = Self {
            path,
            current: AppSettings::default(),
            problem: None,
            read_only: false,
            unsaved: false,
        };

        let text = match read_patiently(&store.path, wait) {
            Ok(Some(text)) => text,
            Ok(None) => {
                log::info!("No settings file yet; starting with defaults.");
                return store;
            }
            Err(error) => {
                log::error!(
                    "The settings file could not be read. Starting with defaults and saving \
                     nothing: {error}"
                );
                store.problem = Some(UNREADABLE.to_owned());
                store.read_only = true;
                return store;
            }
        };

        match settings::parse(&text) {
            Ok(read) => {
                store.current = read.settings;
                if read.misread {
                    store.keep_aside("Parts of the settings file could not be read. The file");
                }
            }
            Err(error) => {
                log::error!("The settings file could not be parsed: {error}");
                store.keep_aside("The settings file could not be parsed and");
                store.problem = Some(if store.read_only {
                    UNREADABLE.to_owned()
                } else {
                    format!(
                        "The settings file could not be parsed and was copied to {}. Starting \
                         with defaults.",
                        store.sibling("invalid").display()
                    )
                });
            }
        }
        store
    }

    /// Copies the file as a version before `first` left it, once. This version's settings can say
    /// things an older one does not know, so going back needs the old file.
    ///
    /// The first run writes its own version into the file, which is why this is asked before that.
    pub fn keep_from_before(&self, first: &str) {
        let last_run = self.current.last_run_version.as_deref();
        let is_older = last_run
            .and_then(Version::parse)
            .zip(Version::parse(first))
            .is_some_and(|(last, first)| last < first);
        let aside = self.sibling(&format!("before-{first}"));
        if !is_older || aside.exists() {
            return;
        }
        match fs::copy(&self.path, &aside) {
            Ok(_) => log::info!("The settings from before are kept in {}.", aside.display()),
            Err(error) => log::warn!("The settings from before could not be copied: {error}"),
        }
    }

    /// The settings now.
    #[must_use]
    pub fn current(&self) -> &AppSettings {
        &self.current
    }

    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What is wrong with the file, for a banner. `None` while saves are landing.
    ///
    /// Settings that quietly cannot be written are lost on exit, which is far worse than an ugly
    /// warning.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Whether the file is being left alone because it could not be read, so that nothing is saved
    /// until the app has been restarted.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether there are changes that are not in the file.
    #[must_use]
    pub fn has_unsaved(&self) -> bool {
        self.unsaved
    }

    /// Changes the settings and saves them. Returns whether anything changed.
    ///
    /// Every change writes the file, so commit a slider or a text box when it settles.
    pub fn update(&mut self, change: impl FnOnce(&mut AppSettings)) -> bool {
        let before = self.current.clone();
        change(&mut self.current);
        self.current.normalise();
        let changed = self.current != before;
        self.unsaved |= changed;
        self.save();
        changed
    }

    /// Writes anything an earlier save could not. Worth calling once more on exit.
    pub fn save(&mut self) {
        if !self.unsaved {
            return;
        }
        if self.read_only {
            log::warn!("Not saving settings: the settings file could not be read at startup.");
            return;
        }
        match write_settings(&self.path, &self.current) {
            Ok(()) => {
                self.unsaved = false;
                if self.problem.take().is_some() {
                    log::info!("Settings saves are landing again.");
                }
            }
            Err(error) => {
                log::error!("Could not save settings: {error}");
                self.problem = Some(error.to_string());
            }
        }
    }

    /// Copies a file that lost something in reading to where the next save cannot reach it.
    fn keep_aside(&mut self, what: &str) {
        let aside = self.sibling("invalid");
        match fs::copy(&self.path, &aside) {
            Ok(_) => log::error!("{what} was copied to {}.", aside.display()),
            Err(error) => {
                log::error!("The settings file could not be backed up: {error}");
                self.read_only = true;
                self.problem = Some(UNREADABLE.to_owned());
            }
        }
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        sibling(&self.path, suffix)
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

/// Reads the file, giving whatever holds it at sign-in (a virus scanner, a sync client) a moment
/// to let go. `None` when there is no file.
pub(crate) fn read_patiently(
    path: &Path,
    mut wait: impl FnMut(Duration),
) -> io::Result<Option<String>> {
    let mut delays = READ_RETRIES.into_iter();
    loop {
        let error = match read_text(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => error,
            result => return optional(result),
        };
        let Some(delay) = delays.next() else {
            return Err(error);
        };
        log::warn!("The settings file could not be read ({error}); trying again.");
        wait(delay);
    }
}

fn optional(result: io::Result<String>) -> io::Result<Option<String>> {
    match result {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Reads a text file as a Windows editor may have saved it: UTF-8 or UTF-16, by its mark.
fn read_text(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks()
            .0
            .iter()
            .map(|pair| unit(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    Ok(match bytes.as_slice() {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    })
}

/// Writes the settings to a sibling and moves it over the top, so a crash part-way through cannot
/// leave half a file.
pub(crate) fn write_settings(path: &Path, settings: &AppSettings) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let text = settings.to_json()?;
    let temporary = sibling(path, "tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    // Without this a power cut can keep the rename and lose the contents.
    file.sync_data()?;
    drop(file);
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::settings::EntityGrouping;

    const FILE: &str = r#"{ "serverUrl": "http://a:8123", "grouping": "Floor", "unknown": 1 }"#;

    fn folder() -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        (folder, path)
    }

    fn never(_: Duration) {
        panic!("there was nothing to wait for");
    }

    #[test]
    fn a_missing_file_starts_with_defaults_and_the_first_change_creates_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deeper").join("settings.json");
        let mut store = SettingsStore::open_waiting(path.clone(), never);
        assert_eq!(*store.current(), AppSettings::default());
        assert!(!store.update(|_| {}));
        assert!(!path.exists());

        assert!(store.update(|settings| settings.set_pinned("light.library", true)));
        assert_eq!(store.problem(), None);
        assert_eq!(SettingsStore::open(path).current(), store.current());
        assert!(!folder.path().join("deeper/settings.json.tmp").exists());
    }

    #[test]
    fn a_change_keeps_what_another_version_wrote() {
        let (_folder, path) = folder();
        fs::write(&path, FILE).unwrap();
        SettingsStore::open(&path).update(|settings| settings.verbose_logging = true);
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains(r#""unknown": 1"#));
        assert!(saved.contains(r#""grouping": "Floor""#));
    }

    #[test]
    fn a_damaged_file_is_kept_aside_before_anything_is_written() {
        let (folder, path) = folder();
        fs::write(&path, r#"{ "serverUrl": "http:"#).unwrap();
        let mut store = SettingsStore::open(&path);
        assert_eq!(*store.current(), AppSettings::default());
        assert!(store.problem().unwrap().contains("settings.json.invalid"));

        store.update(|settings| settings.verbose_logging = true);
        assert_eq!(store.problem(), None);
        let aside = fs::read_to_string(folder.path().join("settings.json.invalid")).unwrap();
        assert_eq!(aside, r#"{ "serverUrl": "http:"#);
    }

    #[test]
    fn a_file_that_can_be_neither_read_nor_kept_aside_is_not_written_over() {
        let (folder, path) = folder();
        fs::write(&path, "damaged").unwrap();
        fs::create_dir(folder.path().join("settings.json.invalid")).unwrap();
        let mut store = SettingsStore::open(&path);
        store.update(|settings| settings.verbose_logging = true);
        assert!(store.problem().is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), "damaged");
    }

    #[test]
    fn only_a_file_that_lost_something_is_kept_aside() {
        let (folder, path) = folder();
        let aside = folder.path().join("settings.json.invalid");
        fs::write(&path, r#"{ "grouping": "Room", "pinned": [null] }"#).unwrap();
        drop(SettingsStore::open(&path));
        assert!(!aside.exists());

        fs::write(&path, r#"{ "pinned": "light.library", "themeId": "nord" }"#).unwrap();
        assert_eq!(SettingsStore::open(&path).current().theme_id, "nord");
        assert!(aside.exists());
    }

    #[test]
    fn an_older_versions_file_is_copied_once_as_it_was() {
        let (folder, path) = folder();
        let aside = folder.path().join("settings.json.before-1.0.0");
        let old = r#"{ "lastRunVersion": "0.6.1", "serverUrl": "http://a:8123" }"#;
        SettingsStore::open(&path).keep_from_before("1.0.0");
        assert!(!aside.exists(), "there was nothing to copy");

        fs::write(&path, old).unwrap();
        let mut store = SettingsStore::open(&path);
        store.keep_from_before("1.0.0");
        store.update(|settings| settings.last_run_version = Some("1.0.0".to_owned()));
        SettingsStore::open(&path).keep_from_before("1.0.0");
        assert_eq!(fs::read_to_string(&aside).unwrap(), old);
    }

    #[test]
    fn a_file_saved_by_a_windows_editor_still_reads() {
        let (_folder, path) = folder();
        let utf16: Vec<u8> = std::iter::once(0xFEFF)
            .chain(FILE.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        for bytes in [utf16, [b"\xEF\xBB\xBF", FILE.as_bytes()].concat()] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(
                SettingsStore::open(&path).current().grouping,
                EntityGrouping::Floor
            );
        }
    }

    #[test]
    fn a_save_that_fails_is_reported_and_tried_again() {
        let (folder, path) = folder();
        let mut store = SettingsStore::open(&path);
        let blocker = folder.path().join("settings.json.tmp");
        fs::create_dir(&blocker).unwrap();
        store.update(|settings| settings.verbose_logging = true);
        assert!(store.problem().is_some());

        fs::remove_dir(&blocker).unwrap();
        store.save();
        assert_eq!(store.problem(), None);
        assert!(SettingsStore::open(&path).current().verbose_logging);
    }

    #[cfg(windows)]
    fn hold(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt as _;
        File::options().read(true).share_mode(0).open(path).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_settings_file_that_cannot_be_read_is_never_replaced_with_defaults() {
        let (_folder, path) = folder();
        fs::write(&path, FILE).unwrap();
        let held = hold(&path);
        let mut waits = Vec::new();
        let mut store = SettingsStore::open_waiting(path.clone(), |delay| waits.push(delay));
        drop(held);

        assert_eq!(waits, READ_RETRIES);
        assert_eq!(store.problem(), Some(UNREADABLE));
        store.update(|settings| settings.last_run_version = Some("9.9.9".to_owned()));
        store.save();
        assert!(store.problem().is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), FILE);
    }

    #[cfg(windows)]
    #[test]
    fn a_settings_file_locked_for_a_moment_is_read_once_it_is_free() {
        let (_folder, path) = folder();
        fs::write(&path, FILE).unwrap();
        let mut held = Some(hold(&path));
        let store = SettingsStore::open_waiting(path, |_| held = None);
        assert_eq!(store.current().grouping, EntityGrouping::Floor);
        assert_eq!(store.problem(), None);
    }
}

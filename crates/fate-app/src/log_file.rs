// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A plain log file beside the settings, so that a problem can be looked at afterwards.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use jiff::Zoned;
use log::{LevelFilter, Log, Metadata, Record};

/// Past this the log starts afresh, keeping the one before it. A reconnect loop overnight should
/// not be able to fill anybody's disk.
const LIMIT: u64 = 1024 * 1024;

struct LogFile {
    log: Mutex<Open>,
}

/// The file being written to.
struct Open {
    file: File,
    path: PathBuf,
    written: u64,
}

impl Open {
    fn at(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let written = file.metadata()?.len();
        Ok(Self {
            file,
            path: path.to_owned(),
            written,
        })
    }

    /// Nothing in here may log: the lock is held.
    fn write(&mut self, line: &str) {
        if self.written > LIMIT {
            // When the old one cannot be put aside, for instance because it is open in an editor,
            // carry on with it for another stretch. A long log beats none.
            self.written = 0;
            if fs::rename(&self.path, self.path.with_extension("old.log")).is_ok()
                && let Ok(fresh) = Self::at(&self.path)
            {
                *self = fresh;
            }
        }
        // There is nowhere left to report a log that cannot be written.
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.written += line.len() as u64;
        }
    }
}

/// Starts logging to `path`, with the usual amount until the settings have been read. Without a log the app still runs, so the caller may ignore a failure.
pub(crate) fn start(path: &Path) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let log = Mutex::new(Open::at(path)?);
    log::set_boxed_logger(Box::new(LogFile { log })).map_err(io::Error::other)?;
    set_verbose(false);
    Ok(())
}

/// Chooses how much is written, as the settings ask.
pub(crate) fn set_verbose(asked: bool) {
    log::set_max_level(level(asked, cfg!(debug_assertions)));
}

/// A build made for working on the app always says all it can.
fn level(asked: bool, is_debug_build: bool) -> LevelFilter {
    if asked || is_debug_build {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    }
}

impl Log for LogFile {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        // The libraries underneath log at a level of detail only their authors want, and some of
        // it is the traffic itself, which carries the access token.
        metadata.target().starts_with("fate_")
            || metadata.target().starts_with("FateTakesYouHome")
            || metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // Put together before the lock is taken, so that a panic while doing it can still be logged.
        let line = format!(
            "{} {:<5} {} {}\n",
            Zoned::now().strftime("%Y-%m-%d %H:%M:%S%.3f"),
            record.level(),
            record.target(),
            record.args()
        );
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(&line);
    }

    // Every line goes straight to the file.
    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_copy_is_as_talkative_as_its_settings_ask() {
        assert_eq!(level(false, false), LevelFilter::Info);
        assert_eq!(level(true, false), LevelFilter::Debug);
        assert_eq!(level(false, true), LevelFilter::Debug);
        // What is asked for has to be there to be written.
        assert!(log::STATIC_MAX_LEVEL >= LevelFilter::Debug);
    }

    #[test]
    fn a_log_that_grows_past_its_limit_starts_afresh_and_keeps_the_last() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fate.log");
        let mut log = Open::at(&path).unwrap();
        let line = "x".repeat(600 * 1024);
        for _ in 0..3 {
            log.write(&line);
        }
        assert_eq!(fs::metadata(&path).unwrap().len(), 600 * 1024);
        let old = folder.path().join("fate.old.log");
        assert_eq!(fs::metadata(old).unwrap().len(), 1200 * 1024);
    }
}

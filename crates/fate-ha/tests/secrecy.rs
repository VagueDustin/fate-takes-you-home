// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the log is told about the token. On its own, because a process has only one logger.

mod common;

use std::sync::Mutex;

use common::{Listener, options, serve};
use fate_fake_ha::House;
use log::{LevelFilter, Log, Metadata, Record};

struct Notebook(Mutex<Vec<String>>);

static NOTEBOOK: Notebook = Notebook(Mutex::new(Vec::new()));

impl Log for Notebook {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        let line = format!("{} {}", record.target(), record.args());
        self.0.lock().expect("no panic while writing").push(line);
    }

    fn flush(&self) {}
}

#[tokio::test]
async fn the_most_talkative_log_never_sees_the_token() {
    log::set_logger(&NOTEBOOK).expect("the only logger");
    log::set_max_level(LevelFilter::Trace);

    let server = serve(House::empty()).await;
    Listener::live(options(&server)).await;

    let lines = NOTEBOOK.0.lock().expect("no panic while writing");
    assert!(!lines.is_empty());
    for line in lines.iter() {
        assert!(!line.contains(server.token()), "{line}");
    }
}

// SPDX-License-Identifier: GPL-3.0-only
//! A tiny stderr logger (the app's stderr goes to the system journal): our own messages from
//! info up, libraries' from warn up. Messages never contain keys, tokens, codes, e-mail
//! addresses, user names or titles — log fixed texts and error kinds only. Soloist's own
//! output is not passed through at all (see `soloist.rs`).

use log::{Level, LevelFilter, Log, Metadata, Record};

struct StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        if metadata.target().starts_with("spotime") {
            metadata.level() <= Level::Info
        } else {
            metadata.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "spotime-core [{}] {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

pub fn init() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

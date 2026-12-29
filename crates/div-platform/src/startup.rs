//! Windows startup timestamps and memory samples are collected by the
//! measurement program, which supplies a single process-wide observer.

use std::sync::OnceLock;

/// Called on the window thread while a window opens.
pub static OBSERVER: OnceLock<fn(&str)> = OnceLock::new();

pub(crate) fn mark(stage: &str) {
    if let Some(record) = OBSERVER.get() {
        record(stage);
    }
}

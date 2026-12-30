//! Windows startup timestamps and memory samples are collected by the
//! measurement program, which supplies a single process-wide observer.

use std::sync::OnceLock;

mod minimize;
pub use minimize::minimize_during_preparation;
pub(crate) use minimize::minimize_if_requested;

mod hidden;
pub use hidden::keep_window_hidden;
pub(crate) use hidden::{begin_redraw, check_frame, hidden, request_redraw, show_unless_hidden};

/// Called on the window thread while a window opens.
pub static OBSERVER: OnceLock<fn(&str)> = OnceLock::new();

pub(crate) fn mark(stage: &str) {
    if let Some(record) = OBSERVER.get() {
        record(stage);
    }
}

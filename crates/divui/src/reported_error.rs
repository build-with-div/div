//! Errors a document reports instead of returning or panicking, the
//! framework's equivalent of the web's `error` event on `window`.

use crate::document::Document;
use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;

/// An error a document reported: one of its own, for example "ResizeObserver
/// loop completed with undelivered notifications.", or a failure in the
/// app's code that [`PanicPolicy::Report`](crate::PanicPolicy) contained.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReportedError {
    /// What went wrong: the error's text, or the panic's message.
    pub message: String,
    /// The code that failed, for example "the `click` listener". `None` for
    /// an error of the document itself.
    pub context: Option<String>,
    /// Where a panic happened, as `src/main.rs:12:9`.
    pub location: Option<String>,
}

impl ReportedError {
    /// An error with only a message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }
}

impl std::fmt::Display for ReportedError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.context, &self.location) {
            (Some(context), Some(location)) => {
                write!(formatter, "{context} panicked at {location}: ")?;
            }
            (Some(context), None) => write!(formatter, "{context} failed: ")?,
            (None, Some(location)) => write!(formatter, "at {location}: ")?,
            (None, None) => {}
        }
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ReportedError {}

type Handler = Rc<dyn Fn(&ReportedError)>;

#[derive(Default)]
pub(crate) struct ErrorHandlers {
    handlers: Vec<Handler>,
    /// Set while the handlers run, so that an error they cause does not call
    /// them again without end.
    reporting: Rc<Cell<bool>>,
}

impl ErrorHandlers {
    /// Take the handlers, for the caller to drop.
    pub(crate) fn take_handlers(&mut self) -> Vec<Handler> {
        std::mem::take(&mut self.handlers)
    }
}

/// Write one line to standard error. A closed standard error, as in a
/// Windows app without a console, is not an error.
pub(crate) fn write_stderr(message: &dyn std::fmt::Display) {
    let _ = writeln!(std::io::stderr(), "div: {message}");
}

impl Document {
    /// Call `handler` with each error the document reports from now on.
    /// Handlers run in the order they were added. While no handler is
    /// added, reported errors go to standard error, as Chromium's go to the
    /// console. So does an error that a handler itself causes. A Windows
    /// app without a console shows its first unhandled panic in a message box.
    pub fn on_error(&self, handler: impl Fn(&ReportedError) + 'static) {
        self.inner
            .error_handlers
            .borrow_mut()
            .handlers
            .push(Rc::new(handler));
    }

    pub(crate) fn report_error(&self, message: &str) {
        self.report(&ReportedError::new(message));
    }

    pub(crate) fn report(&self, error: &ReportedError) {
        // Handlers may add handlers; run the ones present now.
        let (handlers, reporting) = {
            let handlers = self.inner.error_handlers.borrow();
            (handlers.handlers.clone(), handlers.reporting.clone())
        };
        if handlers.is_empty() || reporting.get() {
            crate::startup::report(error);
            return;
        }
        struct Reporting(Rc<Cell<bool>>);
        impl Drop for Reporting {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        reporting.set(true);
        let _reporting = Reporting(reporting);
        for handler in handlers {
            crate::context::run_callback(self, || "an error handler".into(), || handler(error));
        }
    }
}

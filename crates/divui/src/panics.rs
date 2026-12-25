//! What happens when code of the app panics: a listener, an effect, a
//! component, a task.
//!
//! An app with a window keeps running. The panic ends the piece of code it
//! happened in, the document reports it ([`Document::on_error`]), and what
//! the user sees and typed stays. A headless document lets the panic through,
//! so a failing assertion in a listener fails its test. Either can be chosen
//! with [`Document::set_panic_policy`].
//!
//! None of this works in a program built with `panic = "abort"`.

use crate::document::Document;
use crate::reported_error::{write_stderr, ReportedError};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, Once};

/// What a document does when code of the app panics while the document runs
/// it. See [`Document::set_panic_policy`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanicPolicy {
    /// The panic continues to whoever caused the code to run, and ends the
    /// app if nothing catches it. The default without a window, so for tests.
    #[default]
    Propagate,
    /// The panic is reported to [`Document::on_error`] and the app goes on.
    /// The default for an app with a window.
    ///
    /// The other listeners of the event still run, and so do its default
    /// action and the other effects. A component that panics is replaced by
    /// the error view of the nearest
    /// [`ErrorBoundary`](crate::ErrorBoundary()); with none around it, by the
    /// app's error view ([`Document::set_error_view`]) in the place of the
    /// `Show`, `For` row or `DynChild` it is in, or of the whole window if it
    /// is in none.
    Report,
}

pub(crate) type Payload = Box<dyn Any + Send>;

/// What the panic hook saw of the last panic on this thread. The payload
/// that `catch_unwind` returns has no location.
#[derive(Clone)]
struct Seen {
    message: String,
    location: Option<String>,
}

/// The last panic of any thread, for one that a background task passes on to
/// the UI task that awaits it.
static LAST_ANYWHERE: Mutex<Option<Seen>> = Mutex::new(None);

thread_local! {
    static LAST: RefCell<Option<Seen>> = const { RefCell::new(None) };
    /// The policy of documents that did not choose one, and of code that
    /// runs without a document.
    static DEFAULT: Cell<PanicPolicy> = const { Cell::new(PanicPolicy::Propagate) };
}

fn message_of(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "a panic without a message".to_owned()
    }
}

/// Note where panics happen, before whatever hook the app has runs.
fn install_hook() {
    static HOOK: Once = Once::new();
    // The hook cannot be changed while this thread panics, as in a `Drop`.
    if HOOK.is_completed() || std::thread::panicking() {
        return;
    }
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let seen = Seen {
                message: message_of(info.payload()),
                location: info.location().map(ToString::to_string),
            };
            if let Ok(mut last) = LAST_ANYWHERE.try_lock() {
                *last = Some(seen.clone());
            }
            let _ = LAST.try_with(|last| {
                if let Ok(mut last) = last.try_borrow_mut() {
                    *last = Some(seen);
                }
            });
            previous(info);
        }));
    });
}

/// Run `f` and return its panic, if it panics.
pub(crate) fn catch<R>(f: impl FnOnce() -> R) -> Result<R, Payload> {
    install_hook();
    catch_unwind(AssertUnwindSafe(f))
}

/// Describe a caught panic of `context`, for example "the `click` listener".
pub(crate) fn describe(payload: Payload, context: impl Into<String>) -> ReportedError {
    let message = message_of(&*payload);
    // Another panic may have been caught since, for example in a cleanup.
    let matching = |seen: &Option<Seen>| {
        let seen = seen.as_ref().filter(|seen| seen.message == message)?;
        seen.location.clone()
    };
    let location = LAST
        .try_with(|last| matching(&*last.try_borrow().ok()?))
        .ok()
        .flatten()
        .or_else(|| matching(&*LAST_ANYWHERE.try_lock().ok()?));
    // Dropping a payload may itself run code of the app.
    let _ = catch_unwind(AssertUnwindSafe(|| drop(payload)));
    ReportedError {
        message,
        context: Some(context.into()),
        location,
    }
}

/// The policy that applies to `document`, or to code that has none.
pub(crate) fn policy(document: Option<&Document>) -> PanicPolicy {
    document
        .and_then(|document| document.inner.panic_policy.get())
        .unwrap_or_else(|| DEFAULT.with(Cell::get))
}

/// Report an error to `document`, or on standard error without one.
pub(crate) fn report(document: Option<&Document>, error: &ReportedError) {
    match document {
        Some(document) => document.report(error),
        None => write_stderr(error),
    }
}

/// Run code of the app that `document` causes to run. With
/// [`PanicPolicy::Report`], a panic is reported and `None` returned.
pub(crate) fn guard<R>(
    document: Option<&Document>,
    context: impl FnOnce() -> String,
    f: impl FnOnce() -> R,
) -> Option<R> {
    if policy(document) == PanicPolicy::Propagate {
        return Some(f());
    }
    match catch(f) {
        Ok(value) => Some(value),
        Err(payload) => {
            report(document, &describe(payload, context()));
            None
        }
    }
}

/// The payload of a panic that has been reported already and still has to end
/// the task it happened in.
pub(crate) struct AlreadyReported;

/// Run one queued piece of UI work. A panic that got this far was in no
/// document's care; with [`PanicPolicy::Report`] it goes to standard error,
/// and the other work still runs.
#[cfg(feature = "async")]
pub(crate) fn run_queued(f: impl FnOnce()) {
    match catch(f) {
        Ok(()) => {}
        Err(payload) if payload.is::<AlreadyReported>() => {}
        Err(payload) if policy(None) == PanicPolicy::Report => {
            report(None, &describe(payload, "a UI task"));
        }
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// While this is alive, documents of this thread that did not choose a
/// policy report panics. An app with a window holds one.
pub(crate) struct ReportByDefault(PanicPolicy);

impl ReportByDefault {
    pub(crate) fn new() -> Self {
        install_hook();
        Self(DEFAULT.with(|default| default.replace(PanicPolicy::Report)))
    }
}

impl Drop for ReportByDefault {
    fn drop(&mut self) {
        DEFAULT.with(|default| default.set(self.0));
    }
}

impl Document {
    /// Choose what happens when code of the app panics while this document
    /// runs it: a listener, an effect, a component, an animation frame
    /// callback or a UI task.
    ///
    /// ```
    /// use div::prelude::*;
    ///
    /// let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())?;
    /// let document = app.document().clone();
    /// document.set_panic_policy(PanicPolicy::Report);
    /// document.on_error(|error| assert_eq!(error.message, "no such row"));
    /// let button = create_node_ref();
    /// app.mount(move || view! {
    ///     <button ref=button on:click=|_| panic!("no such row")>"Open"</button>
    /// })?;
    /// button.get().unwrap().click()?; // reported, and the app goes on
    /// # Ok::<(), div::Error>(())
    /// ```
    pub fn set_panic_policy(&self, policy: PanicPolicy) {
        self.inner.panic_policy.set(Some(policy));
    }

    /// What happens when code of the app panics while this document runs it.
    pub fn panic_policy(&self) -> PanicPolicy {
        policy(Some(self))
    }
}

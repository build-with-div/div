//! Thread-local render context used by `view!` and reactive effects.

use crate::document::DocumentInner;
use crate::runtime::unowned;
use crate::Document;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

thread_local! {
    static RENDER_DOC: RefCell<Option<Document>> = const { RefCell::new(None) };
}

/// Run a closure with a cloneable, lifetime-safe current document.
pub fn with_document<R>(document: &Document, operation: impl FnOnce() -> R) -> R {
    struct Restore(Option<Document>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            let _ = RENDER_DOC.try_with(|current| current.replace(previous));
        }
    }
    // While the thread ends there may be no slot any more: then no document
    // is current.
    let previous = RENDER_DOC.try_with(|current| current.replace(Some(document.clone())));
    let _restore = previous.ok().map(Restore);
    operation()
}

/// Whether the thread is ending and has lost its reactive runtime or its
/// current document. What it still drops cannot run the app's code.
pub(crate) fn thread_is_ending() -> bool {
    RENDER_DOC.try_with(|_| ()).is_err() || crate::runtime::with_runtime(|_| ()).is_none()
}

/// Run a callback the app registered with `document`: an event listener, a
/// media query change, an error handler or a task. `document` is current while it runs, so
/// `view!` works, and it runs [`unowned`]: an effect or a component body can run a
/// listener, for example by focusing an element. The signals the listener reads
/// must not subscribe that effect, and what the listener creates must not be
/// disposed with that component.
///
/// A panic is reported, naming `context`, if the document's
/// [`PanicPolicy`](crate::PanicPolicy) says so, and `None` returned.
pub(crate) fn run_callback<R>(
    document: &Document,
    context: impl FnOnce() -> String,
    callback: impl FnOnce() -> R,
) -> Option<R> {
    crate::panics::guard(Some(document), context, || {
        with_document(document, || unowned(callback))
    })
}

/// Clone the current document for use by generated view code.
///
/// # Panics
///
/// When no document is current, naming the caller's place.
#[track_caller]
pub fn current_document() -> Document {
    RENDER_DOC
        .with(|current| current.borrow().clone())
        .unwrap_or_else(|| {
            panic!(
                "no document is current here, so `view!` and `current_document()` cannot be \
                 used: call this from the function given to `run` or `mount`, a component, an \
                 effect or a listener, or wrap it in `with_document(&document, || ..)`"
            )
        })
}

/// A weak reference to the current document, if there is one. Effects keep
/// this, so an effect never keeps its document alive.
pub(crate) fn current_document_weak() -> Option<Weak<DocumentInner>> {
    RENDER_DOC.with(|current| {
        current
            .borrow()
            .as_ref()
            .map(|document| Rc::downgrade(&document.inner))
    })
}

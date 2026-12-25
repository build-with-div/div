//! Thread-local render context used by `view!` and reactive effects.

use crate::document::DocumentInner;
use crate::runtime::{untracked, ScopeId, RUNTIME};
use crate::Document;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

thread_local! {
    static RENDER_DOC: RefCell<Option<Document>> = const { RefCell::new(None) };
}

/// Run a closure with a cloneable, lifetime-safe current document.
pub fn with_document<R>(document: &Document, operation: impl FnOnce() -> R) -> R {
    RENDER_DOC.with(|current| {
        let previous = current.replace(Some(document.clone()));
        struct Restore<'a> {
            slot: &'a RefCell<Option<Document>>,
            previous: Option<Document>,
        }
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.slot.replace(self.previous.take());
            }
        }
        let _restore = Restore {
            slot: current,
            previous,
        };
        operation()
    })
}

/// Run a callback the app registered with `document`: an event listener, a
/// media query change or a task. `document` is current while it runs, so
/// `view!` works, and it runs [`unowned`].
pub(crate) fn run_callback<R>(document: &Document, callback: impl FnOnce() -> R) -> R {
    with_document(document, || unowned(callback))
}

/// Run `operation` outside any effect and any reactive scope, whichever code
/// led to it. An effect or a component body can run a listener, for example
/// by focusing an element. The signals the listener reads must not subscribe
/// that effect, and what the listener creates must not be disposed with that
/// component. The effect and the scope are restored afterwards, also when
/// `operation` panics.
///
/// Scope cleanups and [`Signal::update`](crate::Signal::update) closures run
/// while the runtime is borrowed, and they can cause an event too. Nothing can
/// subscribe, or be created in a scope, until that borrow ends, so `operation`
/// then runs as it is.
pub(crate) fn unowned<R>(operation: impl FnOnce() -> R) -> R {
    struct Restore(Option<ScopeId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let scope = self.0.take();
            RUNTIME.with(|rt| rt.borrow_mut().current_scope = scope);
        }
    }
    let scope = RUNTIME.with(|rt| {
        let mut rt = rt.try_borrow_mut().ok()?;
        Some(rt.current_scope.take())
    });
    let Some(scope) = scope else {
        return operation();
    };
    let _restore = Restore(scope);
    untracked(operation)
}

/// Clone the current document for use by generated view code.
pub fn current_document() -> Document {
    RENDER_DOC.with(|current| {
        current
            .borrow()
            .clone()
            .expect("current_document() called outside with_document()")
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

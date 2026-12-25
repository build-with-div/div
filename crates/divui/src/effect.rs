//! Side-effect creation, batching and untracked reads.

#![forbid(unsafe_code)]

use std::panic::Location;
use std::rc::Rc;

use crate::runtime;

/// Create a side effect that re-runs whenever any signal it reads changes.
///
/// The function executes **immediately once** upon creation, and then
/// re-executes every time a dependency is updated.
///
/// # Order
///
/// Effects run after the change that triggered them: a write made outside any
/// effect runs them before it returns, and a write made inside an effect, or
/// inside [`batch`], runs them once that is over. An effect runs once for one
/// change, and the memos it reads are up to date.
///
/// Triggered effects run in the order they were created. One that they
/// trigger again runs again after the others, and an effect always runs
/// before the effects it created.
///
/// An effect that writes what it reads runs again, up to 100 times for one
/// change. If it is still triggered then, it is stopped until something else
/// changes, and the error is reported to
/// [`Document::on_error`](crate::Document::on_error), or on standard error,
/// naming the line that created the effect.
///
/// # Ownership
///
/// The effect belongs to the current scope and stops with it. Each run has a
/// scope of its own that is disposed before the next run, so signals, memos,
/// effects and scopes created in a run end there, and an
/// [`on_cleanup`](crate::on_cleanup) in the effect runs before every re-run.
///
/// A panic in the effect goes to whoever triggered the run, after the other
/// triggered effects have run. An effect whose first run panics is removed.
///
/// If a document is current when the effect is created (inside a view, a
/// component or [`with_document`](crate::with_document)), every re-run makes
/// that document current again, so [`current_document`](crate::current_document)
/// and `view!` work inside it. The effect holds the document weakly: it does
/// not keep the document alive, and once the document is dropped the effect
/// stops and its closure is dropped.
///
/// # Example
/// ```
/// use div::{create_effect, create_signal};
///
/// let count = create_signal(0);
/// create_effect(move || {
///     println!("count = {}", count.get());
/// });
/// count.set(1); // prints "count = 1"
/// ```
#[track_caller]
pub fn create_effect(f: impl Fn() + 'static) {
    runtime::create_computation(Rc::new(f), None, Location::caller());
}

/// Run a batch of updates: effects are deferred until the batch ends.
///
/// This is useful when making multiple signal updates that should only
/// trigger effects once (with the final state), rather than once per update.
/// A memo read inside the batch is already up to date. If `f` panics, the
/// updates it made still trigger their effects before the panic continues.
///
/// # Example
/// ```
/// use div::{batch, create_effect, create_signal};
///
/// let a = create_signal(0);
/// let b = create_signal(0);
/// create_effect(move || println!("{}", a.get() + b.get()));
///
/// batch(|| {
///     a.set(1);
///     b.set(2);
/// }); // the effect runs once here, not twice
/// ```
pub fn batch(f: impl FnOnce()) {
    runtime::deferred(f);
}

/// Run `f` without subscribing the running effect or memo to the signals it
/// reads, and return its result.
///
/// # Example
/// ```
/// use div::{create_effect, create_signal, untrack};
///
/// let query = create_signal(String::new());
/// let page = create_signal(1);
/// // Runs when `query` changes, not when `page` does.
/// create_effect(move || {
///     println!("search {} from page {}", query.get(), untrack(|| page.get()));
/// });
/// ```
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::untracked(f)
}

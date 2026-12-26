//! Reactive scopes: they own signals, memos, effects, cleanups and context
//! values, and free them together, for example when a component goes away.

#![forbid(unsafe_code)]

use crate::runtime::{self, ScopeId};

/// Create a new reactive scope and run `f` in it. The scope owns every
/// signal, memo, effect, cleanup, context value and nested scope that `f`
/// creates, and frees them when it is disposed. It is itself owned by the
/// scope that is current now, if any, and disposed with it.
///
/// Every component runs in a scope of its own, and so does every run of an
/// effect, so a scope created in an effect ends before the effect's next run.
///
/// Returns the [`ScopeId`] so the caller can dispose it earlier. If `f`
/// panics, the scope is disposed before the panic continues.
pub fn create_scope(f: impl FnOnce()) -> ScopeId {
    runtime::create_scope_in(runtime::current_scope(), f)
}

/// Dispose a scope and everything it owns, nested scopes first.
///
/// All its effects stop before the first cleanup runs, and its signals and
/// memos are freed after the last one, so a cleanup can still read and write
/// them. Effects outside the scope that depend on what a cleanup writes run
/// once the scope is gone.
///
/// An effect may dispose the scope it belongs to while it runs: the run goes
/// on to its end, and what it creates after that is freed when it ends.
/// Disposing a scope that is already gone does nothing.
pub fn dispose_scope(id: ScopeId) {
    runtime::dispose(id);
}

/// Register a cleanup function in the current scope. It runs once, when the
/// scope is disposed; inside an effect, that is before the effect runs again
/// or when the effect is disposed.
///
/// A cleanup may use signals and memos freely. It runs with no current scope
/// and no current effect: it subscribes nothing, and what it creates belongs
/// to no scope.
///
/// If there is no current scope, the closure is intentionally leaked to keep
/// its captures (e.g., `TextNode` handles) alive for the application lifetime.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    runtime::add_cleanup(Box::new(f));
}

/// The scope that is current, to create a scope in it later with
/// [`__create_scope_in`]. For Div's own components; not a stable API.
#[doc(hidden)]
pub fn __current_scope() -> Option<ScopeId> {
    runtime::current_scope()
}

/// Run `f` in a new scope that belongs to `owner` and not to the current
/// scope, untracked: for content that a listener or an effect adds to a
/// component. For Div's own components; not a stable API.
#[doc(hidden)]
pub fn __create_scope_in(owner: Option<ScopeId>, f: impl FnOnce()) -> ScopeId {
    create_kept_scope(owner, f)
}

/// Create a scope from inside an effect that outlives the effect's run: it
/// belongs to `owner`, the scope the effect was created in. `Show` and `For`
/// keep their content in such scopes while their effect runs again, and
/// dispose them themselves.
///
/// `f` runs untracked: the content's own effects follow the signals it reads.
pub(crate) fn create_kept_scope(owner: Option<ScopeId>, f: impl FnOnce()) -> ScopeId {
    runtime::create_scope_in(owner, || runtime::untracked(f))
}

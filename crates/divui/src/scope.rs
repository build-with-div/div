//! Reactive scopes: they own memos, effects, cleanups and context values, and
//! end them together, for example when a component goes away.

#![forbid(unsafe_code)]

use crate::runtime::{self, ScopeId};

/// Create a new reactive scope and run `f` in it. The scope owns every
/// memo, effect, cleanup, context value and nested scope that `f` creates, and
/// ends them when it is disposed. It is itself owned by the scope that is
/// current now, if any, and disposed with it.
///
/// Returns the [`ScopeId`] so the caller can dispose it earlier. If `f`
/// panics, the scope is disposed before the panic continues.
pub fn create_scope(f: impl FnOnce()) -> ScopeId {
    runtime::create_scope_in(runtime::current_scope(), f)
}

/// Dispose a scope and everything it owns, nested scopes first.
///
/// All its effects stop before the first cleanup runs, and its memos after the
/// last one, so a cleanup can still read and write them. Effects outside the scope that depend on what a cleanup writes run
/// once the scope is gone.
///
/// An effect may dispose the scope it belongs to while it runs: the run goes
/// on to its end, and what it creates after that ends with it.
/// Disposing a scope that is already gone does nothing.
pub fn dispose_scope(id: ScopeId) {
    runtime::dispose(id);
}

/// Register a cleanup function in the current scope. It runs once, when the
/// scope is disposed.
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

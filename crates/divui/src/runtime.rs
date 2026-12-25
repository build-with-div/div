//! Core reactive runtime — thread-local generational arena for signals, effects, and scopes.
//!
//! All public mutation flows through standalone functions that borrow/release
//! the `RefCell<Runtime>` in small, non-overlapping windows so that effect
//! closures can re-borrow the runtime for signal reads and writes.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::document::DocumentInner;
use crate::Document;

mod arena;
use arena::{Arena, Key};

/// Names a signal. Never reused, also after the signal is freed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SignalId(Key);

/// Internal storage slot for a single signal.
pub(crate) struct SignalSlot {
    pub(crate) value: Box<dyn Any>,
    pub(crate) subscribers: Vec<EffectId>,
}

/// A handle to an effect in the runtime. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EffectId(Key);

/// Internal storage slot for a single effect.
pub(crate) struct EffectSlot {
    /// Shared, so a run keeps the closure alive when the effect is disposed
    /// or stopped meanwhile.
    pub(crate) f: Rc<dyn Fn()>,
    pub(crate) dependencies: Vec<SignalId>,
    pub(crate) scope: Option<ScopeId>,
    pub(crate) active: bool,
    /// The document that was current when the effect was created. Every run
    /// makes it current again, so `current_document()` works in a re-run. It
    /// is weak: an effect never keeps its document alive, and once the
    /// document is gone the effect stops.
    pub(crate) document: Option<Weak<DocumentInner>>,
}

/// A handle to a reactive scope. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ScopeId(Key);

/// Internal storage slot for a scope.
pub(crate) struct ScopeSlot {
    pub(crate) effects: Vec<EffectId>,
    pub(crate) children: Vec<ScopeId>,
    pub(crate) parent: Option<ScopeId>,
    pub(crate) cleanups: Vec<Box<dyn FnOnce()>>,
    /// Values given to `provide_context` in this scope, one per type.
    pub(crate) contexts: Vec<(TypeId, Rc<dyn Any>)>,
}

/// The thread-local reactive runtime.
pub struct Runtime {
    last_serial: u64,
    signals: Arena<SignalSlot>,
    effects: Arena<EffectSlot>,
    scopes: Arena<ScopeSlot>,
    pub(crate) current_effect: Option<EffectId>,
    pub(crate) current_scope: Option<ScopeId>,
    pub(crate) batch_depth: u32,
    pub(crate) pending_effects: Vec<EffectId>,
}

thread_local! {
    pub(crate) static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::new());
}

impl Runtime {
    /// Create a fresh, empty runtime.
    pub fn new() -> Self {
        Self {
            last_serial: 0,
            signals: Arena::new(),
            effects: Arena::new(),
            scopes: Arena::new(),
            current_effect: None,
            current_scope: None,
            batch_depth: 0,
            pending_effects: Vec::new(),
        }
    }

    fn next_serial(&mut self) -> u64 {
        self.last_serial += 1;
        self.last_serial
    }

    // ── Signals ──────────────────────────────────────────────────────

    /// Store a new signal and return its id.
    pub(crate) fn create_signal_raw(&mut self, value: Box<dyn Any>) -> SignalId {
        let serial = self.next_serial();
        SignalId(self.signals.insert(
            serial,
            SignalSlot {
                value,
                subscribers: Vec::new(),
            },
        ))
    }

    /// A signal's slot, unless the signal is gone.
    pub(crate) fn signal_mut(&mut self, id: SignalId) -> Option<&mut SignalSlot> {
        self.signals.get_mut(id.0)
    }

    /// Track the read (if inside an effect) and clone the typed value.
    pub(crate) fn get_signal_value_cloned<T: Clone + 'static>(
        &mut self,
        id: SignalId,
    ) -> Option<T> {
        // Dependency tracking
        let slot = self.signals.get_mut(id.0)?;
        if let Some(eff_id) = self.current_effect {
            if !slot.subscribers.contains(&eff_id) {
                slot.subscribers.push(eff_id);
            }
            if let Some(eff_slot) = self.effects.get_mut(eff_id.0) {
                if !eff_slot.dependencies.contains(&id) {
                    eff_slot.dependencies.push(id);
                }
            }
        }
        Some(
            slot.value
                .downcast_ref::<T>()
                .expect("signal type mismatch")
                .clone(),
        )
    }

    /// Overwrite value. Returns the list of subscriber effect ids to schedule.
    pub(crate) fn set_signal_value(&mut self, id: SignalId, value: Box<dyn Any>) -> Vec<EffectId> {
        let Some(slot) = self.signals.get_mut(id.0) else {
            return Vec::new();
        };
        slot.value = value;
        slot.subscribers.clone()
    }

    /// Enqueue effects without flushing (flushing is done outside the borrow).
    pub(crate) fn enqueue_effects(&mut self, ids: Vec<EffectId>) {
        for eid in ids {
            if !self.pending_effects.contains(&eid) {
                self.pending_effects.push(eid);
            }
        }
    }

    // ── Scopes ───────────────────────────────────────────────────────

    /// Create a new scope, optionally nested under the current scope.
    pub(crate) fn create_scope_raw(&mut self) -> ScopeId {
        let parent = self.current_scope;
        let serial = self.next_serial();
        let id = ScopeId(self.scopes.insert(
            serial,
            ScopeSlot {
                effects: Vec::new(),
                children: Vec::new(),
                parent,
                cleanups: Vec::new(),
                contexts: Vec::new(),
            },
        ));
        if let Some(parent) = parent.and_then(|parent| self.scopes.get_mut(parent.0)) {
            parent.children.push(id);
        }
        id
    }

    /// Store an effect in the current scope and return its id.
    pub(crate) fn create_effect_raw(
        &mut self,
        f: Rc<dyn Fn()>,
        document: Option<Weak<DocumentInner>>,
    ) -> EffectId {
        let scope = self.current_scope;
        let serial = self.next_serial();
        let id = EffectId(self.effects.insert(
            serial,
            EffectSlot {
                f,
                dependencies: Vec::new(),
                scope,
                active: true,
                document,
            },
        ));
        if let Some(scope) = scope.and_then(|scope| self.scopes.get_mut(scope.0)) {
            scope.effects.push(id);
        }
        id
    }

    /// The current scope's slot, if there is a current scope.
    pub(crate) fn current_scope_slot(&mut self) -> Option<&mut ScopeSlot> {
        let id = self.current_scope?;
        self.scopes.get_mut(id.0)
    }

    /// The value of a type provided by the nearest enclosing scope.
    pub(crate) fn find_context(&self, key: TypeId) -> Option<Rc<dyn Any>> {
        let mut scope = self.current_scope;
        while let Some(slot) = scope.and_then(|id| self.scopes.get(id.0)) {
            if let Some((_, value)) = slot.contexts.iter().find(|(id, _)| *id == key) {
                return Some(Rc::clone(value));
            }
            scope = slot.parent;
        }
        None
    }

    /// Dispose a scope and unlink it from its parent. The values its scopes
    /// provided are returned, so the caller drops them after the runtime
    /// borrow ends.
    pub(crate) fn dispose_scope_raw(&mut self, id: ScopeId) -> Vec<Rc<dyn Any>> {
        let parent = self.scopes.get(id.0).and_then(|slot| slot.parent);
        if let Some(parent) = parent.and_then(|parent| self.scopes.get_mut(parent.0)) {
            parent.children.retain(|child| *child != id);
        }
        let mut released = Vec::new();
        self.dispose_scope_tree(id, &mut released);
        released
    }

    /// Dispose a scope: deactivate effects, run cleanups, recurse into children.
    fn dispose_scope_tree(&mut self, id: ScopeId, released: &mut Vec<Rc<dyn Any>>) {
        let Some(slot) = self.scopes.get(id.0) else {
            return;
        };
        let children = slot.children.clone();
        let effect_ids = slot.effects.clone();

        for child in children {
            self.dispose_scope_tree(child, released);
        }

        for eid in &effect_ids {
            let Some(effect) = self.effects.remove(eid.0) else {
                continue;
            };
            for source in effect.dependencies {
                if let Some(slot) = self.signals.get_mut(source.0) {
                    slot.subscribers.retain(|e| e != eid);
                }
            }
        }

        self.pending_effects.retain(|e| !effect_ids.contains(e));

        let cleanups: Vec<Box<dyn FnOnce()>> = self
            .scopes
            .get_mut(id.0)
            .map(|slot| std::mem::take(&mut slot.cleanups))
            .unwrap_or_default();
        for cleanup in cleanups {
            cleanup();
        }

        if let Some(scope) = self.scopes.remove(id.0) {
            released.extend(scope.contexts.into_iter().map(|(_, value)| value));
        }
    }
}

// ─── Standalone helpers (borrow-safe) ────────────────────────────────

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

/// Flush all pending effects. Each effect is run outside any `RefCell` borrow
/// so its closure can freely read/write signals.
/// The reactive scope new effects and cleanups belong to, if any.
#[cfg(feature = "async")]
pub(crate) fn current_scope() -> Option<ScopeId> {
    RUNTIME.with(|rt| rt.borrow().current_scope)
}

/// Whether `id` still names a live signal.
#[cfg(feature = "async")]
pub(crate) fn signal_exists(id: SignalId) -> bool {
    RUNTIME.with(|rt| rt.borrow().signals.get(id.0).is_some())
}

/// Run `f` outside any effect, so the signals it reads gain no subscriber.
/// The running effect is restored afterwards, also when `f` panics.
pub(crate) fn untracked<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(Option<EffectId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let effect = self.0.take();
            RUNTIME.with(|rt| rt.borrow_mut().current_effect = effect);
        }
    }
    let _restore = Restore(RUNTIME.with(|rt| rt.borrow_mut().current_effect.take()));
    f()
}

pub(crate) fn flush_pending() {
    loop {
        let next = RUNTIME.with(|rt| {
            let mut rt = rt.borrow_mut();
            if rt.batch_depth > 0 {
                return None; // still inside a batch
            }
            if rt.pending_effects.is_empty() {
                return None;
            }
            // Take the first pending effect
            Some(rt.pending_effects.remove(0))
        });

        match next {
            Some(eid) => run_effect_standalone(eid),
            None => break,
        }
    }
}

/// Run a single effect outside any `&mut Runtime` borrow.
///
/// An effect created while a document was current runs with that document
/// current again. If that document has been dropped, the effect is stopped
/// instead: it is marked inactive, keeps no dependencies, and its closure is
/// dropped.
pub(crate) fn run_effect_standalone(id: EffectId) {
    // 1. Check active, clear old deps and find the effect's document.
    let document = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let effect = rt.effects.get_mut(id.0)?;
        if !effect.active {
            return None;
        }
        let document = effect.document.clone();
        for source in std::mem::take(&mut effect.dependencies) {
            if let Some(slot) = rt.signals.get_mut(source.0) {
                slot.subscribers.retain(|e| *e != id);
            }
        }
        Some(document)
    });

    let Some(document) = document else {
        return;
    };
    let document = match document {
        None => None,
        Some(weak) => match weak.upgrade() {
            Some(inner) => Some(Document { inner }),
            None => {
                stop_effect(id);
                return;
            }
        },
    };

    // 2. Set current_effect and the effect's own scope, save the previous ones.
    // A re-run sees the scope that created the effect, so scopes and effects
    // it creates are owned there and `use_context` finds that scope's values.
    let Some((f, prev_effect, prev_scope)) = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let effect = rt.effects.get(id.0)?;
        let (f, scope) = (effect.f.clone(), effect.scope);
        let previous = (f, rt.current_effect, rt.current_scope);
        rt.current_effect = Some(id);
        rt.current_scope = scope;
        Some(previous)
    }) else {
        return;
    };

    // 3. Call it. This run owns a share of the closure, so it stays alive
    // until the run ends, whatever happens to the effect.
    match &document {
        Some(document) => crate::context::with_document(document, || f()),
        None => f(),
    }

    // 4. Restore the previous effect and scope.
    RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.current_effect = prev_effect;
        rt.current_scope = prev_scope;
    });
}

/// Stop an effect whose document is gone. Its closure is dropped after the
/// runtime borrow ends, since dropping it may release signals or scopes.
fn stop_effect(id: EffectId) {
    let closure = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let effect = rt.effects.get_mut(id.0)?;
        effect.active = false;
        effect.document = None;
        Some(std::mem::replace(&mut effect.f, Rc::new(|| {})))
    });
    drop(closure);
}

/// How many signals, effects and scopes are alive on this thread. For tests
/// that look for leaks; not a stable API.
#[doc(hidden)]
pub fn live_counts() -> (usize, usize, usize) {
    RUNTIME.with(|rt| {
        let rt = rt.borrow();
        (rt.signals.len(), rt.effects.len(), rt.scopes.len())
    })
}

/// Reset the entire runtime (useful for test isolation).
#[cfg(test)]
pub(crate) fn reset_runtime() {
    RUNTIME.with(|rt| {
        let last_serial = rt.borrow().last_serial;
        *rt.borrow_mut() = Runtime {
            last_serial,
            ..Runtime::new()
        };
    });
}

//! Core reactive runtime — thread-local generational arena for signals, effects, and scopes.
//!
//! All public mutation flows through standalone functions that borrow/release
//! the `RefCell<Runtime>` in small, non-overlapping windows so that effect
//! closures can re-borrow the runtime for signal reads and writes.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::document::DocumentInner;
use crate::Document;

/// A generational index into the signal arena. `Copy` for ergonomic use.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SignalId {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}

/// Internal storage slot for a single signal.
pub(crate) struct SignalSlot {
    pub(crate) value: Box<dyn Any>,
    pub(crate) generation: u32,
    pub(crate) subscribers: Vec<EffectId>,
}

/// A handle to an effect in the runtime.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EffectId(pub(crate) u32);

/// Internal storage slot for a single effect.
pub(crate) struct EffectSlot {
    pub(crate) f: Box<dyn Fn()>,
    pub(crate) dependencies: Vec<SignalId>,
    pub(crate) scope: Option<ScopeId>,
    pub(crate) active: bool,
    /// The document that was current when the effect was created. Every run
    /// makes it current again, so `current_document()` works in a re-run. It
    /// is weak: an effect never keeps its document alive, and once the
    /// document is gone the effect stops.
    pub(crate) document: Option<Weak<DocumentInner>>,
}

/// A handle to a reactive scope.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ScopeId(pub(crate) u32);

/// Internal storage slot for a scope.
#[allow(dead_code)] // `parent` and `active` retained for future introspection
pub(crate) struct ScopeSlot {
    pub(crate) effects: Vec<EffectId>,
    pub(crate) children: Vec<ScopeId>,
    pub(crate) parent: Option<ScopeId>,
    pub(crate) cleanups: Vec<Box<dyn FnOnce()>>,
    pub(crate) active: bool,
    /// Values given to `provide_context` in this scope, one per type.
    pub(crate) contexts: Vec<(TypeId, Rc<dyn Any>)>,
}

/// The thread-local reactive runtime.
pub struct Runtime {
    pub(crate) signals: Vec<Option<SignalSlot>>,
    pub(crate) free_signals: Vec<u32>,
    pub(crate) effects: Vec<Option<EffectSlot>>,
    pub(crate) free_effects: Vec<u32>,
    pub(crate) scopes: Vec<Option<ScopeSlot>>,
    pub(crate) free_scopes: Vec<u32>,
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
            signals: Vec::new(),
            free_signals: Vec::new(),
            effects: Vec::new(),
            free_effects: Vec::new(),
            scopes: Vec::new(),
            free_scopes: Vec::new(),
            current_effect: None,
            current_scope: None,
            batch_depth: 0,
            pending_effects: Vec::new(),
        }
    }

    // ── Signals ──────────────────────────────────────────────────────

    /// Allocate a new signal slot, return its generational id.
    pub(crate) fn create_signal_raw(&mut self, value: Box<dyn Any>) -> SignalId {
        if let Some(index) = self.free_signals.pop() {
            let idx = index as usize;
            let gen = match &self.signals[idx] {
                Some(slot) => slot.generation + 1,
                None => 1,
            };
            self.signals[idx] = Some(SignalSlot {
                value,
                generation: gen,
                subscribers: Vec::new(),
            });
            SignalId {
                index,
                generation: gen,
            }
        } else {
            let index = self.signals.len() as u32;
            self.signals.push(Some(SignalSlot {
                value,
                generation: 0,
                subscribers: Vec::new(),
            }));
            SignalId {
                index,
                generation: 0,
            }
        }
    }

    /// Track the read (if inside an effect) and clone the typed value.
    pub(crate) fn get_signal_value_cloned<T: Clone + 'static>(
        &mut self,
        id: SignalId,
    ) -> Option<T> {
        let slot = self.signals.get(id.index as usize)?.as_ref()?;
        if slot.generation != id.generation {
            return None;
        }

        // Dependency tracking
        if let Some(eff_id) = self.current_effect {
            let slot = self.signals[id.index as usize].as_mut().unwrap();
            if !slot.subscribers.contains(&eff_id) {
                slot.subscribers.push(eff_id);
            }
            if let Some(eff_slot) = self.effects[eff_id.0 as usize].as_mut() {
                if !eff_slot.dependencies.contains(&id) {
                    eff_slot.dependencies.push(id);
                }
            }
        }

        let slot = self.signals[id.index as usize].as_ref().unwrap();
        Some(
            slot.value
                .downcast_ref::<T>()
                .expect("signal type mismatch")
                .clone(),
        )
    }

    /// Overwrite value. Returns the list of subscriber effect ids to schedule.
    pub(crate) fn set_signal_value(&mut self, id: SignalId, value: Box<dyn Any>) -> Vec<EffectId> {
        let slot = match self.signals.get_mut(id.index as usize) {
            Some(Some(s)) if s.generation == id.generation => s,
            _ => return Vec::new(),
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
        let id = if let Some(index) = self.free_scopes.pop() {
            self.scopes[index as usize] = Some(ScopeSlot {
                effects: Vec::new(),
                children: Vec::new(),
                parent,
                cleanups: Vec::new(),
                active: true,
                contexts: Vec::new(),
            });
            ScopeId(index)
        } else {
            let index = self.scopes.len() as u32;
            self.scopes.push(Some(ScopeSlot {
                effects: Vec::new(),
                children: Vec::new(),
                parent,
                cleanups: Vec::new(),
                active: true,
                contexts: Vec::new(),
            }));
            ScopeId(index)
        };

        if let Some(parent_id) = parent {
            if let Some(Some(parent_slot)) = self.scopes.get_mut(parent_id.0 as usize) {
                parent_slot.children.push(id);
            }
        }
        id
    }

    /// Dispose a scope and unlink it from its parent. The values its scopes
    /// provided are returned, so the caller drops them after the runtime
    /// borrow ends.
    pub(crate) fn dispose_scope_raw(&mut self, id: ScopeId) -> Vec<Rc<dyn Any>> {
        // A disposed index is reused, so the parent must forget it: otherwise
        // disposing the parent later would dispose whichever scope reuses it.
        let parent = self
            .scopes
            .get(id.0 as usize)
            .and_then(|s| s.as_ref())
            .and_then(|s| s.parent);
        if let Some(Some(parent)) = parent.and_then(|parent| self.scopes.get_mut(parent.0 as usize))
        {
            parent.children.retain(|child| *child != id);
        }
        let mut released = Vec::new();
        self.dispose_scope_tree(id, &mut released);
        released
    }

    /// Dispose a scope: deactivate effects, run cleanups, recurse into children.
    fn dispose_scope_tree(&mut self, id: ScopeId, released: &mut Vec<Rc<dyn Any>>) {
        let children: Vec<ScopeId> = self
            .scopes
            .get(id.0 as usize)
            .and_then(|s| s.as_ref())
            .map(|s| s.children.clone())
            .unwrap_or_default();

        for child in children {
            self.dispose_scope_tree(child, released);
        }

        let effect_ids: Vec<EffectId> = self
            .scopes
            .get(id.0 as usize)
            .and_then(|s| s.as_ref())
            .map(|s| s.effects.clone())
            .unwrap_or_default();

        for eid in &effect_ids {
            if let Some(Some(eff)) = self.effects.get_mut(eid.0 as usize) {
                eff.active = false;
                let deps = std::mem::take(&mut eff.dependencies);
                for sig_id in deps {
                    if let Some(Some(sig)) = self.signals.get_mut(sig_id.index as usize) {
                        if sig.generation == sig_id.generation {
                            sig.subscribers.retain(|e| e != eid);
                        }
                    }
                }
            }
            if let Some(slot) = self.effects.get_mut(eid.0 as usize) {
                *slot = None;
                self.free_effects.push(eid.0);
            }
        }

        self.pending_effects.retain(|e| !effect_ids.contains(e));

        let cleanups: Vec<Box<dyn FnOnce()>> = self
            .scopes
            .get_mut(id.0 as usize)
            .and_then(|s| s.as_mut())
            .map(|s| std::mem::take(&mut s.cleanups))
            .unwrap_or_default();
        for cleanup in cleanups {
            cleanup();
        }

        if let Some(slot) = self.scopes.get_mut(id.0 as usize) {
            if let Some(scope) = slot.take() {
                released.extend(scope.contexts.into_iter().map(|(_, value)| value));
                self.free_scopes.push(id.0);
            }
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
    RUNTIME.with(|rt| {
        rt.borrow()
            .signals
            .get(id.index as usize)
            .and_then(Option::as_ref)
            .is_some_and(|slot| slot.generation == id.generation)
    })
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
        let Some(Some(effect)) = rt.effects.get(id.0 as usize) else {
            return None;
        };
        if !effect.active {
            return None;
        }
        let old_deps = effect.dependencies.clone();
        let document = effect.document.clone();

        for sig_id in &old_deps {
            if let Some(Some(slot)) = rt.signals.get_mut(sig_id.index as usize) {
                if slot.generation == sig_id.generation {
                    slot.subscribers.retain(|e| *e != id);
                }
            }
        }
        if let Some(Some(eff)) = rt.effects.get_mut(id.0 as usize) {
            eff.dependencies.clear();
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
    let (prev_effect, prev_scope) = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let prev = (rt.current_effect, rt.current_scope);
        let scope = rt.effects[id.0 as usize].as_ref().and_then(|e| e.scope);
        rt.current_effect = Some(id);
        rt.current_scope = scope;
        prev
    });

    // 3. Extract function pointer and call it.
    let f_ptr: *const dyn Fn() = RUNTIME.with(|rt| {
        let rt = rt.borrow();
        let eff = rt.effects[id.0 as usize].as_ref().unwrap();
        &*eff.f as *const dyn Fn()
    });

    // SAFETY: Single-threaded (thread-local), function object lives in the
    // arena and is not freed during execution, RefCell borrow is released.
    let run = || unsafe { (*f_ptr)() };
    match &document {
        Some(document) => crate::context::with_document(document, run),
        None => run(),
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
        let effect = rt.effects.get_mut(id.0 as usize)?.as_mut()?;
        effect.active = false;
        effect.document = None;
        Some(std::mem::replace(&mut effect.f, Box::new(|| {})))
    });
    drop(closure);
}

/// Stop an effect that read no signal, so nothing can run it again.
pub(crate) fn stop_effect_without_dependencies(id: EffectId) {
    let unused = RUNTIME.with(|rt| {
        rt.borrow()
            .effects
            .get(id.0 as usize)
            .and_then(Option::as_ref)
            .is_some_and(|effect| effect.active && effect.dependencies.is_empty())
    });
    if unused {
        stop_effect(id);
    }
}

/// Reset the entire runtime (useful for test isolation).
#[cfg(test)]
pub(crate) fn reset_runtime() {
    RUNTIME.with(|rt| {
        *rt.borrow_mut() = Runtime::new();
    });
}

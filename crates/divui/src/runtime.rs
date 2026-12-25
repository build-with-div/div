//! Core reactive runtime: a thread-local store of signals, effects and the
//! scopes that own them.
//!
//! Three rules hold throughout this module.
//!
//! - **No user code runs while the runtime is borrowed.** User code is every
//!   effect, cleanup and `update` closure, and also the `Clone` and `Drop` of values and of captured data. `with_runtime`
//!   is the only borrow; whatever it removes, it returns, and the caller
//!   drops it.
//! - **Effects are queued, not recursed.** A write marks the effects
//!   that depend on it and queues them. The outermost `deferred`
//!   runs the queue in rounds, each in creation order. An effect never runs
//!   before an effect it was created in, if that has to run too.
//! - **A panic in user code is caught, the state is restored, and the panic
//!   goes on** to whoever caused the run.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe, Location};
use std::rc::{Rc, Weak};

use crate::document::DocumentInner;
use crate::Document;

mod arena;
use arena::{Arena, Key};

/// How often one effect may run while the runtime works through the
/// consequences of one change. An effect that is still triggered after that
/// keeps triggering itself, directly or through others, and is stopped.
pub(crate) const RUN_LIMIT: u32 = 100;

/// Names a signal. Never reused, also after the signal is freed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SignalId(Key);

/// A handle to an effect in the runtime. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EffectId(Key);

/// A handle to a reactive scope. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ScopeId(Key);

/// Internal storage slot for a signal.
pub(crate) struct SignalSlot {
    /// `None` while [`Signal::update`](crate::Signal::update) has the value.
    /// Shared, so a reader can use it after the runtime borrow ends.
    value: Option<Rc<dyn Any>>,
    subscribers: BTreeSet<EffectId>,
}

/// Internal storage slot for an effect.
pub(crate) struct EffectSlot {
    /// Shared, so a run keeps the closure alive when the effect is disposed
    /// meanwhile. `None` once the effect has been stopped.
    f: Option<Rc<dyn Fn()>>,
    /// The signals the last run read, in the order it first read them.
    sources: Vec<SignalId>,
    /// The scope the effect was created in.
    scope: Option<ScopeId>,
    /// Something it read changed since it last ran.
    stale: bool,
    running: bool,
    /// The last round this ran in.
    round: u64,
    /// Runs during the flush numbered `counted_flush`.
    runs: u32,
    counted_flush: u64,
    /// The flush that stopped this effect for reaching [`RUN_LIMIT`].
    stopped_flush: u64,
    /// The document that was current when the effect was created. Every run
    /// makes it current again, so `current_document()` works in a re-run. It
    /// is weak: an effect never keeps its document alive, and once the
    /// document is gone the effect stops.
    document: Option<Weak<DocumentInner>>,
    created_at: &'static Location<'static>,
}

/// Internal storage slot for a scope.
#[derive(Default)]
pub(crate) struct ScopeSlot {
    effects: Vec<EffectId>,
    children: BTreeSet<ScopeId>,
    /// The effect whose run created the scope. It may dispose the scope when
    /// it runs again, so it has to run before the effects in the scope.
    effect: Option<EffectId>,
    parent: Option<ScopeId>,
    cleanups: VecDeque<Box<dyn FnOnce()>>,
    /// Its disposal has begun and its cleanups are running.
    disposing: bool,
    /// Values given to `provide_context` in this scope, one per type.
    pub(crate) contexts: Vec<(TypeId, Rc<dyn Any>)>,
}

/// The thread-local reactive runtime.
pub struct Runtime {
    last_serial: u64,
    signals: Arena<SignalSlot>,
    effects: Arena<EffectSlot>,
    scopes: Arena<ScopeSlot>,
    current_effect: Option<EffectId>,
    current_scope: Option<ScopeId>,
    /// How many [`deferred`] calls are running. Queued effects wait for the
    /// outermost one to end.
    holds: u32,
    /// Effects to run, by round, then in creation order. An entry whose effect
    /// has run by its turn is skipped.
    queue: BTreeSet<(u64, EffectId)>,
    /// The round being run. An effect triggered again after it ran waits for
    /// the next one, so many writes in one round trigger it once.
    round: u64,
    /// Changes when a flush begins and again when it ends.
    flush: u64,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::new());
}

/// Borrow the runtime for `f`, which must not run or drop user code. `None`
/// while the thread is ending and its runtime is already gone: a value
/// dropped then may still use the reactive functions.
pub(crate) fn with_runtime<R>(f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    RUNTIME.try_with(|rt| f(&mut rt.borrow_mut())).ok()
}

/// Why a signal's value is not available.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unavailable {
    /// Its scope was disposed.
    Gone,
    /// `Signal::update` has it.
    Updating,
    /// `Signal::with` or a clone is reading it, so it cannot be updated.
    Reading,
}

/// Everything a disposed scope owned, for the caller to drop.
#[derive(Default)]
struct Freed {
    effects: Vec<EffectSlot>,
    scopes: Vec<ScopeSlot>,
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
            holds: 0,
            queue: BTreeSet::new(),
            round: 1,
            flush: 1,
        }
    }

    fn next_serial(&mut self) -> u64 {
        self.last_serial += 1;
        self.last_serial
    }

    // ── Signals ──────────────────────────────────────────────────────

    /// Store a signal.
    fn insert_signal(&mut self, value: Rc<dyn Any>) -> SignalId {
        let serial = self.next_serial();
        SignalId(self.signals.insert(
            serial,
            SignalSlot {
                value: Some(value),
                subscribers: BTreeSet::new(),
            },
        ))
    }

    /// Read a signal and subscribe the running effect, if any.
    fn read(&mut self, id: SignalId) -> Result<Rc<dyn Any>, Unavailable> {
        self.track(id);
        let slot = self.signals.get(id.0).ok_or(Unavailable::Gone)?;
        slot.value.clone().ok_or(Unavailable::Updating)
    }

    /// Subscribe the running effect, if any, to a signal.
    fn track(&mut self, id: SignalId) {
        let Some(reader) = self.current_effect else {
            return;
        };
        let (Some(slot), Some(effect)) =
            (self.signals.get_mut(id.0), self.effects.get_mut(reader.0))
        else {
            return;
        };
        if effect.f.is_some() && slot.subscribers.insert(reader) {
            effect.sources.push(id);
        }
    }

    /// Mark and queue the effects that read a changed signal.
    fn mark(&mut self, changed: SignalId) {
        let Some(slot) = self.signals.get(changed.0) else {
            return;
        };
        for id in &slot.subscribers {
            let Some(effect) = self.effects.get_mut(id.0) else {
                continue;
            };
            if effect.f.is_none() || effect.stopped_flush == self.flush || effect.stale {
                continue;
            }
            effect.stale = true;
            self.queue.insert((self.round.max(effect.round + 1), *id));
        }
    }

    // ── Effects ──────────────────────────────────────────────────────

    /// Whether an effect has to run.
    fn is_stale(&self, id: EffectId) -> bool {
        self.effects
            .get(id.0)
            .is_some_and(|effect| effect.f.is_some() && !effect.running && effect.stale)
    }

    /// The next effect to run: the first queued one, or the outermost effect
    /// it was created in that is stale too.
    fn next_queued(&mut self) -> Option<EffectId> {
        while let Some(entry) = self.queue.pop_first() {
            let (round, id) = entry;
            if !self.is_stale(id) {
                continue;
            }
            self.round = self.round.max(round);
            let mut owner = None;
            let mut scope = self.effects.get(id.0).and_then(|effect| effect.scope);
            while let Some(slot) = scope.and_then(|scope| self.scopes.get(scope.0)) {
                owner = slot.effect.filter(|id| self.is_stale(*id)).or(owner);
                scope = slot.parent;
            }
            if owner.is_some() {
                self.queue.insert(entry);
                return owner;
            }
            return Some(id);
        }
        None
    }

    /// Stop an effect for the rest of this flush if it reached
    /// [`RUN_LIMIT`], and describe it.
    fn stop_runaway(&mut self, id: EffectId) -> Option<Runaway> {
        let flush = self.flush;
        let effect = self.effects.get_mut(id.0)?;
        if effect.counted_flush != flush || effect.runs < RUN_LIMIT {
            return None;
        }
        effect.stopped_flush = flush;
        effect.stale = false;
        Some(Runaway {
            created_at: effect.created_at,
            document: effect.document.clone(),
        })
    }

    /// Forget what an effect read.
    fn unsubscribe(&mut self, id: EffectId) {
        let Some(effect) = self.effects.get_mut(id.0) else {
            return;
        };
        for source in std::mem::take(&mut effect.sources) {
            if let Some(slot) = self.signals.get_mut(source.0) {
                slot.subscribers.remove(&id);
            }
        }
    }

    /// Prepare an effect for its next run and return its document.
    fn begin_run(&mut self, id: EffectId) -> Option<Option<Weak<DocumentInner>>> {
        self.unsubscribe(id);
        let flush = self.flush;
        let effect = self.effects.get_mut(id.0)?;
        effect.f.as_ref()?;
        effect.stale = false;
        effect.round = self.round;
        if effect.counted_flush != flush {
            effect.counted_flush = flush;
            effect.runs = 0;
        }
        effect.runs += 1;
        Some(effect.document.clone())
    }

    /// Mark an effect as running and return its closure and scope.
    fn enter_run(&mut self, id: EffectId) -> Option<(Rc<dyn Fn()>, Option<ScopeId>)> {
        let effect = self.effects.get_mut(id.0)?;
        let run = (effect.f.clone()?, effect.scope);
        effect.running = true;
        Some(run)
    }

    /// Finish a run.
    fn leave_run(&mut self, id: EffectId) {
        if let Some(effect) = self.effects.get_mut(id.0) {
            effect.running = false;
        }
    }

    // ── Scopes ───────────────────────────────────────────────────────

    fn insert_scope(&mut self, parent: Option<ScopeId>, effect: Option<EffectId>) -> ScopeId {
        let serial = self.next_serial();
        ScopeId(self.scopes.insert(
            serial,
            ScopeSlot {
                parent,
                effect,
                ..ScopeSlot::default()
            },
        ))
    }

    /// The scope that owns what is created now. If the running code has
    /// disposed the scope it runs in, that is a scope of its own, which ends
    /// when the code does; see [`enter`].
    fn live_current_scope(&mut self) -> Option<ScopeId> {
        let current = self.current_scope?;
        if self.scopes.get(current.0).is_none() {
            self.current_scope = Some(self.insert_scope(None, None));
        }
        self.current_scope
    }

    /// The current scope's slot, if there is a current scope.
    pub(crate) fn current_scope_slot(&mut self) -> Option<&mut ScopeSlot> {
        let id = self.live_current_scope()?;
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

    /// A scope and all scopes in it: children before their parent, and
    /// siblings in creation order.
    fn scope_tree(&self, root: ScopeId) -> Vec<ScopeId> {
        let mut order = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(slot) = self.scopes.get(id.0) else {
                continue;
            };
            order.push(id);
            stack.extend(&slot.children);
        }
        order.reverse();
        order
    }

    /// Begin to dispose a scope: unlink it from its parent. `false` if it is
    /// gone or its disposal has already begun.
    fn begin_dispose(&mut self, id: ScopeId) -> bool {
        let Some(slot) = self.scopes.get(id.0).filter(|slot| !slot.disposing) else {
            return false;
        };
        if let Some(parent) = slot.parent.and_then(|id| self.scopes.get_mut(id.0)) {
            parent.children.remove(&id);
        }
        true
    }

    /// Stop the effects of a scope tree. Returns the tree and the closures,
    /// for the caller to drop.
    fn stop_tree(&mut self, root: ScopeId) -> (Vec<ScopeId>, Vec<Rc<dyn Fn()>>) {
        let tree = self.scope_tree(root);
        let mut closures = Vec::new();
        for id in &tree {
            let Some(slot) = self.scopes.get_mut(id.0) else {
                continue;
            };
            slot.disposing = true;
            for id in slot.effects.clone() {
                let Some(effect) = self.effects.get_mut(id.0) else {
                    continue;
                };
                closures.extend(effect.f.take());
                self.unsubscribe(id);
            }
        }
        (tree, closures)
    }

    /// Free a scope tree and everything it owns.
    fn free_tree(&mut self, root: ScopeId) -> Freed {
        let mut freed = Freed::default();
        for id in self.scope_tree(root) {
            let Some(scope) = self.scopes.remove(id.0) else {
                continue;
            };
            for id in &scope.effects {
                freed.effects.extend(self.effects.remove(id.0));
            }
            freed.scopes.push(scope);
        }
        freed
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Standalone helpers: these run user code, outside any borrow ─────

/// Runs several pieces of user code and keeps the first panic, so that one
/// panicking does not keep the others from running.
#[derive(Default)]
struct FirstPanic(Option<Box<dyn Any + Send>>);

impl FirstPanic {
    fn run(&mut self, f: impl FnOnce()) {
        self.keep(catch_unwind(AssertUnwindSafe(f)));
    }

    fn keep(&mut self, result: std::thread::Result<()>) {
        if let Err(panic) = result {
            self.0.get_or_insert(panic);
        }
    }

    /// Continue the first panic, if there was one.
    fn resume(self) {
        if let Some(panic) = self.0 {
            resume_unwind(panic);
        }
    }
}

/// Run `f` while queued effects wait, then run them unless this call is
/// nested in another. They also run when `f` panics: the writes it made stay.
pub(crate) fn deferred<R>(f: impl FnOnce() -> R) -> R {
    with_runtime(|rt| rt.holds += 1);
    let result = catch_unwind(AssertUnwindSafe(f));
    with_runtime(|rt| rt.holds -= 1);
    let flushed = catch_unwind(AssertUnwindSafe(flush));
    match (result, flushed) {
        (Ok(value), Ok(())) => value,
        (Err(panic), _) | (Ok(_), Err(panic)) => resume_unwind(panic),
    }
}

/// Run queued effects until none is left. An effect that panics does not
/// keep the others from running.
fn flush() {
    let begun = with_runtime(|rt| {
        let begin = rt.holds == 0 && !rt.queue.is_empty();
        if begin {
            rt.holds = 1;
            rt.flush += 1;
        }
        begin
    });
    if begun != Some(true) {
        return;
    }
    let mut panics = FirstPanic::default();
    while let Some(id) = with_runtime(Runtime::next_queued).flatten() {
        panics.run(|| {
            match with_runtime(|rt| rt.stop_runaway(id)).flatten() {
                Some(runaway) => runaway.report(),
                None => run_effect(id),
            }
        });
    }
    with_runtime(|rt| {
        rt.holds = 0;
        rt.flush += 1;
        rt.round += 1;
    });
    panics.resume();
}

/// An effect that was stopped because it kept triggering itself.
struct Runaway {
    created_at: &'static Location<'static>,
    document: Option<Weak<DocumentInner>>,
}

impl Runaway {
    /// Report the error to the effect's document, or on standard error.
    fn report(self) {
        let message = format!(
            "the effect created at {} kept triggering itself: it ran {RUN_LIMIT} times for one \
             change and was stopped. Something it reads is written by itself or by an effect it \
             triggers. It runs again when a signal it read changes later.",
            self.created_at
        );
        match self.document.and_then(|document| document.upgrade()) {
            Some(inner) => {
                let document = Document { inner };
                if let Err(panic) = enter(None, None, || document.report_error(&message)) {
                    resume_unwind(panic);
                }
            }
            None => eprintln!("div: {message}"),
        }
    }
}

/// Run `f` with the given current effect and scope, and restore the previous
/// ones, also when `f` panics.
///
/// If `f` disposes `scope` and creates something afterwards, that belongs to
/// a scope made for it ([`Runtime::live_current_scope`]), disposed here.
fn enter<R>(
    effect: Option<EffectId>,
    scope: Option<ScopeId>,
    f: impl FnOnce() -> R,
) -> std::thread::Result<R> {
    let previous = with_runtime(|rt| {
        (
            std::mem::replace(&mut rt.current_effect, effect),
            std::mem::replace(&mut rt.current_scope, scope),
        )
    });
    let result = catch_unwind(AssertUnwindSafe(f));
    let last = previous.and_then(|(effect, scope)| {
        with_runtime(|rt| {
            rt.current_effect = effect;
            std::mem::replace(&mut rt.current_scope, scope)
        })?
    });
    if let Some(late) = last.filter(|last| Some(*last) != scope) {
        let disposed = catch_unwind(|| dispose(late));
        if let (Ok(_), Err(panic)) = (&result, disposed) {
            return Err(panic);
        }
    }
    result
}

/// Run an effect outside any borrow of the runtime, in the scope that created
/// it.
///
/// An effect created while a document was current runs with that document
/// current again. If that document has been dropped, the effect is stopped
/// and its closure dropped.
fn run_effect(id: EffectId) {
    let Some(document) = with_runtime(|rt| rt.begin_run(id)).flatten() else {
        return;
    };
    let had_document = document.is_some();
    let document = document
        .and_then(|document| document.upgrade())
        .map(|inner| Document { inner });
    if had_document && document.is_none() {
        free_effect(id);
        return;
    }
    let Some((f, scope)) = with_runtime(|rt| rt.enter_run(id)).flatten() else {
        return;
    };
    let result = enter(Some(id), scope, || match &document {
        Some(document) => crate::context::with_document(document, || f()),
        None => f(),
    });
    with_runtime(|rt| rt.leave_run(id));
    let mut panics = FirstPanic::default();
    panics.keep(result);
    // These may be the last references, if the run disposed the effect or
    // dropped the document.
    panics.run(|| drop(f));
    panics.run(|| drop(document));
    panics.resume();
}

/// Remove one effect without disposing the scope that owns it.
fn free_effect(id: EffectId) {
    let effect = with_runtime(|rt| {
        rt.unsubscribe(id);
        rt.effects.remove(id.0)
    });
    drop(effect);
}

/// Create an effect in the current scope and run it once. If that run panics,
/// the effect is removed.
pub(crate) fn create_computation(f: Rc<dyn Fn()>, created_at: &'static Location<'static>) {
    let document = crate::context::current_document_weak();
    let Some(id) = with_runtime(|rt| {
        let scope = rt.live_current_scope();
        let serial = rt.next_serial();
        let id = EffectId(rt.effects.insert(
            serial,
            EffectSlot {
                f: Some(f),
                sources: Vec::new(),
                scope,
                stale: false,
                running: false,
                round: 0,
                runs: 0,
                counted_flush: 0,
                stopped_flush: 0,
                document,
                created_at,
            },
        ));
        if let Some(scope) = scope.and_then(|scope| rt.scopes.get_mut(scope.0)) {
            scope.effects.push(id);
        }
        id
    }) else {
        return;
    };
    deferred(|| {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| run_effect(id))) {
            let _ = catch_unwind(AssertUnwindSafe(|| free_effect(id)));
            resume_unwind(panic);
        }
    });
}

/// Run `f` outside any effect, so the signals it reads gain no subscriber.
/// The running effect is restored afterwards, also when `f` panics.
pub(crate) fn untracked<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(Option<EffectId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let effect = self.0.take();
            with_runtime(|rt| rt.current_effect = effect);
        }
    }
    let _restore = Restore(with_runtime(|rt| rt.current_effect.take()).flatten());
    f()
}

// ─── Signal values ───────────────────────────────────────────────────

/// Create a signal.
pub(crate) fn create_value(value: Rc<dyn Any>) -> SignalId {
    with_runtime(|rt| rt.insert_signal(value)).unwrap_or(SignalId(Key::DEAD))
}

/// Read a signal's value and subscribe the running effect to it.
pub(crate) fn read_value(id: SignalId) -> Result<Rc<dyn Any>, Unavailable> {
    with_runtime(|rt| rt.read(id)).unwrap_or(Err(Unavailable::Gone))
}

/// Replace a signal's value and queue its subscribers. A signal that is gone
/// drops the value.
pub(crate) fn set_value(id: SignalId, value: Rc<dyn Any>) -> Result<(), Unavailable> {
    deferred(|| {
        // Holds the old value after the exchange. Either is dropped here,
        // after the borrow and before the subscribers run.
        let mut value = Some(value);
        with_runtime(|rt| {
            let slot = rt.signals.get_mut(id.0).ok_or(Unavailable::Gone)?;
            if slot.value.is_none() {
                return Err(Unavailable::Updating);
            }
            value = std::mem::replace(&mut slot.value, value.take());
            rt.mark(id);
            Ok(())
        })
        .unwrap_or(Err(Unavailable::Gone))
    })
}

/// Change a signal's value in place and queue its subscribers. The value is
/// out of the runtime while `f` runs and is put back also when `f` panics.
pub(crate) fn update_value<T: 'static>(
    id: SignalId,
    f: impl FnOnce(&mut T),
) -> Result<(), Unavailable> {
    deferred(|| {
        let mut value = with_runtime(|rt| {
            let slot = rt.signals.get_mut(id.0).ok_or(Unavailable::Gone)?;
            let shared = slot.value.as_ref().ok_or(Unavailable::Updating)?;
            if Rc::strong_count(shared) > 1 {
                return Err(Unavailable::Reading);
            }
            slot.value.take().ok_or(Unavailable::Updating)
        })
        .unwrap_or(Err(Unavailable::Gone))?;
        let result = catch_unwind(AssertUnwindSafe(|| {
            f(Rc::get_mut(&mut value)
                .and_then(|value| value.downcast_mut())
                .expect("the runtime held the only reference to a value of the signal's type"));
        }));
        let mut value = Some(value);
        with_runtime(|rt| {
            // `f` may have disposed the signal.
            if let Some(slot) = rt.signals.get_mut(id.0) {
                slot.value = value.take();
                rt.mark(id);
            }
        });
        drop(value);
        if let Err(panic) = result {
            resume_unwind(panic);
        }
        Ok(())
    })
}

// ─── Scopes ──────────────────────────────────────────────────────────

/// The reactive scope new effects and cleanups belong to, if any.
pub(crate) fn current_scope() -> Option<ScopeId> {
    with_runtime(Runtime::live_current_scope).flatten()
}

/// Create a scope inside `parent`, or inside the current scope if `parent`
/// is gone, and run `f` in it. If `f` panics, the scope is disposed.
pub(crate) fn create_scope_in(parent: Option<ScopeId>, f: impl FnOnce()) -> ScopeId {
    let Some(id) = with_runtime(|rt| {
        let parent = match parent {
            Some(parent) if rt.scopes.get(parent.0).is_none() => rt.live_current_scope(),
            parent => parent,
        };
        let id = rt.insert_scope(parent, rt.current_effect);
        if let Some(parent) = parent.and_then(|parent| rt.scopes.get_mut(parent.0)) {
            parent.children.insert(id);
        }
        id
    }) else {
        f();
        return ScopeId(Key::DEAD);
    };
    let effect = with_runtime(|rt| rt.current_effect).flatten();
    if let Err(panic) = enter(effect, Some(id), f) {
        let _ = catch_unwind(|| dispose(id));
        resume_unwind(panic);
    }
    id
}

/// Dispose a scope and everything in it. In this order:
///
/// 1. all its effects are stopped and their closures dropped;
/// 2. the cleanups run, children before parents, with no current scope and
///    no current effect;
/// 3. context values are dropped.
///
/// A panic does not cut this short; the first one continues at the end.
pub(crate) fn dispose(id: ScopeId) {
    if with_runtime(|rt| rt.begin_dispose(id)) != Some(true) {
        return;
    }
    deferred(|| {
        let mut panics = FirstPanic::default();
        let Some((tree, closures)) = with_runtime(|rt| rt.stop_tree(id)) else {
            return;
        };
        for closure in closures {
            panics.run(|| drop(closure));
        }
        for scope in tree {
            while let Some(cleanup) =
                with_runtime(|rt| rt.scopes.get_mut(scope.0)?.cleanups.pop_front()).flatten()
            {
                panics.keep(enter(None, None, cleanup));
            }
        }
        let freed = with_runtime(|rt| rt.free_tree(id)).unwrap_or_default();
        for effect in freed.effects {
            panics.run(|| drop(effect));
        }
        for scope in freed.scopes {
            panics.run(|| drop(scope));
        }
        panics.resume();
    });
}

/// Run `f` when the current scope is disposed. Without a current scope `f` is
/// never run and never dropped.
pub(crate) fn add_cleanup(f: Box<dyn FnOnce()>) {
    let mut cleanup = Some(f);
    with_runtime(|rt| {
        if let Some(scope) = rt.current_scope_slot() {
            scope.cleanups.extend(cleanup.take());
        }
    });
    std::mem::forget(cleanup);
}

// ─── Tests and diagnostics ───────────────────────────────────────────

/// How many signals, effects and scopes are alive on this thread. For tests that look for leaks; not a stable API.
#[doc(hidden)]
pub fn live_counts() -> (usize, usize, usize) {
    with_runtime(|rt| (rt.signals.len(), rt.effects.len(), rt.scopes.len())).unwrap_or_default()
}

/// Reset the entire runtime (useful for test isolation).
#[cfg(test)]
pub(crate) fn reset_runtime() {
    let old = with_runtime(|rt| {
        let last_serial = rt.last_serial;
        std::mem::replace(
            rt,
            Runtime {
                last_serial,
                ..Runtime::new()
            },
        )
    });
    drop(old);
}

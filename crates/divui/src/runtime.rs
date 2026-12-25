//! Core reactive runtime: a thread-local store of signals, effects, memos and
//! the scopes that own them.
//!
//! Three rules hold throughout this module.
//!
//! - **No user code runs while the runtime is borrowed.** User code is every
//!   effect, memo, cleanup and `update` closure, and also the `Clone`,
//!   `PartialEq` and `Drop` of values and of captured data. `with_runtime`
//!   is the only borrow; whatever it removes, it returns, and the caller
//!   drops it.
//! - **Effects are queued, not recursed.** A write marks the effects and
//!   memos that depend on it and queues them. The outermost `deferred`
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
///
/// Every effect may make a memo compute again each time it runs, so a memo's
/// limit is this times the number of live effects. Only a memo that causes
/// its own changes reaches it.
pub(crate) const RUN_LIMIT: u32 = 100;

/// How many effects and memos may run inside each other before a memo's stale
/// sources are computed ahead of it (see [`Runtime::next_step`]).
const NESTING_LIMIT: u32 = 32;

/// Names a signal or memo. Never reused, also after the signal is freed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SignalId(Key);

/// A handle to an effect in the runtime. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EffectId(Key);

/// A handle to a reactive scope. Ids sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ScopeId(Key);

/// Internal storage slot for a signal, or for the value of a memo.
pub(crate) struct SignalSlot {
    /// `None` while [`Signal::update`](crate::Signal::update) has the value,
    /// and until a memo has computed its first one. Shared, so a reader can
    /// use it after the runtime borrow ends.
    value: Option<Rc<dyn Any>>,
    subscribers: BTreeSet<EffectId>,
    /// The computation that keeps this value up to date, for a memo.
    memo: Option<EffectId>,
}

/// Whether an effect or memo has to run again.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    /// Everything it read is unchanged.
    Clean,
    /// A memo it read may change: bring that memo up to date to find out.
    Check,
    /// Something it read changed.
    Dirty,
}

/// Internal storage slot for an effect or the computation of a memo.
pub(crate) struct EffectSlot {
    /// Shared, so a run keeps the closure alive when the effect is disposed
    /// meanwhile. `None` once the effect has been stopped.
    f: Option<Rc<dyn Fn()>>,
    /// The signals the last run read, in the order it first read them.
    sources: Vec<SignalId>,
    /// The scope the effect was created in.
    scope: Option<ScopeId>,
    /// The scope that owns what the last run created.
    run_scope: Option<ScopeId>,
    /// The signal this computes, for a memo.
    memo: Option<SignalId>,
    state: State,
    running: bool,
    /// The memo's last run panicked, so it has no current value: the next
    /// read computes it again.
    failed: bool,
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
    signals: Vec<SignalId>,
    /// Effects and memos.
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
    /// How many effects and memos are running, each inside the one before.
    nesting: u32,
    /// How many [`deferred`] calls are running. Queued effects wait for the
    /// outermost one to end.
    holds: u32,
    /// Effects to run, then memos (`true`) that no effect needed meanwhile;
    /// each by round, then in creation order. An entry whose effect is up to
    /// date by its turn is skipped.
    queue: BTreeSet<(bool, u64, EffectId)>,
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
    /// It is a memo that is being computed.
    Computing,
}

/// What [`Runtime::read`] found.
enum Read {
    Value(Rc<dyn Any>),
    /// The value of a memo that has to be brought up to date first.
    Stale(EffectId),
}

/// What [`settle`] does next for a computation.
enum Step {
    Done,
    Settle(EffectId),
    Run,
}

/// Everything a disposed scope owned, for the caller to drop.
#[derive(Default)]
struct Freed {
    effects: Vec<EffectSlot>,
    signals: Vec<SignalSlot>,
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
            nesting: 0,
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

    /// Store a signal, owned by the current scope.
    fn insert_signal(&mut self, value: Option<Rc<dyn Any>>) -> SignalId {
        let owner = self.live_current_scope();
        let serial = self.next_serial();
        let id = SignalId(self.signals.insert(
            serial,
            SignalSlot {
                value,
                subscribers: BTreeSet::new(),
                memo: None,
            },
        ));
        if let Some(scope) = owner.and_then(|scope| self.scopes.get_mut(scope.0)) {
            scope.signals.push(id);
        }
        id
    }

    /// Read a signal and subscribe the running effect, if any.
    fn read(&mut self, id: SignalId) -> Result<Read, Unavailable> {
        let slot = self.signals.get(id.0).ok_or(Unavailable::Gone)?;
        if let Some((memo, effect)) = slot
            .memo
            .and_then(|memo| Some((memo, self.effects.get(memo.0)?)))
        {
            if effect.running {
                return Err(Unavailable::Computing);
            }
            if effect.f.is_some() && (effect.failed || effect.state != State::Clean) {
                return Ok(Read::Stale(memo));
            }
        }
        self.read_stored(id).map(Read::Value)
    }

    /// Read a signal as it is and subscribe the running effect, if any.
    fn read_stored(&mut self, id: SignalId) -> Result<Rc<dyn Any>, Unavailable> {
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

    /// Mark and queue everything that depends on a changed signal: its own
    /// readers are dirty, and what reads those that are memos has to check.
    fn mark(&mut self, changed: SignalId) {
        let mut stack = vec![(changed, State::Dirty)];
        while let Some((signal, state)) = stack.pop() {
            let Some(slot) = self.signals.get(signal.0) else {
                continue;
            };
            for id in &slot.subscribers {
                let Some(effect) = self.effects.get_mut(id.0) else {
                    continue;
                };
                if effect.f.is_none() || effect.stopped_flush == self.flush {
                    continue;
                }
                let was = effect.state;
                effect.state = was.max(state);
                if was == State::Clean {
                    let round = self.round.max(effect.round + 1);
                    self.queue.insert((effect.memo.is_some(), round, *id));
                    stack.extend(effect.memo.map(|memo| (memo, State::Check)));
                }
            }
        }
    }

    // ── Effects ──────────────────────────────────────────────────────

    /// Whether an effect or memo has to be brought up to date.
    fn is_stale(&self, id: EffectId) -> bool {
        self.effects.get(id.0).is_some_and(|effect| {
            effect.f.is_some() && !effect.running && effect.state != State::Clean
        })
    }

    /// The next effect or memo to bring up to date: the first queued one, or
    /// the outermost effect it was created in that is stale too.
    fn next_queued(&mut self) -> Option<EffectId> {
        while let Some(entry) = self.queue.pop_first() {
            let (is_memo, round, id) = entry;
            if !self.is_stale(id) {
                continue;
            }
            if !is_memo {
                self.round = self.round.max(round);
            }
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

    /// Decide what bringing `id` up to date needs next. `next` is the first
    /// source not yet looked at.
    ///
    /// A dirty memo runs at once and pulls the memos it reads. A long chain of
    /// dirty memos would use up the stack that way, so beyond
    /// [`NESTING_LIMIT`] the stale memos that the last run read come first.
    fn next_step(&mut self, id: EffectId, next: &mut usize) -> Step {
        let Some(effect) = self.effects.get(id.0) else {
            return Step::Done;
        };
        if effect.f.is_none() || effect.running {
            return Step::Done;
        }
        let run = effect.failed || effect.state == State::Dirty;
        if run && self.nesting < NESTING_LIMIT {
            return Step::Run;
        }
        while let Some(source) = effect.sources.get(*next) {
            *next += 1;
            let memo = self.signals.get(source.0).and_then(|slot| slot.memo);
            if let Some(memo) = memo {
                if self.is_stale(memo) {
                    return Step::Settle(memo);
                }
            }
        }
        if run {
            return Step::Run;
        }
        if let Some(effect) = self.effects.get_mut(id.0) {
            effect.state = State::Clean;
        }
        Step::Done
    }

    /// Stop an effect or memo for the rest of this flush if it reached its
    /// limit (see [`RUN_LIMIT`]), and describe it.
    fn stop_runaway(&mut self, id: EffectId) -> Option<Runaway> {
        let flush = self.flush;
        let live = u32::try_from(self.effects.len()).unwrap_or(u32::MAX);
        let effect = self.effects.get_mut(id.0)?;
        let limit = match effect.memo {
            Some(_) => RUN_LIMIT.saturating_mul(live),
            None => RUN_LIMIT,
        };
        if effect.counted_flush != flush || effect.runs < limit {
            return None;
        }
        effect.stopped_flush = flush;
        effect.state = State::Clean;
        effect.failed = effect.memo.is_some();
        Some(Runaway {
            memo: effect.memo.is_some(),
            runs: effect.runs,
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

    /// Prepare an effect for its next run. Returns its document and the scope
    /// of its last run, which has to be disposed first.
    fn begin_run(
        &mut self,
        id: EffectId,
    ) -> Option<(Option<Weak<DocumentInner>>, Option<ScopeId>)> {
        self.unsubscribe(id);
        let flush = self.flush;
        let effect = self.effects.get_mut(id.0)?;
        effect.f.as_ref()?;
        effect.state = State::Clean;
        effect.round = self.round;
        if effect.counted_flush != flush {
            effect.counted_flush = flush;
            effect.runs = 0;
        }
        effect.runs += 1;
        Some((effect.document.clone(), effect.run_scope.take()))
    }

    /// Give an effect a scope for this run and return its closure.
    fn enter_run(&mut self, id: EffectId) -> Option<(Rc<dyn Fn()>, ScopeId)> {
        let effect = self.effects.get(id.0)?;
        let f = effect.f.clone()?;
        let run_scope = self.insert_scope(effect.scope, Some(id));
        let effect = self.effects.get_mut(id.0)?;
        effect.run_scope = Some(run_scope);
        effect.running = true;
        self.nesting += 1;
        Some((f, run_scope))
    }

    /// Finish a run: free its scope if it owns nothing, as is usual.
    fn leave_run(&mut self, id: EffectId, run_scope: ScopeId, panicked: bool) {
        self.nesting -= 1;
        let empty = self.scopes.get(run_scope.0).is_some_and(|scope| {
            scope.signals.is_empty()
                && scope.effects.is_empty()
                && scope.children.is_empty()
                && scope.cleanups.is_empty()
                && scope.contexts.is_empty()
        });
        if empty {
            self.scopes.remove(run_scope.0);
        }
        let Some(effect) = self.effects.get_mut(id.0) else {
            return;
        };
        effect.running = false;
        if empty {
            effect.run_scope = None;
        }
        if let Some(memo) = effect.memo {
            // Its readers have to see that there is no value now, or that
            // there is one again.
            if std::mem::replace(&mut effect.failed, panicked) != panicked {
                self.mark(memo);
            }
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
    /// siblings in creation order. The scope of an effect's last run counts
    /// as a child of the scope that owns the effect.
    fn scope_tree(&self, root: ScopeId) -> Vec<ScopeId> {
        let mut order = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(slot) = self.scopes.get(id.0) else {
                continue;
            };
            order.push(id);
            let first = stack.len();
            stack.extend(&slot.children);
            stack.extend(
                slot.effects
                    .iter()
                    .filter_map(|effect| self.effects.get(effect.0)?.run_scope),
            );
            stack[first..].sort_unstable();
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

    /// Stop the effects of a scope tree, or its memos. Returns the tree and
    /// the closures, for the caller to drop.
    fn stop_tree(&mut self, root: ScopeId, memos: bool) -> (Vec<ScopeId>, Vec<Rc<dyn Fn()>>) {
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
                if effect.memo.is_some() == memos {
                    closures.extend(effect.f.take());
                    self.unsubscribe(id);
                }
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
            for id in &scope.signals {
                freed.signals.extend(self.signals.remove(id.0));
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
        panics.run(|| settle(id, true));
    }
    with_runtime(|rt| {
        rt.holds = 0;
        rt.flush += 1;
        rt.round += 1;
    });
    panics.resume();
}

/// Bring an effect or memo up to date: run it if something it read changed.
/// The memos it read are brought up to date first, without recursion, so a
/// long chain of memos does not use up the stack.
///
/// With `limited`, an effect or memo that reached its limit is stopped
/// instead, and reported.
fn settle(root: EffectId, limited: bool) {
    let mut panics = FirstPanic::default();
    let mut stack = vec![(root, 0)];
    while let Some((id, next)) = stack.last_mut() {
        let id = *id;
        match with_runtime(|rt| rt.next_step(id, next)).unwrap_or(Step::Done) {
            Step::Done => {
                stack.pop();
            }
            Step::Settle(memo) => stack.push((memo, 0)),
            Step::Run => {
                stack.pop();
                let runaway = with_runtime(|rt| limited.then(|| rt.stop_runaway(id))?);
                if let Some(runaway) = runaway.flatten() {
                    panics.run(|| runaway.report());
                } else if stack.is_empty() {
                    panics.run(|| run_effect(id));
                } else {
                    // A memo that panics marks its readers dirty. They run
                    // next, and meet the panic if they still read it.
                    let _ = catch_unwind(AssertUnwindSafe(|| run_effect(id)));
                }
            }
        }
    }
    panics.resume();
}

/// An effect that was stopped because it kept triggering itself.
struct Runaway {
    memo: bool,
    runs: u32,
    created_at: &'static Location<'static>,
    document: Option<Weak<DocumentInner>>,
}

impl Runaway {
    /// Report the error to the effect's document, or on standard error.
    fn report(self) {
        let kind = if self.memo { "memo" } else { "effect" };
        let message = format!(
            "the {kind} created at {} kept triggering itself: it ran {} times for one change \
             and was stopped. Something it reads is written by itself or by an effect it \
             triggers. It runs again when a signal it read changes later.",
            self.created_at, self.runs
        );
        match self.document.and_then(|document| document.upgrade()) {
            Some(inner) => {
                let document = Document { inner };
                unowned(|| document.report_error(&message));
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

/// Run `f` outside any effect and any scope: it subscribes nothing, and what it
/// creates belongs to no scope.
pub(crate) fn unowned<R>(f: impl FnOnce() -> R) -> R {
    enter(None, None, f).unwrap_or_else(|panic| resume_unwind(panic))
}

/// Run an effect or memo outside any borrow of the runtime, in a scope of
/// its own. The scope of its previous run is disposed first.
///
/// An effect created while a document was current runs with that document
/// current again. If that document has been dropped, the effect is stopped
/// and its closure dropped; a memo still computes, with no document current.
fn run_effect(id: EffectId) {
    let mut panics = FirstPanic::default();
    let Some((document, last_scope)) = with_runtime(|rt| rt.begin_run(id)).flatten() else {
        return;
    };
    if let Some(scope) = last_scope {
        panics.run(|| dispose(scope));
    }
    let had_document = document.is_some();
    let document = document
        .and_then(|document| document.upgrade())
        .map(|inner| Document { inner });
    let is_memo = with_runtime(|rt| Some(rt.effects.get(id.0)?.memo.is_some())).flatten();
    if had_document && document.is_none() && is_memo == Some(false) {
        free_effect(id);
        return panics.resume();
    }
    let Some((f, run_scope)) = with_runtime(|rt| rt.enter_run(id)).flatten() else {
        // A cleanup of the last run disposed the effect.
        return panics.resume();
    };
    let result = enter(Some(id), Some(run_scope), || match &document {
        Some(document) => crate::context::with_document(document, || f()),
        None => f(),
    });
    with_runtime(|rt| rt.leave_run(id, run_scope, result.is_err()));
    panics.keep(result);
    // These may be the last references, if the run disposed the effect or
    // dropped the document.
    panics.run(|| drop(f));
    panics.run(|| drop(document));
    panics.resume();
}

/// Remove one effect or memo without disposing the scope that owns it.
fn free_effect(id: EffectId) {
    let Some((effect, value)) = with_runtime(|rt| {
        rt.unsubscribe(id);
        let effect = rt.effects.remove(id.0)?;
        let value = effect.memo.and_then(|memo| rt.signals.remove(memo.0));
        Some((effect, value))
    })
    .flatten() else {
        return;
    };
    let mut panics = FirstPanic::default();
    if let Some(scope) = effect.run_scope {
        panics.run(|| dispose(scope));
    }
    panics.run(|| drop(effect));
    panics.run(|| drop(value));
    panics.resume();
}

/// Create an effect, or the computation of the memo `memo`, in the current
/// scope and run it once. If that run panics, the effect is removed.
pub(crate) fn create_computation(
    f: Rc<dyn Fn()>,
    memo: Option<SignalId>,
    created_at: &'static Location<'static>,
) {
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
                run_scope: None,
                memo,
                state: State::Clean,
                running: false,
                failed: false,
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
        if let Some(slot) = memo.and_then(|memo| rt.signals.get_mut(memo.0)) {
            slot.memo = Some(id);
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

/// Create a signal, or with no value the storage of a memo, in the current
/// scope.
pub(crate) fn create_value(value: Option<Rc<dyn Any>>) -> SignalId {
    with_runtime(|rt| rt.insert_signal(value)).unwrap_or(SignalId(Key::DEAD))
}

/// Read a signal's value and subscribe the running effect to it. A memo is
/// brought up to date first.
pub(crate) fn read_value(id: SignalId) -> Result<Rc<dyn Any>, Unavailable> {
    let memo = match with_runtime(|rt| rt.read(id)).unwrap_or(Err(Unavailable::Gone))? {
        Read::Value(value) => return Ok(value),
        Read::Stale(memo) => memo,
    };
    let settled = catch_unwind(AssertUnwindSafe(|| deferred(|| settle(memo, false))));
    // A reader that meets the memo's panic is subscribed too: it runs again
    // when the memo may work again.
    let value = with_runtime(|rt| rt.read_stored(id));
    match settled {
        Ok(()) => value.unwrap_or(Err(Unavailable::Gone)),
        Err(panic) => resume_unwind(panic),
    }
}

/// A signal's value as it is, for the memo that owns it.
pub(crate) fn stored_value(id: SignalId) -> Option<Rc<dyn Any>> {
    with_runtime(|rt| rt.signals.get(id.0)?.value.clone()).flatten()
}

/// Replace a memo's value and mark its readers.
pub(crate) fn store_memo(id: SignalId, value: Rc<dyn Any>) {
    let mut value = Some(value);
    with_runtime(|rt| {
        if let Some(slot) = rt.signals.get_mut(id.0) {
            value = std::mem::replace(&mut slot.value, value.take());
            rt.mark(id);
        }
    });
    drop(value);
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

/// The reactive scope new signals, effects and cleanups belong to, if any.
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
///    no current effect. The scope's signals and memos still work;
/// 3. signals, memos and context values are freed and dropped.
///
/// A panic does not cut this short; the first one continues at the end.
pub(crate) fn dispose(id: ScopeId) {
    if with_runtime(|rt| rt.begin_dispose(id)) != Some(true) {
        return;
    }
    deferred(|| {
        let mut panics = FirstPanic::default();
        // Memos are stopped after the effects' round: a cleanup may read one,
        // and computing it may register cleanups, which the second round runs.
        for memos in [false, true] {
            let Some((tree, closures)) = with_runtime(|rt| rt.stop_tree(id, memos)) else {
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
        }
        let freed = with_runtime(|rt| rt.free_tree(id)).unwrap_or_default();
        for effect in freed.effects {
            panics.run(|| drop(effect));
        }
        for signal in freed.signals {
            panics.run(|| drop(signal));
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

/// How many signals (memos included), effects (memos included) and scopes are
/// alive on this thread. For tests that look for leaks; not a stable API.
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

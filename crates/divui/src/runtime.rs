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
use crate::teardown::BuiltView;
use crate::Document;

mod arena;
mod ids;
use arena::{Arena, Key};
use ids::{Ids, Ordered};

/// How often one effect may run while the runtime works through the
/// consequences of one change. An effect that is still triggered after that
/// keeps triggering itself, directly or through others, and is stopped.
///
/// Every effect may make a memo compute again each time it runs, so for a memo
/// this counts from the last run of a queued effect. A memo that creates the
/// effects which trigger it starts that count again and again; what stops it is
/// a limit of this many runs, for one change, for each live effect.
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
    subscribers: Ordered<EffectId>,
    /// The computation that keeps this value up to date, for a memo.
    memo: Option<EffectId>,
}

type Panic = Box<dyn Any + Send>;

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
    sources: Ids<SignalId>,
    /// The scope the effect was created in.
    scope: Option<ScopeId>,
    /// The scope that owns what the last run created. For a memo, that is only
    /// until the run ends or its value is stored.
    run_scope: Option<ScopeId>,
    /// The scope of the run that computed a memo's stored value. It lives as
    /// long as the value, which may hold signals made in that run.
    value_scope: Option<ScopeId>,
    /// The signal this computes, for a memo.
    memo: Option<SignalId>,
    state: State,
    running: bool,
    /// The memo's last run panicked, so it has no current value.
    failed: bool,
    /// The panic of a failed memo, until the first reader meets it.
    panic: Option<Panic>,
    /// The memo was stopped for reaching its limit: the next read computes it
    /// again.
    interrupted: bool,
    /// The last round this ran in.
    round: u64,
    /// Runs during the flush numbered `counted_flush`.
    runs: u32,
    counted_flush: u64,
    /// For a memo, the queued runs since `counted_turn`.
    turn_runs: u32,
    counted_turn: u64,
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
    signals: Ids<SignalId>,
    /// Effects and memos.
    effects: Ids<EffectId>,
    children: BTreeSet<ScopeId>,
    /// The effect whose run created the scope. It may dispose the scope when
    /// it runs again, so it has to run before the effects in the scope.
    effect: Option<EffectId>,
    parent: Option<ScopeId>,
    /// Its disposal has begun and its cleanups are running.
    disposing: bool,
    /// Most runs own no cleanups, contexts or pending views.
    data: Option<Box<ScopeData>>,
}

impl ScopeSlot {
    pub(crate) fn data_mut(&mut self) -> &mut ScopeData {
        self.data.get_or_insert_with(Default::default)
    }
}

#[derive(Default)]
pub(crate) struct ScopeData {
    cleanups: VecDeque<Box<dyn FnOnce()>>,
    /// Values given to `provide_context` in this scope, one per type.
    pub(crate) contexts: Vec<(TypeId, Rc<dyn Any>)>,
    /// The views built in this scope, which go with it unless mounted.
    views: Vec<BuiltView>,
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
    /// Changes when a flush begins and when it runs an effect, not a memo.
    turn: u64,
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
    /// It is a memo, and computing it panicked.
    Failed,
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

/// What [`Runtime::begin_run`] found.
struct BeginRun {
    is_memo: bool,
    document: Option<Weak<DocumentInner>>,
    /// The scope of the last run, to be disposed first. A memo has none.
    last_scope: Option<ScopeId>,
    /// A panic no reader met, for the caller to drop.
    last_panic: Option<Panic>,
}

/// Only the parts of a disposed tree that can run user code on drop.
/// Keep the effect, signal and scope order, including field drop order,
/// and release the lists of ids without copying them out of the arena.
#[derive(Default)]
struct Freed {
    effects: Vec<EffectDrops>,
    signals: Vec<Rc<dyn Any>>,
    scopes: Vec<ScopeData>,
}

struct EffectDrops {
    _f: Option<Rc<dyn Fn()>>,
    _panic: Option<Panic>,
    _document: Option<Weak<DocumentInner>>,
}

impl ScopeData {
    fn is_empty(&self) -> bool {
        self.cleanups.is_empty() && self.contexts.is_empty() && self.views.is_empty()
    }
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
            turn: 1,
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
                subscribers: Ordered::default(),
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
            if effect.f.is_some() && (effect.interrupted || effect.state != State::Clean) {
                return Ok(Read::Stale(memo));
            }
        }
        self.read_stored(id).map(Read::Value)
    }

    /// Read a signal as it is and subscribe the running effect, if any.
    fn read_stored(&mut self, id: SignalId) -> Result<Rc<dyn Any>, Unavailable> {
        self.track(id);
        let slot = self.signals.get(id.0).ok_or(Unavailable::Gone)?;
        let memo = slot.memo.and_then(|memo| self.effects.get(memo.0));
        if memo.is_some_and(|memo| memo.failed) {
            return Err(Unavailable::Failed);
        }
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
        // Follow one dependency without allocating a stack. Save the
        // other branches in the same last-in, first-out order.
        let mut pending = Some((changed, State::Dirty));
        let mut stack = Vec::new();
        while let Some((signal, state)) = pending.take().or_else(|| stack.pop()) {
            let Some(slot) = self.signals.get(signal.0) else {
                continue;
            };
            for id in slot.subscribers.iter() {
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
                    if let Some(memo) = effect.memo {
                        if let Some(previous) = pending.replace((memo, State::Check)) {
                            stack.push(previous);
                        }
                    }
                }
            }
        }
    }

    /// After a memo failed, make the readers that wait for its result run.
    /// Those that are up to date have met this failure already.
    fn mark_failed(&mut self, memo: SignalId) {
        for id in self
            .signals
            .get(memo.0)
            .iter()
            .flat_map(|slot| slot.subscribers.iter())
        {
            if let Some(effect) = self.effects.get_mut(id.0) {
                if effect.state == State::Check {
                    effect.state = State::Dirty;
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
    /// the outermost effect it was created in that is stale too. Also a memo
    /// with a panic that no reader has met.
    fn next_queued(&mut self) -> Option<EffectId> {
        while let Some(entry) = self.queue.pop_first() {
            let (is_memo, round, id) = entry;
            if !self.is_stale(id) {
                if self
                    .effects
                    .get(id.0)
                    .is_some_and(|memo| memo.panic.is_some())
                {
                    return Some(id);
                }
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
        let run = effect.interrupted || effect.state == State::Dirty;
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

    /// Count a run of the queue. If the effect or memo reached its limit (see
    /// [`RUN_LIMIT`]), stop it for the rest of this flush and describe it.
    fn stop_runaway(&mut self, id: EffectId) -> Option<Runaway> {
        let flush = self.flush;
        let live = u32::try_from(self.effects.len()).unwrap_or(u32::MAX);
        let effect = self.effects.get_mut(id.0)?;
        let runs = match effect.counted_flush == flush {
            true => effect.runs,
            false => 0,
        };
        let within_limit = if effect.memo.is_none() {
            runs < RUN_LIMIT
        } else {
            if effect.counted_turn != self.turn {
                effect.counted_turn = self.turn;
                effect.turn_runs = 0;
            }
            effect.turn_runs += 1;
            effect.turn_runs <= RUN_LIMIT && runs < RUN_LIMIT.saturating_mul(live)
        };
        if within_limit {
            if effect.memo.is_none() {
                self.turn += 1;
            }
            return None;
        }
        effect.stopped_flush = flush;
        effect.state = State::Clean;
        effect.interrupted = effect.memo.is_some();
        Some(Runaway {
            memo: effect.memo.is_some(),
            runs,
            created_at: effect.created_at,
            document: effect.document.clone(),
        })
    }

    fn failure_site(&self, id: EffectId) -> Option<FailureSite> {
        let effect = self.effects.get(id.0)?;
        Some(FailureSite {
            memo: effect.memo.is_some(),
            scope: effect.scope,
            created_at: effect.created_at,
            document: effect.document.clone(),
        })
    }

    /// Forget what an effect read.
    fn unsubscribe(&mut self, id: EffectId) {
        let Some(effect) = self.effects.get_mut(id.0) else {
            return;
        };
        Self::remove_sources(&mut self.signals, effect, id);
    }

    fn remove_sources(signals: &mut Arena<SignalSlot>, effect: &mut EffectSlot, id: EffectId) {
        for source in std::mem::take(&mut effect.sources).iter() {
            if let Some(slot) = signals.get_mut(source.0) {
                slot.subscribers.remove(&id);
            }
        }
    }

    /// Prepare an effect for its next run.
    fn begin_run(&mut self, id: EffectId) -> Option<BeginRun> {
        self.unsubscribe(id);
        let flush = self.flush;
        let effect = self.effects.get_mut(id.0)?;
        effect.f.as_ref()?;
        effect.state = State::Clean;
        effect.interrupted = false;
        effect.round = self.round;
        if effect.counted_flush != flush {
            effect.counted_flush = flush;
            effect.runs = 0;
        }
        effect.runs += 1;
        Some(BeginRun {
            is_memo: effect.memo.is_some(),
            document: effect.document.clone(),
            last_scope: effect.run_scope.take(),
            last_panic: effect.panic.take(),
        })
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

    /// Finish a run: free its scope if it owns nothing, as is usual. Returns
    /// the scope if it has to be disposed now, because a memo's run ended
    /// without storing a value.
    fn leave_run(&mut self, id: EffectId, run_scope: ScopeId, panicked: bool) -> Option<ScopeId> {
        self.nesting -= 1;
        let empty = self.scopes.get(run_scope.0).is_some_and(|scope| {
            scope.signals.is_empty()
                && scope.effects.is_empty()
                && scope.children.is_empty()
                && scope.data.as_deref().is_none_or(ScopeData::is_empty)
        });
        if empty {
            self.scopes.remove(run_scope.0);
        }
        let effect = self.effects.get_mut(id.0)?;
        effect.running = false;
        if empty {
            effect.run_scope = None;
            effect.value_scope = effect.value_scope.filter(|scope| *scope != run_scope);
        }
        let memo = effect.memo?;
        let unused = effect.run_scope.take();
        let had_failed = std::mem::replace(&mut effect.failed, panicked);
        if panicked {
            self.mark_failed(memo);
        } else if had_failed {
            // Its readers have to see that there is a value again.
            self.mark(memo);
        }
        unused
    }

    /// The panic of a failed memo, if no reader has met it yet.
    fn take_panic(&mut self, id: EffectId) -> Option<Panic> {
        self.effects.get_mut(id.0)?.panic.take()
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
        self.find_context_from(self.current_scope, key)
    }

    fn find_context_from(&self, scope: Option<ScopeId>, key: TypeId) -> Option<Rc<dyn Any>> {
        let mut scope = scope;
        while let Some(slot) = scope.and_then(|id| self.scopes.get(id.0)) {
            if let Some((_, value)) = slot
                .data
                .as_ref()
                .and_then(|data| data.contexts.iter().find(|(id, _)| *id == key))
            {
                return Some(Rc::clone(value));
            }
            scope = slot.parent;
        }
        None
    }

    /// A scope and all scopes in it: children before their parent, and
    /// siblings in creation order. The scopes of an effect's runs count as
    /// children of the scope that owns the effect.
    fn scope_tree(&self, root: ScopeId) -> Vec<ScopeId> {
        let mut order = Vec::new();
        let mut first = Some(root);
        let mut stack = Vec::new();
        while let Some(id) = first.take().or_else(|| stack.pop()) {
            let Some(slot) = self.scopes.get(id.0) else {
                continue;
            };
            order.push(id);
            let first = stack.len();
            stack.extend(&slot.children);
            // Most runs own no scope. Leave the stack alone for them.
            for id in slot.effects.iter() {
                if let Some(effect) = self.effects.get(id.0) {
                    if let Some(value) = effect.value_scope {
                        stack.push(value);
                    }
                    if let Some(run) = effect.run_scope {
                        stack.push(run);
                    }
                }
            }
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
            // Stopping an effect only touches the effect and its signals.
            // Read a scope's effect ids in place, even for a large list.
            for &id in slot.effects.iter() {
                let Some(effect) = self.effects.get_mut(id.0) else {
                    continue;
                };
                if effect.memo.is_some() == memos {
                    closures.extend(effect.f.take());
                    Self::remove_sources(&mut self.signals, effect, id);
                }
            }
        }
        (tree, closures)
    }

    /// The views built in a scope tree.
    fn take_views(&mut self, root: ScopeId) -> Vec<BuiltView> {
        let mut views = Vec::new();
        for id in self.scope_tree(root) {
            if let Some(slot) = self.scopes.get_mut(id.0) {
                if let Some(data) = &mut slot.data {
                    views.append(&mut data.views);
                }
            }
        }
        views
    }

    /// Free a scope tree and everything it owns.
    fn free_tree(&mut self, root: ScopeId) -> Freed {
        let mut freed = Freed::default();
        for id in self.scope_tree(root) {
            let Some(scope) = self.scopes.remove(id.0) else {
                continue;
            };
            for id in scope.effects.iter() {
                if let Some(effect) = self.effects.remove(id.0) {
                    if effect.f.is_some() || effect.panic.is_some() || effect.document.is_some() {
                        freed.effects.push(EffectDrops {
                            _f: effect.f,
                            _panic: effect.panic,
                            _document: effect.document,
                        });
                    }
                }
            }
            if scope.signals.len() > 1 {
                self.signals.reserve_removals(scope.signals.len());
                freed.signals.reserve(scope.signals.len());
            }
            for id in scope.signals.iter() {
                if let Some(value) = self.signals.remove(id.0).and_then(|slot| slot.value) {
                    freed.signals.push(value);
                }
            }
            if let Some(data) = scope.data.filter(|data| !data.is_empty()) {
                freed.scopes.push(*data);
            }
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
pub(crate) struct FirstPanic(Option<Panic>);

impl FirstPanic {
    pub(crate) fn run(&mut self, f: impl FnOnce()) {
        self.keep(catch_unwind(AssertUnwindSafe(f)));
    }

    fn keep(&mut self, result: std::thread::Result<()>) {
        if let Err(panic) = result {
            self.0.get_or_insert(panic);
        }
    }

    /// Continue the first panic, if there was one.
    pub(crate) fn resume(self) {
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
            rt.turn += 1;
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
///
/// With `limited` it also was the queue that ran it, not a reader, so there is
/// nobody to meet its panic: see [`FailureSite::contain`].
fn settle(root: EffectId, limited: bool) {
    let mut panics = FirstPanic::default();
    let site = with_runtime(|rt| limited.then(|| rt.failure_site(root))?).flatten();
    // An ordinary signal read has no stale computations to settle.
    // Keep just the suspended computations on the stack.
    let mut parents = Vec::new();
    let (mut id, mut next) = (root, 0);
    loop {
        match with_runtime(|rt| rt.next_step(id, &mut next)).unwrap_or(Step::Done) {
            Step::Done => {
                if parents.is_empty() {
                    // A failed memo that no reader has asked about.
                    if let Some(panic) = with_runtime(|rt| rt.take_panic(id)).flatten() {
                        panics.keep(Err(panic));
                    }
                }
            }
            Step::Settle(memo) => {
                parents.push((id, next));
                id = memo;
                next = 0;
                continue;
            }
            Step::Run => {
                let runaway = with_runtime(|rt| limited.then(|| rt.stop_runaway(id))?);
                if let Some(runaway) = runaway.flatten() {
                    panics.run(|| runaway.report());
                } else if parents.is_empty() {
                    panics.run(|| run_effect(id));
                } else if let Err(panic) = catch_unwind(AssertUnwindSafe(|| run_effect(id))) {
                    // A memo that fails makes its readers run. They run next,
                    // and meet the panic if they still read the memo.
                    let mut panic = Some(panic);
                    with_runtime(|rt| {
                        if let Some(memo) = rt.effects.get_mut(id.0).filter(|memo| memo.failed) {
                            memo.panic = panic.take();
                        }
                    });
                    if let Some(panic) = panic {
                        // It has a value: something else panicked, such as a
                        // cleanup.
                        panics.keep(Err(panic));
                    }
                }
            }
        }
        let Some(parent) = parents.pop() else { break };
        (id, next) = parent;
    }
    if let Some(site) = site {
        panics.0 = panics.0.and_then(|panic| site.contain(panic));
    }
    panics.resume();
}

/// What is known about an effect before it runs, in case it panics. The run
/// may remove the effect.
struct FailureSite {
    memo: bool,
    scope: Option<ScopeId>,
    created_at: &'static Location<'static>,
    document: Option<Weak<DocumentInner>>,
}

impl FailureSite {
    /// Give a panic of the effect to the [`ErrorBoundary`](crate::ErrorBoundary())
    /// around it, else report it if the document's
    /// [`PanicPolicy`](crate::PanicPolicy) says so, else return it.
    fn contain(self, panic: Panic) -> Option<Panic> {
        use crate::error_boundary::ErrorBoundaryHandle;
        use crate::panics;
        let kind = if self.memo { "memo" } else { "effect" };
        let context = format!("the {kind} created at {}", self.created_at);
        let boundary = with_runtime(|rt| {
            rt.find_context_from(self.scope, TypeId::of::<ErrorBoundaryHandle>())
        })
        .flatten();
        if let Some(boundary) = boundary
            .as_ref()
            .and_then(|boundary| boundary.downcast_ref::<ErrorBoundaryHandle>())
        {
            unowned(|| boundary.failed(panic, context));
            return None;
        }
        let document = self
            .document
            .and_then(|document| document.upgrade())
            .map(|inner| Document { inner });
        if panics::policy(document.as_ref()) == crate::PanicPolicy::Propagate {
            return Some(panic);
        }
        unowned(|| panics::report(document.as_ref(), &panics::describe(panic, context)));
        None
    }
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
                document.report_error(&message);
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

/// Drop a value that user code gave the runtime. Its `Drop` runs outside any
/// effect and any scope, as a cleanup does: whoever caused the drop does not
/// depend on what it reads.
pub(crate) fn drop_unowned<T>(value: T) {
    unowned(|| drop(value));
}

/// Run an effect or memo outside any borrow of the runtime, in a scope of
/// its own. An effect's previous run scope is disposed first; a memo's lives
/// until its value is replaced.
///
/// An effect created while a document was current runs with that document
/// current again. If that document has been dropped, the effect is stopped
/// and its closure dropped; a memo still computes, with no document current.
fn run_effect(id: EffectId) {
    let mut panics = FirstPanic::default();
    let Some(begin) = with_runtime(|rt| rt.begin_run(id)).flatten() else {
        return;
    };
    drop(begin.last_panic);
    if let Some(scope) = begin.last_scope {
        panics.run(|| dispose(scope));
    }
    let had_document = begin.document.is_some();
    let document = begin
        .document
        .and_then(|document| document.upgrade())
        .map(|inner| Document { inner });
    if had_document && document.is_none() && !begin.is_memo {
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
    let unused = with_runtime(|rt| rt.leave_run(id, run_scope, result.is_err())).flatten();
    panics.keep(result);
    if let Some(scope) = unused {
        panics.run(|| dispose(scope));
    }
    // These may be the last references, if the run disposed the effect or
    // dropped the document.
    panics.run(|| drop_unowned(f));
    panics.run(|| drop_unowned(document));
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
    for scope in [effect.value_scope, effect.run_scope].into_iter().flatten() {
        panics.run(|| dispose(scope));
    }
    panics.run(|| drop_unowned(effect));
    panics.run(|| drop_unowned(value));
    panics.resume();
}

/// Create an effect, or the computation of the memo `memo`, in the current
/// scope and run it once. If that run panics, the effect is removed.
pub(crate) fn create_computation(
    f: Rc<dyn Fn()>,
    memo: Option<SignalId>,
    created_at: &'static Location<'static>,
) -> Option<EffectId> {
    let document = crate::context::current_document_weak();
    let Some(id) = with_runtime(|rt| {
        let scope = rt.live_current_scope();
        let serial = rt.next_serial();
        let id = EffectId(rt.effects.insert(
            serial,
            EffectSlot {
                f: Some(f),
                sources: Ids::default(),
                scope,
                run_scope: None,
                value_scope: None,
                memo,
                state: State::Clean,
                running: false,
                failed: false,
                panic: None,
                interrupted: false,
                round: 0,
                runs: 0,
                counted_flush: 0,
                turn_runs: 0,
                counted_turn: 0,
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
        return None;
    };
    deferred(|| {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| run_effect(id))) {
            let _ = catch_unwind(AssertUnwindSafe(|| free_effect(id)));
            resume_unwind(panic);
        }
    });
    Some(id)
}

/// Remove an effect that has run and read no signal: nothing can run it
/// again.
pub(crate) fn free_idle_effect(id: EffectId) {
    let idle = with_runtime(|rt| {
        rt.effects.get(id.0).is_some_and(|effect| {
            effect.sources.is_empty()
                && effect.runs > 0
                && !effect.running
                && !effect.interrupted
                && effect.state == State::Clean
        })
    });
    if idle == Some(true) {
        free_effect(id);
    }
}

/// Remove the effects created while `document` was current, wherever they
/// were created: the document ends. Memos stay, since what reads one may
/// outlive the document.
pub(crate) fn free_document_effects(document: &Rc<DocumentInner>) {
    let document = Rc::downgrade(document);
    let mut effects = with_runtime(|rt| {
        let of_document = |effect: &EffectSlot| {
            let current = effect.document.as_ref();
            effect.memo.is_none() && current.is_some_and(|current| current.ptr_eq(&document))
        };
        let effects = rt.effects.iter();
        effects
            .filter(|(_, effect)| of_document(effect))
            .map(|(key, _)| EffectId(key))
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    effects.sort_unstable();
    let mut panics = FirstPanic::default();
    deferred(|| {
        for effect in effects {
            panics.run(|| free_effect(effect));
        }
    });
    panics.resume();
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
    let memo = match with_runtime(|rt| rt.read(id)).unwrap_or(Err(Unavailable::Gone)) {
        Ok(Read::Value(value)) => return Ok(value),
        Ok(Read::Stale(memo)) => memo,
        Err(reason) => {
            // The first reader of a failed memo meets the panic itself.
            let panic = with_runtime(|rt| rt.take_panic(rt.signals.get(id.0)?.memo?)).flatten();
            match panic {
                Some(panic) => resume_unwind(panic),
                None => return Err(reason),
            }
        }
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

/// A value being read. It may have been replaced meanwhile, so that this is
/// the last reference.
struct Reading(Option<Rc<dyn Any>>);

impl Drop for Reading {
    fn drop(&mut self) {
        if let Some(value) = self.0.take().filter(|value| Rc::strong_count(value) == 1) {
            drop_unowned(value);
        }
    }
}

/// Run `f` on a value from [`read_value`]. Effects that `f` triggers wait
/// until the value is released, so they may update it.
pub(crate) fn with_value<R>(value: Rc<dyn Any>, f: impl FnOnce(&dyn Any) -> R) -> R {
    deferred(|| {
        let reading = Reading(Some(value));
        f(reading
            .0
            .as_deref()
            .expect("the value is taken only on drop"))
    })
}

/// A signal's value as it is, for the memo that owns it.
pub(crate) fn stored_value(id: SignalId) -> Option<Rc<dyn Any>> {
    with_runtime(|rt| rt.signals.get(id.0)?.value.clone()).flatten()
}

/// Replace a memo's value with the result of the current run and mark its
/// readers. Then end the scope of the run that computed the old value.
pub(crate) fn store_memo(id: SignalId, value: Rc<dyn Any>) {
    let mut value = Some(value);
    let last_scope = with_runtime(|rt| {
        let slot = rt.signals.get_mut(id.0)?;
        value = std::mem::replace(&mut slot.value, value.take());
        let effect = rt.effects.get_mut(slot.memo?.0)?;
        let last_scope = std::mem::replace(&mut effect.value_scope, effect.run_scope.take());
        rt.mark(id);
        last_scope
    })
    .flatten();
    let mut panics = FirstPanic::default();
    panics.run(|| drop_unowned(value));
    if let Some(scope) = last_scope {
        panics.run(|| dispose(scope));
    }
    panics.resume();
}

/// Replace a signal's value and queue its subscribers. A signal that is gone
/// drops the value.
pub(crate) fn set_value(id: SignalId, value: Rc<dyn Any>) -> Result<(), Unavailable> {
    deferred(|| {
        // Holds the old value after the exchange. Either is dropped here,
        // after the borrow and before the subscribers run.
        let mut value = Some(value);
        let result = with_runtime(|rt| {
            let slot = rt.signals.get_mut(id.0).ok_or(Unavailable::Gone)?;
            if slot.value.is_none() {
                return Err(Unavailable::Updating);
            }
            value = std::mem::replace(&mut slot.value, value.take());
            rt.mark(id);
            Ok(())
        });
        drop_unowned(value);
        result.unwrap_or(Err(Unavailable::Gone))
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
        if let Some(value) = value {
            drop_unowned(value);
        }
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
/// 3. the views built in it that nobody mounted are removed;
/// 4. signals, memos and context values are freed and dropped.
///
/// Everything that is dropped is dropped with no current scope and no current
/// effect too. A panic does not cut this short; the first one continues at the end.
pub(crate) fn dispose(id: ScopeId) {
    dispose_then(id, || ());
}

/// [`dispose`], with `last` between the cleanups and the end of the signals
/// and memos: it runs once, also when the scope is gone already.
fn dispose_then(id: ScopeId, last: impl FnOnce()) {
    if with_runtime(|rt| rt.begin_dispose(id)) != Some(true) {
        return last();
    }
    let mut last = Some(last);
    deferred(|| {
        unowned(|| {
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
                    while let Some(cleanup) = with_runtime(|rt| {
                        rt.scopes
                            .get_mut(scope.0)?
                            .data
                            .as_mut()?
                            .cleanups
                            .pop_front()
                    })
                    .flatten()
                    {
                        panics.run(cleanup);
                    }
                }
                if let Some(last) = last.take() {
                    panics.run(last);
                }
            }
            for view in with_runtime(|rt| rt.take_views(id)).unwrap_or_default() {
                panics.run(|| view.remove_unless_mounted());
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
        })
    });
}

/// End content that was built in `scope`: take the focus out of it with
/// `blur`, dispose the scope, and destroy the nodes with `remove`.
///
/// Elements that leave get their last events in `blur`, before anything of the
/// scope has ended. A listener or a cleanup may put the focus back into the
/// content, so `remove` can send events too: it runs while the scope's signals
/// and memos still work. A panic does not keep the later steps from running.
pub(crate) fn end_content(scope: Option<ScopeId>, blur: impl FnOnce(), remove: impl FnOnce()) {
    deferred(|| {
        let mut panics = FirstPanic::default();
        panics.run(blur);
        panics.run(|| match scope {
            Some(scope) => dispose_then(scope, remove),
            None => remove(),
        });
        panics.resume();
    });
}

/// Run `f` when the current scope is disposed. Without a current scope `f` is
/// never run and never dropped.
pub(crate) fn add_cleanup(f: Box<dyn FnOnce()>) {
    let mut cleanup = Some(f);
    with_runtime(|rt| {
        if let Some(scope) = rt.current_scope_slot() {
            scope.data_mut().cleanups.extend(cleanup.take());
        }
    });
    std::mem::forget(cleanup);
}

/// Give a view to the current scope, which removes it when it ends unless it
/// was mounted. Without a current scope `view` is not called.
pub(crate) fn own_view(view: impl FnOnce() -> BuiltView) {
    if current_scope().is_some() {
        let view = view();
        with_runtime(|rt| {
            if let Some(slot) = rt.current_scope_slot() {
                slot.data_mut().views.push(view);
            }
        });
    }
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

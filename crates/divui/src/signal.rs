//! Public [`Signal`] and [`Memo`] types: lightweight `Copy` handles into the runtime.

#![forbid(unsafe_code)]

use std::any::Any;
use std::marker::PhantomData;
use std::panic::Location;
use std::rc::Rc;

use crate::runtime::{self, SignalId, Unavailable};

/// A reactive signal holding a value of type `T`.
///
/// `Signal<T>` is [`Copy`]: it is just an id for a value in the thread-local
/// runtime. Reading inside an effect automatically subscribes to future
/// changes.
///
/// # Lifetime
///
/// A signal belongs to the scope it was created in: the component, the
/// [`create_scope`](crate::create_scope) or the run of an effect. It is freed
/// when that scope is disposed, but a copy of the handle can outlive it:
///
/// - reading it ([`get`](Self::get), [`with`](Self::with) and their untracked
///   forms) or [`update`](Self::update) then panics, naming the line that
///   created the signal;
/// - [`try_get`](Self::try_get) returns `None`;
/// - [`set`](Self::set) and `SignalSender::send` do nothing, because a
///   background task may outlive the component it works for.
///
/// So create a signal in the outermost component that uses it. A signal
/// created outside any scope, as in `main`, lives as long as the thread. One
/// created in a listener does too, so create it in the component's body.
///
/// Signals belong to the UI thread that created them, so they are neither
/// `Send` nor `Sync`; `Signal::sender` gives other threads a way to set
/// one.
pub struct Signal<T: 'static> {
    pub(crate) id: SignalId,
    created_at: &'static Location<'static>,
    _marker: PhantomData<(T, *const ())>,
}

impl<T: 'static> Copy for Signal<T> {}
impl<T: 'static> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signal").field("id", &self.id).finish()
    }
}

/// Panic because the value of a signal or memo is not available.
#[track_caller]
fn unavailable(kind: &str, created_at: &Location<'_>, operation: &str, reason: Unavailable) -> ! {
    match reason {
        Unavailable::Gone => panic!(
            "{kind}::{operation}: the {kind} created at {created_at} is gone, because the scope \
             it was created in was disposed; create it in a scope that lives as long as its \
             readers, or use try_get"
        ),
        Unavailable::Updating => panic!(
            "{kind}::{operation}: the {kind} created at {created_at} is being changed by \
             Signal::update; inside that closure, use the value the closure was given"
        ),
        Unavailable::Reading => panic!(
            "{kind}::{operation}: the {kind} created at {created_at} is being read; it cannot be \
             updated inside its own `with` closure or while its value is cloned"
        ),
        Unavailable::Computing => panic!(
            "{kind}::{operation}: the {kind} created at {created_at} is being computed, so its \
             value depends on itself"
        ),
        Unavailable::Failed => panic!(
            "{kind}::{operation}: the {kind} created at {created_at} has no value, because \
             computing it panicked; it is computed again when something it read changes"
        ),
    }
}

/// Read a value outside the runtime borrow, or panic naming the caller.
#[track_caller]
fn read<T: 'static, R>(
    kind: &str,
    id: SignalId,
    created_at: &Location<'_>,
    operation: &str,
    f: impl FnOnce(&T) -> R,
) -> R {
    match runtime::read_value(id) {
        Ok(value) => runtime::with_value(value, |value| f(typed(value))),
        Err(reason) => unavailable(kind, created_at, operation, reason),
    }
}

/// As [`read`], without subscribing the running effect. `f` itself runs as
/// the caller does: what else it reads is tracked.
#[track_caller]
fn read_untracked<T: 'static, R>(
    kind: &str,
    id: SignalId,
    created_at: &Location<'_>,
    operation: &str,
    f: impl FnOnce(&T) -> R,
) -> R {
    match runtime::untracked(|| runtime::read_value(id)) {
        Ok(value) => runtime::with_value(value, |value| f(typed(value))),
        Err(reason) => unavailable(kind, created_at, operation, reason),
    }
}

/// Clone a value, or `None` if it is gone.
#[track_caller]
fn try_read<T: Clone + 'static>(kind: &str, id: SignalId, created_at: &Location<'_>) -> Option<T> {
    match runtime::read_value(id) {
        Ok(value) => runtime::with_value(value, |value| Some(typed::<T>(value).clone())),
        Err(Unavailable::Gone) => None,
        Err(reason) => unavailable(kind, created_at, "try_get", reason),
    }
}

fn typed<T: 'static>(value: &dyn Any) -> &T {
    value
        .downcast_ref()
        .expect("a signal's value has the signal's type")
}

impl<T: Clone + 'static> Signal<T> {
    /// Read the current value, cloning it out.
    ///
    /// If called inside an effect, the effect is subscribed to future changes
    /// of this signal.
    ///
    /// # Panics
    ///
    /// Panics if the signal is gone (see [`Signal`]), and inside its own
    /// [`update`](Self::update) closure.
    #[track_caller]
    pub fn get(&self) -> T {
        read("Signal", self.id, self.created_at, "get", T::clone)
    }

    /// As [`get`](Self::get), without subscribing the running effect.
    #[track_caller]
    pub fn get_untracked(&self) -> T {
        let (id, created_at) = (self.id, self.created_at);
        read_untracked("Signal", id, created_at, "get_untracked", T::clone)
    }

    /// As [`get`](Self::get), but `None` if the signal is gone.
    #[track_caller]
    pub fn try_get(&self) -> Option<T> {
        try_read("Signal", self.id, self.created_at)
    }
}

impl<T: 'static> Signal<T> {
    /// Read the current value in place, without cloning it, and subscribe the
    /// running effect as [`get`](Self::get) does.
    ///
    /// `f` may read any signal and set any, this one included: it keeps
    /// seeing the value it was given. Effects wait until it returns, so they
    /// may [`update`](Self::update) this signal. `f` itself cannot, nor can an
    /// effect it creates in its first run.
    ///
    /// # Panics
    ///
    /// As [`get`](Self::get).
    ///
    /// # Example
    /// ```
    /// let names = div::create_signal(vec!["Ada", "Grace"]);
    /// assert_eq!(names.with(|names| names.len()), 2);
    /// ```
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        read("Signal", self.id, self.created_at, "with", f)
    }

    /// As [`with`](Self::with), without subscribing the running effect to
    /// this signal. Other signals `f` reads are tracked as usual.
    #[track_caller]
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        read_untracked("Signal", self.id, self.created_at, "with_untracked", f)
    }

    /// Overwrite the value and notify all subscribers. Does nothing if the
    /// signal is gone (see [`Signal`]).
    ///
    /// # Panics
    ///
    /// Panics inside the signal's own [`update`](Self::update) closure.
    #[track_caller]
    pub fn set(&self, value: T) {
        match runtime::set_value(self.id, Rc::new(value)) {
            Ok(()) | Err(Unavailable::Gone) => {}
            Err(reason) => unavailable("Signal", self.created_at, "set", reason),
        }
    }

    /// Mutate the value in place via a closure and notify subscribers.
    ///
    /// The closure may read and write any other signal. Effects wait until it
    /// returns. If it panics, the signal keeps the value as the closure left
    /// it, and subscribers are notified before the panic continues.
    ///
    /// # Panics
    ///
    /// Panics if the signal is gone (see [`Signal`]), and inside this
    /// signal's own `update` or [`with`](Self::with) closure.
    #[track_caller]
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        if let Err(reason) = runtime::update_value(self.id, f) {
            unavailable("Signal", self.created_at, "update", reason);
        }
    }

    /// A `Send` handle that sets this signal from any thread. The value is
    /// applied on the UI thread when it next runs queued tasks; a value sent
    /// after the signal was disposed is dropped.
    #[cfg(feature = "async")]
    pub fn sender(&self) -> SignalSender<T>
    where
        T: Send,
    {
        SignalSender {
            id: self.id,
            created_at: self.created_at,
            queue: crate::task::ui_queue(),
            _marker: PhantomData,
        }
    }

    /// Get the underlying [`SignalId`] for advanced use.
    pub fn id(&self) -> SignalId {
        self.id
    }
}

/// Create a new signal with the given initial value.
///
/// The signal belongs to the current scope and is freed with it; see
/// [`Signal`].
///
/// # Example
/// ```
/// use div::create_signal;
///
/// let count = create_signal(0);
/// assert_eq!(count.get(), 0);
/// count.set(1);
/// assert_eq!(count.get(), 1);
/// ```
#[track_caller]
pub fn create_signal<T: 'static>(initial: T) -> Signal<T> {
    Signal {
        id: runtime::create_value(Some(Rc::new(initial))),
        created_at: Location::caller(),
        _marker: PhantomData,
    }
}

/// Sets a [`Signal`] from any thread. See [`Signal::sender`].
#[cfg(feature = "async")]
pub struct SignalSender<T: Send + 'static> {
    id: SignalId,
    created_at: &'static Location<'static>,
    queue: std::sync::Arc<crate::task::UiQueue>,
    _marker: PhantomData<fn(T)>,
}

#[cfg(feature = "async")]
impl<T: Send + 'static> Clone for SignalSender<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            created_at: self.created_at,
            queue: self.queue.clone(),
            _marker: PhantomData,
        }
    }
}

#[cfg(feature = "async")]
impl<T: Send + 'static> SignalSender<T> {
    /// Set the signal to `value` when the UI thread next runs queued tasks.
    /// If the signal is gone by then, this does nothing.
    pub fn send(&self, value: T) {
        let id = self.id;
        let created_at = self.created_at;
        self.queue.push_job(Box::new(move || {
            Signal::<T> {
                id,
                created_at,
                _marker: PhantomData,
            }
            .set(value);
        }));
    }
}

#[cfg(feature = "async")]
impl<T: Send + 'static> std::fmt::Debug for SignalSender<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignalSender")
            .field("id", &self.id)
            .finish()
    }
}

// ── Memo ─────────────────────────────────────────────────────────────

/// A derived/computed signal that caches its result.
///
/// `Memo<T>` re-computes only when one of its dependencies changes, and
/// only propagates if the new value differs from the cached one
/// (requires [`PartialEq`]).
///
/// A memo belongs to the scope it was created in, as a [`Signal`] does:
/// reading it after that scope was disposed panics, and
/// [`try_get`](Self::try_get) returns `None`.
pub struct Memo<T: 'static> {
    signal: Signal<T>,
}

impl<T: 'static> Copy for Memo<T> {}
impl<T: 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> std::fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memo")
            .field("signal", &self.signal)
            .finish()
    }
}

impl<T: Clone + 'static> Memo<T> {
    /// Read the current value, cloning it out. Subscribes the calling effect,
    /// if any.
    ///
    /// The value is always up to date: if a dependency changed and the memo
    /// has not been computed since, as inside [`batch`](crate::batch), it is
    /// computed now.
    ///
    /// # Panics
    ///
    /// Panics if the memo is gone, and if it is read by its own computation.
    /// If the computation panics, so does every read, until a dependency
    /// changes and it succeeds; it is not computed again before that.
    #[track_caller]
    pub fn get(&self) -> T {
        read(
            "Memo",
            self.signal.id,
            self.signal.created_at,
            "get",
            T::clone,
        )
    }

    /// As [`get`](Self::get), without subscribing the running effect.
    #[track_caller]
    pub fn get_untracked(&self) -> T {
        let Signal { id, created_at, .. } = self.signal;
        read_untracked("Memo", id, created_at, "get_untracked", T::clone)
    }

    /// As [`get`](Self::get), but `None` if the memo is gone.
    #[track_caller]
    pub fn try_get(&self) -> Option<T> {
        try_read("Memo", self.signal.id, self.signal.created_at)
    }
}

impl<T: 'static> Memo<T> {
    /// Read the current value in place, without cloning it, and subscribe the
    /// running effect as [`get`](Self::get) does.
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        read("Memo", self.signal.id, self.signal.created_at, "with", f)
    }

    /// As [`with`](Self::with), without subscribing the running effect to
    /// this memo. Other signals `f` reads are tracked as usual.
    #[track_caller]
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let Signal { id, created_at, .. } = self.signal;
        read_untracked("Memo", id, created_at, "with_untracked", f)
    }
}

/// Create a memo: a derived signal that recomputes when its dependencies change.
///
/// `f` runs once now and once for each change of what it read. The result is
/// only stored (and readers only notified) when it differs from the previous
/// one.
///
/// Each run has a scope of its own, so what `f` creates, such as a signal in
/// its result, lives as long as the result does: it is freed when a different
/// result replaces that one. What a run created whose result is equal, and so
/// not kept, is freed at once. An [`on_cleanup`](crate::on_cleanup) in `f`
/// follows the same rule.
///
/// # Example
/// ```
/// use div::{create_memo, create_signal};
///
/// let a = create_signal(2);
/// let doubled = create_memo(move || a.get() * 2);
/// assert_eq!(doubled.get(), 4);
/// ```
#[track_caller]
pub fn create_memo<T: PartialEq + 'static>(f: impl Fn() -> T + 'static) -> Memo<T> {
    let created_at = Location::caller();
    let id = runtime::create_value(None);
    let compute = move || {
        let value = f();
        let unchanged = runtime::stored_value(id)
            .is_some_and(|stored| runtime::untracked(|| value == *typed::<T>(&*stored)));
        match unchanged {
            true => runtime::drop_unowned(value),
            false => runtime::store_memo(id, Rc::new(value)),
        }
    };
    runtime::create_computation(Rc::new(compute), Some(id), created_at);
    Memo {
        signal: Signal {
            id,
            created_at,
            _marker: PhantomData,
        },
    }
}

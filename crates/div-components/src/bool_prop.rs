//! [`BoolProp`], a yes-or-no prop such as `disabled` that can follow a
//! signal.

use std::rc::Rc;

use div::prelude::{create_effect, create_signal, on_cleanup, untrack, Element, Memo, Signal};

/// A yes-or-no prop: a plain `bool`, or a signal, memo or closure that the
/// component follows.
///
/// ```
/// use div::prelude::*;
/// use div_components::{Button, ButtonProps, Input, InputProps};
///
/// #[component]
/// fn Save() -> ViewNode {
///     let saving = create_signal(false);
///     let name = create_signal(String::new());
///     view! {
///         <div>
///             <Input input_type={"text"} disabled=saving />
///             <Button disabled={move || saving.get() || name.with(String::is_empty)}>"Save"</Button>
///             <Button disabled=true>"Never"</Button>
///         </div>
///     }
/// }
/// # let document = Document::new(200, 100).unwrap();
/// # with_document(&document, || create_scope(|| { Save(SaveProps::__builder().__build()); }));
/// ```
///
/// `saving.get()` is a plain `bool`, read once: give the signal itself, or a
/// closure.
#[derive(Clone)]
pub struct BoolProp(Source);

#[derive(Clone)]
enum Source {
    Fixed(bool),
    Read(Rc<dyn Fn() -> bool>),
}

impl BoolProp {
    /// The value now. Inside an effect, the effect reruns when it changes.
    pub fn get(&self) -> bool {
        match &self.0 {
            Source::Fixed(value) => *value,
            Source::Read(read) => read(),
        }
    }

    /// The value now, without making an effect depend on it.
    pub fn get_untracked(&self) -> bool {
        untrack(|| self.get())
    }

    /// The value, if it never changes.
    fn fixed(&self) -> Option<bool> {
        match self.0 {
            Source::Fixed(value) => Some(value),
            Source::Read(_) => None,
        }
    }

    /// True while this or `other` is.
    pub(crate) fn or(self, other: Self) -> Self {
        match (self.fixed(), other.fixed()) {
            (Some(true), _) | (_, Some(false)) => self,
            (Some(false), _) | (_, Some(true)) => other,
            (None, None) => Self::from(move || self.get() || other.get()),
        }
    }

    /// Call `apply` with `element` and the value: now, and after each change.
    pub(crate) fn follow(&self, element: &Element, apply: impl Fn(&Element, bool) + 'static) {
        if let Some(value) = self.fixed() {
            return apply(element, value);
        }
        let (own, weak) = (self.clone(), element.downgrade());
        create_effect(move || {
            let value = own.get();
            if let Some(element) = weak.upgrade() {
                untrack(|| apply(&element, value));
            }
        });
    }

    /// Give `element` each `(name, value)` attribute while this is true, and
    /// take it away while it isn't.
    pub(crate) fn attributes(
        &self,
        element: &Element,
        attributes: &'static [(&'static str, &'static str)],
    ) {
        if self.fixed() == Some(false) {
            return;
        }
        self.follow(element, move |element, on| {
            for (name, value) in attributes {
                if on {
                    element.set_attribute(name, value)
                } else {
                    element.remove_attribute(name).map(|_| ())
                }
                .unwrap_or_else(|error| panic!("change {name}: {error}"));
            }
        });
    }
}

/// The attributes of a disabled control.
pub(crate) const DISABLED: &[(&str, &str)] = &[("disabled", ""), ("data-disabled", "")];

impl Default for BoolProp {
    fn default() -> Self {
        Self::from(false)
    }
}

impl From<bool> for BoolProp {
    fn from(value: bool) -> Self {
        Self(Source::Fixed(value))
    }
}

/// False once the component that holds the signal is gone.
impl From<Signal<bool>> for BoolProp {
    fn from(signal: Signal<bool>) -> Self {
        Self::from(move || signal.try_get().unwrap_or(false))
    }
}

/// False once the component that holds the memo is gone.
impl From<Memo<bool>> for BoolProp {
    fn from(memo: Memo<bool>) -> Self {
        Self::from(move || memo.try_get().unwrap_or(false))
    }
}

impl<F: Fn() -> bool + 'static> From<F> for BoolProp {
    fn from(read: F) -> Self {
        Self(Source::Read(Rc::new(read)))
    }
}

impl std::fmt::Debug for BoolProp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BoolProp")
            .field(&self.get_untracked())
            .finish()
    }
}

/// Whether a primitive is disabled: by its options, or by a component that
/// shows it.
#[derive(Clone)]
pub(crate) struct Disabled {
    option: bool,
    shown: Signal<Vec<Rc<BoolProp>>>,
}

impl Disabled {
    #[track_caller]
    pub(crate) fn new(option: bool) -> Self {
        Self {
            option,
            shown: create_signal(Vec::new()),
        }
    }

    /// Whether it is disabled now. Inside an effect, the effect reruns when
    /// that changes.
    pub(crate) fn get(&self) -> bool {
        self.option
            || self
                .shown
                .try_get()
                .is_some_and(|props| props.iter().any(|prop| prop.get()))
    }

    /// As [`get`](Self::get), without making an effect depend on it.
    pub(crate) fn get_untracked(&self) -> bool {
        untrack(|| self.get())
    }

    /// Disable the primitive while `prop` is true, for as long as the
    /// component that calls this is there.
    pub(crate) fn add(&self, prop: BoolProp) {
        if prop.fixed() == Some(false) {
            return;
        }
        let entry = Rc::new(prop);
        let shown = self.shown;
        let own = entry.clone();
        shown.update(move |props| props.push(own));
        on_cleanup(move || {
            if shown.try_get().is_some() {
                shown.update(|props| props.retain(|prop| !Rc::ptr_eq(prop, &entry)));
            }
        });
    }

    pub(crate) fn prop(&self) -> BoolProp {
        let own = self.clone();
        BoolProp::from(move || own.get())
    }
}

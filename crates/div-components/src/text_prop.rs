//! Text sources shared by the styled controls.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::{create_effect, untrack, Element, Memo, Signal};

use crate::primitives::roving_focus::listen;
use crate::primitives::CommandState;

/// Text from a string, signal, memo or closure. A borrowed string is copied.
///
/// A `Signal<String>` passed as a field's `value` also receives edits.
/// Use `value={move || text.get()}` for a one-way source. Placeholders and
/// reset defaults only read their sources.
#[derive(Clone, Default)]
pub struct TextProp(Source);

#[derive(Clone, Default)]
enum Source {
    #[default]
    Missing,
    Fixed(String),
    Writable(Signal<String>),
    Read(Rc<dyn Fn() -> String>),
}

impl From<String> for TextProp {
    fn from(text: String) -> Self {
        Self(Source::Fixed(text))
    }
}

impl From<&str> for TextProp {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl From<&String> for TextProp {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

// Keep a single Option conversion so existing bare `None` calls infer its type.
impl From<Option<&str>> for TextProp {
    fn from(text: Option<&str>) -> Self {
        text.map(Self::from).unwrap_or_default()
    }
}

impl From<Signal<String>> for TextProp {
    fn from(signal: Signal<String>) -> Self {
        Self(Source::Writable(signal))
    }
}

impl From<Signal<&'static str>> for TextProp {
    fn from(signal: Signal<&'static str>) -> Self {
        Self::from(move || signal.try_get().unwrap_or_default())
    }
}

impl<T: Clone + Into<String> + 'static> From<Memo<T>> for TextProp {
    fn from(memo: Memo<T>) -> Self {
        Self::from(move || memo.try_get().map(Into::into).unwrap_or_default())
    }
}

impl<F, T> From<F> for TextProp
where
    F: Fn() -> T + 'static,
    T: Into<String>,
{
    fn from(read: F) -> Self {
        Self(Source::Read(Rc::new(move || read().into())))
    }
}

impl TextProp {
    /// Read the text, subscribing the current effect. Omitted text is empty.
    pub fn get(&self) -> String {
        match &self.0 {
            Source::Missing => String::new(),
            Source::Fixed(text) => text.clone(),
            Source::Writable(signal) => signal.try_get().unwrap_or_default(),
            Source::Read(read) => read(),
        }
    }

    /// Read an initial choice without subscribing the view that creates the menu.
    pub(crate) fn initial(&self) -> String {
        untrack(|| self.get())
    }

    fn follow(self, field: &Element, apply: impl Fn(&Element, &str) + 'static) {
        match self.0 {
            Source::Missing => {}
            Source::Fixed(text) => untrack(|| apply(field, &text)),
            _ => {
                let weak = field.downgrade();
                create_effect(move || {
                    if let Some(field) = weak.upgrade() {
                        let text = self.get();
                        untrack(|| apply(&field, &text));
                    }
                });
            }
        }
    }

    pub(crate) fn set_placeholder(self, field: &Element) {
        self.follow(field, |field, text| {
            field
                .set_attribute("placeholder", text)
                .expect("set placeholder");
        });
    }

    pub(crate) fn set_default(self, field: &Element) {
        self.follow(field, |field, text| {
            field
                .set_default_value(text)
                .expect("set field reset value");
        });
    }

    pub(crate) fn set_value(self, field: &Element) {
        if let Source::Writable(signal) = self.0 {
            let weak = field.downgrade();
            let publish = move |reset: bool| {
                if let Some(field) = weak.upgrade() {
                    if let Some(text) = field.control_value().expect("read edited field") {
                        // Reset cleared the dirty flag. Re-establish the live
                        // value before a later default can change the field
                        // independently of its bound signal.
                        if reset {
                            field
                                .set_control_value(&text)
                                .expect("restore live field binding");
                        }
                        signal.set(text);
                    }
                }
            };
            let edit = publish.clone();
            listen(field, "input", move |_| edit(false));
            field
                .on_form_reset(move || publish(true))
                .expect("follow field reset");
        }
        // An explicit initial value puts the field in dirty-value mode even
        // if it equals the default. Echoing an edit would clear user-edit
        // state and interfere with constraint validation.
        let first = Cell::new(true);
        self.follow(field, move |field, text| {
            if first.replace(false)
                || field.control_value().expect("read field").as_deref() != Some(text)
            {
                field.set_control_value(text).expect("set live field value");
            }
        });
    }

    pub(crate) fn set_search(self, field: &Element, state: CommandState) {
        let target = state.clone();
        self.clone()
            .follow(field, move |_, text| target.set_search(text));
        if let Source::Writable(signal) = self.0 {
            // The command may also clear its search when a popup closes.
            create_effect(move || {
                let search = state.search();
                if untrack(|| signal.try_get()).is_some_and(|old| old != search) {
                    signal.set(search);
                }
            });
        }
    }
}

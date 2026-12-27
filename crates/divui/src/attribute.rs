//! Attribute, class, style and property values in `view!`.
//!
//! `view!` turns `name={expression}` into two steps:
//!
//! 1. **Where the value comes from.** An expression that can read a signal
//!    (`{count.get() > 3}`) runs in an effect and runs again when the signal
//!    changes. A variable, a field or a literal is read once, by reference;
//!    if it holds a [`Signal`], a [`Memo`] or a closure it is followed too.
//!    [`Source`] picks between these by type.
//! 2. **What the value means.** A `bool` attribute is present or absent, an
//!    `Option` leaves the attribute out for `None`, and everything else is
//!    text. [`AttributeValue`] and [`ClassValue`] say so for a type; any
//!    other type with `Display` is text.
//!
//! Both picks use autoref specialization, as `{expression}` children do (see
//! `view_child.rs`): the macro calls a method on `&&&&Value`, and method
//! resolution takes the most specific impl.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::element::{class_tokens, Element, WeakElement};
use crate::typed_style::{Style, StyleProperty, StyleValue};
use crate::{Memo, Signal};

// ─── Attribute values ──────────────────────────────────────────

/// A value an attribute in `view!` can take.
///
/// `view!` takes any type with `Display` as text. Implement this for a type
/// of your own that should sometimes leave the attribute out:
///
/// ```
/// use div::AttributeValue;
///
/// struct Tooltip(String);
///
/// impl AttributeValue for Tooltip {
///     fn attribute_value(&self, _name: &str) -> Option<String> {
///         (!self.0.is_empty()).then(|| self.0.clone())
///     }
/// }
/// ```
pub trait AttributeValue {
    /// The text of the attribute called `name`, or `None` to leave it out.
    fn attribute_value(&self, name: &str) -> Option<String>;
}

/// Whether `name` is an attribute whose values are the words `true` and
/// `false`, so that leaving it out means something else than `false`: the
/// states and properties of WAI-ARIA, an application's `data-*`, and the
/// HTML Standard's enumerated attributes with those keywords.
fn is_true_false_attribute(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("aria-")
        || name.starts_with("data-")
        || matches!(
            name.as_str(),
            "contenteditable" | "draggable" | "spellcheck" | "writingsuggestions"
        )
}

impl AttributeValue for bool {
    /// HTML's boolean attributes are true when present, whatever their
    /// value, so `false` leaves the attribute out. The attributes whose
    /// values are the words `true` and `false` (`aria-*`, `data-*`,
    /// `draggable`, `contenteditable`, `spellcheck`) get the word.
    fn attribute_value(&self, name: &str) -> Option<String> {
        if is_true_false_attribute(name) {
            Some(self.to_string())
        } else {
            self.then(String::new)
        }
    }
}

impl<T: AttributeValue> AttributeValue for Option<T> {
    fn attribute_value(&self, name: &str) -> Option<String> {
        self.as_ref().and_then(|value| value.attribute_value(name))
    }
}

impl<T: AttributeValue + ?Sized> AttributeValue for &T {
    fn attribute_value(&self, name: &str) -> Option<String> {
        (**self).attribute_value(name)
    }
}

macro_rules! text_values {
    ($($ty:ty),* $(,)?) => {$(
        impl AttributeValue for $ty {
            fn attribute_value(&self, _name: &str) -> Option<String> {
                Some(self.to_string())
            }
        }
    )*};
}

text_values!(
    str,
    String,
    std::borrow::Cow<'_, str>,
    Rc<str>,
    std::sync::Arc<str>,
    char,
    f32,
    f64,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    crate::typed_style::stylesheet::ClassId,
);

// ─── Class values ──────────────────────────────────────────────

/// A value `class={..}` can take: text, an `Option` of one, a list of them,
/// a class of a `stylesheet!` or a [`ScopedStyle`](crate::ScopedStyle).
pub trait ClassValue {
    /// Append this value's class names to `classes`, separated by spaces.
    /// `element` is the element that gets them.
    fn add_classes(&self, element: &Element, classes: &mut String);
}

fn push_classes(classes: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if !classes.is_empty() {
        classes.push(' ');
    }
    classes.push_str(text);
}

macro_rules! class_text {
    ($($ty:ty),* $(,)?) => {$(
        impl ClassValue for $ty {
            fn add_classes(&self, _element: &Element, classes: &mut String) {
                push_classes(classes, self);
            }
        }
    )*};
}

class_text!(
    str,
    String,
    std::borrow::Cow<'_, str>,
    Rc<str>,
    std::sync::Arc<str>,
    crate::typed_style::stylesheet::ClassId,
);

impl ClassValue for crate::ScopedStyle {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        element
            .document
            .adopt_scoped(self)
            .expect("adopt a scoped style");
        push_classes(classes, self.class());
    }
}

impl<T: ClassValue + ?Sized> ClassValue for &T {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        (**self).add_classes(element, classes);
    }
}

impl<T: ClassValue> ClassValue for Option<T> {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        if let Some(value) = self {
            value.add_classes(element, classes);
        }
    }
}

impl<T: ClassValue> ClassValue for [T] {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        for value in self {
            value.add_classes(element, classes);
        }
    }
}

impl<T: ClassValue, const N: usize> ClassValue for [T; N] {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        self.as_slice().add_classes(element, classes);
    }
}

impl<T: ClassValue> ClassValue for Vec<T> {
    fn add_classes(&self, element: &Element, classes: &mut String) {
        self.as_slice().add_classes(element, classes);
    }
}

macro_rules! class_tuples {
    ($(($($name:ident $index:tt),+))*) => {$(
        impl<$($name: ClassValue),+> ClassValue for ($($name,)+) {
            fn add_classes(&self, element: &Element, classes: &mut String) {
                $(self.$index.add_classes(element, classes);)+
            }
        }
    )*};
}

class_tuples! {
    (A 0)
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4)
    (A 0, B 1, C 2, D 3, E 4, F 5)
}

// ─── Where a value comes from ──────────────────────────────────

/// A value written in `view!`, borrowed, until its source is known.
pub struct Source<T>(pub T);

/// A plain value: read once.
pub struct Once<'a, T>(&'a T);

/// A signal, a memo or a closure: read again when it changes.
pub struct Live<T>(Box<dyn Fn() -> T>);

impl<T> Once<'_, T> {
    pub fn __each(self, apply: impl FnOnce(&T)) {
        apply(self.0);
    }
    pub fn __now(self, apply: impl FnOnce(&T)) {
        apply(self.0);
    }
}

impl<T: 'static> Live<T> {
    /// Apply each value in an effect of its own.
    pub fn __each(self, apply: impl Fn(&T) + 'static) {
        follow(move || apply(&(self.0)()));
    }
    /// Apply the current value; the running effect follows it.
    pub fn __now(self, apply: impl FnOnce(&T)) {
        apply(&(self.0)());
    }
}

pub trait __SourceSignal {
    type Item;
    fn __source(&self) -> Live<Self::Item>;
}

macro_rules! signal_sources {
    ($($signal:ident)*) => {$(
        impl<T: Clone + 'static> __SourceSignal for &&Source<&$signal<T>> {
            type Item = T;
            fn __source(&self) -> Live<T> {
                let signal = *self.0;
                Live(Box::new(move || signal.get()))
            }
        }
        impl<T: Clone + 'static> __SourceSignal for &&Source<&&$signal<T>> {
            type Item = T;
            fn __source(&self) -> Live<T> {
                let signal = **self.0;
                Live(Box::new(move || signal.get()))
            }
        }
    )*};
}

signal_sources!(Signal Memo);

pub trait __SourceClosure {
    type Item;
    fn __source(&self) -> Live<Self::Item>;
}

impl<T: 'static, F: Fn() -> T + Clone + 'static> __SourceClosure for &Source<&F> {
    type Item = T;
    fn __source(&self) -> Live<T> {
        Live(Box::new(self.0.clone()))
    }
}

pub trait __SourceOnce<'a> {
    type Item;
    fn __source(&self) -> Once<'a, Self::Item>;
}

impl<'a, T> __SourceOnce<'a> for Source<&'a T> {
    type Item = T;
    fn __source(&self) -> Once<'a, T> {
        Once(self.0)
    }
}

/// Run `apply` in an effect, and drop it after the first run if it read no
/// signal: nothing can run it again.
#[track_caller]
pub fn follow(apply: impl Fn() + 'static) {
    let created_at = std::panic::Location::caller();
    let effect = crate::runtime::create_computation(Rc::new(apply), None, created_at);
    if let Some(effect) = effect {
        crate::runtime::free_idle_effect(effect);
    }
}

// ─── What a value means ────────────────────────────────────────

/// A value written in `view!`, borrowed, until its meaning is known.
pub struct Value<T>(pub T);

pub trait __KnownAttribute {
    fn __attribute(&self, name: &str) -> Option<String>;
}

impl<T: AttributeValue + ?Sized> __KnownAttribute for &&&Value<&T> {
    fn __attribute(&self, name: &str) -> Option<String> {
        self.0.attribute_value(name)
    }
}

pub trait __OptionalText {
    fn __attribute(&self, name: &str) -> Option<String>;
    fn __class(&self, element: &Element, classes: &mut String);
}

impl<T: ToString> __OptionalText for &&Value<&Option<T>> {
    fn __attribute(&self, _name: &str) -> Option<String> {
        self.0.as_ref().map(ToString::to_string)
    }
    fn __class(&self, _element: &Element, classes: &mut String) {
        if let Some(value) = self.0 {
            push_classes(classes, &value.to_string());
        }
    }
}

pub trait __Text {
    fn __attribute(&self, name: &str) -> Option<String>;
    fn __class(&self, element: &Element, classes: &mut String);
}

impl<T: ToString + ?Sized> __Text for &Value<&T> {
    fn __attribute(&self, _name: &str) -> Option<String> {
        Some(self.0.to_string())
    }
    fn __class(&self, _element: &Element, classes: &mut String) {
        push_classes(classes, &self.0.to_string());
    }
}

/// Not usable as a value.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the value of an attribute in `view!`",
    label = "neither text (`Display`), a `bool`, an `Option` of those, nor an `AttributeValue`",
    note = "read a signal inside another value with `.get()`"
)]
pub trait AttributeExpression {}

pub trait __NotAValue {
    type Inner;
    fn __attribute(&self, name: &str) -> Option<String>
    where
        Self::Inner: AttributeExpression;
    fn __class(&self, element: &Element, classes: &mut String)
    where
        Self::Inner: AttributeExpression;
}

impl<T> __NotAValue for Value<&T> {
    type Inner = T;
    fn __attribute(&self, _name: &str) -> Option<String>
    where
        T: AttributeExpression,
    {
        unreachable!("no type implements AttributeExpression")
    }
    fn __class(&self, _element: &Element, _classes: &mut String)
    where
        T: AttributeExpression,
    {
        unreachable!("no type implements AttributeExpression")
    }
}

pub trait __KnownClass {
    fn __class(&self, element: &Element, classes: &mut String);
}

impl<T: ClassValue + ?Sized> __KnownClass for &&&Value<&T> {
    fn __class(&self, element: &Element, classes: &mut String) {
        self.0.add_classes(element, classes);
    }
}

/// A `bool`, for `class:name` and `prop:checked`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `bool`",
    label = "`class:name={{..}}`, `prop:checked` and `prop:indeterminate` take a `bool`, a \
             `Signal<bool>` or a closure returning one"
)]
pub trait Truth {
    fn truth(&self) -> bool;
}

impl Truth for bool {
    fn truth(&self) -> bool {
        *self
    }
}

impl<T: Truth> Truth for &T {
    fn truth(&self) -> bool {
        (**self).truth()
    }
}

pub fn truth<T: Truth>(value: &T) -> bool {
    value.truth()
}

// ─── Styles ────────────────────────────────────────────────────

/// What `style:property={..}` writes: a value of the property's own type
/// `T`, CSS text, or nothing, which removes the declaration.
pub enum StyleWrite<T> {
    Typed(T),
    Text(String),
    Remove,
}

/// The type of a property that only takes CSS text: a shorthand or a custom
/// property. It has no values.
pub enum TextOnly {}

impl From<TextOnly> for StyleValue {
    fn from(value: TextOnly) -> Self {
        match value {}
    }
}

/// The properties' plain number types, from a Rust integer.
pub trait FromInteger {
    fn from_integer(value: i128) -> Self;
}

impl FromInteger for f32 {
    fn from_integer(value: i128) -> Self {
        value as f32
    }
}

impl FromInteger for i32 {
    fn from_integer(value: i128) -> Self {
        value.clamp(i32::MIN.into(), i32::MAX.into()) as i32
    }
}

pub trait __StyleInteger {
    fn __style<T: FromInteger>(&self) -> StyleWrite<T>;
}

macro_rules! style_integers {
    ($($ty:ty)*) => {$(
        impl __StyleInteger for &&&Value<&$ty> {
            fn __style<T: FromInteger>(&self) -> StyleWrite<T> {
                StyleWrite::Typed(T::from_integer(*self.0 as i128))
            }
        }
    )*};
}

style_integers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

/// A Rust float: a property with a fraction takes it, an integer one not.
pub trait FromFloat {
    fn from_float(value: f64) -> Self;
}

impl FromFloat for f32 {
    fn from_float(value: f64) -> Self {
        value as f32
    }
}

pub trait __StyleFloat {
    fn __style<T: FromFloat>(&self) -> StyleWrite<T>;
}

impl __StyleFloat for &&&Value<&f32> {
    fn __style<T: FromFloat>(&self) -> StyleWrite<T> {
        StyleWrite::Typed(T::from_float((*self.0).into()))
    }
}

impl __StyleFloat for &&&Value<&f64> {
    fn __style<T: FromFloat>(&self) -> StyleWrite<T> {
        StyleWrite::Typed(T::from_float(*self.0))
    }
}

pub trait __StyleText {
    fn __style<T>(&self) -> StyleWrite<T>;
}

macro_rules! style_text {
    ($($ty:ty)*) => {$(
        impl __StyleText for &&&Value<&$ty> {
            fn __style<T>(&self) -> StyleWrite<T> {
                StyleWrite::Text(self.0.to_string())
            }
        }
        impl __StyleText for &&&Value<&Option<$ty>> {
            fn __style<T>(&self) -> StyleWrite<T> {
                match self.0 {
                    Some(text) => StyleWrite::Text(text.to_string()),
                    None => StyleWrite::Remove,
                }
            }
        }
    )*};
}

style_text!(String &str &String std::borrow::Cow<'_, str>);

pub trait __StyleTyped {
    type Input;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        Self::Input: Into<T>;
}

impl<V: Clone + Into<StyleValue>> __StyleTyped for &&Value<&V> {
    type Input = V;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        V: Into<T>,
    {
        StyleWrite::Typed(self.0.clone().into())
    }
}

pub trait __StyleOptional {
    type Input;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        Self::Input: Into<T>;
}

impl<V: Clone + Into<StyleValue>> __StyleOptional for &Value<&Option<V>> {
    type Input = V;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        V: Into<T>,
    {
        match self.0 {
            Some(value) => StyleWrite::Typed(value.clone().into()),
            None => StyleWrite::Remove,
        }
    }
}

/// Not usable as a style value.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a style value in `view!`",
    label = "neither a value of the property's type, CSS text, nor an `Option` of those"
)]
pub trait StyleExpression {}

pub trait __NotAStyle {
    type Inner;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        Self::Inner: StyleExpression;
}

impl<V> __NotAStyle for Value<&V> {
    type Inner = V;
    fn __style<T>(&self) -> StyleWrite<T>
    where
        V: StyleExpression,
    {
        unreachable!("no type implements StyleExpression")
    }
}

/// A block of declarations `style={..}` takes: a [`Style`], a reference to
/// one, or an `Option` of one.
pub trait StyleBlock {
    fn style_block(&self) -> Style;
}

impl StyleBlock for Style {
    fn style_block(&self) -> Style {
        self.clone()
    }
}

impl<T: StyleBlock> StyleBlock for &T {
    fn style_block(&self) -> Style {
        (**self).style_block()
    }
}

impl<T: StyleBlock> StyleBlock for Option<T> {
    fn style_block(&self) -> Style {
        self.as_ref().map(T::style_block).unwrap_or_default()
    }
}

pub trait __StyleBlockValue {
    fn __style_block(&self, target: &Target);
}

impl<T: StyleBlock> __StyleBlockValue for &&&Value<&T> {
    fn __style_block(&self, target: &Target) {
        target.style_block(self.0.style_block());
    }
}

pub trait __StyleBlockOptionalText {
    fn __style_block(&self, target: &Target);
}

impl<T: ToString> __StyleBlockOptionalText for &&Value<&Option<T>> {
    fn __style_block(&self, target: &Target) {
        target.attribute("style", self.0.as_ref().map(ToString::to_string));
    }
}

pub trait __StyleBlockText {
    fn __style_block(&self, target: &Target);
}

impl<T: ToString> __StyleBlockText for &Value<&T> {
    fn __style_block(&self, target: &Target) {
        target.attribute("style", Some(self.0.to_string()));
    }
}

/// Bring the dispatch traits into scope for the generated code.
pub mod traits {
    pub use super::{
        __KnownAttribute as _, __KnownClass as _, __NotAStyle as _, __NotAValue as _,
        __OptionalText as _, __SourceClosure as _, __SourceOnce as _, __SourceSignal as _,
        __StyleBlockOptionalText as _, __StyleBlockText as _, __StyleBlockValue as _,
        __StyleFloat as _, __StyleInteger as _, __StyleOptional as _, __StyleText as _,
        __StyleTyped as _, __Text as _,
    };
}

// ─── The element a value goes to ───────────────────────────────

/// The element an attribute was written on. It does not keep the element
/// alive, so an effect holding one does not either.
pub struct Target {
    element: WeakElement,
    /// What the last `style={..}` block set, to take away what the next one
    /// no longer has.
    block: RefCell<Style>,
}

impl Target {
    pub fn new(element: &Element) -> Self {
        Self {
            element: element.downgrade(),
            block: RefCell::default(),
        }
    }

    pub fn element(&self) -> Option<Element> {
        self.element.upgrade()
    }

    /// Set the attribute, or remove it for `None`.
    pub fn attribute(&self, name: &str, value: Option<String>) {
        let Some(element) = self.element() else {
            return;
        };
        match value {
            Some(value) => element.set_attribute(name, &value),
            None => element.remove_attribute(name).map(|_| ()),
        }
        .unwrap_or_else(|error| panic!("set the attribute `{name}`: {error}"));
    }

    /// Set the `class` attribute to what `write` appends.
    pub fn class(&self, write: impl FnOnce(&Element, &mut String)) {
        if let Some(element) = self.element() {
            let mut classes = String::new();
            write(&element, &mut classes);
            self.attribute("class", (!classes.is_empty()).then_some(classes));
        }
    }

    /// Set a custom property, or remove it for `None`.
    pub fn custom_property(&self, name: &str, value: Option<String>) {
        self.style::<TextOnly>(
            name,
            None,
            value.map_or(StyleWrite::Remove, StyleWrite::Text),
        );
    }

    /// Set the live value of a form control. A field that already has the
    /// value is left alone, whatever it shows for it: the caret of someone
    /// typing does not move, and "1." can become "1.5".
    pub fn value(&self, value: Option<String>) {
        if let Some(element) = self.element() {
            element
                .document
                .follow_control_value(element.handle, &value.unwrap_or_default())
                .unwrap_or_else(|error| panic!("set `prop:value`: {error}"));
        }
    }

    pub fn checked(&self, checked: bool) {
        if let Some(element) = self.element() {
            element
                .set_checked(checked)
                .unwrap_or_else(|error| panic!("set `prop:checked`: {error}"));
        }
    }

    pub fn indeterminate(&self, indeterminate: bool) {
        if let Some(element) = self.element() {
            element
                .set_indeterminate(indeterminate)
                .unwrap_or_else(|error| panic!("set `prop:indeterminate`: {error}"));
        }
    }

    pub fn text_content(&self, text: Option<String>) {
        if let Some(element) = self.element() {
            element
                .set_text(&text.unwrap_or_default())
                .unwrap_or_else(|error| panic!("set `prop:textContent`: {error}"));
        }
    }

    /// Write one `style:property`. CSS text Div cannot read leaves the
    /// property as it was and is reported to `Document::on_error`, since it
    /// can come from data the application did not write.
    pub fn style<T: Into<StyleValue>>(
        &self,
        name: &str,
        property: Option<StyleProperty>,
        write: StyleWrite<T>,
    ) {
        let Some(element) = self.element() else {
            return;
        };
        let result = match (write, property) {
            (StyleWrite::Typed(value), Some(property)) => {
                element.set_property(property, value.into())
            }
            (StyleWrite::Typed(_), None) => unreachable!("a shorthand has no typed value"),
            (StyleWrite::Text(text), _) => element.set_style(name, &text),
            (StyleWrite::Remove, _) => element.remove_style(name).map(|_| ()),
        };
        if let Err(error) = result {
            element
                .document
                .report_error(&format!("`style:{name}` in view!: {error}"));
        }
    }

    pub fn style_block(&self, style: Style) {
        let Some(element) = self.element() else {
            return;
        };
        let previous = self.block.replace(style.clone());
        element
            .replace_style_block(&previous, &style)
            .unwrap_or_else(|error| panic!("set the `style` block: {error}"));
    }
}

/// The classes of an element with more than one source of them: `class=` and
/// any number of `class:name=`. Each source keeps its own part, so a change
/// of one leaves the others as they are. A name with a `class:name=` is on
/// the element exactly when that says so.
pub struct ClassList {
    element: WeakElement,
    base: RefCell<Vec<String>>,
    toggles: RefCell<Vec<(&'static str, bool)>>,
    ready: Cell<bool>,
}

impl ClassList {
    pub fn new(element: &Element, bases: usize) -> Rc<Self> {
        Rc::new(Self {
            element: element.downgrade(),
            base: RefCell::new(vec![String::new(); bases]),
            toggles: RefCell::default(),
            ready: Cell::new(false),
        })
    }

    pub fn element(&self) -> Option<Element> {
        self.element.upgrade()
    }

    pub fn base(&self, index: usize, classes: String) {
        self.base.borrow_mut()[index] = classes;
        self.write();
    }

    pub fn toggle(&self, name: &'static str, on: bool) {
        let mut toggles = self.toggles.borrow_mut();
        match toggles.iter_mut().find(|(other, _)| *other == name) {
            Some(toggle) => toggle.1 = on,
            None => toggles.push((name, on)),
        }
        drop(toggles);
        self.write();
    }

    /// Every source has given its first value: set the attribute, and set it
    /// again on each change from now on.
    pub fn ready(&self) {
        self.ready.set(true);
        self.write();
    }

    fn write(&self) {
        if !self.ready.get() {
            return;
        }
        let Some(element) = self.element() else {
            return;
        };
        let toggles = self.toggles.borrow();
        let base = self.base.borrow();
        let mut classes = String::new();
        for name in base.iter().flat_map(|text| class_tokens(text)) {
            if !toggles.iter().any(|(toggle, _)| *toggle == name) {
                push_classes(&mut classes, name);
            }
        }
        for (name, on) in toggles.iter() {
            if *on {
                push_classes(&mut classes, name);
            }
        }
        if classes.is_empty() && base.iter().all(String::is_empty) {
            element.remove_attribute("class").map(|_| ())
        } else {
            element.set_class(&classes)
        }
        .expect("set the class attribute");
    }
}

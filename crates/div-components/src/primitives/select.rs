//! Select: the headless single-value select behind shadcn/ui's `Select`,
//! written for Div from the WAI-ARIA Authoring Practices Guide's
//! "Select-Only Combobox" pattern. It is not a port.
//!
//! - The trigger is a `button` with `role="combobox"`, `aria-expanded`,
//!   `aria-controls` naming the listbox, `aria-autocomplete="none"`,
//!   `data-state`, and `data-placeholder` while no value is chosen. A
//!   primary press opens the list; Enter, Space, ArrowDown and ArrowUp
//!   open it too. Typing a character while the list is closed chooses the
//!   next option whose text starts with what was typed in the last second.
//! - The value part shows the chosen option's text, else the placeholder.
//! - The list (`role="listbox"`) shows in a popup below the trigger
//!   at least as wide as the trigger. In the
//!   item-aligned position ([`SelectState::set_item_aligned`]) it lies over
//!   the trigger instead, the chosen option (else the first enabled one)
//!   level with the trigger and its text where the value's text starts;
//!   where that does not fit in the viewport it goes below as before. Opening focuses
//!   the chosen option, else the first enabled one. ArrowDown and ArrowUp
//!   move focus without wrapping; Home and End go to the first and last;
//!   typing moves focus as on the trigger. Enter, Space and a click choose
//!   the focused option and close the list; Escape and a press outside
//!   close it without choosing. Focus then returns to the trigger. Tab does
//!   nothing while the list is open.
//! - Options (`role="option"`) have `aria-selected`, `data-state`
//!   (`checked` or `unchecked`) and, when disabled, `aria-disabled` and
//!   `data-disabled`; disabled options take no focus and cannot be chosen.
//!   Moving the pointer over an option focuses it; leaving it focuses the
//!   list.
//!
//! Not built: scrolling the list in the item-aligned position to keep the
//! chosen option over the trigger near the viewport's edges (it goes below
//! the trigger instead), a press, drag and release choosing
//! in one gesture, the scroll buttons, right-to-left.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use div::prelude::{
    create_effect, current_document, on_cleanup, untrack, Element, Event, Signal, WeakElement,
};

use super::collection::sort_in_tree_order;
use super::controllable::{Controllable, OnChange};
use super::focus::KEEP_SCROLL;
use super::form_input::FormInput;
use super::id::unique_id;
use super::keys::{Held, Key};
use super::popup::{focus_option, Align, Popup};
use super::roving_focus::{is_primary_press, listen, same, set_attribute};
use crate::bool_prop::{BoolProp, Disabled, DISABLED};

/// How a [`SelectState`] starts.
#[derive(Clone, Default)]
pub struct SelectOptions {
    /// The chosen value, held by the caller (controlled), or `None`.
    pub value: Option<Signal<Option<String>>>,
    /// The value chosen at the start when uncontrolled.
    pub default_value: Option<String>,
    /// Called with the new value when the user chooses an option.
    pub on_value_change: Option<OnChange<Option<String>>>,
    /// Whether the list is open, held by the caller, or `None`.
    pub open: Option<Signal<bool>>,
    /// Whether the list starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes the list.
    pub on_open_change: Option<OnChange<bool>>,
    /// Whether the select takes no input.
    pub disabled: bool,
    /// Whether the form needs a value; also sets `aria-required="true"`.
    pub required: bool,
    /// The name the form's data has the value under. Without one, and
    /// outside a named field, nothing is sent.
    pub name: Option<String>,
    /// The id of the form that owns the control, when that isn't an ancestor.
    pub form: Option<String>,
}

struct Option_ {
    element: WeakElement,
    value: String,
    disabled: BoolProp,
}

struct Select {
    value: Controllable<Option<String>>,
    open: Controllable<bool>,
    disabled: Disabled,
    required: bool,
    name: Option<String>,
    form: Option<String>,
    /// The value a reset of the form returns to.
    initial: Option<String>,
    content_id: String,
    trigger: RefCell<Option<WeakElement>>,
    content: RefCell<Option<Element>>,
    popup: RefCell<Option<Rc<Popup>>>,
    options: RefCell<Vec<Option_>>,
    search: RefCell<(String, f64)>,
    refresh: RefCell<Vec<Weak<dyn Fn()>>>,
    /// The value part, whose text the item-aligned position lines up with.
    value_span: RefCell<Option<WeakElement>>,
    item_aligned: Cell<bool>,
}

/// The state of one select, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct SelectState {
    select: Rc<Select>,
}

impl SelectState {
    /// A new select in the current document.
    pub fn new(options: SelectOptions) -> Self {
        let value = match options.value {
            Some(signal) => {
                Controllable::controlled_for("Select", "value", signal, options.on_value_change)
            }
            None => Controllable::uncontrolled(options.default_value, options.on_value_change),
        };
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for("Select", "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        let initial = value.get_untracked();
        Self {
            select: Rc::new(Select {
                value,
                open,
                disabled: Disabled::new(options.disabled),
                required: options.required,
                name: options.name,
                form: options.form,
                initial,
                content_id: unique_id("select-content"),
                trigger: RefCell::new(None),
                content: RefCell::new(None),
                popup: RefCell::new(None),
                options: RefCell::new(Vec::new()),
                value_span: RefCell::new(None),
                item_aligned: Cell::new(false),
                search: RefCell::new((String::new(), f64::NEG_INFINITY)),
                refresh: RefCell::new(Vec::new()),
            }),
        }
    }

    /// The chosen value. Inside an effect, the effect reruns when it
    /// changes.
    pub fn value(&self) -> Option<String> {
        self.select.value.get()
    }

    /// Choose `value`, as the user does.
    pub fn set_value(&self, value: Option<String>) {
        self.select.value.set(value);
    }

    /// Whether the list is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.select.open.get()
    }

    /// Ask for the list to open or close, as the user does.
    pub fn set_open(&self, open: bool) {
        if open && self.select.disabled.get_untracked() {
            return;
        }
        self.select.open.set(open);
    }

    /// Whether the select takes no input. Inside an effect, the effect reruns
    /// when that changes.
    pub fn is_disabled(&self) -> bool {
        self.select.disabled.get()
    }

    /// Take no input while `disabled` is true, or the option is, for as long
    /// as the component that calls this is there. An open list closes.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.select.disabled.add(disabled.into());
    }

    /// The trigger: a `button` with `role="combobox"`.
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        set_attribute(&trigger, "role", "combobox");
        set_attribute(&trigger, "aria-controls", &self.select.content_id);
        set_attribute(&trigger, "aria-autocomplete", "none");
        if self.select.required {
            set_attribute(&trigger, "aria-required", "true");
        }
        self.select.disabled.prop().attributes(&trigger, DISABLED);
        *self.select.trigger.borrow_mut() = Some(trigger.downgrade());
        if let Some(popup) = self.select.popup.borrow().as_ref() {
            popup.set_trigger(&trigger);
        }
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            let empty = state.value().is_none();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(&trigger, "aria-expanded", bool_name(open));
                set_attribute(&trigger, "data-state", state_name(open));
                if empty {
                    set_attribute(&trigger, "data-placeholder", "");
                } else {
                    let _ = trigger.remove_attribute("data-placeholder");
                }
            }
        });
        let state = self.clone();
        create_effect(move || {
            if state.is_disabled() {
                untrack(|| {
                    if state.is_open() {
                        state.set_open(false);
                    }
                });
            }
        });
        let state = self.clone();
        listen(&trigger, "pointerdown", move |event| {
            if state.select.disabled.get_untracked() || !is_primary_press(event) {
                return;
            }
            if !state.is_open() {
                // Keep focus off the trigger, so the chosen option takes it.
                event.prevent_default();
                state.set_open(true);
            }
        });
        let state = self.clone();
        listen(&trigger, "keydown", move |event| {
            if state.select.disabled.get_untracked() {
                return;
            }
            match Key::of(event) {
                Some(Key::Space) if state.searching(event) => {}
                Some(Key::Enter | Key::Space | Key::ArrowDown | Key::ArrowUp) => {
                    event.prevent_default();
                    state.set_open(true);
                    return;
                }
                Some(_) => return,
                None => {}
            }
            if let Some(character) = typed(event) {
                // A closed select chooses the matching option at once.
                let current = state.value();
                let options = state.enabled_options();
                let current = options
                    .iter()
                    .position(|(_, value)| Some(value) == current.as_ref());
                if let Some(index) = state.typeahead(event, character, &options, current) {
                    state.set_value(Some(options[index].1.clone()));
                }
            }
        });
        trigger
    }

    /// The native select that the control's form reads, for right after
    /// `trigger` in the document. `name` stands in
    /// for the option. `None` when the form has no use for one: no name, and
    /// not required.
    pub fn form_input(&self, trigger: &Element, name: Option<&str>) -> Option<Element> {
        let own = &self.select;
        let name = own.name.as_deref().or(name);
        if name.is_none() && !own.required {
            return None;
        }
        let options = FormInput {
            kind: "select",
            name,
            form: own.form.as_deref(),
            required: own.required,
            disabled: own.disabled.prop(),
        };
        let state = self.clone();
        let value = move || state.value();
        let state = self.clone();
        let reset = move || state.select.value.restore(state.select.initial.clone());
        Some(options.select(trigger, value, reset))
    }

    /// The value part: a `span` showing the chosen option's text, else
    /// `placeholder`.
    pub fn value_text(&self, placeholder: &str) -> Element {
        self.value_text_prop(placeholder.into())
    }

    pub(crate) fn value_text_prop(&self, placeholder: crate::TextProp) -> Element {
        let span = create("span");
        set_attribute(&span, "data-slot", "select-value");
        *self.select.value_span.borrow_mut() = Some(span.downgrade());
        set(&span, &[("pointer-events", "none")]);
        // The placeholder itself can capture the select. The effect owns
        // the refresh callback and the select only keeps a weak reference.
        let state = self.clone();
        let weak = span.downgrade();
        let refresh: Rc<dyn Fn()> = Rc::new(move || {
            let Some(span) = weak.upgrade() else {
                return;
            };
            let text = state
                .value()
                .and_then(|value| state.option_text(&value))
                .unwrap_or_else(|| placeholder.get());
            span.set_text(&text).expect("set the value text");
        });
        {
            let mut callbacks = self.select.refresh.borrow_mut();
            callbacks.retain(|callback| callback.strong_count() > 0);
            callbacks.push(Rc::downgrade(&refresh));
        }
        create_effect(move || refresh());
        span
    }

    /// The list: a `role="listbox"` element, shown in a popup while the
    /// select is open. Build one per state.
    pub fn content(&self) -> Element {
        let content = create("div");
        set_attribute(&content, "id", &self.select.content_id);
        set_attribute(&content, "role", "listbox");
        set_attribute(&content, "tabindex", "-1");
        set_attribute(&content, "data-state", "closed");
        set(&content, &[("outline-style", "none")]);
        let popup = Popup::new(&content);
        if let Some(trigger) = self.trigger_element() {
            popup.set_trigger(&trigger);
        }
        popup.set_placement(Align::Start, 4.0);
        let select = Rc::downgrade(&self.select);
        popup.align_over(move |anchor, natural| {
            let state = SelectState {
                select: select.upgrade()?,
            };
            state.aligned_position(anchor, natural)
        });
        *self.select.popup.borrow_mut() = Some(popup);
        *self.select.content.borrow_mut() = Some(content.clone());

        let state = self.clone();
        listen(&content, "keydown", move |event| state.key_down(event));
        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });
        // The popup lives on the body, outside the component: take it away
        // with the component, even while open.
        let state = self.clone();
        on_cleanup(move || {
            if let Some(popup) = state.select.popup.borrow().clone() {
                popup.dispose();
            }
        });
        content
    }

    /// Whether the list lies over the trigger, the chosen option level with
    /// it (shadcn's default `item-aligned` position), rather than below it.
    pub fn set_item_aligned(&self, item_aligned: bool) {
        self.select.item_aligned.set(item_aligned);
    }

    /// Where the list goes in the item-aligned position, measured with the
    /// list at the origin (`natural`): its option to line up (the chosen
    /// one, else the first enabled one) level with the trigger, and that
    /// option's text, after its left padding, under the value's text.
    fn aligned_position(&self, anchor: div::Rect, natural: div::Rect) -> Option<(f32, f32)> {
        if !self.select.item_aligned.get() {
            return None;
        }
        let options = self.enabled_options();
        let chosen = self.value();
        let item = options
            .iter()
            .find(|(_, value)| Some(value) == chosen.as_ref())
            .or_else(|| options.first())
            .map(|(element, _)| element.clone())?;
        let rect = item.bounding_rect().ok()??;
        let padding = item.computed_style().ok()?.padding_left.value();
        let text_start = rect.x + padding - natural.x;
        let value_start = self
            .select
            .value_span
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
            .and_then(|span| span.bounding_rect().ok().flatten())
            .map_or(anchor.x, |span| span.x);
        let middle = rect.y - natural.y + rect.height / 2.0;
        Some((
            value_start - text_start,
            anchor.y + anchor.height / 2.0 - middle,
        ))
    }

    /// Place the open list again, as a page scroll does.
    #[cfg(test)]
    pub(crate) fn place_popup(&self) {
        if let Some(popup) = self.select.popup.borrow().clone() {
            popup.place();
        }
    }

    /// Whether the popup is open, false once its signal is gone: for frame
    /// callbacks that may outlive the component.
    fn is_still_open(&self) -> bool {
        self.select.open.try_get().unwrap_or(false)
    }

    /// Run `hook` with the list and the trigger's box before each
    /// placement.
    pub(crate) fn before_place(&self, hook: impl Fn(&Element, div::Rect) + 'static) {
        if let Some(popup) = self.select.popup.borrow().as_ref() {
            popup.before_place(hook);
        }
    }

    /// A `role="option"` choosing `value`.
    pub fn option(&self, value: &str, disabled: impl Into<BoolProp>) -> Element {
        let disabled = disabled.into();
        let option = create("div");
        set_attribute(&option, "role", "option");
        set_attribute(&option, "tabindex", "-1");
        disabled.attributes(&option, &[("aria-disabled", "true"), ("data-disabled", "")]);
        let weak = option.downgrade();
        let state = self.clone();
        let own = value.to_owned();
        create_effect(move || {
            let selected = state.value().as_deref() == Some(own.as_str());
            if let Some(option) = weak.upgrade() {
                set_attribute(&option, "aria-selected", bool_name(selected));
                set_attribute(&option, "data-state", checked_name(selected));
            }
        });
        self.select.options.borrow_mut().push(Option_ {
            element: option.downgrade(),
            value: value.to_owned(),
            disabled: disabled.clone(),
        });
        // Options built again (a reloaded list) must not leave their old
        // entries ahead of the new ones.
        let state = self.clone();
        let mine = option.downgrade();
        on_cleanup(move || {
            let mine = mine.upgrade();
            state.select.options.borrow_mut().retain(|entry| {
                match (entry.element.upgrade(), &mine) {
                    (Some(element), Some(mine)) => !element.is_same_node(mine).unwrap_or(false),
                    (Some(_), None) => true,
                    (None, _) => false,
                }
            });
        });
        let state = self.clone();
        let weak = option.downgrade();
        let blocked = disabled.clone();
        listen(&option, "pointermove", move |_| {
            let Some(option) = weak.upgrade() else {
                return;
            };
            if blocked.get_untracked() {
                state.focus_content();
            } else if !option.has_focus().unwrap_or(false) {
                let _ = option.focus_with(KEEP_SCROLL);
            }
        });
        let state = self.clone();
        listen(&option, "pointerleave", move |_| state.focus_content());
        let state = self.clone();
        let chosen = value.to_owned();
        listen(&option, "click", move |_| {
            if !disabled.get_untracked() {
                state.choose(chosen.clone());
            }
        });
        option
    }

    /// Refresh the value text once the options it names exist.
    pub(crate) fn refresh_value_text(&self) {
        let callbacks: Vec<_> = self
            .select
            .refresh
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for refresh in callbacks {
            untrack(|| refresh());
        }
    }

    /// Close the list, then take `value`: a change that removes the
    /// select (say, a theme switch that rebuilds the view) leaves nothing
    /// open.
    fn choose(&self, value: String) {
        // Disabled while the list was still closing.
        if self.select.disabled.get_untracked() {
            return;
        }
        self.set_open(false);
        self.set_value(Some(value));
    }

    fn option_text(&self, value: &str) -> Option<String> {
        self.select
            .options
            .borrow()
            .iter()
            .filter(|option| option.value == value)
            .find_map(|option| option.element.upgrade())
            .and_then(|element| element.text_content().ok())
    }

    /// Focus the list, unless it is closing: the pointer leaves its options
    /// then too, and the focus is on the trigger already.
    fn focus_content(&self) {
        if !self.is_still_open() {
            return;
        }
        if let Some(content) = self.select.content.borrow().clone() {
            let _ = content.focus_with(KEEP_SCROLL);
        }
    }

    fn trigger_element(&self) -> Option<Element> {
        self.select
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// The enabled options and their values, in tree order.
    fn enabled_options(&self) -> Vec<(Element, String)> {
        let mut options: Vec<(Element, String)> = self
            .select
            .options
            .borrow()
            .iter()
            .filter(|option| !option.disabled.get_untracked())
            .filter_map(|option| {
                option
                    .element
                    .upgrade()
                    .map(|element| (element, option.value.clone()))
            })
            .collect();
        sort_in_tree_order(&mut options, |(element, _)| element.clone());
        options
    }

    fn key_down(&self, event: &Event) {
        let focused = current_document().focused_element().ok().flatten();
        let options = self.enabled_options();
        let current = focused.as_ref().and_then(|focused| {
            options
                .iter()
                .position(|(element, _)| same(element, focused))
        });
        match Key::of(event) {
            Some(Key::Escape) => {
                event.prevent_default();
                self.set_open(false);
                return;
            }
            Some(Key::Tab) => {
                event.prevent_default();
                return;
            }
            Some(Key::Space) if self.searching(event) => {}
            Some(Key::Enter | Key::Space) => {
                event.prevent_default();
                if let Some(index) = current {
                    self.choose(options[index].1.clone());
                }
                return;
            }
            Some(key @ (Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End)) => {
                event.prevent_default();
                if options.is_empty() {
                    return;
                }
                let last = options.len() - 1;
                let next = match (key, current) {
                    (Key::Home, _) => 0,
                    (Key::End, _) => last,
                    (Key::ArrowDown, Some(index)) => (index + 1).min(last),
                    (Key::ArrowUp, Some(index)) => index.saturating_sub(1),
                    (Key::ArrowDown, None) => 0,
                    _ => last,
                };
                focus_option(&options[next].0);
                return;
            }
            Some(_) => return,
            None => {}
        }
        if let Some(character) = typed(event) {
            if let Some(index) = self.typeahead(event, character, &options, current) {
                focus_option(&options[index].0);
            }
        }
    }

    /// Whether a typeahead search typed within the last second is going on,
    /// so that Space is part of it.
    fn searching(&self, event: &Event) -> bool {
        let search = self.select.search.borrow();
        !search.0.is_empty() && event_time(event) - search.1 < 1000.0
    }

    /// Add `character` to the search and find the option it names: the
    /// first, from the current one, whose text starts with the search;
    /// typing one character again moves on to the next option it starts.
    fn typeahead(
        &self,
        event: &Event,
        character: char,
        options: &[(Element, String)],
        current: Option<usize>,
    ) -> Option<usize> {
        let now = event_time(event);
        let search = {
            let mut search = self.select.search.borrow_mut();
            if now - search.1 >= 1000.0 {
                search.0.clear();
            }
            search.0.extend(character.to_lowercase());
            search.1 = now;
            search.0.clone()
        };
        if options.is_empty() {
            return None;
        }
        let mut chars = search.chars();
        let first = chars.next()?;
        let repeated = chars.all(|character| character == first);
        let needle = if repeated { first.to_string() } else { search };
        let start = current.map_or(0, |index| if repeated { index + 1 } else { index });
        (0..options.len())
            .map(|offset| (start + offset) % options.len())
            .find(|&index| {
                options[index]
                    .0
                    .text_content()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase()
                    .starts_with(&needle)
            })
            .filter(|&index| Some(index) != current)
    }

    /// Show the list and focus the chosen option when opening; hide it when
    /// closing.
    fn sync(&self, open: bool) {
        let (Some(popup), Some(content)) = (
            self.select.popup.borrow().clone(),
            self.select.content.borrow().clone(),
        ) else {
            return;
        };
        set_attribute(&content, "data-state", state_name(open));
        if open && !popup.is_shown() {
            if !popup.can_show() {
                // A select open from the start opens once its trigger is in
                // the document.
                let state = self.clone();
                current_document().request_animation_frame(move |_| {
                    if state.is_still_open() {
                        state.sync(true);
                    }
                });
                return;
            }
            let state = self.clone();
            popup.show(move || state.set_open(false));
            let options = self.enabled_options();
            let value = self.value();
            let chosen = options
                .iter()
                .find(|(_, option)| Some(option) == value.as_ref())
                .or(options.first());
            match chosen {
                Some((element, _)) => focus_option(element),
                None => {
                    let _ = content.focus_with(KEEP_SCROLL);
                }
            }
        } else if !open && popup.is_shown() {
            popup.hide();
            // A press right after a choice is for the page, not for the
            // list that is still fading: it would choose again.
            popup.let_pointer_through();
            self.select.search.borrow_mut().0.clear();
        }
    }
}

/// The character a key types, if it is a typeahead character.
fn typed(event: &Event) -> Option<char> {
    let held = Held::of(event);
    if held.ctrl || held.alt || held.meta {
        return None;
    }
    let mut chars = event.key_text.chars();
    match (chars.next(), chars.next()) {
        (Some(character), None) if !character.is_control() => Some(character),
        _ => None,
    }
}

/// The time of `event` in milliseconds: the native timestamp, else the
/// document's clock.
fn event_time(event: &Event) -> f64 {
    match event.timestamp_ns() {
        0 => current_document().get_time().unwrap_or(0.0),
        ns => ns as f64 / 1_000_000.0,
    }
}

fn set(element: &Element, declarations: &[(&str, &str)]) {
    crate::css::set(element, declarations);
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

fn bool_name(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn state_name(open: bool) -> &'static str {
    if open {
        "open"
    } else {
        "closed"
    }
}

fn checked_name(checked: bool) -> &'static str {
    if checked {
        "checked"
    } else {
        "unchecked"
    }
}

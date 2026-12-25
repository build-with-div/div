//! Menu: the headless dropdown menu behind shadcn/ui's `DropdownMenu`,
//! written for Div from the WAI-ARIA Authoring Practices Guide's "Menu
//! Button" and "Menu and Menubar" patterns. It is not a port.
//!
//! - The trigger is a button with `aria-haspopup="menu"`, `aria-expanded`,
//!   `data-state` and, while open, `aria-controls`. A primary press opens
//!   the menu and focuses the menu itself; Enter and Space toggle it and
//!   ArrowDown opens it, focusing the first item; ArrowUp opens it focusing
//!   the last item.
//! - The content (`role="menu"`) lives in a `position: fixed` wrapper that
//!   is appended to the body while the menu is open, placed below the
//!   trigger `side_offset` pixels away, aligned at the start, center or end
//!   of the trigger, flipped above it when it does not fit below and there
//!   is room above, and shifted to stay inside the viewport. Its
//!   `max-height` is the height left on that side. It is placed again when
//!   anything scrolls.
//! - In the menu ArrowDown and ArrowUp move focus between the enabled items,
//!   wrapping; Home, End, PageUp and PageDown go to the first or last.
//!   Typing a character moves focus to the next item whose text starts with
//!   the characters typed within a second. Enter and Space choose the
//!   focused item: the menu closes after the item's action and its
//!   `on_select`. Disabled items take no focus and cannot be chosen.
//! - Moving the pointer over an item focuses it; leaving it focuses the
//!   menu, so the focus style follows the pointer.
//! - Escape, Tab, choosing an item and a press outside the menu close it,
//!   and focus returns to the trigger. While open the menu is modal for the
//!   pointer: the body gets `pointer-events: none`, so the page under a press
//!   outside receives nothing, and the press does not move focus.
//! - Checkbox items (`menuitemcheckbox`) toggle and radio items
//!   (`menuitemradio`, in a `group`) choose their group's value, with
//!   `aria-checked` and `data-state`.
//!
//! Not built: submenus, the `loop` option (arrows always wrap, as the
//! task's APG reading asks), a non-modal menu, right-to-left placement, side
//! choices other than below (with the flip above).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Event, WeakElement};
use div::typed_style::StyleProperty;
use div::ListenerHandle;

use super::collection::sort_in_tree_order;
use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::{Held, Key};
use super::roving_focus::{is_primary_press, listen, same, set_attribute};
use crate::css::set;

/// Where the content lines up with the trigger along the trigger's width.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    /// The content's left edge at the trigger's left edge.
    #[default]
    Start,
    /// Centered on the trigger.
    Center,
    /// The content's right edge at the trigger's right edge.
    End,
}

impl Align {
    /// The `data-align` value.
    pub fn name(self) -> &'static str {
        match self {
            Align::Start => "start",
            Align::Center => "center",
            Align::End => "end",
        }
    }
}

/// How a [`MenuState`] starts.
#[derive(Clone, Default)]
pub struct MenuOptions {
    /// Whether the menu is open, held by the caller (controlled), or `None`.
    pub open: Option<div::prelude::Signal<bool>>,
    /// Whether the menu starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes the menu.
    pub on_open_change: Option<OnChange<bool>>,
}

/// A callback run when the user chooses an item.
#[derive(Clone)]
pub struct OnSelect(Rc<dyn Fn()>);

impl<F: Fn() + 'static> From<F> for OnSelect {
    fn from(callback: F) -> Self {
        Self(Rc::new(callback))
    }
}

impl Default for OnSelect {
    /// A callback that does nothing.
    fn default() -> Self {
        Self(Rc::new(|| {}))
    }
}

impl OnSelect {
    /// Run the callback.
    pub fn call(&self) {
        (self.0)()
    }
}

/// Which element takes focus when the menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Content,
    First,
    Last,
}

struct Item {
    element: WeakElement,
    disabled: bool,
    action: Rc<dyn Fn()>,
}

struct Menu {
    open: Controllable<bool>,
    content_id: String,
    trigger_id: RefCell<String>,
    trigger: RefCell<Option<WeakElement>>,
    wrapper: RefCell<Option<Element>>,
    content: RefCell<Option<Element>>,
    items: RefCell<Vec<Item>>,
    entry: Cell<Entry>,
    align: Cell<Align>,
    side_offset: Cell<f32>,
    listeners: RefCell<Vec<ListenerHandle>>,
    search: RefCell<(String, f64)>,
}

/// The state of one dropdown menu, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct MenuState {
    menu: Rc<Menu>,
}

/// A radio group inside a menu: the value its radio items choose. Clones
/// share it.
#[derive(Clone)]
pub struct MenuRadioGroup {
    value: Controllable<String>,
}

impl MenuRadioGroup {
    /// A group whose value is `value`.
    pub fn new(value: Controllable<String>) -> Self {
        Self { value }
    }

    /// The chosen value. Inside an effect, the effect reruns when it
    /// changes.
    pub fn value(&self) -> String {
        self.value.get()
    }
}

impl MenuState {
    /// A new menu in the current document, aligned at the start and 4px
    /// below its trigger until [`Self::set_placement`] says otherwise.
    pub fn new(options: MenuOptions) -> Self {
        let open = match options.open {
            Some(signal) => Controllable::controlled(signal, options.on_open_change),
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            menu: Rc::new(Menu {
                open,
                content_id: unique_id("menu-content"),
                trigger_id: RefCell::new(unique_id("menu-trigger")),
                trigger: RefCell::new(None),
                wrapper: RefCell::new(None),
                content: RefCell::new(None),
                items: RefCell::new(Vec::new()),
                entry: Cell::new(Entry::Content),
                align: Cell::new(Align::Start),
                side_offset: Cell::new(4.0),
                listeners: RefCell::new(Vec::new()),
                search: RefCell::new((String::new(), f64::NEG_INFINITY)),
            }),
        }
    }

    /// Whether the menu is open. Inside an effect, the effect reruns when it
    /// changes.
    pub fn is_open(&self) -> bool {
        self.menu.open.get()
    }

    /// Ask for the menu to open or close, as the user does. A controlled
    /// menu reports the request and leaves the change to the caller.
    pub fn set_open(&self, open: bool) {
        self.menu.open.set(open);
    }

    /// Where the content goes: `align` along the trigger and `side_offset`
    /// pixels below it.
    pub fn set_placement(&self, align: Align, side_offset: f32) {
        self.menu.align.set(align);
        self.menu.side_offset.set(side_offset);
    }

    /// A new `button` that opens the menu ([`Self::attach_trigger`]).
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        self.attach_trigger(&trigger);
        trigger
    }

    /// Make `trigger` (a button) open the menu, as Radix's `asChild`
    /// trigger does. It keeps its own `id` if it has one.
    pub fn attach_trigger(&self, trigger: &Element) {
        match trigger.get_attribute("id").ok().flatten() {
            Some(id) if !id.is_empty() => *self.menu.trigger_id.borrow_mut() = id,
            _ => set_attribute(trigger, "id", &self.menu.trigger_id.borrow()),
        }
        if let Some(content) = self.content_element() {
            set_attribute(&content, "aria-labelledby", &self.menu.trigger_id.borrow());
        }
        set_attribute(trigger, "aria-haspopup", "menu");
        *self.menu.trigger.borrow_mut() = Some(trigger.downgrade());
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(&trigger, "aria-expanded", bool_name(open));
                set_attribute(&trigger, "data-state", state_name(open));
                if open {
                    set_attribute(&trigger, "aria-controls", &state.menu.content_id);
                } else {
                    let _ = trigger.remove_attribute("aria-controls");
                }
            }
        });
        let state = self.clone();
        listen(trigger, "pointerdown", move |event| {
            if !is_primary_press(event) {
                return;
            }
            if state.is_open() {
                state.set_open(false);
            } else {
                // Keep focus off the trigger, so the menu takes it.
                event.prevent_default();
                state.menu.entry.set(Entry::Content);
                state.set_open(true);
            }
        });
        let state = self.clone();
        listen(trigger, "keydown", move |event| {
            let entry = match Key::of(event) {
                Some(Key::Enter | Key::Space) => {
                    event.prevent_default();
                    state.menu.entry.set(Entry::First);
                    state.set_open(!state.is_open());
                    return;
                }
                Some(Key::ArrowDown) => Entry::First,
                Some(Key::ArrowUp) => Entry::Last,
                _ => return,
            };
            event.prevent_default();
            state.menu.entry.set(entry);
            state.set_open(true);
        });
    }

    /// The content: a `role="menu"` element, shown in a fixed wrapper
    /// appended to the body while the menu is open. Build one per state.
    pub fn content(&self) -> Element {
        let wrapper = create("div");
        set(
            &wrapper,
            &[
                ("position", "fixed"),
                ("left", "0px"),
                ("top", "0px"),
                ("z-index", "50"),
                ("pointer-events", "auto"),
            ],
        );
        let content = create("div");
        set_attribute(&content, "id", &self.menu.content_id);
        set_attribute(&content, "role", "menu");
        set_attribute(&content, "aria-orientation", "vertical");
        set_attribute(&content, "aria-labelledby", &self.menu.trigger_id.borrow());
        set_attribute(&content, "tabindex", "-1");
        set_attribute(&content, "data-state", "closed");
        set(&content, &[("outline-style", "none")]);
        wrapper.append_child(&content).expect("hold the content");
        *self.menu.wrapper.borrow_mut() = Some(wrapper);
        *self.menu.content.borrow_mut() = Some(content.clone());

        let state = self.clone();
        listen(&content, "keydown", move |event| state.key_down(event));

        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });
        content
    }

    /// A `role="menuitem"` that runs `on_select` and closes the menu when
    /// chosen.
    pub fn item(&self, disabled: bool, on_select: Option<OnSelect>) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitem");
        self.register(&item, disabled, on_select, Rc::new(|| {}));
        item
    }

    /// A `role="menuitemcheckbox"` that toggles `checked` when chosen.
    pub fn checkbox_item(
        &self,
        checked: Controllable<bool>,
        disabled: bool,
        on_select: Option<OnSelect>,
    ) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitemcheckbox");
        let weak = item.downgrade();
        let value = checked.clone();
        create_effect(move || {
            let checked = value.get();
            if let Some(item) = weak.upgrade() {
                set_attribute(&item, "aria-checked", bool_name(checked));
                set_attribute(&item, "data-state", checked_name(checked));
            }
        });
        self.register(
            &item,
            disabled,
            on_select,
            Rc::new(move || checked.set(!checked.get())),
        );
        item
    }

    /// The `role="group"` element of a radio group.
    pub fn radio_group(&self) -> Element {
        let group = create("div");
        set_attribute(&group, "role", "group");
        group
    }

    /// A `role="menuitemradio"` of `group` that chooses `value`.
    pub fn radio_item(
        &self,
        group: &MenuRadioGroup,
        value: &str,
        disabled: bool,
        on_select: Option<OnSelect>,
    ) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitemradio");
        let weak = item.downgrade();
        let (watched, own) = (group.clone(), value.to_owned());
        create_effect(move || {
            let checked = watched.value() == own;
            if let Some(item) = weak.upgrade() {
                set_attribute(&item, "aria-checked", bool_name(checked));
                set_attribute(&item, "data-state", checked_name(checked));
            }
        });
        let (group, value) = (group.clone(), value.to_owned());
        self.register(
            &item,
            disabled,
            on_select,
            Rc::new(move || group.value.set(value.clone())),
        );
        item
    }

    /// A `role="separator"` between items.
    pub fn separator(&self) -> Element {
        let separator = create("div");
        set_attribute(&separator, "role", "separator");
        set_attribute(&separator, "aria-orientation", "horizontal");
        separator
    }

    /// A `role="group"` of items.
    pub fn group(&self) -> Element {
        let group = create("div");
        set_attribute(&group, "role", "group");
        group
    }

    fn register(
        &self,
        item: &Element,
        disabled: bool,
        on_select: Option<OnSelect>,
        action: Rc<dyn Fn()>,
    ) {
        set_attribute(item, "tabindex", "-1");
        if disabled {
            set_attribute(item, "aria-disabled", "true");
            set_attribute(item, "data-disabled", "");
        }
        let action: Rc<dyn Fn()> = Rc::new(move || {
            action();
            if let Some(on_select) = &on_select {
                on_select.call();
            }
        });
        self.menu.items.borrow_mut().push(Item {
            element: item.downgrade(),
            disabled,
            action: action.clone(),
        });
        let state = self.clone();
        let weak = item.downgrade();
        listen(item, "pointermove", move |_| {
            let Some(item) = weak.upgrade() else {
                return;
            };
            if disabled {
                state.focus_content();
            } else if !item.has_focus().unwrap_or(false) {
                let _ = item.focus();
            }
        });
        let state = self.clone();
        listen(item, "pointerleave", move |_| state.focus_content());
        let state = self.clone();
        listen(item, "click", move |_| {
            if !disabled {
                state.choose(&action);
            }
        });
    }

    /// Run an item's action, then close the menu.
    fn choose(&self, action: &Rc<dyn Fn()>) {
        action();
        self.set_open(false);
    }

    fn focus_content(&self) {
        if let Some(content) = self.content_element() {
            let _ = content.focus();
        }
    }

    fn content_element(&self) -> Option<Element> {
        self.menu.content.borrow().clone()
    }

    fn trigger_element(&self) -> Option<Element> {
        self.menu
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// The enabled items in the open menu, in tree order.
    fn enabled_items(&self) -> Vec<Element> {
        let mut items: Vec<Element> = self
            .menu
            .items
            .borrow()
            .iter()
            .filter(|item| !item.disabled)
            .filter_map(|item| item.element.upgrade())
            .filter(|item| item.is_connected().unwrap_or(false))
            .collect();
        sort_in_tree_order(&mut items, Element::clone);
        items
    }

    fn key_down(&self, event: &Event) {
        let Some(content) = self.content_element() else {
            return;
        };
        let target = event.target();
        let on_content = target.as_ref().is_none_or(|target| same(target, &content));
        match Key::of(event) {
            Some(Key::Escape) => {
                event.prevent_default();
                self.set_open(false);
                return;
            }
            // The APG's Tab: close, and let focus move on from the trigger.
            Some(Key::Tab) => {
                self.set_open(false);
                return;
            }
            Some(Key::Space) if self.searching(event) => {}
            Some(Key::Enter | Key::Space) => {
                event.prevent_default();
                let Some(target) = target else {
                    return;
                };
                let action = self
                    .menu
                    .items
                    .borrow()
                    .iter()
                    .find(|item| {
                        !item.disabled
                            && item
                                .element
                                .upgrade()
                                .is_some_and(|element| same(&element, &target))
                    })
                    .map(|item| item.action.clone());
                if let Some(action) = action {
                    self.choose(&action);
                }
                return;
            }
            Some(key @ (Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End))
            | Some(key @ (Key::PageUp | Key::PageDown)) => {
                event.prevent_default();
                let items = self.enabled_items();
                if items.is_empty() {
                    return;
                }
                let current = target
                    .as_ref()
                    .and_then(|target| items.iter().position(|item| same(item, target)));
                let last = items.len() - 1;
                let next = match (key, current) {
                    (Key::Home | Key::PageUp, _) => 0,
                    (Key::End | Key::PageDown, _) => last,
                    (Key::ArrowDown, Some(index)) => (index + 1) % items.len(),
                    (Key::ArrowUp, Some(index)) => (index + last) % items.len(),
                    (Key::ArrowDown, None) => 0,
                    _ => last,
                };
                if current.is_some() || on_content {
                    let _ = items[next].focus();
                }
                return;
            }
            Some(_) => return,
            None => {}
        }
        let held = Held::of(event);
        if held.ctrl || held.alt || held.meta {
            return;
        }
        let mut chars = event.key_text.chars();
        let (Some(character), None) = (chars.next(), chars.next()) else {
            return;
        };
        if character.is_control() {
            return;
        }
        self.typeahead(event, character);
    }

    /// The time of `event` in milliseconds: the native timestamp, else the
    /// document's clock.
    fn event_time(event: &Event) -> f64 {
        match event.timestamp_ns() {
            0 => current_document().get_time().unwrap_or(0.0),
            ns => ns as f64 / 1_000_000.0,
        }
    }

    /// Whether a typeahead search typed within the last second is going on,
    /// so that Space is part of it.
    fn searching(&self, event: &Event) -> bool {
        let search = self.menu.search.borrow();
        !search.0.is_empty() && Self::event_time(event) - search.1 < 1000.0
    }

    fn typeahead(&self, event: &Event, character: char) {
        let now = Self::event_time(event);
        let search = {
            let mut search = self.menu.search.borrow_mut();
            if now - search.1 >= 1000.0 {
                search.0.clear();
            }
            search.0.extend(character.to_lowercase());
            search.1 = now;
            search.0.clone()
        };
        let items = self.enabled_items();
        if items.is_empty() {
            return;
        }
        let focused = current_document().focused_element().ok().flatten();
        let current = focused
            .as_ref()
            .and_then(|focused| items.iter().position(|item| same(item, focused)));
        // Typing the same character again cycles through the items it
        // starts, so it searches for one character from the next item.
        let mut search_chars = search.chars();
        let first = search_chars.next().expect("a typed character");
        let repeated = search_chars.all(|character| character == first);
        let needle = if repeated { first.to_string() } else { search };
        let start = current.map_or(0, |index| if repeated { index + 1 } else { index });
        let found = (0..items.len())
            .map(|offset| (start + offset) % items.len())
            .find(|&index| {
                items[index]
                    .text_content()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase()
                    .starts_with(&needle)
            });
        if let Some(index) = found {
            if Some(index) != current {
                let _ = items[index].focus();
            }
        }
    }

    /// Bring the document to the state's value: attach, place and focus the
    /// content when opening, detach it and focus the trigger when closing.
    fn sync(&self, open: bool) {
        let (Some(wrapper), Some(content)) =
            (self.menu.wrapper.borrow().clone(), self.content_element())
        else {
            return;
        };
        let attached = wrapper.is_connected().unwrap_or(false);
        set_attribute(&content, "data-state", state_name(open));
        let document = current_document();
        if open && !attached {
            let Some(trigger) = self.trigger_element() else {
                return;
            };
            if !trigger.is_connected().unwrap_or(false) {
                // A menu open from the start opens once its trigger is in
                // the document.
                let state = self.clone();
                document.request_animation_frame(move |_| {
                    if state.is_open() {
                        state.sync(true);
                    }
                });
                return;
            }
            let body = document.body();
            body.append_child(&wrapper).expect("attach the menu");
            set(&body, &[("pointer-events", "none")]);
            self.place();
            let mut listeners = self.menu.listeners.borrow_mut();
            let state = self.clone();
            listeners.push(
                document
                    .on("pointerdown", move |event| {
                        state.pointer_down_outside(event)
                    })
                    .expect("listen for presses"),
            );
            let state = self.clone();
            listeners.push(
                document
                    .on_capture("scroll", move |_| state.place())
                    .expect("listen for scrolls"),
            );
            drop(listeners);
            match self.menu.entry.replace(Entry::Content) {
                Entry::Content => {
                    let _ = content.focus();
                }
                entry => {
                    let items = self.enabled_items();
                    let item = if entry == Entry::First {
                        items.first()
                    } else {
                        items.last()
                    };
                    let _ = item.unwrap_or(&content).focus();
                }
            }
        } else if !open && attached {
            for listener in self.menu.listeners.borrow_mut().drain(..) {
                let _ = listener.remove();
            }
            let body = document.body();
            let _ = body.remove_property(StyleProperty::PointerEvents);
            if let Some(trigger) = self.trigger_element() {
                let _ = trigger.focus();
            }
            wrapper.detach().expect("detach the menu");
            self.menu.search.borrow_mut().0.clear();
        }
    }

    /// A press anywhere outside the menu closes it. The press does not move
    /// focus, which returns to the trigger.
    fn pointer_down_outside(&self, event: &Event) {
        let Some(wrapper) = self.menu.wrapper.borrow().clone() else {
            return;
        };
        if let Some(target) = event.target() {
            let inside = wrapper.contains(&target).unwrap_or(false)
                || self
                    .trigger_element()
                    .is_some_and(|trigger| trigger.contains(&target).unwrap_or(false));
            if inside {
                return;
            }
        }
        event.prevent_default();
        self.set_open(false);
    }

    /// Place the open content below the trigger (or above it, when it fits
    /// there and not below), aligned and kept inside the viewport.
    fn place(&self) {
        let (Some(wrapper), Some(content), Some(trigger)) = (
            self.menu.wrapper.borrow().clone(),
            self.content_element(),
            self.trigger_element(),
        ) else {
            return;
        };
        let Ok(Some(anchor)) = trigger.bounding_rect() else {
            return;
        };
        // Measure at the origin, where the fixed wrapper's shrink-to-fit
        // width is the content's own (Div has no `min-width: max-content`
        // literal to keep it so elsewhere).
        let _ = content.remove_property(StyleProperty::MaxHeight);
        set(&wrapper, &[("left", "0px"), ("top", "0px")]);
        let Ok(Some(natural)) = wrapper.bounding_rect() else {
            return;
        };
        let root = current_document().document_element();
        let viewport_width = root.client_width().unwrap_or(0) as f32;
        let viewport_height = root.client_height().unwrap_or(0) as f32;
        let offset = self.menu.side_offset.get();
        let below = anchor.y + anchor.height + offset;
        let room_below = viewport_height - below;
        let room_above = anchor.y - offset;
        let above =
            viewport_height > 0.0 && natural.height > room_below && natural.height <= room_above;
        let available = if above { room_above } else { room_below };
        if viewport_height > 0.0 && natural.height > available {
            set(
                &content,
                &[("max-height", &format!("{}px", available.max(0.0)))],
            );
        }
        let height = natural.height.min(available.max(0.0));
        let top = if above {
            anchor.y - offset - height
        } else {
            below
        };
        let align = self.menu.align.get();
        let mut left = match align {
            Align::Start => anchor.x,
            Align::Center => anchor.x + (anchor.width - natural.width) / 2.0,
            Align::End => anchor.x + anchor.width - natural.width,
        };
        if viewport_width > 0.0 {
            left = left.min(viewport_width - natural.width).max(0.0);
        }
        set(
            &wrapper,
            &[("left", &format!("{left}px")), ("top", &format!("{top}px"))],
        );
        set_attribute(&content, "data-side", if above { "top" } else { "bottom" });
        set_attribute(&content, "data-align", align.name());
    }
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

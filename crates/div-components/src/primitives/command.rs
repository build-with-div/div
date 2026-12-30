//! Command: the headless command menu behind shadcn/ui's `Command` (which
//! wraps cmdk): a search field over a filtered list of actions. Written for
//! Div from the WAI-ARIA Authoring Practices Guide's combobox pattern (a
//! list that is always shown, with `aria-activedescendant`) and the public
//! behaviour of cmdk 1. It is not a port.
//!
//! - The input is a `role="combobox"` with `aria-expanded="true"`,
//!   `aria-controls` naming the list, `aria-autocomplete="list"` and
//!   `aria-activedescendant` naming the active item. Focus stays in it:
//!   the active item is shown by `aria-selected` and `data-selected`.
//! - The list is a `role="listbox"`; items are `role="option"` with an id,
//!   `data-value` and, when disabled, `aria-disabled` and `data-disabled`.
//! - Typing filters the items: an item stays while its value or one of
//!   its keywords matches the search ([`default_score`], or the caller's
//!   [`CommandOptions::filter`]); the rest are hidden. While searching,
//!   items are ordered by score inside their group and groups by their
//!   best item, separators are hidden, and a group with no item left is
//!   hidden. The empty element shows only when no item is left. Clearing
//!   the search puts everything back in its first order.
//! - After each search the first item left becomes active. ArrowDown and
//!   ArrowUp move it among the enabled items left (stopping at the ends
//!   unless [`CommandOptions::looping`]), Home and End go to the first or
//!   last, and the active item is scrolled into view. Moving the pointer
//!   over an enabled item makes it active. Enter or a click chooses it:
//!   its `on_select` runs with its value.
//! - The parts carry cmdk's attributes (`cmdk-root`, `cmdk-input`,
//!   `cmdk-list`, `cmdk-group`, `cmdk-group-heading`, `cmdk-group-items`,
//!   `cmdk-item`, `cmdk-empty`, `cmdk-separator`), which shadcn/ui's
//!   classes select. The styled layer adds `data-slot` and classes.
//!
//! Ctrl+N and Ctrl+J move down and Ctrl+P and Ctrl+K up, as the arrows
//! do, unless [`CommandOptions::vim_bindings`] is off.
//!
//! Hidden parts get `hidden` and an inline `display: none`, which a style
//! of the caller's on them would lose. Not built: cmdk's `Alt` and `Meta`
//! arrow bindings, `forceMount`, a loading element, and cmdk's own fuzzy
//! scorer (the default scorer is Div's).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, untrack, Element, Event, Signal, WeakElement};
use div::typed_style::StyleProperty;
use div::{Node, ScrollAlignment, ScrollIntoViewContainer, ScrollIntoViewOptions};

use super::collection::sort_in_tree_order;
use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::{Held, Key};
use super::roving_focus::{listen, same, set_attribute};
use crate::bool_prop::BoolProp;
use crate::css::set;

/// Scores an item for a search: `(value, search, keywords)` to a score,
/// 0 hiding the item. Higher scores come first.
pub type CommandFilter = Rc<dyn Fn(&str, &str, &[String]) -> f64>;

/// How a [`CommandState`] starts.
#[derive(Clone)]
pub struct CommandOptions {
    /// The search, held by the caller (controlled), or `None`.
    pub search: Option<Signal<String>>,
    /// Called with the new search as the user types.
    pub on_search_change: Option<OnChange<String>>,
    /// The active item's value, held by the caller, or `None`.
    pub value: Option<Signal<String>>,
    /// Called with the new active value.
    pub on_value_change: Option<OnChange<String>>,
    /// Whether typing filters and orders the items (cmdk's
    /// `shouldFilter`); `false` leaves them to the caller.
    pub should_filter: bool,
    /// The scorer; [`default_score`] when `None`.
    pub filter: Option<CommandFilter>,
    /// Whether the arrows wrap from the last item to the first.
    pub looping: bool,
    /// Whether Ctrl+N and Ctrl+J move down and Ctrl+P and Ctrl+K up, as
    /// cmdk's `vimBindings` (on by default).
    pub vim_bindings: bool,
    /// The accessible name of the command field and its list.
    pub label: String,
}

impl Default for CommandOptions {
    fn default() -> Self {
        Self {
            search: None,
            on_search_change: None,
            value: None,
            on_value_change: None,
            should_filter: true,
            filter: None,
            looping: false,
            vim_bindings: true,
            label: "Suggestions".to_owned(),
        }
    }
}

/// A callback run with an item's value when the user chooses it.
pub type OnCommandSelect = Rc<dyn Fn(&str)>;

struct Item {
    element: WeakElement,
    value: String,
    keywords: Vec<String>,
    disabled: BoolProp,
    on_select: Option<OnCommandSelect>,
    score: Cell<f64>,
}

struct Group {
    element: WeakElement,
    items: WeakElement,
}

struct Command {
    search: Controllable<String>,
    active: Controllable<String>,
    should_filter: bool,
    filter: Option<CommandFilter>,
    looping: bool,
    vim_bindings: bool,
    label: String,
    list_id: String,
    input: RefCell<Option<WeakElement>>,
    items: RefCell<Vec<Rc<Item>>>,
    groups: RefCell<Vec<Group>>,
    empties: RefCell<Vec<WeakElement>>,
    separators: RefCell<Vec<WeakElement>>,
    /// The first order of the children of each parent the search
    /// reordered, to put back when the search is cleared. The caller may
    /// remove any of them meanwhile.
    orders: RefCell<Vec<(WeakElement, Vec<WeakElement>)>>,
    scheduled: Cell<bool>,
}

/// The state of one command menu, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct CommandState {
    command: Rc<Command>,
}

/// A group: `element` (to mount) holds the heading, if any, and `items`,
/// where its items go.
pub struct CommandGroup {
    /// The container element of the command view.
    pub element: Element,
    /// The element containing the command result items.
    pub items: Element,
}

impl CommandState {
    /// Create command state using the given settings.
    pub fn new(options: CommandOptions) -> Self {
        let search = match options.search {
            Some(signal) => {
                Controllable::controlled_for("Command", "search", signal, options.on_search_change)
            }
            None => Controllable::uncontrolled(String::new(), options.on_search_change),
        };
        let active = match options.value {
            Some(signal) => {
                Controllable::controlled_for("Command", "value", signal, options.on_value_change)
            }
            None => Controllable::uncontrolled(String::new(), options.on_value_change),
        };
        let state = Self {
            command: Rc::new(Command {
                search,
                active,
                should_filter: options.should_filter,
                filter: options.filter,
                looping: options.looping,
                vim_bindings: options.vim_bindings,
                label: options.label,
                list_id: unique_id("command-list"),
                input: RefCell::new(None),
                items: RefCell::new(Vec::new()),
                groups: RefCell::new(Vec::new()),
                empties: RefCell::new(Vec::new()),
                separators: RefCell::new(Vec::new()),
                orders: RefCell::new(Vec::new()),
                scheduled: Cell::new(false),
            }),
        };
        let filtering = state.clone();
        create_effect(move || {
            let _ = filtering.command.search.get();
            untrack(|| filtering.filter_and_activate_first());
        });
        let marking = state.clone();
        create_effect(move || {
            let active = marking.command.active.get();
            untrack(|| marking.mark_active(&active));
        });
        state
    }

    /// The search typed so far. Inside an effect, the effect reruns when
    /// it changes.
    pub fn search(&self) -> String {
        self.command.search.get()
    }

    /// Set the search, as typing does.
    pub fn set_search(&self, search: &str) {
        self.command.search.set(search.to_owned());
    }

    /// The active item's value, or empty.
    pub fn active(&self) -> String {
        self.command.active.get()
    }

    /// The root: a `div` holding the input and the list, which handles
    /// the keys.
    pub fn root(&self) -> Element {
        let root = create("div");
        set_attribute(&root, "cmdk-root", "");
        let state = self.clone();
        listen(&root, "keydown", move |event| state.key_down(event));
        root
    }

    /// The search field.
    pub fn input(&self) -> Element {
        let input = create("input");
        set_attribute(&input, "cmdk-input", "");
        set_attribute(&input, "type", "text");
        set_attribute(&input, "role", "combobox");
        set_attribute(&input, "aria-label", &self.command.label);
        set_attribute(&input, "aria-expanded", "true");
        set_attribute(&input, "aria-controls", &self.command.list_id);
        set_attribute(&input, "aria-autocomplete", "list");
        set_attribute(&input, "autocomplete", "off");
        set_attribute(&input, "autocorrect", "off");
        set_attribute(&input, "spellcheck", "false");
        *self.command.input.borrow_mut() = Some(input.downgrade());
        let state = self.clone();
        let weak = input.downgrade();
        listen(&input, "input", move |_| {
            if let Some(input) = weak.upgrade() {
                let value = input.control_value().ok().flatten().unwrap_or_default();
                state.command.search.set(value);
            }
        });
        // A search set by the caller shows in the field.
        let state = self.clone();
        let weak = input.downgrade();
        create_effect(move || {
            let search = state.command.search.get();
            if let Some(input) = weak.upgrade() {
                let shown = input.control_value().ok().flatten().unwrap_or_default();
                if shown != search {
                    let _ = input.set_control_value(&search);
                }
            }
        });
        let active = self.command.active.try_get().unwrap_or_default();
        self.mark_active(&active);
        input
    }

    /// The list: a `role="listbox"` holding the items, groups, separators
    /// and the empty element.
    pub fn list(&self) -> Element {
        let list = create("div");
        set_attribute(&list, "cmdk-list", "");
        set_attribute(&list, "role", "listbox");
        set_attribute(&list, "id", &self.command.list_id);
        set_attribute(&list, "aria-label", &self.command.label);
        set_attribute(&list, "tabindex", "-1");
        list
    }

    /// A group, with a heading that names it when `heading` is given.
    pub fn group(&self, heading: Option<&str>) -> CommandGroup {
        let element = create("div");
        set_attribute(&element, "cmdk-group", "");
        set_attribute(&element, "role", "presentation");
        let items = create("div");
        set_attribute(&items, "cmdk-group-items", "");
        set_attribute(&items, "role", "group");
        if let Some(text) = heading {
            let heading = create("div");
            let id = unique_id("command-group-heading");
            set_attribute(&heading, "cmdk-group-heading", "");
            set_attribute(&heading, "aria-hidden", "true");
            set_attribute(&heading, "id", &id);
            heading.set_text(text).expect("set the heading");
            element.append_child(&heading).expect("hold the heading");
            set_attribute(&items, "aria-labelledby", &id);
        }
        element.append_child(&items).expect("hold the items");
        self.command.groups.borrow_mut().push(Group {
            element: element.downgrade(),
            items: items.downgrade(),
        });
        self.schedule();
        CommandGroup { element, items }
    }

    /// An item with `value` (matched by the search, with `keywords`),
    /// running `on_select` with the value when chosen, except while
    /// `disabled` is true.
    pub fn item(
        &self,
        value: &str,
        keywords: &[&str],
        disabled: impl Into<BoolProp>,
        on_select: Option<OnCommandSelect>,
    ) -> Element {
        let element = create("div");
        set_attribute(&element, "cmdk-item", "");
        set_attribute(&element, "role", "option");
        set_attribute(&element, "id", &unique_id("command-item"));
        set_attribute(&element, "data-value", value);
        set_attribute(&element, "aria-selected", "false");
        set_attribute(&element, "data-selected", "false");
        let disabled = disabled.into();
        disabled.attributes(
            &element,
            &[("aria-disabled", "true"), ("data-disabled", "true")],
        );
        // The active item is one that can be chosen: look again.
        let weak = Rc::downgrade(&self.command);
        let before = Cell::new(disabled.get_untracked());
        disabled.follow(&element, move |_, disabled| {
            if before.replace(disabled) != disabled {
                if let Some(command) = weak.upgrade() {
                    CommandState { command }.schedule();
                }
            }
        });
        let item = Rc::new(Item {
            element: element.downgrade(),
            value: value.to_owned(),
            keywords: keywords
                .iter()
                .map(|keyword| (*keyword).to_owned())
                .collect(),
            disabled,
            on_select,
            score: Cell::new(1.0),
        });
        let (state, weak) = (self.clone(), Rc::downgrade(&item));
        listen(&element, "pointermove", move |_| {
            if let Some(item) = weak.upgrade() {
                if !item.disabled.get_untracked()
                    && state.command.active.try_get().as_deref() != Some(&item.value)
                {
                    state.command.active.set(item.value.clone());
                }
            }
        });
        let (state, weak) = (self.clone(), Rc::downgrade(&item));
        listen(&element, "click", move |_| {
            if let Some(item) = weak.upgrade() {
                state.choose(&item);
            }
        });
        // Hidden until scored, if a search is under way.
        let search = self.command.search.try_get().unwrap_or_default();
        self.score_item(&item, &search);
        self.command.items.borrow_mut().push(item);
        self.schedule();
        element
    }

    /// The element shown when no item is left.
    pub fn empty(&self) -> Element {
        let empty = create("div");
        set_attribute(&empty, "cmdk-empty", "");
        set_attribute(&empty, "role", "status");
        self.command.empties.borrow_mut().push(empty.downgrade());
        self.schedule();
        empty
    }

    /// A separator, hidden while searching.
    pub fn separator(&self) -> Element {
        let separator = create("div");
        set_attribute(&separator, "cmdk-separator", "");
        set_attribute(&separator, "role", "separator");
        self.command
            .separators
            .borrow_mut()
            .push(separator.downgrade());
        self.schedule();
        separator
    }

    /// Apply the search once the parts are mounted, at the next frame.
    fn schedule(&self) {
        if self.command.scheduled.replace(true) {
            return;
        }
        let weak = Rc::downgrade(&self.command);
        current_document().request_animation_frame(move |_| {
            if let Some(command) = weak.upgrade() {
                command.scheduled.set(false);
                let state = CommandState { command };
                if state.command.search.try_get().is_some() {
                    state.apply();
                    state.keep_active_or_first();
                }
            }
        });
    }

    fn score_item(&self, item: &Item, search: &str) {
        let score = if !self.command.should_filter || search.trim().is_empty() {
            1.0
        } else {
            match &self.command.filter {
                Some(filter) => filter(&item.value, search, &item.keywords),
                None => default_score(&item.value, search, &item.keywords),
            }
        };
        item.score.set(score);
        if let Some(element) = item.element.upgrade() {
            show(&element, score > 0.0);
        }
    }

    /// The items in tree order.
    fn items(&self) -> Vec<(Rc<Item>, Element)> {
        let mut items: Vec<(Rc<Item>, Element)> = self
            .command
            .items
            .borrow()
            .iter()
            .filter_map(|item| Some((item.clone(), item.element.upgrade()?)))
            .collect();
        sort_in_tree_order(&mut items, |(_, element)| element.clone());
        items
    }

    /// The items left by the search that can be chosen, in tree order.
    fn enabled_left(&self) -> Vec<(Rc<Item>, Element)> {
        self.items()
            .into_iter()
            .filter(|(item, _)| !item.disabled.get_untracked() && item.score.get() > 0.0)
            .collect()
    }

    /// Filter again and make the first item left active, as cmdk does when
    /// it mounts.
    pub(crate) fn filter_and_activate_first(&self) {
        self.apply();
        let first = self
            .enabled_left()
            .first()
            .map(|(item, _)| item.value.clone());
        self.set_active(first.unwrap_or_default());
    }

    /// Forget the search, unless the caller holds it, and make the first
    /// item active, as building the command again does.
    pub(crate) fn start_again(&self) {
        if !self.command.search.is_controlled() {
            self.set_search("");
        }
        self.filter_and_activate_first();
    }

    fn keep_active_or_first(&self) {
        let active = self.command.active.try_get().unwrap_or_default();
        let left = self.enabled_left();
        if !left.iter().any(|(item, _)| item.value == active) {
            let first = left.first().map(|(item, _)| item.value.clone());
            self.set_active(first.unwrap_or_default());
        } else {
            self.mark_active(&active);
        }
    }

    fn set_active(&self, value: String) {
        if self.command.active.try_get().as_ref() != Some(&value) {
            self.command.active.set(value);
        }
    }

    /// Score, show and order everything for the current search.
    fn apply(&self) {
        let Some(search) = self.command.search.try_get() else {
            return;
        };
        let items: Vec<Rc<Item>> = self.command.items.borrow().clone();
        for item in &items {
            self.score_item(item, &search);
        }
        let searching = self.command.should_filter && !search.trim().is_empty();
        let mut any_left = false;
        for group in self.command.groups.borrow().iter() {
            let (Some(element), Some(holder)) = (group.element.upgrade(), group.items.upgrade())
            else {
                continue;
            };
            let left = items.iter().any(|item| {
                item.score.get() > 0.0
                    && item
                        .element
                        .upgrade()
                        .is_some_and(|item| holder.contains(&item).unwrap_or(false))
            });
            show(&element, left);
        }
        for item in &items {
            any_left |= item.score.get() > 0.0 && item.element.upgrade().is_some();
        }
        for separator in self.command.separators.borrow().iter() {
            if let Some(separator) = separator.upgrade() {
                show(&separator, !searching);
            }
        }
        for empty in self.command.empties.borrow().iter() {
            if let Some(empty) = empty.upgrade() {
                show(&empty, !any_left);
            }
        }
        self.order(&items, searching);
    }

    /// Order items by score inside their parent and groups by their best
    /// item while searching; put the first order back otherwise.
    fn order(&self, items: &[Rc<Item>], searching: bool) {
        // The parents holding items, and each group's best score.
        let mut parents: Vec<Element> = Vec::new();
        let mut best: Vec<(Element, f64)> = Vec::new();
        for item in items {
            let Some(element) = item.element.upgrade() else {
                continue;
            };
            let Some(parent) = element.parent().ok().flatten() else {
                continue;
            };
            if !parents.iter().any(|known| same(known, &parent)) {
                parents.push(parent.clone());
            }
            for group in self.command.groups.borrow().iter() {
                let Some(holder) = group.items.upgrade() else {
                    continue;
                };
                if same(&holder, &parent) {
                    if let Some(group) = group.element.upgrade() {
                        match best.iter_mut().find(|(known, _)| same(known, &group)) {
                            Some((_, score)) => *score = score.max(item.score.get()),
                            None => best.push((group, item.score.get())),
                        }
                    }
                }
            }
        }
        for (group, _) in &best {
            if let Some(parent) = group.parent().ok().flatten() {
                if !parents.iter().any(|known| same(known, &parent)) {
                    parents.push(parent);
                }
            }
        }
        let score_of = |element: &Element| -> Option<f64> {
            items
                .iter()
                .find(|item| {
                    item.element
                        .upgrade()
                        .is_some_and(|own| same(&own, element))
                })
                .map(|item| item.score.get())
                .or_else(|| {
                    best.iter()
                        .find(|(group, _)| same(group, element))
                        .map(|(_, score)| *score)
                })
        };
        for parent in parents {
            let children = children_of(&parent);
            let mut orders = self.command.orders.borrow_mut();
            orders.retain(|(known, _)| known.upgrade().is_some());
            let at = orders.iter().position(|(known, _)| is(known, &parent));
            if !searching {
                if let Some(at) = at {
                    let (_, first) = orders.remove(at);
                    let mut wanted: Vec<Element> = first
                        .iter()
                        .filter_map(WeakElement::upgrade)
                        .filter(|element| children.iter().any(|child| same(child, element)))
                        .collect();
                    for child in &children {
                        if !wanted.iter().any(|known| same(known, child)) {
                            wanted.push(child.clone());
                        }
                    }
                    rearrange(&parent, &children, &wanted);
                }
                continue;
            }
            if at.is_none() {
                let first = children.iter().map(Element::downgrade).collect();
                orders.push((parent.downgrade(), first));
            }
            drop(orders);
            // Sortable children keep their slots; they are filled by score,
            // the first order breaking ties.
            let slots: Vec<usize> = (0..children.len())
                .filter(|&index| score_of(&children[index]).is_some())
                .collect();
            let first_order: Vec<Element> = self
                .command
                .orders
                .borrow()
                .iter()
                .find(|(known, _)| is(known, &parent))
                .map(|(_, first)| first.iter().filter_map(WeakElement::upgrade).collect())
                .unwrap_or_default();
            let rank = |element: &Element| {
                first_order
                    .iter()
                    .position(|known| same(known, element))
                    .unwrap_or(usize::MAX)
            };
            // Each score and rank is looked up once, not at every comparison.
            let mut sortable: Vec<(f64, usize, Element)> = slots
                .iter()
                .map(|&i| {
                    let child = &children[i];
                    (score_of(child).unwrap_or(0.0), rank(child), child.clone())
                })
                .collect();
            sortable.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.1.cmp(&b.1))
            });
            let mut wanted = children.clone();
            for (slot, (_, _, element)) in slots.iter().zip(sortable) {
                wanted[*slot] = element;
            }
            rearrange(&parent, &children, &wanted);
        }
    }

    fn mark_active(&self, active: &str) {
        let mut active_id = None;
        for item in self.command.items.borrow().iter() {
            let Some(element) = item.element.upgrade() else {
                continue;
            };
            let is_active = !active.is_empty() && item.value == active;
            set_attribute(&element, "aria-selected", bool_name(is_active));
            set_attribute(&element, "data-selected", bool_name(is_active));
            if is_active {
                active_id = element.get_attribute("id").ok().flatten();
            }
        }
        let input = self
            .command
            .input
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade);
        if let Some(input) = input {
            match active_id {
                Some(id) => set_attribute(&input, "aria-activedescendant", &id),
                None => {
                    let _ = input.remove_attribute("aria-activedescendant");
                }
            }
        }
    }

    fn choose(&self, item: &Item) {
        if item.disabled.get_untracked() {
            return;
        }
        self.set_active(item.value.clone());
        if let Some(on_select) = &item.on_select {
            on_select(&item.value);
        }
    }

    fn key_down(&self, event: &Event) {
        let Some(key) = Key::of(event).or_else(|| self.vim_key(event)) else {
            return;
        };
        let left = self.enabled_left();
        if left.is_empty() {
            return;
        }
        let active = self.command.active.try_get().unwrap_or_default();
        let at = left.iter().position(|(item, _)| item.value == active);
        let last = left.len() - 1;
        let next = match key {
            Key::ArrowDown => match at {
                None => 0,
                Some(at) if at == last => {
                    if self.command.looping {
                        0
                    } else {
                        last
                    }
                }
                Some(at) => at + 1,
            },
            Key::ArrowUp => match at {
                None => last,
                Some(0) => {
                    if self.command.looping {
                        last
                    } else {
                        0
                    }
                }
                Some(at) => at - 1,
            },
            Key::Home => 0,
            Key::End => last,
            Key::Enter => {
                event.prevent_default();
                if let Some(at) = at {
                    let item = left[at].0.clone();
                    self.choose(&item);
                }
                return;
            }
            _ => return,
        };
        event.prevent_default();
        let (item, element) = &left[next];
        self.set_active(item.value.clone());
        let _ = element.scroll_into_view(ScrollIntoViewOptions {
            block: ScrollAlignment::Nearest,
            inline: ScrollAlignment::Nearest,
            container: ScrollIntoViewContainer::Nearest,
        });
    }
}

impl CommandState {
    /// Ctrl+N or Ctrl+J as ArrowDown and Ctrl+P or Ctrl+K as ArrowUp,
    /// with no other modifier, when the bindings are on.
    fn vim_key(&self, event: &Event) -> Option<Key> {
        let held = Held::of(event);
        if !self.command.vim_bindings || !held.ctrl || held.shift || held.alt || held.meta {
            return None;
        }
        // The letters' key codes, as Div's platform layer reports them.
        match event.key_code {
            78 | 74 => Some(Key::ArrowDown),
            80 | 75 => Some(Key::ArrowUp),
            _ => None,
        }
    }
}

/// Div's default scorer, case-insensitive, over the value and each
/// keyword (a keyword's match counts a little less): 1 for a prefix, 0.9
/// at the start of a word, 0.8 anywhere else, and up to 0.5 when the
/// search's characters appear in order (more for a shorter text); 0
/// otherwise. Spaces in the search separate words that must each match.
pub fn default_score(value: &str, search: &str, keywords: &[String]) -> f64 {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return 1.0;
    }
    let candidates = std::iter::once((value, 1.0))
        .chain(keywords.iter().map(|keyword| (keyword.as_str(), 0.95)));
    let mut best = 0.0f64;
    for (text, weight) in candidates {
        let text = text.to_lowercase();
        let mut total = 0.0;
        for word in &words {
            let score = word_score(&text, word);
            if score == 0.0 {
                total = 0.0;
                break;
            }
            total += score;
        }
        best = best.max(weight * total / words.len() as f64);
    }
    best
}

fn word_score(text: &str, word: &str) -> f64 {
    if text.starts_with(word) {
        return 1.0;
    }
    let mut found = false;
    for (at, _) in text.match_indices(word) {
        found = true;
        let starts_word = text[..at]
            .chars()
            .next_back()
            .is_some_and(|before| !before.is_alphanumeric());
        if starts_word {
            return 0.9;
        }
    }
    if found {
        return 0.8;
    }
    let mut rest = text.chars();
    for wanted in word.chars() {
        if !rest.any(|character| character == wanted) {
            return 0.0;
        }
    }
    let length = text.chars().count().max(1) as f64;
    0.5 * (word.chars().count() as f64 / length).min(1.0).max(0.1)
}

/// Whether `known` is still there and is `element`.
fn is(known: &WeakElement, element: &Element) -> bool {
    known.upgrade().is_some_and(|known| same(&known, element))
}

fn children_of(parent: &Element) -> Vec<Element> {
    let mut children = Vec::new();
    let mut child = parent.first_child().ok().flatten();
    while let Some(node) = child {
        child = node.next_sibling().ok().flatten();
        children.push(node);
    }
    children
}

/// Move `parent`'s child elements into `wanted`'s order, if they are not. Text
/// keeps its place between them: the content of a `For` or a `Show` ends at an
/// empty text node, and what it adds later goes before that.
fn rearrange(parent: &Element, children: &[Element], wanted: &[Element]) {
    let in_order =
        children.len() == wanted.len() && children.iter().zip(wanted).all(|(a, b)| same(a, b));
    if in_order {
        return;
    }
    let mut wanted = wanted.iter();
    for node in parent.child_nodes().unwrap_or_default() {
        let next = match &node {
            Node::Element(_) => wanted.next().map(Node::from),
            Node::Text(_) => Some(node),
        };
        if let Some(next) = next {
            let _ = parent.append_node(next);
        }
    }
}

fn show(element: &Element, shown: bool) {
    if shown {
        let _ = element.remove_attribute("hidden");
        let _ = element.remove_property(StyleProperty::Display);
    } else {
        set_attribute(element, "hidden", "");
        set(element, &[("display", "none")]);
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

#[cfg(test)]
mod tests {
    use div::prelude::{with_document, Document};

    use super::*;
    use crate::primitives::popover::tests::Driver;

    struct Page {
        driver: Driver,
        state: CommandState,
        input: Element,
        list: Element,
        empty: Element,
        separator: Element,
        groups: Vec<Element>,
        items: Vec<Element>,
        chosen: Rc<RefCell<Vec<String>>>,
    }

    /// Two groups, Suggestions (Calendar, Search Emoji, Calculator,
    /// disabled) and Settings (Profile, Billing, Settings), a separator
    /// between them and an empty element.
    fn page(options: CommandOptions) -> Page {
        let document = Document::new(800, 600).unwrap();
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let page = with_document(&document, || {
            let state = CommandState::new(options);
            let root = state.root();
            let input = state.input();
            let list = state.list();
            list.set_attribute("style", "max-height: 120px; overflow-y: auto")
                .unwrap();
            let empty = state.empty();
            empty.set_text("No results found.").unwrap();
            list.append_child(&empty).unwrap();
            let mut items = Vec::new();
            let mut groups = Vec::new();
            let separator = state.separator();
            separator.set_attribute("style", "height: 1px").unwrap();
            for (index, (heading, entries)) in [
                (
                    "Suggestions",
                    vec![
                        ("Calendar", vec![]),
                        ("Search Emoji", vec!["smiley"]),
                        ("Calculator", vec![]),
                    ],
                ),
                (
                    "Settings",
                    vec![
                        ("Profile", vec![]),
                        ("Billing", vec!["payment"]),
                        ("Settings", vec![]),
                    ],
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if index == 1 {
                    list.append_child(&separator).unwrap();
                }
                let group = state.group(Some(heading));
                for (value, keywords) in entries {
                    let chosen = chosen.clone();
                    let item = state.item(
                        value,
                        &keywords,
                        value == "Calculator",
                        Some(Rc::new(move |value: &str| {
                            chosen.borrow_mut().push(value.to_owned())
                        })),
                    );
                    item.set_attribute("style", "height: 30px").unwrap();
                    item.set_text(value).unwrap();
                    group.items.append_child(&item).unwrap();
                    items.push(item);
                }
                list.append_child(&group.element).unwrap();
                groups.push(group.element);
            }
            root.append_child(&input).unwrap();
            root.append_child(&list).unwrap();
            document.body().append_child(&root).unwrap();
            (state, input, list, empty, separator, groups, items)
        });
        let (state, input, list, empty, separator, groups, items) = page;
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        input.focus().unwrap();
        Page {
            driver,
            state,
            input,
            list,
            empty,
            separator,
            groups,
            items,
            chosen,
        }
    }

    fn shown(element: &Element) -> bool {
        element
            .bounding_rect()
            .unwrap()
            .is_some_and(|rect| rect.height > 0.0)
    }

    /// The values of the items shown, in the list's order.
    fn values_shown(page: &Page) -> Vec<String> {
        fn walk(element: &Element, values: &mut Vec<String>) {
            if !shown(element) {
                return;
            }
            if let Some(value) = element.get_attribute("data-value").unwrap() {
                values.push(value);
                return;
            }
            let mut child = element.first_child().unwrap();
            while let Some(node) = child {
                walk(&node, values);
                child = node.next_sibling().unwrap();
            }
        }
        let mut values = Vec::new();
        walk(&page.list, &mut values);
        values
    }

    fn active_value(page: &Page) -> Option<String> {
        let id = page.input.get_attribute("aria-activedescendant").unwrap()?;
        page.items
            .iter()
            .find(|item| item.get_attribute("id").unwrap().as_deref() == Some(&id))
            .map(|item| item.get_attribute("data-value").unwrap().unwrap())
    }

    fn type_text(page: &mut Page, text: &str) {
        page.driver.document.dispatch_text_input(text).unwrap();
        page.driver.document.update_all().unwrap();
        page.driver.frames(16.0);
    }

    #[test]
    fn the_parts_carry_the_combobox_and_listbox_roles() {
        let page = page(CommandOptions::default());
        let attr = |element: &Element, name: &str| element.get_attribute(name).unwrap();
        assert_eq!(attr(&page.input, "role").as_deref(), Some("combobox"));
        assert_eq!(
            attr(&page.input, "aria-label"),
            attr(&page.list, "aria-label")
        );
        assert_eq!(attr(&page.input, "aria-expanded").as_deref(), Some("true"));
        assert_eq!(attr(&page.input, "aria-controls"), attr(&page.list, "id"));
        assert_eq!(attr(&page.list, "role").as_deref(), Some("listbox"));
        assert_eq!(attr(&page.items[0], "role").as_deref(), Some("option"));
        assert_eq!(
            attr(&page.items[2], "aria-disabled").as_deref(),
            Some("true")
        );
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Calendar"),
            "the first item is active"
        );
        assert_eq!(
            attr(&page.items[0], "aria-selected").as_deref(),
            Some("true")
        );
        assert_eq!(
            attr(&page.items[0], "data-selected").as_deref(),
            Some("true")
        );
        assert!(!shown(&page.empty), "items are left");
        assert!(shown(&page.separator));
    }

    #[test]
    fn typing_filters_orders_and_hides_empty_groups() {
        let mut page = page(CommandOptions::default());
        type_text(&mut page, "e");
        assert_eq!(page.state.search(), "e");
        // "Emoji" starts a word (0.9); the others hold an "e" inside a
        // word (0.8) and keep their first order, except Billing, matched
        // only by its keyword "payment" (0.95 * 0.8).
        assert_eq!(
            values_shown(&page),
            ["Search Emoji", "Calendar", "Profile", "Settings", "Billing"]
        );
        assert!(!shown(&page.separator), "separators hide while searching");
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Search Emoji"),
            "the first left"
        );
        type_text(&mut page, "t");
        // Billing's keyword "payment" holds "e" then "t", far weaker.
        assert_eq!(values_shown(&page), ["Settings", "Billing"]);
        assert!(!shown(&page.groups[0]), "a group with nothing left hides");
        assert!(shown(&page.groups[1]));
        assert_eq!(active_value(&page).as_deref(), Some("Settings"));
        type_text(&mut page, "zz");
        assert!(values_shown(&page).is_empty());
        assert!(shown(&page.empty), "the empty element shows");
        assert_eq!(active_value(&page), None);
        page.state.set_search("");
        page.driver.document.update_all().unwrap();
        assert_eq!(
            page.input.control_value().unwrap().as_deref(),
            Some(""),
            "a search set in code shows in the field"
        );
        assert_eq!(
            values_shown(&page),
            [
                "Calendar",
                "Search Emoji",
                "Calculator",
                "Profile",
                "Billing",
                "Settings"
            ],
            "the first order comes back"
        );
        assert!(shown(&page.separator) && !shown(&page.empty));
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
    }

    #[test]
    fn an_item_or_a_group_may_go_while_a_search_is_typed() {
        // The first and the last item of the first group, and with the whole
        // second group what the list itself remembers.
        for removed in [vec![0], vec![2], vec![0, 1, 3]] {
            let mut page = page(CommandOptions::default());
            type_text(&mut page, "e");
            assert_eq!(values_shown(&page).len(), 5);
            for &item in &removed {
                page.items[item].remove().unwrap();
            }
            if removed.len() == 3 {
                page.groups[1].remove().unwrap();
            }
            let late = with_document(&page.driver.document, || {
                let late = page.state.item("Create e", &[], false, None);
                late.set_attribute("style", "height: 30px").unwrap();
                let holder = page.items[if removed[0] == 2 { 0 } else { 2 }]
                    .parent()
                    .unwrap()
                    .unwrap();
                holder.append_child(&late).unwrap();
                late
            });
            page.items
                .retain(|item| item.is_connected().unwrap_or(false));
            page.items.push(late);
            page.driver.frames(32.0);
            type_text(&mut page, "t");
            let shown = values_shown(&page);
            assert!(
                !shown.is_empty(),
                "\"Create e\" holds \"et\" or a rest does"
            );
            assert_eq!(active_value(&page).as_ref(), shown.first());
            page.state.set_search("");
            page.driver.document.update_all().unwrap();
            let all = values_shown(&page);
            let first_order: Vec<&str> = [
                "Calendar",
                "Search Emoji",
                "Calculator",
                "Create e",
                "Profile",
                "Billing",
                "Settings",
            ]
            .into_iter()
            .filter(|value| all.iter().any(|shown| shown == value))
            .collect();
            assert_eq!(all, first_order, "the first order comes back");
            assert_eq!(all.len(), page.items.len());
        }
    }

    #[test]
    fn a_caller_filter_orders_groups_by_their_best_item() {
        let filter: CommandFilter = Rc::new(|value: &str, _: &str, _: &[String]| match value {
            "Profile" => 1.0,
            "Calendar" => 0.5,
            "Settings" => 0.25,
            _ => 0.0,
        });
        let mut page = page(CommandOptions {
            filter: Some(filter),
            ..CommandOptions::default()
        });
        type_text(&mut page, "x");
        assert_eq!(values_shown(&page), ["Profile", "Settings", "Calendar"]);
        let first_group = page.list.first_child().unwrap().unwrap();
        let first_group =
            std::iter::successors(Some(first_group), |node| node.next_sibling().unwrap())
                .find(|node| node.get_attribute("cmdk-group").unwrap().is_some())
                .unwrap();
        assert!(
            first_group.is_same_node(&page.groups[1]).unwrap(),
            "Settings first"
        );
    }

    #[test]
    fn without_filtering_typing_hides_nothing() {
        let mut page = page(CommandOptions {
            should_filter: false,
            ..CommandOptions::default()
        });
        type_text(&mut page, "zz");
        assert_eq!(values_shown(&page).len(), 6);
        assert!(!shown(&page.empty));
    }

    #[test]
    fn keywords_match_too() {
        let mut page = page(CommandOptions::default());
        type_text(&mut page, "payment");
        assert_eq!(values_shown(&page), ["Billing"]);
        assert_eq!(active_value(&page).as_deref(), Some("Billing"));
    }

    #[test]
    fn the_arrows_move_the_active_item_over_enabled_items_only() {
        let page = page(CommandOptions::default());
        page.driver.press(Key::ArrowDown);
        assert_eq!(active_value(&page).as_deref(), Some("Search Emoji"));
        page.driver.press(Key::ArrowDown);
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Profile"),
            "Calculator is disabled"
        );
        page.driver.press(Key::End);
        assert_eq!(active_value(&page).as_deref(), Some("Settings"));
        page.driver.press(Key::ArrowDown);
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Settings"),
            "no wrapping by default"
        );
        let list = page.list.bounding_rect().unwrap().unwrap();
        let last = page.items[5].bounding_rect().unwrap().unwrap();
        assert!(
            last.y + last.height <= list.y + list.height + 0.5,
            "scrolled into view"
        );
        page.driver.press(Key::Home);
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
        page.driver.press(Key::ArrowUp);
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
        page.driver.press(Key::ArrowDown);
        page.driver.press(Key::Enter);
        assert_eq!(*page.chosen.borrow(), ["Search Emoji"]);
    }

    #[test]
    fn looping_wraps_the_arrows() {
        let page = page(CommandOptions {
            looping: true,
            ..CommandOptions::default()
        });
        page.driver.press(Key::ArrowUp);
        assert_eq!(active_value(&page).as_deref(), Some("Settings"));
        page.driver.press(Key::ArrowDown);
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
    }

    #[test]
    fn the_pointer_activates_and_a_click_chooses() {
        let page = page(CommandOptions::default());
        page.driver.hover(&page.items[1]);
        assert_eq!(active_value(&page).as_deref(), Some("Search Emoji"));
        page.driver.hover(&page.items[2]);
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Search Emoji"),
            "disabled items stay inactive"
        );
        page.driver.click(&page.items[2]);
        assert!(page.chosen.borrow().is_empty(), "nor can they be chosen");
        page.driver.click(&page.items[0]);
        assert_eq!(*page.chosen.borrow(), ["Calendar"]);
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
    }

    #[test]
    fn the_default_score_ranks_prefixes_words_and_letters() {
        let none: [String; 0] = [];
        assert_eq!(default_score("Settings", "set", &none), 1.0);
        assert_eq!(default_score("Search Emoji", "emo", &none), 0.9);
        assert_eq!(default_score("Calendar", "end", &none), 0.8);
        assert!(default_score("Calculator", "clr", &none) > 0.0);
        assert!(default_score("Calculator", "clr", &none) < 0.5);
        assert_eq!(default_score("Calendar", "x", &none), 0.0);
        assert_eq!(
            default_score("Billing", "pay", &["payment".to_owned()]),
            0.95
        );
        assert_eq!(default_score("Search Emoji", "se em", &none), 0.95);
    }

    #[test]
    fn ctrl_n_j_p_k_move_like_the_arrows() {
        let page = page(CommandOptions::default());
        let ctrl = |code: i32| {
            for kind in [div::KeyEventType::Down, div::KeyEventType::Up] {
                page.driver
                    .document
                    .dispatch_key_input(kind, code, None, None, div::Modifiers::CTRL)
                    .unwrap();
            }
            page.driver.document.update_all().unwrap();
        };
        ctrl(78);
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Search Emoji"),
            "Ctrl+N"
        );
        ctrl(74);
        assert_eq!(active_value(&page).as_deref(), Some("Profile"), "Ctrl+J");
        ctrl(80);
        assert_eq!(
            active_value(&page).as_deref(),
            Some("Search Emoji"),
            "Ctrl+P"
        );
        ctrl(75);
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"), "Ctrl+K");
    }

    #[test]
    fn the_bindings_can_be_turned_off() {
        let page = page(CommandOptions {
            vim_bindings: false,
            ..CommandOptions::default()
        });
        for kind in [div::KeyEventType::Down, div::KeyEventType::Up] {
            page.driver
                .document
                .dispatch_key_input(kind, 78, None, None, div::Modifiers::CTRL)
                .unwrap();
        }
        assert_eq!(active_value(&page).as_deref(), Some("Calendar"));
    }
}

//! Radio group: a set of checkable buttons of which at most one is checked,
//! written from the WAI-ARIA Authoring Practices Guide's Radio Group
//! pattern (the roving tabindex variant).
//!
//! - The root has `role="radiogroup"`; each item is a `button` with
//!   `role="radio"`, `aria-checked` and `data-state` (`checked` or
//!   `unchecked`).
//! - Tab enters the group on the checked radio, or on the first enabled one
//!   when none is checked; only one radio is in the tab order (roving
//!   tabindex, [`RovingFocusGroup`]).
//! - The arrow keys move focus to the next or previous enabled radio,
//!   wrapping at the ends, and check it. Disabled radios are skipped.
//! - Space checks the focused radio (a button's activation); a click does
//!   too. Enter does nothing, as for a native radio button.
//!
//! The value is controlled or uncontrolled through [`Controllable`]. Div
//! has no hidden native radio inputs here, so the group does not take part
//! in form submission.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::{
    create_effect, current_document, on_cleanup, with_document, Element, Signal, WeakElement,
};

use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::{Held, Key};
use super::roving_focus::{
    listen, same, set_attribute, Direction, ItemOptions, RovingFocusGroup, RovingFocusOptions,
};
use crate::css::set;
use crate::Orientation;

/// How a [`RadioGroupState`] starts.
#[derive(Clone)]
pub struct RadioGroupOptions {
    /// The checked item's value, held by the caller (controlled), or
    /// `None`. The signal holds `None` while no item is checked.
    pub value: Option<Signal<Option<String>>>,
    /// The item checked first when uncontrolled; none when `None`.
    pub default_value: Option<String>,
    /// Called with an item's value when the user checks it.
    pub on_value_change: Option<OnChange<String>>,
    /// Whether every item is disabled.
    pub disabled: bool,
    /// Sets `aria-required="true"` on the group.
    pub required: bool,
    /// The arrow keys that move between items, also given as
    /// `aria-orientation`; both axes when `None`, as the APG pattern has it.
    pub orientation: Option<Orientation>,
    pub dir: Direction,
    /// Whether moving past the last item wraps to the first (true by
    /// default, as the APG pattern has it).
    pub looping: bool,
}

impl Default for RadioGroupOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            on_value_change: None,
            disabled: false,
            required: false,
            orientation: None,
            dir: Direction::Ltr,
            looping: true,
        }
    }
}

struct RadioItem {
    id: String,
    element: WeakElement,
    value: String,
    disabled: bool,
}

struct RadioGroup {
    value: Controllable<Option<String>>,
    disabled: bool,
    required: bool,
    orientation: Option<Orientation>,
    dir: Direction,
    roving: RovingFocusGroup,
    items: RefCell<Vec<RadioItem>>,
}

/// The state of one radio group, shared by its root and items. Clones share
/// it.
#[derive(Clone)]
pub struct RadioGroupState {
    group: Rc<RadioGroup>,
}

impl RadioGroupState {
    /// A new radio group in the current document.
    pub fn new(options: RadioGroupOptions) -> Self {
        let on_change: Option<OnChange<Option<String>>> =
            options.on_value_change.map(|on_change| {
                Rc::new(move |value: Option<String>| {
                    if let Some(value) = value {
                        on_change(value);
                    }
                }) as OnChange<Option<String>>
            });
        let value = match options.value {
            Some(signal) => Controllable::controlled(signal, on_change),
            None => Controllable::uncontrolled(options.default_value, on_change),
        };
        Self {
            group: Rc::new(RadioGroup {
                value,
                disabled: options.disabled,
                required: options.required,
                orientation: options.orientation,
                dir: options.dir,
                roving: RovingFocusGroup::new(RovingFocusOptions {
                    orientation: options.orientation,
                    dir: options.dir,
                    looping: options.looping,
                }),
                items: RefCell::new(Vec::new()),
            }),
        }
    }

    /// The checked item's value. Inside an effect, the effect reruns when
    /// it changes.
    pub fn value(&self) -> Option<String> {
        self.group.value.get()
    }

    /// Whether the item `value` is checked.
    pub fn is_checked(&self, value: &str) -> bool {
        self.group.value.get().as_deref() == Some(value)
    }

    /// Check the item `value`, as the user does.
    pub fn select(&self, value: &str) {
        self.group.value.set(Some(value.to_owned()));
    }

    /// Whether the whole group is disabled.
    pub fn disabled(&self) -> bool {
        self.group.disabled
    }

    pub fn orientation(&self) -> Option<Orientation> {
        self.group.orientation
    }

    pub fn dir(&self) -> Direction {
        self.group.dir
    }

    /// The group's root: a `div` with `role="radiogroup"` that is the roving
    /// focus group's root.
    pub fn root(&self) -> Element {
        let root = create("div");
        set_attribute(&root, "role", "radiogroup");
        set_attribute(&root, "dir", self.group.dir.name());
        if let Some(orientation) = self.group.orientation {
            set_attribute(&root, "aria-orientation", orientation.name());
        }
        if self.group.required {
            set_attribute(&root, "aria-required", "true");
        }
        if self.group.disabled {
            set_attribute(&root, "data-disabled", "");
        }
        self.group.roving.attach_root(&root);
        root
    }

    /// The item `value`: a `button` with `role="radio"`. It is disabled when
    /// `disabled` is or the group is.
    pub fn item(&self, value: &str, disabled: bool) -> Element {
        let disabled = disabled || self.group.disabled;
        let item = create("button");
        set_attribute(&item, "type", "button");
        set_attribute(&item, "role", "radio");
        set_attribute(&item, "value", value);
        if disabled {
            set_attribute(&item, "data-disabled", "");
            set_attribute(&item, "disabled", "");
        }

        let entry_id = unique_id("radio");
        self.group.items.borrow_mut().push(RadioItem {
            id: entry_id.clone(),
            element: item.downgrade(),
            value: value.to_owned(),
            disabled,
        });
        let group = self.group.clone();
        on_cleanup(move || {
            group
                .items
                .borrow_mut()
                .retain(|entry| entry.id != entry_id);
        });

        let state = self.clone();
        let weak = item.downgrade();
        let own = value.to_owned();
        create_effect(move || {
            let checked = state.is_checked(&own);
            if let Some(item) = weak.upgrade() {
                set_attribute(
                    &item,
                    "aria-checked",
                    if checked { "true" } else { "false" },
                );
                set_attribute(&item, "data-state", state_name(checked));
            }
        });

        // Enter does not check a radio button.
        listen(&item, "keydown", |event| {
            if Key::of(event) == Some(Key::Enter) {
                event.prevent_default();
            }
        });

        // A click, or Space on the focused button, checks it. A disabled
        // button receives no click in the browser; Div's does, so the
        // handler checks.
        let state = self.clone();
        let own = value.to_owned();
        listen(&item, "click", move |_| {
            if !disabled {
                state.select(&own);
            }
        });

        let state = self.clone();
        let own = value.to_owned();
        self.group.roving.attach_item(
            &item,
            ItemOptions {
                tab_stop_id: None,
                focusable: !disabled,
                active: Rc::new(move || state.is_checked(&own)),
            },
        );

        // After the roving group has moved focus for an arrow key, the radio
        // that now has focus is checked.
        let state = self.clone();
        listen(&item, "keydown", move |event| {
            let arrow = matches!(
                Key::of(event),
                Some(Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight)
            );
            if !arrow || Held::of(event).any() {
                return;
            }
            let document = current_document();
            let Some(focused) = document.focused_element().expect("the document answers") else {
                return;
            };
            let target = state
                .group
                .items
                .borrow()
                .iter()
                .find(|entry| {
                    !entry.disabled
                        && entry
                            .element
                            .upgrade()
                            .is_some_and(|element| same(&element, &focused))
                })
                .map(|entry| entry.value.clone());
            if let Some(value) = target {
                state.select(&value);
            }
        });
        item
    }

    /// The indicator of the item `value`: a `span` with the item's
    /// `data-state`, present only while the item is checked. `parent`
    /// receives it when it appears, with `build` called on it first; it is
    /// removed when the item is unchecked.
    pub fn indicator(&self, parent: &Element, value: &str, build: impl Fn(&Element) + 'static) {
        let state = self.clone();
        let weak_parent = parent.downgrade();
        let own = value.to_owned();
        // The effect reruns from event handlers, outside the view's render
        // context; the indicator is built in the document it was declared in.
        let document = current_document();
        let current: RefCell<Option<Element>> = RefCell::new(None);
        create_effect(move || {
            let checked = state.is_checked(&own);
            let Some(parent) = weak_parent.upgrade() else {
                return;
            };
            let mut current = current.borrow_mut();
            match (checked, current.as_ref()) {
                (true, None) => with_document(&document, || {
                    let indicator = create("span");
                    set_attribute(&indicator, "data-state", state_name(true));
                    set(&indicator, &[("pointer-events", "none")]);
                    build(&indicator);
                    parent
                        .append_child(&indicator)
                        .expect("attach the indicator");
                    *current = Some(indicator);
                }),
                (false, Some(indicator)) => {
                    indicator.remove().expect("detach the indicator");
                    *current = None;
                }
                _ => {}
            }
        });
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

fn state_name(checked: bool) -> &'static str {
    if checked {
        "checked"
    } else {
        "unchecked"
    }
}

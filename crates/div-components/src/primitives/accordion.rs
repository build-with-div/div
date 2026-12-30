//! Accordion: a stack of headers, each with a button that shows and hides
//! its section.
//!
//! It follows the WAI-ARIA Authoring Practices "Accordion" pattern:
//!
//! - each button is in a heading, has `aria-expanded` and `aria-controls`,
//!   and names its panel, a `region`;
//! - a button whose panel is open and may not be closed has
//!   `aria-disabled="true"`;
//! - Enter and Space open and close, as on any button, and every button is
//!   in the Tab order;
//! - the pattern's optional keys: Down and Up move the focus to the next and
//!   the previous button, going round at the ends, and Home and End to the
//!   first and the last. In a horizontal accordion they are Right and Left.
//!
//! Disabled buttons are skipped. A panel's content stays built while it is
//! hidden.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, on_cleanup, Element, Signal, WeakElement};

use super::collection::sort_in_tree_order;
use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::{Held, Key};
use super::reveal::Reveal;
use super::roving_focus::{is_target, listen, same, set_attribute, Direction};
use crate::bool_prop::{BoolProp, Disabled};
use crate::Orientation;

/// How many sections may be open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccordionType {
    /// At most one. With `collapsible`, the open one can be closed, so that
    /// none is.
    Single {
        /// Whether the open section can be closed by its own button.
        collapsible: bool,
    },
    /// Any number.
    Multiple,
}

impl Default for AccordionType {
    fn default() -> Self {
        Self::Single { collapsible: true }
    }
}

/// How an [`AccordionState`] starts.
#[derive(Clone)]
pub struct AccordionOptions {
    /// How many sections may be open.
    pub kind: AccordionType,
    /// The values of the open sections, held by the caller (controlled), or
    /// `None`.
    pub value: Option<Signal<Vec<String>>>,
    /// The sections that start open when uncontrolled.
    pub default_value: Vec<String>,
    /// Called with the open sections' values when the user changes them.
    pub on_value_change: Option<OnChange<Vec<String>>>,
    /// Every button does nothing and takes no focus.
    pub disabled: bool,
    /// The direction the sections are stacked in, which chooses the arrow
    /// keys.
    pub orientation: Orientation,
    /// The text direction, which swaps Left and Right.
    pub dir: Direction,
    /// Open and close with a change of height over time.
    pub animated: bool,
}

impl Default for AccordionOptions {
    fn default() -> Self {
        Self {
            kind: AccordionType::default(),
            value: None,
            default_value: Vec::new(),
            on_value_change: None,
            disabled: false,
            orientation: Orientation::Vertical,
            dir: Direction::Ltr,
            animated: true,
        }
    }
}

struct Accordion {
    kind: AccordionType,
    value: Controllable<Vec<String>>,
    disabled: Disabled,
    orientation: Orientation,
    dir: Direction,
    animated: bool,
    triggers: RefCell<Vec<WeakElement>>,
}

/// The state of one accordion, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct AccordionState {
    accordion: Rc<Accordion>,
}

impl AccordionState {
    /// A new accordion.
    #[track_caller]
    pub fn new(options: AccordionOptions) -> Self {
        let value = match options.value {
            Some(signal) => {
                Controllable::controlled_for("Accordion", "value", signal, options.on_value_change)
            }
            None => Controllable::uncontrolled(options.default_value, options.on_value_change),
        };
        Self {
            accordion: Rc::new(Accordion {
                kind: options.kind,
                value,
                disabled: Disabled::new(options.disabled),
                orientation: options.orientation,
                dir: options.dir,
                animated: options.animated,
                triggers: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Disable every button while `disabled` is true, or the option is, for
    /// as long as the component that calls this is there. Open sections stay
    /// open.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.accordion.disabled.add(disabled.into());
    }

    /// The values of the open sections. Inside an effect, the effect reruns
    /// when they change.
    pub fn value(&self) -> Vec<String> {
        self.accordion.value.get()
    }

    /// Whether the section `value` is open.
    pub fn is_open(&self, value: &str) -> bool {
        self.value().iter().any(|open| open == value)
    }

    /// What the button of the section `value` does: open the section, or
    /// close it if the accordion lets it be closed. Opening a section of a
    /// single accordion closes the one that was open.
    pub fn toggle(&self, value: &str) {
        let open = self.value();
        let is_open = open.iter().any(|other| other == value);
        let next = match (self.accordion.kind, is_open) {
            (AccordionType::Single { collapsible: false }, true) => return,
            (AccordionType::Single { .. }, true) => Vec::new(),
            (AccordionType::Single { .. }, false) => vec![value.to_owned()],
            (AccordionType::Multiple, true) => {
                open.into_iter().filter(|other| other != value).collect()
            }
            (AccordionType::Multiple, false) => {
                let mut open = open;
                open.push(value.to_owned());
                open
            }
        };
        self.accordion.value.set(next);
    }

    /// The `div` around the sections.
    pub fn root(&self) -> Element {
        let root = create("div");
        set_attribute(&root, "data-orientation", self.accordion.orientation.name());
        root
    }

    /// The section `value`, whose parts are built from the result. Its
    /// button is disabled while `disabled` is true.
    pub fn item(
        &self,
        value: impl Into<String>,
        disabled: impl Into<BoolProp>,
    ) -> AccordionItemState {
        AccordionItemState {
            item: Rc::new(Item {
                accordion: self.clone(),
                value: value.into(),
                disabled: disabled.into().or(self.accordion.disabled.prop()),
                trigger_id: unique_id("accordion-trigger"),
                content_id: unique_id("accordion-content"),
                controls: crate::landmark_parts::Controls::named_target(),
            }),
        }
    }

    /// Move the focus from `from` to the button the key asks for. Whether
    /// the key was one of the accordion's.
    fn move_focus(&self, from: &Element, key: Key) -> bool {
        let (previous, next) = match (self.accordion.orientation, self.accordion.dir) {
            (Orientation::Vertical, _) => (Key::ArrowUp, Key::ArrowDown),
            (Orientation::Horizontal, Direction::Ltr) => (Key::ArrowLeft, Key::ArrowRight),
            (Orientation::Horizontal, Direction::Rtl) => (Key::ArrowRight, Key::ArrowLeft),
        };
        if ![previous, next, Key::Home, Key::End].contains(&key) {
            return false;
        }
        let mut triggers: Vec<Element> = self
            .accordion
            .triggers
            .borrow()
            .iter()
            .filter_map(WeakElement::upgrade)
            .filter(|trigger| !trigger.is_effectively_disabled().unwrap_or(true))
            .collect();
        sort_in_tree_order(&mut triggers, Clone::clone);
        let count = triggers.len();
        let Some(index) = triggers.iter().position(|trigger| same(trigger, from)) else {
            return false;
        };
        let target = if key == Key::Home {
            0
        } else if key == Key::End {
            count - 1
        } else if key == next {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        };
        let _ = triggers[target].focus();
        true
    }
}

struct Item {
    accordion: AccordionState,
    value: String,
    disabled: BoolProp,
    trigger_id: String,
    content_id: String,
    controls: crate::landmark_parts::Controls,
}

/// One section of an accordion, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct AccordionItemState {
    item: Rc<Item>,
}

impl AccordionItemState {
    /// Whether the section is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.item.accordion.is_open(&self.item.value)
    }

    /// Whether the section's button is disabled. Inside an effect, the
    /// effect reruns when that changes.
    pub fn disabled(&self) -> bool {
        self.item.disabled.get()
    }

    /// The `div` around the section's header and panel.
    pub fn root(&self) -> Element {
        self.part("div")
    }

    /// The heading that holds the button. `level` is 1 to 6.
    pub fn header(&self, level: u8) -> Element {
        self.part(&format!("h{}", level.clamp(1, 6)))
    }

    /// The button that opens and closes the section.
    pub fn trigger(&self) -> Element {
        let trigger = self.part("button");
        set_attribute(&trigger, "type", "button");
        set_attribute(&trigger, "id", &self.item.trigger_id);
        set_attribute(&trigger, "aria-controls", &self.item.content_id);
        self.item.controls.controller(&trigger);
        self.item.disabled.attributes(&trigger, &[("disabled", "")]);
        let accordion = &self.item.accordion;
        accordion
            .accordion
            .triggers
            .borrow_mut()
            .push(trigger.downgrade());
        let state = accordion.clone();
        let weak = trigger.downgrade();
        on_cleanup(move || {
            state.accordion.triggers.borrow_mut().retain(|other| {
                match (other.upgrade(), weak.upgrade()) {
                    (Some(other), Some(trigger)) => !same(&other, &trigger),
                    (other, _) => other.is_some(),
                }
            });
        });

        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            let Some(trigger) = weak.upgrade() else {
                return;
            };
            set_attribute(
                &trigger,
                "aria-expanded",
                if open { "true" } else { "false" },
            );
            let locked = open
                && state.item.accordion.accordion.kind
                    == AccordionType::Single { collapsible: false };
            if locked {
                set_attribute(&trigger, "aria-disabled", "true");
            } else {
                let _ = trigger.remove_attribute("aria-disabled");
            }
        });

        let state = self.clone();
        listen(&trigger, "click", move |_| {
            if !state.item.disabled.get_untracked() {
                state.item.accordion.toggle(&state.item.value);
            }
        });
        let state = accordion.clone();
        let weak = trigger.downgrade();
        listen(&trigger, "keydown", move |event| {
            let (Some(key), Some(trigger)) = (Key::of(event), weak.upgrade()) else {
                return;
            };
            if is_target(event, &trigger)
                && !Held::of(event).any()
                && state.move_focus(&trigger, key)
            {
                event.prevent_default();
            }
        });
        trigger
    }

    /// The section's panel. The caller gives it its content.
    pub fn content(&self) -> Element {
        let content = self.part("div");
        set_attribute(&content, "id", &self.item.content_id);
        set_attribute(&content, "role", "region");
        crate::landmark_parts::role(&content, div::AccessibilityRole::Region);
        self.item.controls.target(&content);
        set_attribute(&content, "aria-labelledby", &self.item.trigger_id);
        let reveal = Rc::new(Reveal::new(&content, self.is_open()));
        let state = self.clone();
        let last = Cell::new(self.is_open());
        create_effect(move || {
            let open = state.is_open();
            if last.replace(open) != open {
                reveal.set_open(open, state.item.accordion.accordion.animated);
            }
        });
        content
    }

    /// An element with the section's `data-state` and `data-disabled`.
    fn part(&self, tag: &str) -> Element {
        let part = create(tag);
        set_attribute(
            &part,
            "data-orientation",
            self.item.accordion.accordion.orientation.name(),
        );
        self.item
            .disabled
            .attributes(&part, &[("data-disabled", "")]);
        let state = self.clone();
        let weak = part.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(part) = weak.upgrade() {
                set_attribute(&part, "data-state", if open { "open" } else { "closed" });
            }
        });
        part
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(kind: AccordionType) -> AccordionState {
        AccordionState::new(AccordionOptions {
            kind,
            default_value: vec!["a".to_owned()],
            ..AccordionOptions::default()
        })
    }

    #[test]
    fn a_single_accordion_keeps_at_most_one_section_open() {
        let state = state(AccordionType::Single { collapsible: true });
        state.toggle("b");
        assert_eq!(state.value(), ["b"]);
        state.toggle("b");
        assert!(state.value().is_empty());
    }

    #[test]
    fn a_section_that_may_not_close_stays_open() {
        let state = state(AccordionType::Single { collapsible: false });
        state.toggle("a");
        assert_eq!(state.value(), ["a"]);
    }

    #[test]
    fn a_multiple_accordion_opens_and_closes_each_section_alone() {
        let state = state(AccordionType::Multiple);
        state.toggle("b");
        assert_eq!(state.value(), ["a", "b"]);
        state.toggle("a");
        assert_eq!(state.value(), ["b"]);
    }
}

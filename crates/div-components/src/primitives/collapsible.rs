//! Collapsible: one button that shows and hides one panel.
//!
//! It follows the WAI-ARIA Authoring Practices "Disclosure (Show/Hide)"
//! pattern: the button has `aria-expanded`, `true` while the panel is
//! visible, and `aria-controls` naming the panel; Enter and Space activate
//! it, as they do any button. The parts carry `data-state` (`open` or
//! `closed`) and, on a disabled collapsible, `data-disabled`, for style.
//!
//! The panel's content stays built while it is hidden, so what the user
//! typed in it is still there when it opens again.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Signal};

use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::reveal::Reveal;
use super::roving_focus::{listen, set_attribute};
use crate::bool_prop::{BoolProp, Disabled};

/// How a [`CollapsibleState`] starts.
#[derive(Clone, Default)]
pub struct CollapsibleOptions {
    /// Whether it is open, held by the caller (controlled), or `None`.
    pub open: Option<Signal<bool>>,
    /// Whether it starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes it.
    pub on_open_change: Option<OnChange<bool>>,
    /// The button does nothing and takes no focus.
    pub disabled: bool,
    /// Open and close with a change of height over time.
    pub animated: bool,
}

struct Collapsible {
    open: Controllable<bool>,
    disabled: Disabled,
    animated: bool,
    content_id: String,
    controls: crate::landmark_parts::Controls,
}

/// The state of one collapsible, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct CollapsibleState {
    collapsible: Rc<Collapsible>,
}

impl CollapsibleState {
    /// A new collapsible.
    #[track_caller]
    pub fn new(options: CollapsibleOptions) -> Self {
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for("Collapsible", "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            collapsible: Rc::new(Collapsible {
                open,
                disabled: Disabled::new(options.disabled),
                animated: options.animated,
                content_id: unique_id("collapsible"),
                controls: Default::default(),
            }),
        }
    }

    /// Whether the panel is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.collapsible.open.get()
    }

    /// Open or close the panel.
    pub fn set_open(&self, open: bool) {
        self.collapsible.open.set(open);
    }

    /// Open the panel if it is closed, else close it, as the button does.
    pub fn toggle(&self) {
        self.set_open(!self.is_open());
    }

    /// Whether the button is disabled. Inside an effect, the effect reruns
    /// when that changes.
    pub fn disabled(&self) -> bool {
        self.collapsible.disabled.get()
    }

    /// Disable the button while `disabled` is true, or the option is, for as
    /// long as the component that calls this is there. An open panel stays
    /// open.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.collapsible.disabled.add(disabled.into());
    }

    /// The `div` around the button and the panel.
    pub fn root(&self) -> Element {
        let root = create("div");
        self.mark(&root);
        root
    }

    /// The button that opens and closes the panel.
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        self.attach_trigger(&trigger);
        trigger
    }

    /// Make `trigger`, a `<button>`, the button that opens and closes the
    /// panel.
    pub fn attach_trigger(&self, trigger: &Element) {
        set_attribute(trigger, "aria-controls", &self.collapsible.content_id);
        self.collapsible.controls.controller(trigger);
        self.collapsible
            .disabled
            .prop()
            .attributes(trigger, &[("disabled", "")]);
        self.mark(trigger);
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(
                    &trigger,
                    "aria-expanded",
                    if open { "true" } else { "false" },
                );
            }
        });
        let state = self.clone();
        listen(trigger, "click", move |_| {
            if !state.collapsible.disabled.get_untracked() {
                state.toggle();
            }
        });
    }

    /// The panel. The caller gives it its content.
    pub fn content(&self) -> Element {
        let content = create("div");
        set_attribute(&content, "id", &self.collapsible.content_id);
        self.collapsible.controls.target(&content);
        self.mark(&content);
        let reveal = Rc::new(Reveal::new(&content, self.is_open()));
        let state = self.clone();
        let last = Cell::new(self.is_open());
        create_effect(move || {
            let open = state.is_open();
            if last.replace(open) != open {
                reveal.set_open(open, state.collapsible.animated);
            }
        });
        content
    }

    /// Keep `data-state` and `data-disabled` on a part.
    fn mark(&self, part: &Element) {
        self.collapsible
            .disabled
            .prop()
            .attributes(part, &[("data-disabled", "")]);
        let state = self.clone();
        let weak = part.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(part) = weak.upgrade() {
                set_attribute(&part, "data-state", if open { "open" } else { "closed" });
            }
        });
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

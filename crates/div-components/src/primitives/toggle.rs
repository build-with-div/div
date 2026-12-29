//! Toggle and toggle group: buttons that stay pressed.
//!
//! A toggle follows the WAI-ARIA Authoring Practices "Button" pattern's
//! toggle button: a `button` whose `aria-pressed` says whether it is on, and
//! whose label does not change with it. Enter and Space press it, as they do
//! any button.
//!
//! A toggle group is a `group` of toggle buttons that is one stop in the Tab
//! order, as the pattern "Toolbar" describes: the arrow keys move the focus
//! between the buttons and go round at the ends, Home and End go to the
//! first and the last, and Tab leaves the group. Tab enters on the button
//! that had the focus last, else the first one that is on. A single group
//! has at most one button on.

use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Signal};

use super::controllable::{Controllable, OnChange};
use super::roving_focus::{listen, set_attribute, Direction, RovingFocusGroup, RovingFocusOptions};
use crate::bool_prop::{BoolProp, Disabled, DISABLED};
use crate::Orientation;

/// How a [`ToggleState`] starts.
#[derive(Clone, Default)]
pub struct ToggleOptions {
    /// Whether it is on, held by the caller (controlled), or `None`.
    pub pressed: Option<Signal<bool>>,
    /// Whether it starts on when uncontrolled.
    pub default_pressed: bool,
    /// Called with the new state when the user presses the toggle.
    pub on_pressed_change: Option<OnChange<bool>>,
    /// The button does nothing and takes no focus.
    pub disabled: bool,
}

/// The state of one toggle. Clones share it.
#[derive(Clone)]
pub struct ToggleState {
    pressed: Controllable<bool>,
    disabled: Disabled,
}

impl ToggleState {
    /// A new toggle.
    #[track_caller]
    pub fn new(options: ToggleOptions) -> Self {
        let pressed = match options.pressed {
            Some(signal) => {
                Controllable::controlled_for("Toggle", "pressed", signal, options.on_pressed_change)
            }
            None => Controllable::uncontrolled(options.default_pressed, options.on_pressed_change),
        };
        Self {
            pressed,
            disabled: Disabled::new(options.disabled),
        }
    }

    /// Whether the toggle is on. Inside an effect, the effect reruns when it
    /// changes.
    pub fn is_pressed(&self) -> bool {
        self.pressed.get()
    }

    /// Turn the toggle over, as a click does.
    pub fn toggle(&self) {
        self.pressed.set(!self.is_pressed());
    }

    /// Whether the button is disabled. Inside an effect, the effect reruns
    /// when that changes.
    pub fn disabled(&self) -> bool {
        self.disabled.get()
    }

    /// Disable the button while `disabled` is true, or the option is, for as
    /// long as the component that calls this is there.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.disabled.add(disabled.into());
    }

    /// The toggle's `button`.
    pub fn root(&self) -> Element {
        let state = self.clone();
        let button = toggle_button(&self.disabled.prop(), move || state.is_pressed());
        let state = self.clone();
        listen(&button, "click", move |_| {
            if !state.disabled.get_untracked() {
                state.toggle();
            }
        });
        button
    }
}

/// How a [`ToggleGroupState`] starts.
#[derive(Clone)]
pub struct ToggleGroupOptions {
    /// Any number of buttons may be on, instead of at most one.
    pub multiple: bool,
    /// The values of the buttons that are on, held by the caller
    /// (controlled), or `None`.
    pub value: Option<Signal<Vec<String>>>,
    /// The buttons that start on when uncontrolled.
    pub default_value: Vec<String>,
    /// Called with the values that are on when the user changes them.
    pub on_value_change: Option<OnChange<Vec<String>>>,
    /// Every button is disabled.
    pub disabled: bool,
    /// The direction the buttons are laid out in, which chooses the arrow
    /// keys.
    pub orientation: Orientation,
    /// The text direction, which swaps Left and Right.
    pub dir: Direction,
}

impl Default for ToggleGroupOptions {
    fn default() -> Self {
        Self {
            multiple: false,
            value: None,
            default_value: Vec::new(),
            on_value_change: None,
            disabled: false,
            orientation: Orientation::Horizontal,
            dir: Direction::Ltr,
        }
    }
}

/// The state of one toggle group, shared by its buttons. Clones share it.
#[derive(Clone)]
pub struct ToggleGroupState {
    group: Rc<ToggleGroup>,
}

struct ToggleGroup {
    multiple: bool,
    value: Controllable<Vec<String>>,
    disabled: Disabled,
    orientation: Orientation,
    focus: RovingFocusGroup,
}

impl ToggleGroupState {
    /// A new group in the current document.
    #[track_caller]
    pub fn new(options: ToggleGroupOptions) -> Self {
        let value = match options.value {
            Some(signal) => Controllable::controlled_for(
                "ToggleGroup",
                "value",
                signal,
                options.on_value_change,
            ),
            None => Controllable::uncontrolled(options.default_value, options.on_value_change),
        };
        Self {
            group: Rc::new(ToggleGroup {
                multiple: options.multiple,
                value,
                disabled: Disabled::new(options.disabled),
                orientation: options.orientation,
                focus: RovingFocusGroup::new(RovingFocusOptions {
                    orientation: Some(options.orientation),
                    dir: options.dir,
                    looping: true,
                }),
            }),
        }
    }

    /// The values that are on. Inside an effect, the effect reruns when they
    /// change.
    pub fn value(&self) -> Vec<String> {
        self.group.value.get()
    }

    /// Whether the button `value` is on.
    pub fn is_on(&self, value: &str) -> bool {
        self.value().iter().any(|on| on == value)
    }

    /// The direction the buttons are laid out in.
    pub fn orientation(&self) -> Orientation {
        self.group.orientation
    }

    /// Turn the button `value` over, as a click does.
    pub fn toggle(&self, value: &str) {
        let mut on = self.value();
        if on.iter().any(|other| other == value) {
            on.retain(|other| other != value);
        } else {
            if !self.group.multiple {
                on.clear();
            }
            on.push(value.to_owned());
        }
        self.group.value.set(on);
    }

    /// Disable every button while `disabled` is true, or the option is, for
    /// as long as the component that calls this is there.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.group.disabled.add(disabled.into());
    }

    /// The `div` around the buttons.
    pub fn root(&self) -> Element {
        let root = create("div");
        set_attribute(&root, "role", "group");
        crate::landmark_parts::role(&root, div::AccessibilityRole::Group);
        self.group
            .disabled
            .prop()
            .attributes(&root, &[("data-disabled", "")]);
        self.group.focus.attach_root(&root);
        root
    }

    /// The button `value`.
    pub fn item(&self, value: impl Into<String>, disabled: impl Into<BoolProp>) -> Element {
        let value: Rc<str> = value.into().into();
        let disabled = disabled.into().or(self.group.disabled.prop());
        let state = self.clone();
        let own = value.clone();
        let button = toggle_button(&disabled, move || state.is_on(&own));
        let state = self.clone();
        let own = value.clone();
        let blocked = disabled.clone();
        listen(&button, "click", move |_| {
            if !blocked.get_untracked() {
                state.toggle(&own);
            }
        });
        let state = self.clone();
        self.group.focus.attach(
            &button,
            None,
            disabled,
            Rc::new(move || state.is_on(&value)),
        );
        button
    }
}

/// A `button` whose `aria-pressed` and `data-state` follow `is_on`.
fn toggle_button(disabled: &BoolProp, is_on: impl Fn() -> bool + 'static) -> Element {
    let button = create("button");
    set_attribute(&button, "type", "button");
    disabled.attributes(&button, DISABLED);
    let weak = button.downgrade();
    create_effect(move || {
        let on = is_on();
        if let Some(button) = weak.upgrade() {
            set_attribute(&button, "aria-pressed", if on { "true" } else { "false" });
            set_attribute(&button, "data-state", if on { "on" } else { "off" });
        }
    });
    button
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

#[cfg(test)]
mod tests {
    use super::*;
    use div::prelude::{with_document, Document};

    #[test]
    fn a_single_group_has_at_most_one_button_on() {
        let doc = Document::new(320, 240).unwrap();
        let state = with_document(
            &doc,
            || ToggleGroupState::new(ToggleGroupOptions::default()),
        );
        state.toggle("left");
        state.toggle("right");
        assert_eq!(state.value(), ["right"]);
        state.toggle("right");
        assert!(state.value().is_empty());
    }

    #[test]
    fn a_multiple_group_turns_each_button_over_alone() {
        let doc = Document::new(320, 240).unwrap();
        let state = with_document(&doc, || {
            ToggleGroupState::new(ToggleGroupOptions {
                multiple: true,
                ..ToggleGroupOptions::default()
            })
        });
        state.toggle("bold");
        state.toggle("italic");
        state.toggle("bold");
        assert_eq!(state.value(), ["italic"]);
    }
}

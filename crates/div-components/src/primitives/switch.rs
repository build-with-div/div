//! Switch: a port of Radix's `react-switch` 1.4.1 (`Switch`, `SwitchThumb`);
//! its source is the specification.
//!
//! The root is a `button` with `role="switch"`, so the browser's button
//! behavior toggles it: a click, Space (on release) and Enter, which Div's
//! buttons also do. The parts set no visual style beyond what Radix sets;
//! `crate::switch` styles them as shadcn/ui does.
//!
//! Div has no context API yet (RFC 0003, request 1), so the root's state is a
//! [`SwitchState`] handle that both parts are built from. Radix's hidden form
//! input (`SwitchBubbleInput`), which it renders after the button inside a
//! `<form>`, is out of scope until forms (RFC 0003).

use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Signal};

use super::controllable::{Controllable, OnChange};
use super::form_input::FormInput;
use super::roving_focus::{listen, set_attribute};
use crate::bool_prop::{BoolProp, Disabled, DISABLED};

/// How a [`SwitchState`] starts. Radix's `Switch` props.
#[derive(Clone)]
pub struct SwitchOptions {
    /// Whether the switch is on, held by the caller (controlled), or `None`.
    pub checked: Option<Signal<bool>>,
    /// Whether the switch starts on when uncontrolled.
    pub default_checked: bool,
    /// Called with the new state when the user toggles the switch.
    pub on_checked_change: Option<OnChange<bool>>,
    /// Whether the switch blocks interaction.
    pub disabled: bool,
    /// Sets `aria-required="true"`; Radix leaves the attribute out unless
    /// `required` is given.
    pub required: bool,
    /// The name the form's data has the value under. Without one, and
    /// outside a named field, nothing is sent.
    pub name: Option<String>,
    /// The id of the form that owns the control, when that isn't an ancestor.
    pub form: Option<String>,
    /// The value sent while it is on (`"on"` by default).
    pub value: String,
}

impl Default for SwitchOptions {
    fn default() -> Self {
        Self {
            checked: None,
            default_checked: false,
            on_checked_change: None,
            disabled: false,
            required: false,
            name: None,
            form: None,
            value: "on".to_owned(),
        }
    }
}

struct Switch {
    checked: Controllable<bool>,
    disabled: Disabled,
    required: bool,
    name: Option<String>,
    form: Option<String>,
    value: String,
    /// The state a reset of the form returns to.
    initial: bool,
}

/// The state of one switch, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct SwitchState {
    switch: Rc<Switch>,
}

impl SwitchState {
    /// A new switch in the current document.
    #[track_caller]
    pub fn new(options: SwitchOptions) -> Self {
        let checked = match options.checked {
            Some(signal) => {
                Controllable::controlled_for("Switch", "checked", signal, options.on_checked_change)
            }
            // Radix: `defaultProp: defaultChecked ?? false`.
            None => Controllable::uncontrolled(options.default_checked, options.on_checked_change),
        };
        let initial = checked.get_untracked();
        Self {
            switch: Rc::new(Switch {
                checked,
                disabled: Disabled::new(options.disabled),
                required: options.required,
                name: options.name,
                form: options.form,
                initial,
                value: options.value,
            }),
        }
    }

    /// Whether the switch is on. Inside an effect, the effect reruns when it
    /// changes.
    pub fn is_checked(&self) -> bool {
        self.switch.checked.get()
    }

    /// Turn the switch over, as a click does.
    pub fn toggle(&self) {
        self.switch.checked.set(!self.switch.checked.get());
    }

    /// Return whether this switch blocks interaction. Inside an effect, the
    /// effect reruns when that changes.
    pub fn disabled(&self) -> bool {
        self.switch.disabled.get()
    }

    /// Block interaction while `disabled` is true, or the option is, for as
    /// long as the component that calls this is there.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.switch.disabled.add(disabled.into());
    }

    /// Radix's `Switch` root (its `SwitchTrigger`): a `button` with
    /// `role="switch"` and `aria-checked` that a click toggles.
    pub fn root(&self) -> Element {
        let root = create("button");
        set_attribute(&root, "type", "button");
        set_attribute(&root, "role", "switch");
        if self.switch.required {
            set_attribute(&root, "aria-required", "true");
        }
        self.switch.disabled.prop().attributes(&root, DISABLED);
        set_attribute(&root, "value", &self.switch.value);

        let state = self.clone();
        let weak = root.downgrade();
        create_effect(move || {
            let checked = state.is_checked();
            if let Some(root) = weak.upgrade() {
                set_attribute(
                    &root,
                    "aria-checked",
                    if checked { "true" } else { "false" },
                );
                set_attribute(&root, "data-state", state_name(checked));
            }
        });

        // A disabled button receives no click in the browser; Div's does, so
        // the handler checks.
        let state = self.clone();
        listen(&root, "click", move |_| {
            if !state.switch.disabled.get_untracked() {
                state.toggle();
            }
        });
        root
    }

    /// The native checkbox that the control's form reads, for right after
    /// `root` in the document. `name` stands in for
    /// the option. `None` when the form has no use for one: no name, and not
    /// required.
    pub fn form_input(&self, root: &Element, name: Option<&str>) -> Option<Element> {
        let own = &self.switch;
        let name = own.name.as_deref().or(name);
        if name.is_none() && !own.required {
            return None;
        }
        let options = FormInput {
            kind: "checkbox",
            name,
            form: own.form.as_deref(),
            required: own.required,
            disabled: own.disabled.prop(),
        };
        let state = self.clone();
        let checked = move || state.is_checked();
        let state = self.clone();
        let reset = move || state.switch.checked.restore(state.switch.initial);
        Some(options.checkable(root, &own.value, checked, reset))
    }

    /// Radix's `SwitchThumb`: a `span` with the root's `data-state`.
    pub fn thumb(&self) -> Element {
        let thumb = create("span");
        self.switch
            .disabled
            .prop()
            .attributes(&thumb, &[("data-disabled", "")]);
        let state = self.clone();
        let weak = thumb.downgrade();
        create_effect(move || {
            let checked = state.is_checked();
            if let Some(thumb) = weak.upgrade() {
                set_attribute(&thumb, "data-state", state_name(checked));
            }
        });
        thumb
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

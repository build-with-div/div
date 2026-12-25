//! The native form control behind a checkbox, radio, switch or select that is
//! drawn as a `button`.
//!
//! A button sends nothing with its form. So, as Radix does, a transparent
//! native control follows the button: it holds the name, value and state for
//! the form's data, takes part in validation (`required`), and changes with
//! the visible control, with bubbling `input` and `change` events for the
//! form's listeners. It is hidden from accessibility, the pointer and Tab.
//!
//! Two things differ from a page's own input. Focus that a failed validation
//! gives it goes on to the visible control, so the user sees it. And after
//! the form's reset the visible control returns to its first state.

use std::rc::Rc;

use div::prelude::{create_effect, current_document, untrack, Element, Event};

use super::roving_focus::{listen, set_attribute};
use crate::css::set;

/// What a form reads from one control.
pub(crate) struct FormInput<'a> {
    /// `checkbox`, `radio` or `select`.
    pub kind: &'a str,
    pub name: Option<&'a str>,
    /// The `form` attribute: the id of a form elsewhere in the page.
    pub form: Option<&'a str>,
    pub required: bool,
    pub disabled: bool,
}

impl FormInput<'_> {
    /// The hidden control for `visible`, which is to follow it.
    fn build(&self, visible: &Element) -> Element {
        let tag = if self.kind == "select" {
            "select"
        } else {
            "input"
        };
        let input = Element::create(&current_document(), tag).expect("create a form control");
        if tag == "input" {
            set_attribute(&input, "type", self.kind);
        }
        for (name, value) in [("name", self.name), ("form", self.form)] {
            if let Some(value) = value {
                set_attribute(&input, name, value);
            }
        }
        for (name, present) in [("required", self.required), ("disabled", self.disabled)] {
            if present {
                set_attribute(&input, name, "");
            }
        }
        set_attribute(&input, "aria-hidden", "true");
        set_attribute(&input, "tabindex", "-1");
        // Over the control it follows, where it takes no space.
        set(
            &input,
            &[
                ("position", "absolute"),
                ("pointer-events", "none"),
                ("opacity", "0"),
                ("margin", "0"),
                ("width", "16px"),
                ("height", "16px"),
                ("transform", "translateX(-100%)"),
            ],
        );
        let weak = visible.downgrade();
        listen(&input, "focus", move |_| {
            if let Some(visible) = weak.upgrade() {
                let _ = visible.focus();
            }
        });
        input
    }

    /// A checkbox or radio sending `value` while `checked`, which is read in
    /// an effect. `reset` gives the visible control its first state back.
    pub(crate) fn checkable(
        &self,
        visible: &Element,
        value: &str,
        checked: impl Fn() -> bool + 'static,
        reset: impl Fn() + 'static,
    ) -> Element {
        let input = self.build(visible);
        set_attribute(&input, "value", value);
        if untrack(&checked) {
            set_attribute(&input, "checked", "");
        }
        let is_radio = self.kind == "radio";
        let weak = input.downgrade();
        follow(&input, checked, reset, move |&checked| {
            let input = weak.upgrade()?;
            if input.is_checked().ok()? == checked {
                return None;
            }
            input.set_checked(checked).ok()?;
            // Of a radio group, only the radio that is checked reports.
            (checked || !is_radio).then_some(input)
        });
        input
    }

    /// A select sending the chosen `value`, read in an effect, or an empty
    /// one while nothing is chosen.
    pub(crate) fn select(
        &self,
        visible: &Element,
        value: impl Fn() -> Option<String> + 'static,
        reset: impl Fn() + 'static,
    ) -> Element {
        let input = self.build(visible);
        // The empty option is the placeholder, which `required` refuses.
        let [placeholder, chosen] = [(); 2].map(|()| {
            let option = Element::create(&current_document(), "option").expect("create an option");
            set_attribute(&option, "value", "");
            input.append_child(&option).expect("add the option");
            option
        });
        drop(placeholder);
        let weak = (input.downgrade(), chosen.downgrade());
        follow(&input, value, reset, move |value| {
            let (input, chosen) = (weak.0.upgrade()?, weak.1.upgrade()?);
            let value = value.as_deref().unwrap_or_default();
            if input.control_value().ok()?.as_deref() == Some(value) {
                return None;
            }
            chosen.set_attribute("value", value).ok()?;
            input.set_control_value(value).ok()?;
            Some(input)
        });
        input
    }
}

/// Keep a hidden control at `read()`'s value. `write` returns the control when
/// its value changed and listeners should hear of it.
fn follow<T: 'static>(
    input: &Element,
    read: impl Fn() -> T + 'static,
    reset: impl Fn() + 'static,
    write: impl Fn(&T) -> Option<Element> + 'static,
) {
    let read = Rc::new(read);
    let write = Rc::new(write);
    // The first value was there before anyone could listen.
    write(&untrack(|| read()));
    let (reading, writing) = (read.clone(), write.clone());
    let document = current_document();
    create_effect(move || {
        let value = reading();
        untrack(|| {
            if let Some(input) = writing(&value) {
                for kind in ["input", "change"] {
                    let _ = document.dispatch_event(&input, &Event::new(kind, true, false));
                }
            }
        });
    });
    input
        .on_form_reset(move || {
            reset();
            write(&untrack(|| read()));
        })
        .expect("hear of the form's reset");
}

//! Input: shadcn/ui `input.tsx` (an `<input>` with `data-slot="input"`).
//!
//! Classes: `h-9 w-full min-w-0 rounded-md border border-input
//! bg-transparent px-3 py-1 text-base shadow-xs outline-none
//! placeholder:text-muted-foreground disabled:pointer-events-none
//! disabled:cursor-not-allowed disabled:opacity-50 md:text-sm
//! dark:bg-input/30`, `focus-visible:border-ring focus-visible:ring-[3px]
//! focus-visible:ring-ring/50`, and `aria-invalid:border-destructive
//! aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40`,
//! over Tailwind's preflight for inputs (`font: inherit; color: inherit;
//! border-radius: 0; background-color: transparent`). Div's literals have
//! no `inherit`; the text color is set from the theme, which is what
//! `inherit` gives on a page whose text is `--foreground`.
//!
//! What the states change, the placeholder and the selection are style rules
//! on a state class ([`crate::states`]), and the text size is a rule with a
//! media query ([`crate::text_field`]).
//!
//! Not built: the `file:` styles of a file input's button.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, element, set_border, set_color, set_transition, with_opacity};
use crate::states::{ring, theme_name, StateRules, Target, When};
use crate::theme::look;

/// A shadcn/ui input. `input_type` defaults to `"text"` and also accepts
/// `"email"`, `"password"` and other text types. `default_value` is its initial value (the
/// `value` attribute); `placeholder` is shown while it is empty. `invalid`
/// sets `aria-invalid="true"`, which shadcn styles with the destructive
/// color. `disabled` and `invalid` can follow a signal: see [`BoolProp`].
///
/// `placeholder`, `default_value` and `value` take [`TextProp`](crate::TextProp).
/// The default is restored on reset. `value` sets the live text and, for a
/// `Signal<String>`, writes edits and resets back to the signal.
///
/// For a form: `name` is the name the value is sent under, or the name of the
/// [`Field`](crate::Field) around it; `required` and `min_length` are
/// checked when the form is submitted; `id` lets a `<label for>` name it.
#[allow(non_snake_case)]
#[component]
pub fn Input(
    #[prop(builder_default = String::from("text"), into)] input_type: String,
    #[prop(optional, into)] placeholder: crate::TextProp,
    #[prop(optional, into)] default_value: crate::TextProp,
    #[prop(optional, into)] value: crate::TextProp,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] id: String,
    #[prop(optional, into)] name: String,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] min_length: Option<u32>,
) -> ViewNode {
    let theme = look();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    let input = element(
        "input",
        "input",
        &[
            ("height", "36px"),
            ("width", "100%"),
            ("min-width", "0px"),
            ("border-radius", &radius),
            ("padding", "4px 12px"),
            ("outline-style", "none"),
        ],
    );
    // Chromium drops a text field's native look once the author styles its
    // background or border; Div is told explicitly.
    input
        .set_native_appearance(false)
        .expect("authored input appearance");
    let name = Some(name)
        .filter(|name| !name.is_empty())
        .or_else(crate::form::field_name);
    let min_length = min_length.map(|length| length.to_string());
    for (name, value) in [
        ("type", Some(input_type.as_str())),
        ("id", Some(id.as_str()).filter(|id| !id.is_empty())),
        ("name", name.as_deref()),
        ("required", required.then_some("")),
        ("minlength", min_length.as_deref()),
    ] {
        if let Some(value) = value {
            input
                .set_attribute(name, value)
                .unwrap_or_else(|error| panic!("set {name}: {error}"));
        }
    }
    placeholder.set_placeholder(&input);
    default_value.set_default(&input);
    value.set_value(&input);
    disabled
        .or(crate::form::field_disabled())
        .attributes(&input, &[("disabled", "")]);
    crate::text_field::size_text(&input);
    set_color(&input, "color", theme.foreground);
    set_border(&input, "1");
    // `border-input`, `bg-transparent` and `shadow-xs`, then
    // `dark:bg-input/30`, then `focus-visible:border-ring
    // focus-visible:ring-[3px] focus-visible:ring-ring/50`, then
    // `aria-invalid:border-destructive aria-invalid:ring-destructive/20`
    // (`dark:` /40): Tailwind's order, so an invalid input keeps its
    // destructive border and ring color while focused. A text field
    // matches `:focus-visible` whenever it has focus.
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let invalid_ring = |percent| ring(with_opacity(theme.destructive, percent));
    let invalid_state = When::Attribute("aria-invalid", "true");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color(theme.input)
                .shadow(vec![shadow.clone()])
                .set("background-color", "transparent")
        })
        .rule(&[When::Dark], |rule| {
            rule.set("background-color", with_opacity(theme.input, 30))
        })
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring(with_opacity(theme.ring, 50)), shadow.clone()])
        })
        .rule(&[When::Disabled], |rule| {
            rule.set("pointer-events", "none")
                .set("cursor", "not-allowed")
                .set("opacity", "0.5")
        })
        .rule(&[invalid_state], |rule| {
            rule.border_color(theme.destructive)
        })
        .rule(&[invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![invalid_ring(20), shadow.clone()])
        })
        .rule(&[When::Dark, invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![invalid_ring(40), shadow.clone()])
        })
        .rule_on(Target::Selection, &[], |rule| {
            rule.set("background-color", theme.primary)
                .set("color", theme.primary_foreground)
        })
        .rule_on(Target::Placeholder, &[], |rule| {
            rule.set("color", theme.muted_foreground)
        })
        .apply(&input, &format!("div-input-{}", theme_name(theme)));
    set_transition(&input, "color, box-shadow");

    crate::form::connect(&input, None, invalid);
    ViewNode::Element(input)
}

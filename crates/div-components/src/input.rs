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
//! Interims, until the stylesheet cascade reaches components (RFC 0003,
//! request 6):
//!
//! - `md:text-sm` is a media query. Div has no media queries for inline
//!   styles, so the input always has the 14px text of viewports 768px and
//!   wider; below that Chromium gives `text-base` (16px).
//! - `aria-invalid` is a prop.
//!
//! The border color and shadow, which `:focus-visible` and `aria-invalid`
//! change, are style rules on a state class ([`crate::states`]).
//!
//! Not built: the `selection:` colors
//! (Div has no `::selection` style); the `file:` styles of a file input's
//! button.

use div::prelude::*;
use div::typed_style::{Declaration, PseudoStyleTarget, Style, StyleProperty, StyleValue};

use crate::css::{black_shadow, element, set, set_border, set_color, set_transition, with_opacity};
use crate::current_theme;
use crate::states::{ring, theme_name, translucent, StateRules, When};

/// A shadcn/ui input of `input_type` (`"text"`, `"email"`, `"password"`
/// and the other text types). `default_value` is its initial value (the
/// `value` attribute); `placeholder` is shown while it is empty. `invalid`
/// sets `aria-invalid="true"`, which shadcn styles with the destructive
/// color.
///
/// For a form: `name` is the name the value is sent under, or the name of the
/// [`Field`](crate::Field) around it; `required` and `min_length` are
/// checked when the form is submitted; `id` lets a `<label for>` name it.
#[allow(non_snake_case)]
#[component]
pub fn Input(
    input_type: &'static str,
    #[prop(optional, into)] placeholder: Option<&'static str>,
    #[prop(optional, into)] default_value: Option<&'static str>,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] invalid: bool,
    #[prop(optional, into)] id: String,
    #[prop(optional, into)] name: String,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] min_length: Option<u32>,
) -> ViewNode {
    let theme = current_theme();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    let input = element(
        "input",
        "input",
        &[
            ("height", "36px"),
            ("width", "100%"),
            ("min-width", "0px"),
            ("border-radius", &radius),
            ("padding", "4px 12px"),
            // `md:text-sm`: 0.875rem with line-height calc(1.25 / 0.875) (see
            // the module documentation).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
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
        ("type", Some(input_type)),
        ("placeholder", placeholder),
        ("value", default_value),
        ("disabled", disabled.then_some("")),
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
    set_color(&input, "color", theme.foreground);
    // `bg-transparent`, and `dark:bg-input/30`.
    let background = if theme.dark {
        with_opacity(theme.input, 30)
    } else {
        "transparent".to_owned()
    };
    set_color(&input, "background-color", background);
    set_border(&input, "1");
    if disabled {
        set(
            &input,
            &[
                ("pointer-events", "none"),
                ("cursor", "not-allowed"),
                ("opacity", "0.5"),
            ],
        );
    }

    // `placeholder:text-muted-foreground`
    let placeholder_style: Style = [Declaration {
        property: StyleProperty::Color,
        value: StyleValue::Color(theme.muted_foreground.color()),
    }]
    .into_iter()
    .collect();
    input
        .set_pseudo_style(PseudoStyleTarget::Placeholder, &placeholder_style)
        .expect("set the placeholder style");

    // `border-input` and `shadow-xs`, then `focus-visible:border-ring
    // focus-visible:ring-[3px] focus-visible:ring-ring/50`, then
    // `aria-invalid:border-destructive aria-invalid:ring-destructive/20`
    // (`dark:` /40): Tailwind's order, so an invalid input keeps its
    // destructive border and ring color while focused. A text field
    // matches `:focus-visible` whenever it has focus.
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let invalid_ring = translucent(theme.destructive, if theme.dark { 0.4 } else { 0.2 });
    let invalid_state = When::Attribute("aria-invalid", "true");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color(theme.input).shadow(vec![shadow.clone()])
        })
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring(translucent(theme.ring, 0.5)), shadow.clone()])
        })
        .rule(&[invalid_state], |rule| {
            rule.border_color(theme.destructive)
        })
        .rule(&[invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![ring(invalid_ring), shadow.clone()])
        })
        .apply(&input, &format!("div-input-{}", theme_name(theme)));
    set_transition(&input, "color, box-shadow");

    crate::form::connect(&input, None, invalid);
    ViewNode::Element(input)
}

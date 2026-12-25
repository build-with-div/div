//! Checkbox: shadcn/ui `checkbox.tsx` over the checkbox primitive
//! ([`CheckboxState`]).
//!
//! Root: `peer size-4 shrink-0 rounded-[4px] border border-input shadow-xs
//! outline-none`, `dark:bg-input/30`; when checked `border-primary
//! bg-primary text-primary-foreground`; when disabled `cursor-not-allowed
//! opacity-50`; with `aria-invalid` (the `invalid` prop) `border-destructive`.
//! Indicator: `grid place-content-center text-current`, holding Lucide's
//! `CheckIcon` at `size-3.5`.
//!
//! The background and text colors of each `data-state` are set inline by an
//! effect on the state. The border color and shadow, which `focus-visible`, `aria-invalid` and
//! `data-state` change, are style rules on a state class
//! ([`crate::states`]).
//!
//! Lucide's check is an inline `<svg>` with one stroked `<path>`. Div
//! creates the outer `svg` element, a replaced box, but no SVG shapes yet
//! (RFC 0009, V1 stage 1), so the icon's box is laid out and its stroke is
//! not drawn.

use div::prelude::*;

use crate::css::{black_shadow, set, set_border, set_color, set_transition, styled, with_opacity};
use crate::current_theme;
use crate::primitives::{CheckboxState, CheckedState};
use crate::states::{ring, theme_name, translucent, StateRules, When};

/// A shadcn/ui checkbox. `state` holds whether it is checked; see
/// [`CheckboxState`]. `invalid` sets `aria-invalid="true"`, and `id` lets a
/// `<label for>` name it. With a name, `required` or a field around it, a
/// hidden native checkbox follows it for the form.
#[allow(non_snake_case)]
#[component]
pub fn Checkbox(
    state: CheckboxState,
    #[prop(optional)] invalid: bool,
    #[prop(optional, into)] id: Option<String>,
) -> ViewNode {
    let theme = current_theme();
    let root = state.root();
    styled(
        &root,
        "checkbox",
        &[
            // Preflight for buttons: `background-color: transparent`,
            // replaced below by the state's color.
            ("background-color", "transparent"),
            ("width", "16px"),
            ("height", "16px"),
            ("flex-shrink", "0"),
            ("border-radius", "4px"),
            ("outline-style", "none"),
        ],
    );
    root.set_native_appearance(false)
        .expect("authored button appearance");
    if let Some(id) = &id {
        root.set_id(id).expect("set the id");
    }
    // `border`
    set_border(&root, "1");
    // The border color and shadow are the state class's: `border-input` and
    // `shadow-xs`, then the `focus-visible:` ring, then
    // `aria-invalid:border-destructive aria-invalid:ring-destructive/20`
    // (`dark:` /40), then `data-[state=checked]:border-primary`, in
    // Tailwind's order: a checked checkbox keeps `border-primary` when it is
    // also invalid.
    // `shadow-xs`: 0 1px 2px 0 rgb(0 0 0 / 0.05)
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
        .rule(&[When::Attribute("data-state", "checked")], |rule| {
            rule.border_color(theme.primary)
        })
        .apply(&root, &format!("div-checkbox-{}", theme_name(theme)));
    set_transition(&root, "box-shadow");
    if state.disabled() {
        set(&root, &[("cursor", "not-allowed"), ("opacity", "0.5")]);
    }

    let weak_root = root.downgrade();
    let effect_state = state.clone();
    create_effect(move || {
        let checked = effect_state.checked() == CheckedState::Checked;
        let Some(root) = weak_root.upgrade() else {
            return;
        };
        let background = match (checked, theme.dark) {
            (true, _) => theme.primary.css().to_owned(),
            (false, false) => "transparent".to_owned(),
            (false, true) => with_opacity(theme.input, 30),
        };
        set_color(&root, "background-color", background);
        // Preflight's `color: inherit`, or `text-primary-foreground` when
        // checked; the icon strokes in `currentColor`.
        let text = if checked {
            theme.primary_foreground
        } else {
            theme.foreground
        };
        set_color(&root, "color", text);
    });

    state.indicator(&root, |indicator| {
        styled(
            indicator,
            "checkbox-indicator",
            &[
                ("display", "grid"),
                ("align-content", "center"),
                ("justify-content", "center"),
            ],
        );
        indicator
            .append_child(&check_icon())
            .expect("attach the check icon");
    });

    let input = state.form_input(&root, crate::form::field_name().as_deref());
    crate::form::connect(&root, input.as_ref(), invalid);
    crate::css::with_form_input(root, input)
}

/// Lucide's `CheckIcon`, `size-3.5` (14px).
fn check_icon() -> Element {
    crate::icons::icon_element(crate::icons::Icon::Check, 14.0)
}

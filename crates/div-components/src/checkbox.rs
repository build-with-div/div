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
//! Lucide's check is an inline `<svg>` with one stroked `<path>`.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set_border, set_color, set_transition, styled, with_opacity};
use crate::primitives::{CheckboxState, CheckedState};
use crate::states::{ring, theme_name, StateRules, When};
use crate::theme::look;

/// A shadcn/ui checkbox. `state` holds whether it is checked; see
/// [`CheckboxState`]. `disabled` blocks it, as the state's option does;
/// `invalid` sets `aria-invalid="true"`, and `id` lets a
/// `<label for>` name it. With a name, `required` or a field around it, a
/// hidden native checkbox follows it for the form.
#[allow(non_snake_case)]
#[component]
pub fn Checkbox(
    #[prop(builder_default = CheckboxState::new(Default::default()))] state: CheckboxState,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] id: String,
) -> ViewNode {
    let theme = look();
    state.disable_while(disabled.or(crate::form::field_disabled()));
    let root = state.root();
    // `peer`: a label after it follows its `:disabled`.
    root.add_class("peer").expect("add the peer class");
    styled(
        &root,
        "checkbox",
        &[
            ("width", "16px"),
            ("height", "16px"),
            ("flex-shrink", "0"),
            ("border-radius", "4px"),
            ("outline-style", "none"),
        ],
    );
    root.set_native_appearance(false)
        .expect("authored button appearance");
    if !id.is_empty() {
        root.set_id(&id).expect("set the id");
    }
    // `border`
    set_border(&root, "1");
    // The border and background colors and the shadow are the state class's:
    // `border-input`, preflight's transparent background and `shadow-xs`,
    // then `dark:bg-input/30`, then the `focus-visible:` ring, then
    // `aria-invalid:border-destructive aria-invalid:ring-destructive/20`
    // (`dark:` /40), then `data-[state=checked]:border-primary
    // data-[state=checked]:bg-primary` (`dark:` too), in
    // Tailwind's order: a checked checkbox keeps `border-primary` when it is
    // also invalid.
    // `shadow-xs`: 0 1px 2px 0 rgb(0 0 0 / 0.05)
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
            rule.set("cursor", "not-allowed").set("opacity", "0.5")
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
        .rule(&[When::Attribute("data-state", "checked")], |rule| {
            rule.border_color(theme.primary)
                .set("background-color", theme.primary)
        })
        .rule(
            &[When::Dark, When::Attribute("data-state", "checked")],
            |rule| rule.set("background-color", theme.primary),
        )
        .apply(&root, &format!("div-checkbox-{}", theme_name(theme)));
    set_transition(&root, "box-shadow");

    let weak_root = root.downgrade();
    let effect_state = state.clone();
    create_effect(move || {
        let checked = effect_state.checked() == CheckedState::Checked;
        let Some(root) = weak_root.upgrade() else {
            return;
        };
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

//! Switch: shadcn/ui `switch.tsx` over the switch primitive
//! ([`SwitchState`]).
//!
//! Root: `inline-flex shrink-0 items-center rounded-full border
//! border-transparent shadow-xs outline-none`, `h-[1.15rem] w-8` at the
//! default size and `h-3.5 w-6` at `sm`, `bg-primary` when checked and
//! `bg-input` when not (dark: `bg-input/80`), and when disabled
//! `cursor-not-allowed opacity-50`. Thumb: `pointer-events-none block
//! rounded-full bg-background ring-0`, `size-4` (`size-3` at `sm`), moved
//! `translate-x-[calc(100%-2px)]` when checked (dark: `bg-primary-foreground`
//! when checked, `bg-foreground` when not).
//!
//! The `data-state` colors are set inline by an effect on the state; the
//! `focus-visible` ring and border color are style rules on a state class
//! ([`crate::states`]). `ring-0` is a zero-width shadow that draws nothing and is left out.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set, set_border, set_transition, styled, with_opacity};
use crate::primitives::SwitchState;
use crate::states::{ring, theme_name, StateRules, When};
use crate::theme::look;

/// `size` of shadcn's switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SwitchSize {
    /// `h-[1.15rem] w-8`, with a 16px thumb.
    #[default]
    Default,
    /// `h-3.5 w-6`, with a 12px thumb.
    Sm,
}

impl SwitchSize {
    /// The size's name in shadcn's `data-size` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
        }
    }

    /// The thumb's width and height in CSS pixels (`size-4` or `size-3`).
    fn thumb(self) -> f32 {
        match self {
            Self::Default => 16.0,
            Self::Sm => 12.0,
        }
    }
}

/// A shadcn/ui switch. `state` holds whether it is on; see
/// [`SwitchState`]. `disabled` blocks it, as the state's option does;
/// `invalid` sets `aria-invalid="true"`, which shadcn's
/// switch doesn't style, and `id` lets a `<label for>` name it. With a name,
/// `required` or a field around it, a hidden native checkbox follows it for
/// the form.
#[allow(non_snake_case)]
#[component]
pub fn Switch(
    #[prop(builder_default = SwitchState::new(Default::default()))] state: SwitchState,
    #[prop(optional)] size: SwitchSize,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] id: String,
) -> ViewNode {
    let theme = look();
    state.disable_while(disabled.or(crate::form::field_disabled()));
    let root = state.root();
    // `peer`: a label after it follows its `:disabled`.
    root.add_class("peer").expect("add the peer class");
    let (height, width) = match size {
        // `h-[1.15rem]`: 1.15 × 16px.
        SwitchSize::Default => ("18.4px", "32px"),
        SwitchSize::Sm => ("14px", "24px"),
    };
    styled(
        &root,
        "switch",
        &[
            ("display", "inline-flex"),
            ("flex-shrink", "0"),
            ("align-items", "center"),
            // `rounded-full` is calc(infinity * 1px); any radius of at least
            // half the height draws the same.
            ("border-radius", "9999px"),
            ("outline-style", "none"),
            ("height", height),
            ("width", width),
        ],
    );
    root.set_native_appearance(false)
        .expect("authored button appearance");
    if !id.is_empty() {
        root.set_id(&id).expect("set the id");
    }
    root.set_attribute("data-size", size.name())
        .expect("set data-size");
    // `border border-transparent shadow-xs`, then `focus-visible:border-ring
    // focus-visible:ring-[3px] focus-visible:ring-ring/50`, then
    // `data-[state=checked]:bg-primary data-[state=unchecked]:bg-input
    // dark:data-[state=unchecked]:bg-input/80`, as style rules on a state
    // class.
    set_border(&root, "1");
    // `shadow-xs`: 0 1px 2px 0 rgb(0 0 0 / 0.05)
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let checked = When::Attribute("data-state", "checked");
    let unchecked = When::Attribute("data-state", "unchecked");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color("transparent")
                .shadow(vec![shadow.clone()])
        })
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring(with_opacity(theme.ring, 50)), shadow.clone()])
        })
        .rule(&[When::Disabled], |rule| {
            rule.set("cursor", "not-allowed").set("opacity", "0.5")
        })
        .rule(&[checked], |rule| {
            rule.set("background-color", theme.primary)
        })
        .rule(&[unchecked], |rule| {
            rule.set("background-color", theme.input)
        })
        .rule(&[When::Dark, unchecked], |rule| {
            rule.set("background-color", with_opacity(theme.input, 80))
        })
        .apply(&root, &format!("div-switch-{}", theme_name(theme)));
    set_transition(&root, "all");

    let thumb = state.thumb();
    let side = format!("{}px", size.thumb());
    styled(
        &thumb,
        "switch-thumb",
        &[
            ("pointer-events", "none"),
            ("display", "block"),
            ("border-radius", "9999px"),
            ("width", &side),
            ("height", &side),
        ],
    );
    // `bg-background dark:data-[state=checked]:bg-primary-foreground
    // dark:data-[state=unchecked]:bg-foreground`
    StateRules::default()
        .rule(&[], |rule| rule.set("background-color", theme.background))
        .rule(&[When::Dark, checked], |rule| {
            rule.set("background-color", theme.primary_foreground)
        })
        .rule(&[When::Dark, unchecked], |rule| {
            rule.set("background-color", theme.foreground)
        })
        .apply(&thumb, &format!("div-switch-thumb-{}", theme_name(theme)));
    // `transition-transform`.
    set_transition(&thumb, "transform, translate, scale, rotate");
    root.append_child(&thumb).expect("attach the thumb");

    let weak_thumb = thumb.downgrade();
    let effect_state = state.clone();
    create_effect(move || {
        let checked = effect_state.is_checked();
        let Some(thumb) = weak_thumb.upgrade() else {
            return;
        };
        // `translate-x-[calc(100%-2px)]`: the thumb's width less 2px. Div
        // has no `translate` property; with no other transform on the
        // thumb, `transform` places it the same.
        let offset = if checked { size.thumb() - 2.0 } else { 0.0 };
        set(
            &thumb,
            &[("transform", &format!("translateX({offset}px)") as &str)],
        );
    });

    let input = state.form_input(&root, crate::form::field_name().as_deref());
    crate::form::connect(&root, input.as_ref(), invalid);
    crate::css::with_form_input(root, input)
}

//! Button: shadcn/ui `button.tsx` (a `<button>` styled by `buttonVariants`).
//!
//! Base classes: `inline-flex shrink-0 items-center justify-center gap-2
//! rounded-md text-sm font-medium whitespace-nowrap outline-none
//! disabled:pointer-events-none disabled:opacity-50`, plus Tailwind's
//! preflight for buttons (`font: inherit; color: inherit;
//! background-color: transparent`). Div's literals have no `inherit`;
//! its button already inherits the font, and the text color is set from the
//! theme, which is what `inherit` gives on a page whose text is
//! `--foreground`. Hover, focus and `aria-invalid` styles
//! are interactive and not built yet. The icon sizes (`icon`, `icon-xs`,
//! `icon-sm`, `icon-lg`) are left out until Div can draw Lucide icons.

use div::prelude::*;

use crate::css::{black_shadow, set, set_border, set_transition, styled, with_opacity};
use crate::current_theme;
use crate::states::{ring, theme_name, translucent, StateRules, When};

/// `variant` in shadcn's `buttonVariants`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// `bg-primary text-primary-foreground`
    #[default]
    Default,
    /// `bg-destructive text-white dark:bg-destructive/60`
    Destructive,
    /// `border bg-background shadow-xs dark:border-input dark:bg-input/30`
    Outline,
    /// `bg-secondary text-secondary-foreground`
    Secondary,
    /// No background or border until hovered.
    Ghost,
    /// `text-primary underline-offset-4`, underlined on hover.
    Link,
}

/// `size` in shadcn's `buttonVariants`, except the icon sizes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// `h-9 px-4 py-2`
    #[default]
    Default,
    /// `h-6 gap-1 px-2 text-xs`
    Xs,
    /// `h-8 gap-1.5 px-3`
    Sm,
    /// `h-10 px-6`
    Lg,
}

/// A shadcn/ui button holding `children`. In a form it submits; `button_type`
/// is `"reset"` or `"button"` for one that doesn't.
#[allow(non_snake_case)]
#[component]
pub fn Button(
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    #[prop(default = "submit")] button_type: &'static str,
    children: Vec<ViewNode>,
) -> ViewNode {
    let button = Element::create(&current_document(), "button").expect("create a button");
    // HTML's default type needs no attribute.
    if button_type != "submit" {
        button
            .set_attribute("type", button_type)
            .expect("set the button's type");
    }
    style_button(&button, "button", variant, size, disabled);
    for child in children {
        mount_view(&button, child);
    }
    ViewNode::Element(button)
}

/// Give `button`, a `<button>`, the look of a [`Button`] of `variant` and
/// `size` with `data-slot` `slot`: what shadcn's `asChild` does when a part
/// such as a dialog's trigger renders through a `Button`.
pub(crate) fn style_button(
    button: &Element,
    slot: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
) {
    let theme = current_theme();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    styled(
        button,
        slot,
        &[
            ("display", "inline-flex"),
            ("flex-shrink", "0"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "8px"),
            ("border-radius", &radius),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
            ("outline-style", "none"),
        ],
    );
    let button = button.clone();
    // Chromium drops a button's native look once the author styles its
    // background or border; Div is told explicitly.
    button
        .set_native_appearance(false)
        .expect("authored button appearance");
    button
        .set_attribute("data-variant", variant.name())
        .expect("set data-variant");
    button
        .set_attribute("data-size", size.name())
        .expect("set data-size");

    match size {
        ButtonSize::Default => set(&button, &[("height", "36px"), ("padding", "8px 16px")]),
        ButtonSize::Xs => set(
            &button,
            &[
                ("height", "24px"),
                ("gap", "4px"),
                ("padding", "0 8px"),
                // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
                ("font-size", "12px"),
                ("line-height", "calc(1 / 0.75)"),
            ],
        ),
        ButtonSize::Sm => set(
            &button,
            &[("height", "32px"), ("gap", "6px"), ("padding", "0 12px")],
        ),
        ButtonSize::Lg => set(&button, &[("height", "40px"), ("padding", "0 24px")]),
    }

    // The properties the states change are the state class's: its base
    // rule, then `hover:`, then `focus-visible:` (Tailwind's order), then
    // the `dark:` variants, which outrank a plain `hover:` of the same
    // specificity because they come later.
    let accent_hover = |rule: crate::states::Rule, background: String| {
        rule.set("background-color", background)
            .set("color", theme.accent_foreground)
    };
    let mut shadow = Vec::new();
    let mut rules = StateRules::default();
    rules = match variant {
        ButtonVariant::Default => rules
            .rule(&[], |rule| {
                rule.set("background-color", theme.primary)
                    .set("color", theme.primary_foreground)
            })
            .rule(&[When::Hover], |rule| {
                rule.set("background-color", with_opacity(theme.primary, 90))
            }),
        ButtonVariant::Destructive => {
            // `text-white`: Tailwind's `--color-white`, #fff.
            let base = rules.rule(&[], |rule| {
                let background = if theme.dark {
                    with_opacity(theme.destructive, 60)
                } else {
                    theme.destructive.css().to_owned()
                };
                rule.set("background-color", background)
                    .set("color", "#fff")
            });
            // `dark:bg-destructive/60` comes after `hover:bg-destructive/90`
            // with the same specificity, so a dark button keeps it.
            if theme.dark {
                base
            } else {
                base.rule(&[When::Hover], |rule| {
                    rule.set("background-color", with_opacity(theme.destructive, 90))
                })
            }
        }
        ButtonVariant::Outline => {
            set_border(&button, "1");
            // `shadow-xs`: 0 1px 2px 0 rgb(0 0 0 / 0.05)
            shadow.push(black_shadow(0.0, 1.0, 2.0, 0.0, 0.05));
            let layers = shadow.clone();
            rules
                .rule(&[], move |rule| {
                    let rule = rule.set("color", theme.foreground).shadow(layers);
                    if theme.dark {
                        rule.border_color(theme.input)
                            .set("background-color", with_opacity(theme.input, 30))
                    } else {
                        // Every element's border is `--border` (shadcn's base
                        // layer).
                        rule.border_color(theme.border)
                            .set("background-color", theme.background)
                    }
                })
                .rule(&[When::Hover], |rule| {
                    // `dark:hover:bg-input/50` outranks `hover:bg-accent`.
                    let background = if theme.dark {
                        with_opacity(theme.input, 50)
                    } else {
                        theme.accent.css().to_owned()
                    };
                    accent_hover(rule, background)
                })
        }
        ButtonVariant::Secondary => rules
            .rule(&[], |rule| {
                rule.set("background-color", theme.secondary)
                    .set("color", theme.secondary_foreground)
            })
            .rule(&[When::Hover], |rule| {
                rule.set("background-color", with_opacity(theme.secondary, 80))
            }),
        ButtonVariant::Ghost => rules
            .rule(&[], |rule| {
                rule.set("background-color", "transparent")
                    .set("color", theme.foreground)
            })
            .rule(&[When::Hover], |rule| {
                // `dark:hover:bg-accent/50` outranks `hover:bg-accent`.
                let background = if theme.dark {
                    with_opacity(theme.accent, 50)
                } else {
                    theme.accent.css().to_owned()
                };
                accent_hover(rule, background)
            }),
        ButtonVariant::Link => {
            set(&button, &[("text-underline-offset", "4px")]);
            rules
                .rule(&[], |rule| {
                    rule.set("background-color", "transparent")
                        .set("color", theme.primary)
                })
                .rule(&[When::Hover], |rule| {
                    rule.set("text-decoration-line", "underline")
                })
        }
    };
    // `focus-visible:border-ring focus-visible:ring-[3px]` in
    // `ring-ring/50`, or for the destructive variant `ring-destructive/20`
    // (`dark:` /40).
    let ring_color = match (variant, theme.dark) {
        (ButtonVariant::Destructive, false) => translucent(theme.destructive, 0.2),
        (ButtonVariant::Destructive, true) => translucent(theme.destructive, 0.4),
        _ => translucent(theme.ring, 0.5),
    };
    let mut focused = vec![ring(ring_color)];
    focused.extend(shadow);
    rules
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring).shadow(focused)
        })
        .apply(
            &button,
            &format!("div-button-{}-{}", variant.name(), theme_name(theme)),
        );
    set_transition(&button, "all");

    if disabled {
        button.set_attribute("disabled", "").expect("set disabled");
        set(&button, &[("pointer-events", "none"), ("opacity", "0.5")]);
    }
}

impl ButtonVariant {
    /// The variant's name in shadcn's `data-variant` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Destructive => "destructive",
            Self::Outline => "outline",
            Self::Secondary => "secondary",
            Self::Ghost => "ghost",
            Self::Link => "link",
        }
    }
}

impl ButtonSize {
    /// The size's name in shadcn's `data-size` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Lg => "lg",
        }
    }
}

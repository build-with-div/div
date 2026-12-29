//! Button: shadcn/ui `button.tsx` (a `<button>` styled by `buttonVariants`).
//!
//! Base classes: `inline-flex shrink-0 items-center justify-center gap-2
//! rounded-md text-sm font-medium whitespace-nowrap outline-none
//! disabled:pointer-events-none disabled:opacity-50`, plus Tailwind's
//! preflight for buttons (`font: inherit; color: inherit;
//! background-color: transparent`). Div's literals have no `inherit`;
//! its button already inherits the font, and the text color is set from the
//! theme, which is what `inherit` gives on a page whose text is
//! `--foreground`. What a state or an icon inside changes is a style rule
//! ([`crate::states`]): `hover:`, `focus-visible:`, `disabled:`,
//! `aria-invalid:`, `has-[>svg]:` and `[&_svg]:`.

use div::prelude::*;
use div::typed_style::StyleProperty;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set, set_border, set_transition, styled, with_opacity};
use crate::states::{ring, theme_name, StateRules, Target, When};
use crate::theme::look;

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

/// `size` in shadcn's `buttonVariants`. An icon directly in the button
/// narrows the padding of the sizes for text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// `h-9 px-4 py-2 has-[>svg]:px-3`
    #[default]
    Default,
    /// `h-6 gap-1 px-2 text-xs has-[>svg]:px-1.5`, with 12px icons.
    Xs,
    /// `h-8 gap-1.5 px-3 has-[>svg]:px-2.5`
    Sm,
    /// `h-10 px-6 has-[>svg]:px-4`
    Lg,
    /// `size-9`, for a button that holds only an icon.
    Icon,
    /// `size-6`, with a 12px icon.
    IconXs,
    /// `size-8`
    IconSm,
    /// `size-10`
    IconLg,
}

/// A shadcn/ui button holding `children`. In a form it submits; `button_type`
/// is `"reset"` or `"button"` for one that doesn't.
///
/// `disabled` and `invalid` (`aria-invalid="true"`) can follow a signal: see
/// [`BoolProp`]. `label` names a button that holds only an icon
/// (`aria-label`). With an `href` it is a link, an `<a>` with the same look,
/// as shadcn's `asChild` around one; while `disabled` it is a link without an
/// `href`, which takes no focus and no clicks (HTML has no disabled links).
/// A [`LucideIcon`](crate::LucideIcon) inside is as large as
/// `size` makes it, unless it has a size of its own.
#[allow(non_snake_case)]
#[component]
pub fn Button(
    #[prop(optional)] variant: ButtonVariant,
    #[prop(optional)] size: ButtonSize,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] label: String,
    #[prop(optional, into)] id: String,
    #[prop(default = String::from("submit"), into)] button_type: String,
    #[prop(optional, into)] href: Option<String>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let tag = if href.is_some() { "a" } else { "button" };
    let button = Element::create(&current_document(), tag).expect("create a button");
    // HTML's default type needs no attribute.
    if href.is_none() && button_type != "submit" {
        button
            .set_attribute("type", &button_type)
            .expect("set the button's type");
    }
    if !label.is_empty() {
        crate::landmark_parts::name(&button, &label);
    }
    if !id.is_empty() {
        button.set_id(&id).expect("set the id");
    }
    match href {
        None => style_button(&button, "button", variant, size, disabled),
        Some(href) => {
            style_button(&button, "button", variant, size, false);
            link_to(&button, href, disabled);
        }
    }
    invalid.attributes(&button, &[("aria-invalid", "true")]);
    for child in children {
        mount_view(&button, child);
    }
    ViewNode::Element(button)
}

/// Make `link`, an `<a>` with a button's look, lead to `href`, except while
/// `disabled` is true.
fn link_to(link: &Element, href: String, disabled: BoolProp) {
    crate::landmark_parts::role(link, div::AccessibilityRole::Link);
    StateRules::default()
        .rule(&[When::Attribute("aria-disabled", "true")], |rule| {
            rule.set("pointer-events", "none").set("opacity", "0.5")
        })
        .apply(link, "div-button-link-disabled");
    disabled.follow(link, move |link, disabled| {
        if disabled {
            link.remove_attribute("href").map(|_| ())
        } else {
            link.set_attribute("href", &href)
        }
        .expect("change href");
    });
    disabled.attributes(link, &[("role", "link"), ("aria-disabled", "true")]);
}

/// Give `button`, a `<button>` or an `<a>`, the look of a [`Button`] of
/// `variant` and `size` with `data-slot` `slot`: what shadcn's `asChild` does when a part
/// such as a dialog's trigger renders through a `Button`.
pub(crate) fn style_button(
    button: &Element,
    slot: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: impl Into<BoolProp>,
) {
    let theme = look();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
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
    if button.local_name().ok().flatten().as_deref() == Some("button") {
        button
            .set_native_appearance(false)
            .expect("authored button appearance");
    }
    button
        .set_attribute("data-variant", variant.name())
        .expect("set data-variant");
    button
        .set_attribute("data-size", size.name())
        .expect("set data-size");

    match size {
        ButtonSize::Default => set(&button, &[("height", "36px")]),
        ButtonSize::Xs => set(
            &button,
            &[
                ("height", "24px"),
                ("gap", "4px"),
                // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
                ("font-size", "12px"),
                ("line-height", "calc(1 / 0.75)"),
            ],
        ),
        ButtonSize::Sm => set(&button, &[("height", "32px"), ("gap", "6px")]),
        ButtonSize::Lg => set(&button, &[("height", "40px")]),
        ButtonSize::Icon => set(&button, &[("width", "36px"), ("height", "36px")]),
        ButtonSize::IconXs => set(&button, &[("width", "24px"), ("height", "24px")]),
        ButtonSize::IconSm => set(&button, &[("width", "32px"), ("height", "32px")]),
        ButtonSize::IconLg => set(&button, &[("width", "40px"), ("height", "40px")]),
    }
    apply_size_rules(&button, size);

    // The properties the states change are the state class's: its base
    // rule, then `hover:`, then `focus-visible:` (Tailwind's order), then
    // the `dark:` variants.
    let destructive_ring = |percent| ring(with_opacity(theme.destructive, percent));
    let mut shadow = Vec::new();
    // A link loses its underline to preflight's `text-decoration: inherit`.
    let mut rules =
        StateRules::default().rule(&[], |rule| rule.set("text-decoration-line", "none"));
    rules = match variant {
        ButtonVariant::Default => rules
            .rule(&[], |rule| {
                rule.set("background-color", theme.primary)
                    .set("color", theme.primary_foreground)
            })
            .rule(&[When::Hover], |rule| {
                rule.set("background-color", with_opacity(theme.primary, 90))
            }),
        // `text-white`: Tailwind's `--color-white`, #fff.
        ButtonVariant::Destructive => rules
            .rule(&[], |rule| {
                rule.set("background-color", theme.destructive)
                    .set("color", "#fff")
            })
            .rule(&[When::Hover], |rule| {
                rule.set("background-color", with_opacity(theme.destructive, 90))
            }),
        ButtonVariant::Outline => {
            set_border(&button, "1");
            // `shadow-xs`: 0 1px 2px 0 rgb(0 0 0 / 0.05)
            shadow.push(black_shadow(0.0, 1.0, 2.0, 0.0, 0.05));
            rules
                .rule(&[], |rule| {
                    // Every element's border is `--border` (shadcn's base
                    // layer).
                    rule.set("color", theme.foreground)
                        .shadow(shadow.clone())
                        .border_color(theme.border)
                        .set("background-color", theme.background)
                })
                .rule(&[When::Hover], |rule| {
                    rule.set("background-color", theme.accent)
                        .set("color", theme.accent_foreground)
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
                rule.set("background-color", theme.accent)
                    .set("color", theme.accent_foreground)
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
    let destructive = variant == ButtonVariant::Destructive;
    let over_shadow = |ring: String| {
        let mut layers = vec![ring];
        layers.extend(shadow.iter().cloned());
        layers
    };
    let focus_ring = if destructive {
        destructive_ring(20)
    } else {
        ring(with_opacity(theme.ring, 50))
    };
    let invalid = When::Attribute("aria-invalid", "true");
    rules = rules
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(over_shadow(focus_ring))
        })
        .rule(&[When::Disabled], |rule| {
            rule.set("pointer-events", "none").set("opacity", "0.5")
        })
        .rule(&[invalid], |rule| rule.border_color(theme.destructive));
    // The `dark:` variants have a plain state's specificity and come later,
    // so a dark outline button keeps its border color while it is focused or
    // invalid, and a dark destructive button its background while hovered.
    rules = match variant {
        ButtonVariant::Destructive => rules
            .rule(&[When::Dark], |rule| {
                rule.set("background-color", with_opacity(theme.destructive, 60))
            })
            .rule(&[When::Dark, When::FocusVisible], |rule| {
                rule.shadow(over_shadow(destructive_ring(40)))
            }),
        ButtonVariant::Outline => rules
            .rule(&[When::Dark], |rule| {
                rule.border_color(theme.input)
                    .set("background-color", with_opacity(theme.input, 30))
            })
            .rule(&[When::Dark, When::Hover], |rule| {
                rule.set("background-color", with_opacity(theme.input, 50))
            }),
        ButtonVariant::Ghost => rules.rule(&[When::Dark, When::Hover], |rule| {
            rule.set("background-color", with_opacity(theme.accent, 50))
        }),
        _ => rules,
    };
    // `aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40`
    rules
        .rule(&[invalid, When::FocusVisible], |rule| {
            rule.shadow(over_shadow(destructive_ring(20)))
        })
        .rule(&[When::Dark, invalid, When::FocusVisible], |rule| {
            rule.shadow(over_shadow(destructive_ring(40)))
        })
        .apply(
            &button,
            &format!("div-button-{}-{}", variant.name(), theme_name(theme)),
        );
    set_transition(&button, "all");

    disabled.into().attributes(&button, &[("disabled", "")]);
}

/// The side padding of a size for text, which an icon directly in the button
/// narrows (`has-[>svg]:`), and the size of its icons (`[&_svg]:`).
fn apply_size_rules(button: &Element, size: ButtonSize) {
    let padding = match size {
        ButtonSize::Default => Some(("16px", "12px")),
        ButtonSize::Xs => Some(("8px", "6px")),
        ButtonSize::Sm => Some(("12px", "10px")),
        ButtonSize::Lg => Some(("24px", "16px")),
        ButtonSize::Icon | ButtonSize::IconXs | ButtonSize::IconSm | ButtonSize::IconLg => None,
    };
    let icon = match size {
        ButtonSize::Xs | ButtonSize::IconXs => "12px",
        _ => "16px",
    };
    let mut rules = StateRules::default();
    if let Some((text, with_icon)) = padding {
        // `styled` reset the padding inline, which outranks the rules. The
        // top and bottom are set as longhands because a `padding` with sides
        // removed still sets all four.
        let vertical = if size == ButtonSize::Default {
            "8px"
        } else {
            "0"
        };
        set(
            button,
            &[("padding-top", vertical), ("padding-bottom", vertical)],
        );
        for side in [StyleProperty::PaddingLeft, StyleProperty::PaddingRight] {
            button.remove_property(side).expect("reset the padding");
        }
        for (conditions, padding) in [(&[][..], text), (&[When::HasChild("svg")][..], with_icon)] {
            rules = rules.rule(conditions, |rule| {
                rule.set("padding-left", padding)
                    .set("padding-right", padding)
            });
        }
    }
    rules
        .rule_on(Target::Descendant("svg"), &[], |rule| {
            rule.set("pointer-events", "none").set("flex-shrink", "0")
        })
        .rule_on(Target::UnsizedIcon, &[], |rule| {
            rule.set("width", icon).set("height", icon)
        })
        .apply(button, &format!("div-button-size-{}", size.name()));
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
            Self::Icon => "icon",
            Self::IconXs => "icon-xs",
            Self::IconSm => "icon-sm",
            Self::IconLg => "icon-lg",
        }
    }
}

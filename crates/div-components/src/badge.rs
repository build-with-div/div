//! Badge: shadcn/ui `badge.tsx` (a `<span>` styled by `badgeVariants`).
//!
//! Base classes: `inline-flex w-fit shrink-0 items-center justify-center
//! gap-1 overflow-hidden rounded-full border border-transparent px-2
//! py-0.5 text-xs font-medium whitespace-nowrap`. The `outline` variant
//! replaces `border-transparent` with `border-border`. The `hover:` styles
//! apply only to badges that are links (`[a&]:hover`). They, `focus-visible:`,
//! `aria-invalid:` and the size of an icon (`[&>svg]:size-3`) are style rules
//! ([`crate::states`]).

use div::prelude::*;
use div::typed_style::{Length, LengthValue, StyleProperty};

use crate::bool_prop::BoolProp;
use crate::css::{element, set, set_border, set_transition, with_opacity};
use crate::states::{ring, theme_name, StateRules, Target, When};
use crate::theme::look;
use crate::Token;

/// `variant` in shadcn's `badgeVariants`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BadgeVariant {
    /// `bg-primary text-primary-foreground`
    #[default]
    Default,
    /// `bg-secondary text-secondary-foreground`
    Secondary,
    /// `bg-destructive text-white dark:bg-destructive/60`
    Destructive,
    /// `border-border text-foreground`
    Outline,
    /// No background or border.
    Ghost,
    /// `text-primary underline-offset-4`
    Link,
}

/// A shadcn/ui badge holding `children`. With `href` it is a link (`<a>`),
/// which has hover and focus styles. `invalid` sets `aria-invalid="true"`.
#[allow(non_snake_case)]
#[component]
pub fn Badge(
    #[prop(optional)] variant: BadgeVariant,
    #[prop(optional, into)] href: Option<String>,
    #[prop(optional, into)] invalid: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = look();
    let badge = element(
        if href.is_some() { "a" } else { "span" },
        "badge",
        &[
            ("display", "inline-flex"),
            ("flex-shrink", "0"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "4px"),
            ("overflow", "hidden"),
            // `rounded-full` is calc(infinity * 1px); any radius of at least
            // half the height draws the same pill once the corners are
            // scaled to fit.
            ("border-radius", "9999px"),
            ("padding", "2px 8px"),
            // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
        ],
    );
    // `w-fit`. Div's length literal has no intrinsic keywords, so the
    // typed value is set.
    badge
        .set_property(
            StyleProperty::Width,
            LengthValue::Computed(Length::fit_content()).into(),
        )
        .expect("set width");
    badge
        .set_attribute("data-variant", variant.name())
        .expect("set data-variant");
    if let Some(href) = &href {
        badge.set_attribute("href", href).expect("set href");
    }
    invalid.attributes(&badge, &[("aria-invalid", "true")]);
    set_border(&badge, "1");
    set_transition(&badge, "color, box-shadow");

    if variant == BadgeVariant::Link {
        set(&badge, &[("text-underline-offset", "4px")]);
    }
    let link = href.is_some();
    let white = "#fff".to_owned();
    let text = |token: Token| Some(token.css().to_owned());
    let faded = |token: Token| with_opacity(token, 90);
    // The background and text, then the hovered link's.
    let accent = (theme.accent.css().to_owned(), text(theme.accent_foreground));
    let (background, color, hovered) = match variant {
        BadgeVariant::Default => (
            theme.primary.css().to_owned(),
            text(theme.primary_foreground),
            Some((faded(theme.primary), None)),
        ),
        BadgeVariant::Secondary => (
            theme.secondary.css().to_owned(),
            text(theme.secondary_foreground),
            Some((faded(theme.secondary), None)),
        ),
        BadgeVariant::Destructive => (
            theme.destructive.css().to_owned(),
            Some(white),
            Some((faded(theme.destructive), None)),
        ),
        BadgeVariant::Outline => (
            "transparent".to_owned(),
            text(theme.foreground),
            Some(accent),
        ),
        // The color around it; a link's own is preflight's `inherit`.
        BadgeVariant::Ghost => (
            "transparent".to_owned(),
            link.then(|| theme.foreground.css().to_owned()),
            Some(accent),
        ),
        BadgeVariant::Link => ("transparent".to_owned(), text(theme.primary), None),
    };
    let mut rules = StateRules::default().rule(&[], |rule| {
        let rule = match variant {
            BadgeVariant::Outline => rule.border_color(theme.border),
            _ => rule.border_color("transparent"),
        };
        let rule = rule.set("background-color", background);
        match color {
            Some(color) => rule.set("color", color),
            None => rule,
        }
    });
    if variant == BadgeVariant::Destructive {
        // `dark:bg-destructive/60`. `[a&]:hover:` names the tag, so it
        // outranks this: its rule comes after.
        rules = rules.rule(&[When::Dark], |rule| {
            rule.set("background-color", with_opacity(theme.destructive, 60))
        });
    }
    if link {
        rules = rules
            .rule(&[], |rule| {
                rule.set("text-decoration-line", "none")
                    .set("cursor", "pointer")
            })
            .rule(&[When::Hover], |rule| match hovered {
                Some((background, color)) => {
                    let rule = rule.set("background-color", background);
                    match color {
                        Some(color) => rule.set("color", color),
                        None => rule,
                    }
                }
                None => rule.set("text-decoration-line", "underline"),
            });
    }
    let destructive_ring = |percent| ring(with_opacity(theme.destructive, percent));
    let destructive = variant == BadgeVariant::Destructive;
    let focus_ring = if destructive {
        destructive_ring(20)
    } else {
        ring(with_opacity(theme.ring, 50))
    };
    let invalid = When::Attribute("aria-invalid", "true");
    rules = rules.rule(&[When::FocusVisible], |rule| {
        rule.border_color(theme.ring).shadow(vec![focus_ring])
    });
    if destructive {
        rules = rules.rule(&[When::Dark, When::FocusVisible], |rule| {
            rule.shadow(vec![destructive_ring(40)])
        });
    }
    rules
        .rule(&[invalid], |rule| rule.border_color(theme.destructive))
        .rule(&[invalid, When::FocusVisible], |rule| {
            rule.shadow(vec![destructive_ring(20)])
        })
        .rule(&[When::Dark, invalid, When::FocusVisible], |rule| {
            rule.shadow(vec![destructive_ring(40)])
        })
        .rule_on(Target::Child("svg"), &[], |rule| {
            rule.set("pointer-events", "none")
                .set("width", "12px")
                .set("height", "12px")
        })
        .apply(
            &badge,
            &format!(
                "div-badge-{}-{}{}",
                variant.name(),
                if link { "link-" } else { "" },
                theme_name(theme)
            ),
        );
    for child in children {
        mount_view(&badge, child);
    }
    ViewNode::Element(badge)
}

impl BadgeVariant {
    /// The variant's name in shadcn's `data-variant` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Secondary => "secondary",
            Self::Destructive => "destructive",
            Self::Outline => "outline",
            Self::Ghost => "ghost",
            Self::Link => "link",
        }
    }
}

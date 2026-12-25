//! The shadcn/ui neutral theme.
//!
//! Each token is the CSS value shadcn's `globals.css` gives it, an `oklch()`
//! color, and Div resolves it as Chromium 147 does. A test checks every
//! token against `tests/fidelity/components/evidence/theme-tokens-v1.json`: its specified
//! value, and the sRGB color Chromium computes for it.
//!
//! Components read the tokens as shadcn's do, through custom properties
//! (`var(--primary)`), so a page switches the theme of what is mounted with
//! a class or a changed property ([`Look`]). [`with_theme`](crate::with_theme)
//! is the exception: it writes one theme's values into what it builds.

use std::cell::Cell;
use std::ops::Deref;

use div::prelude::Color;
use div::typed_style::selector::{Compound, PseudoClass, Selector, SimpleSelector};
use div::typed_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div::typed_style::{
    parse_literal, CustomPropertyName, RendererStyleValue, StyleProperty, StyleValue, UnparsedValue,
};
use div::Style;

/// A theme color: the CSS value of one shadcn custom property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token(pub &'static str);

impl Token {
    /// The CSS value, for example `oklch(0.205 0 0)`.
    pub const fn css(self) -> &'static str {
        self.0
    }

    /// The color Div resolves the value to.
    pub fn color(self) -> Color {
        match parse_literal(StyleProperty::Color, self.0) {
            Ok(StyleValue::Color(color))
            | Ok(StyleValue::Renderer(RendererStyleValue::Color(color))) => color,
            other => panic!("theme token `{}` is not a color: {other:?}", self.0),
        }
    }
}

impl AsRef<str> for Token {
    fn as_ref(&self) -> &str {
        self.0
    }
}

/// A shadcn/ui color theme. Field names follow the CSS custom properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// `--background`
    pub background: Token,
    /// `--foreground`
    pub foreground: Token,
    /// `--card`
    pub card: Token,
    /// `--card-foreground`
    pub card_foreground: Token,
    /// `--popover`
    pub popover: Token,
    /// `--popover-foreground`
    pub popover_foreground: Token,
    /// `--primary`
    pub primary: Token,
    /// `--primary-foreground`
    pub primary_foreground: Token,
    /// `--secondary`
    pub secondary: Token,
    /// `--secondary-foreground`
    pub secondary_foreground: Token,
    /// `--muted`
    pub muted: Token,
    /// `--muted-foreground`
    pub muted_foreground: Token,
    /// `--accent`
    pub accent: Token,
    /// `--accent-foreground`
    pub accent_foreground: Token,
    /// `--destructive`
    pub destructive: Token,
    /// `--border`
    pub border: Token,
    /// `--input`
    pub input: Token,
    /// `--ring`
    pub ring: Token,
    /// `--chart-1`
    pub chart_1: Token,
    /// `--chart-2`
    pub chart_2: Token,
    /// `--chart-3`
    pub chart_3: Token,
    /// `--chart-4`
    pub chart_4: Token,
    /// `--chart-5`
    pub chart_5: Token,
    /// `--sidebar`
    pub sidebar: Token,
    /// `--sidebar-foreground`
    pub sidebar_foreground: Token,
    /// `--sidebar-primary`
    pub sidebar_primary: Token,
    /// `--sidebar-primary-foreground`
    pub sidebar_primary_foreground: Token,
    /// `--sidebar-accent`
    pub sidebar_accent: Token,
    /// `--sidebar-accent-foreground`
    pub sidebar_accent_foreground: Token,
    /// `--sidebar-border`
    pub sidebar_border: Token,
    /// `--sidebar-ring`
    pub sidebar_ring: Token,
    /// Whether Tailwind's `dark:` variants apply: the page root has the
    /// `.dark` class.
    pub dark: bool,
    /// `--radius`, in CSS pixels (`0.625rem` at the 16px root font size).
    pub radius: f32,
}

impl Theme {
    /// Every color token with the name of its custom property, without the
    /// two dashes: `("primary-foreground", theme.primary_foreground)`.
    /// [`PRESET`](crate::PRESET) defines the same ones for style sheets.
    pub const fn tokens(&self) -> [(&'static str, Token); 31] {
        [
            ("background", self.background),
            ("foreground", self.foreground),
            ("card", self.card),
            ("card-foreground", self.card_foreground),
            ("popover", self.popover),
            ("popover-foreground", self.popover_foreground),
            ("primary", self.primary),
            ("primary-foreground", self.primary_foreground),
            ("secondary", self.secondary),
            ("secondary-foreground", self.secondary_foreground),
            ("muted", self.muted),
            ("muted-foreground", self.muted_foreground),
            ("accent", self.accent),
            ("accent-foreground", self.accent_foreground),
            ("destructive", self.destructive),
            ("border", self.border),
            ("input", self.input),
            ("ring", self.ring),
            ("chart-1", self.chart_1),
            ("chart-2", self.chart_2),
            ("chart-3", self.chart_3),
            ("chart-4", self.chart_4),
            ("chart-5", self.chart_5),
            ("sidebar", self.sidebar),
            ("sidebar-foreground", self.sidebar_foreground),
            ("sidebar-primary", self.sidebar_primary),
            (
                "sidebar-primary-foreground",
                self.sidebar_primary_foreground,
            ),
            ("sidebar-accent", self.sidebar_accent),
            ("sidebar-accent-foreground", self.sidebar_accent_foreground),
            ("sidebar-border", self.sidebar_border),
            ("sidebar-ring", self.sidebar_ring),
        ]
    }

    /// The theme as custom properties: every one of [`Theme::tokens`], and
    /// `--radius`. A page takes it on with
    /// `document_element().apply_style(&theme.custom_properties())`, and
    /// components that are already mounted follow. What Tailwind's `dark:`
    /// variants change follows the class `dark` instead.
    pub fn custom_properties(&self) -> Style {
        let property = |style: Style, name: &str, value: &str| {
            style.with_custom_property(
                CustomPropertyName::from_checked(&format!("--{name}")),
                UnparsedValue::parse(value).expect("a token's value is CSS"),
            )
        };
        let radius = format!("{}rem", self.radius / 16.0);
        self.tokens().iter().fold(
            property(Style::default(), "radius", &radius),
            |style, (name, token)| property(style, name, token.css()),
        )
    }

    /// The light neutral theme (`:root`).
    pub const LIGHT: Theme = Theme {
        background: Token("oklch(1 0 0)"),
        foreground: Token("oklch(0.145 0 0)"),
        card: Token("oklch(1 0 0)"),
        card_foreground: Token("oklch(0.145 0 0)"),
        popover: Token("oklch(1 0 0)"),
        popover_foreground: Token("oklch(0.145 0 0)"),
        primary: Token("oklch(0.205 0 0)"),
        primary_foreground: Token("oklch(0.985 0 0)"),
        secondary: Token("oklch(0.97 0 0)"),
        secondary_foreground: Token("oklch(0.205 0 0)"),
        muted: Token("oklch(0.97 0 0)"),
        muted_foreground: Token("oklch(0.556 0 0)"),
        accent: Token("oklch(0.97 0 0)"),
        accent_foreground: Token("oklch(0.205 0 0)"),
        destructive: Token("oklch(0.577 0.245 27.325)"),
        border: Token("oklch(0.922 0 0)"),
        input: Token("oklch(0.922 0 0)"),
        ring: Token("oklch(0.708 0 0)"),
        chart_1: Token("oklch(0.646 0.222 41.116)"),
        chart_2: Token("oklch(0.6 0.118 184.704)"),
        chart_3: Token("oklch(0.398 0.07 227.392)"),
        chart_4: Token("oklch(0.828 0.189 84.429)"),
        chart_5: Token("oklch(0.769 0.188 70.08)"),
        sidebar: Token("oklch(0.985 0 0)"),
        sidebar_foreground: Token("oklch(0.145 0 0)"),
        sidebar_primary: Token("oklch(0.205 0 0)"),
        sidebar_primary_foreground: Token("oklch(0.985 0 0)"),
        sidebar_accent: Token("oklch(0.97 0 0)"),
        sidebar_accent_foreground: Token("oklch(0.205 0 0)"),
        sidebar_border: Token("oklch(0.922 0 0)"),
        sidebar_ring: Token("oklch(0.708 0 0)"),
        dark: false,
        radius: 10.0,
    };

    /// The dark neutral theme (`.dark`).
    pub const DARK: Theme = Theme {
        background: Token("oklch(0.145 0 0)"),
        foreground: Token("oklch(0.985 0 0)"),
        card: Token("oklch(0.205 0 0)"),
        card_foreground: Token("oklch(0.985 0 0)"),
        popover: Token("oklch(0.205 0 0)"),
        popover_foreground: Token("oklch(0.985 0 0)"),
        primary: Token("oklch(0.922 0 0)"),
        primary_foreground: Token("oklch(0.205 0 0)"),
        secondary: Token("oklch(0.269 0 0)"),
        secondary_foreground: Token("oklch(0.985 0 0)"),
        muted: Token("oklch(0.269 0 0)"),
        muted_foreground: Token("oklch(0.708 0 0)"),
        accent: Token("oklch(0.269 0 0)"),
        accent_foreground: Token("oklch(0.985 0 0)"),
        destructive: Token("oklch(0.704 0.191 22.216)"),
        border: Token("oklch(1 0 0 / 10%)"),
        input: Token("oklch(1 0 0 / 15%)"),
        ring: Token("oklch(0.556 0 0)"),
        chart_1: Token("oklch(0.488 0.243 264.376)"),
        chart_2: Token("oklch(0.696 0.17 162.48)"),
        chart_3: Token("oklch(0.769 0.188 70.08)"),
        chart_4: Token("oklch(0.627 0.265 303.9)"),
        chart_5: Token("oklch(0.645 0.246 16.439)"),
        sidebar: Token("oklch(0.205 0 0)"),
        sidebar_foreground: Token("oklch(0.985 0 0)"),
        sidebar_primary: Token("oklch(0.488 0.243 264.376)"),
        sidebar_primary_foreground: Token("oklch(0.985 0 0)"),
        sidebar_accent: Token("oklch(0.269 0 0)"),
        sidebar_accent_foreground: Token("oklch(0.985 0 0)"),
        sidebar_border: Token("oklch(1 0 0 / 10%)"),
        sidebar_ring: Token("oklch(0.556 0 0)"),
        dark: true,
        radius: 10.0,
    };
}

/// Where a component's colors and radii come from.
///
/// It reads as a [`Theme`] whose tokens are what the component writes into
/// its styles: `var(--primary)` for one that follows the page, or the value
/// itself for one that [`with_theme`](crate::with_theme) builds.
///
/// Whether the page is dark is not known here, and changes: what differs is
/// a rule on [`When::Dark`](crate::states::When::Dark).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    tokens: Theme,
    pinned: bool,
}

thread_local! {
    static CURRENT: Cell<Look> = const { Cell::new(Look::PAGE) };
}

impl Look {
    /// Follow the page: every token is its custom property.
    pub(crate) const PAGE: Look = Look {
        tokens: Theme {
            background: Token("var(--background)"),
            foreground: Token("var(--foreground)"),
            card: Token("var(--card)"),
            card_foreground: Token("var(--card-foreground)"),
            popover: Token("var(--popover)"),
            popover_foreground: Token("var(--popover-foreground)"),
            primary: Token("var(--primary)"),
            primary_foreground: Token("var(--primary-foreground)"),
            secondary: Token("var(--secondary)"),
            secondary_foreground: Token("var(--secondary-foreground)"),
            muted: Token("var(--muted)"),
            muted_foreground: Token("var(--muted-foreground)"),
            accent: Token("var(--accent)"),
            accent_foreground: Token("var(--accent-foreground)"),
            destructive: Token("var(--destructive)"),
            border: Token("var(--border)"),
            input: Token("var(--input)"),
            ring: Token("var(--ring)"),
            chart_1: Token("var(--chart-1)"),
            chart_2: Token("var(--chart-2)"),
            chart_3: Token("var(--chart-3)"),
            chart_4: Token("var(--chart-4)"),
            chart_5: Token("var(--chart-5)"),
            sidebar: Token("var(--sidebar)"),
            sidebar_foreground: Token("var(--sidebar-foreground)"),
            sidebar_primary: Token("var(--sidebar-primary)"),
            sidebar_primary_foreground: Token("var(--sidebar-primary-foreground)"),
            sidebar_accent: Token("var(--sidebar-accent)"),
            sidebar_accent_foreground: Token("var(--sidebar-accent-foreground)"),
            sidebar_border: Token("var(--sidebar-border)"),
            sidebar_ring: Token("var(--sidebar-ring)"),
            dark: false,
            radius: 10.0,
        },
        pinned: false,
    };

    /// Keep `theme`, whatever the page does.
    pub(crate) const fn pinned(theme: Theme) -> Self {
        Self {
            tokens: theme,
            pinned: true,
        }
    }

    /// The look of what is being built.
    pub(crate) fn current() -> Self {
        CURRENT.with(Cell::get)
    }

    /// Build with this look, restoring the previous one afterwards.
    pub(crate) fn enter<R>(self, build: impl FnOnce() -> R) -> R {
        struct Restore(Look);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.with(|current| current.set(self.0));
            }
        }
        let _restore = Restore(CURRENT.with(|current| current.replace(self)));
        build()
    }

    /// The theme it keeps, or `None` when it follows the page.
    pub(crate) fn theme(self) -> Option<Theme> {
        self.pinned.then_some(self.tokens)
    }

    /// Whether the theme it keeps is dark, or `None` when it follows the
    /// page.
    pub(crate) fn is_dark(self) -> Option<bool> {
        self.theme().map(|theme| theme.dark)
    }

    /// `--radius` times `factor`: Tailwind's `rounded-*` classes in shadcn's
    /// theme.
    pub(crate) fn radius(self, factor: f32) -> String {
        if self.pinned {
            format!("{}px", self.tokens.radius * factor)
        } else {
            format!("calc(var(--radius) * {factor})")
        }
    }
}

impl Deref for Look {
    type Target = Theme;

    fn deref(&self) -> &Theme {
        &self.tokens
    }
}

/// The look of the component being built. A page need not define the
/// tokens: until it does, they are [`Theme::LIGHT`]'s, and [`Theme::DARK`]'s
/// inside an element with the class `dark`.
pub(crate) fn look() -> Look {
    let look = Look::current();
    if !look.pinned {
        DEFAULTS.with(|sheet| crate::states::adopt_once("div-theme-defaults", sheet));
    }
    look
}

thread_local! {
    /// The tokens for `:root` and `.dark`, in the user-agent origin: every
    /// sheet of the page outranks them.
    static DEFAULTS: StyleSheet = {
        let mut sheet = StyleSheet::new(CascadeOrigin::UserAgent);
        for (selector, theme) in [
            (SimpleSelector::PseudoClass(PseudoClass::Root), Theme::LIGHT),
            (SimpleSelector::Class("dark".to_owned()), Theme::DARK),
        ] {
            sheet.push(StyleRule::new(
                vec![Selector {
                    subject: Compound {
                        simple: vec![selector],
                    },
                    ancestors: Vec::new(),
                    pseudo_element: None,
                }],
                theme.custom_properties(),
            ));
        }
        sheet
    };
}

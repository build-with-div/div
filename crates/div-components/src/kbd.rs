//! Semantic keyboard input and grouped keycaps.

use div::prelude::*;

use crate::css::element;
use crate::current_theme;
use crate::landmark_parts::mount;
use crate::states::{adopt_once, theme_name, StateRules};

// `font-sans`: the page's sans-serif face, or the text's own face on a page
// without the theme's variables.
div::stylesheet!(keycap {
    [data-slot="kbd"] { font-family: var(--font-sans, inherit) }
    [data-slot="kbd"] svg:not([class*="size-"]) { width: 12px; height: 12px }
    [data-slot="tooltip-content"] [data-slot="kbd"] {
        background-color: color-mix(in oklab, var(--background) 20%, transparent);
        color: var(--background);
    }
    .dark [data-slot="tooltip-content"] [data-slot="kbd"] {
        background-color: color-mix(in oklab, var(--background) 10%, transparent);
    }
});

/// A keycap, rendered as HTML `kbd` (user input).
#[allow(non_snake_case)]
#[component]
pub fn Kbd(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let node = element(
        "kbd",
        "kbd",
        &[
            ("pointer-events", "none"),
            ("display", "inline-flex"),
            ("height", "20px"),
            ("min-width", "20px"),
            ("width", "fit-content"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "4px"),
            ("border-radius", &format!("{}px", theme.radius * 0.6)),
            ("padding-left", "4px"),
            ("padding-right", "4px"),
            ("font-size", "12px"),
            ("line-height", "16px"),
            ("font-weight", "500"),
            ("user-select", "none"),
        ],
    );
    adopt_once("div-kbd", &keycap::SHEET);
    StateRules::default()
        .rule(&[], |r| {
            r.set("background-color", theme.muted)
                .set("color", theme.muted_foreground)
        })
        .apply(&node, &format!("div-kbd-{}", theme_name(theme)));
    mount(node, children)
}

/// A sequence of related keycaps, such as a shortcut chord.
#[allow(non_snake_case)]
#[component]
pub fn KbdGroup(children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "kbd",
            "kbd-group",
            &[
                ("display", "inline-flex"),
                ("align-items", "center"),
                ("gap", "4px"),
            ],
        ),
        children,
    )
}

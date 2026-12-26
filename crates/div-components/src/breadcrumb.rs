//! Breadcrumb navigation built from native links and an ordered list.

use div::prelude::*;
use div::AccessibilityRole;

use crate::css::{element, set_color, set_transition};
use crate::icons::{icon_element, Icon};
use crate::landmark_parts::{decoration, mount, name};
use crate::primitives::roving_focus::set_attribute;
use crate::states::{adopt_once, theme_name, StateRules, When};
use crate::theme::look;

div::stylesheet!(responsive {
    [data-slot="breadcrumb-list"] { gap: 6px; list-style: none }
    @media (min-width: 640px) { [data-slot="breadcrumb-list"] { gap: 10px } }
    [data-slot="breadcrumb-separator"] > svg { width: 14px; height: 14px }
});

/// A labeled navigation landmark for the ancestors of the current page.
#[allow(non_snake_case)]
#[component]
pub fn Breadcrumb(
    #[prop(default = String::from("breadcrumb"), into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let node = element("nav", "breadcrumb", &[]);
    name(&node, &label);
    crate::landmark_parts::role(&node, AccessibilityRole::Navigation);
    mount(node, children)
}

/// The ordered list of ancestors, followed by the current page.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbList(children: Vec<ViewNode>) -> ViewNode {
    adopt_once("div-breadcrumb-responsive", &responsive::SHEET);
    let list = element(
        "ol",
        "breadcrumb-list",
        &[
            ("display", "flex"),
            ("flex-wrap", "wrap"),
            ("align-items", "center"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("overflow-wrap", "break-word"),
        ],
    );
    crate::landmark_parts::role(&list, AccessibilityRole::List);
    set_color(&list, "color", look().muted_foreground);
    mount(list, children)
}

/// One step in the trail.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbItem(children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "li",
            "breadcrumb-item",
            &[
                ("display", "inline-flex"),
                ("align-items", "center"),
                ("gap", "6px"),
            ],
        ),
        children,
    )
}

/// A link to an ancestor. Use the application's link handler for app routing.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbLink(#[prop(into)] href: String, children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let link = element("a", "breadcrumb-link", &[("text-decoration-line", "none")]);
    set_attribute(&link, "href", &href);
    crate::landmark_parts::role(&link, AccessibilityRole::Link);
    set_transition(&link, crate::css::COLORS);
    StateRules::default()
        .rule(&[], |r| r.set("color", theme.muted_foreground))
        .rule(&[When::Hover], |r| r.set("color", theme.foreground))
        .apply(&link, &format!("div-breadcrumb-link-{}", theme_name(theme)));
    mount(link, children)
}

/// The current page, announced with `aria-current="page"` and not a Tab stop.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbPage(children: Vec<ViewNode>) -> ViewNode {
    let node = element("span", "breadcrumb-page", &[("font-weight", "400")]);
    set_color(&node, "color", look().foreground);
    set_attribute(&node, "role", "link");
    set_attribute(&node, "aria-current", "page");
    set_attribute(&node, "aria-disabled", "true");
    mount(node, children)
}

/// A visual separator between steps. Defaults to a chevron.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbSeparator(#[prop(optional)] children: Vec<ViewNode>) -> ViewNode {
    let node = element("li", "breadcrumb-separator", &[]);
    decoration(&node);
    if children.is_empty() {
        node.append_child(&icon_element(Icon::ChevronRight, 14.0))
            .expect("separator icon");
    }
    mount(node, children)
}

/// A decorative ellipsis for elided ancestors, or `children`. Use a labeled button instead when interactive.
#[allow(non_snake_case)]
#[component]
pub fn BreadcrumbEllipsis(#[prop(optional)] children: Vec<ViewNode>) -> ViewNode {
    let node = element(
        "span",
        "breadcrumb-ellipsis",
        &[
            ("display", "flex"),
            ("width", "36px"),
            ("height", "36px"),
            ("align-items", "center"),
            ("justify-content", "center"),
        ],
    );
    decoration(&node);
    if children.is_empty() {
        node.append_child(&icon_element(Icon::MoreHorizontal, 16.0))
            .expect("ellipsis icon");
    }
    mount(node, children)
}

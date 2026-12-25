//! Pagination landmarks and page links.

use div::prelude::*;
use div::AccessibilityRole;

use crate::css::{black_shadow, element, set, set_border, set_transition};
use crate::current_theme;
use crate::icons::{icon_element, Icon};
use crate::landmark_parts::{decoration, mount, name};
use crate::primitives::roving_focus::set_attribute;
use crate::states::{adopt_once, ring, theme_name, translucent, StateRules, When};

div::stylesheet!(responsive {
    [data-slot="pagination-content"] { list-style: none }
    [data-pagination-direction-label] { display: none }
    @media (min-width: 640px) { [data-pagination-direction-label] { display: block } }
});

/// A labeled navigation landmark containing the page list.
#[allow(non_snake_case)]
#[component]
pub fn Pagination(
    #[prop(default = String::from("pagination"), into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let node = element(
        "nav",
        "pagination",
        &[
            ("display", "flex"),
            ("width", "100%"),
            ("justify-content", "center"),
        ],
    );
    name(&node, &label);
    crate::landmark_parts::role(&node, AccessibilityRole::Navigation);
    mount(node, children)
}

/// A list of pagination items.
#[allow(non_snake_case)]
#[component]
pub fn PaginationContent(children: Vec<ViewNode>) -> ViewNode {
    adopt_once("div-pagination-responsive", &responsive::SHEET);
    mount(
        element(
            "ul",
            "pagination-content",
            &[
                ("display", "flex"),
                ("align-items", "center"),
                ("gap", "4px"),
            ],
        ),
        children,
    )
}

/// A page link or an ellipsis in the page list.
#[allow(non_snake_case)]
#[component]
pub fn PaginationItem(children: Vec<ViewNode>) -> ViewNode {
    mount(element("li", "pagination-item", &[]), children)
}

fn link(href: &str, active: bool) -> Element {
    let theme = current_theme();
    let node = element(
        "a",
        "pagination-link",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "8px"),
            ("height", "36px"),
            ("font-size", "14px"),
            ("line-height", "20px"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
            ("border-radius", &format!("{}px", theme.radius * 0.8)),
        ],
    );
    if active {
        set_border(&node, "1");
    }
    set_transition(&node, "all");
    let shadow = if active {
        vec![black_shadow(0.0, 1.0, 2.0, 0.0, 0.05)]
    } else {
        vec![]
    };
    let mut focus = vec![ring(translucent(theme.ring, 0.5))];
    focus.extend(shadow.iter().cloned());
    StateRules::default()
        .rule(&[], |r| {
            let r = r.set("color", theme.foreground);
            if active {
                r.set("background-color", theme.background)
                    .border_color(theme.border)
                    .shadow(shadow.clone())
            } else {
                r
            }
        })
        .rule(&[When::Hover], |r| {
            r.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[When::FocusVisible], |r| {
            r.shadow(focus.clone()).border_color(theme.ring)
        })
        .apply(
            &node,
            &format!("div-pagination-link-{active}-{}", theme_name(theme)),
        );
    set_attribute(&node, "href", href);
    crate::landmark_parts::role(&node, AccessibilityRole::Link);
    set_attribute(&node, "data-active", if active { "true" } else { "false" });
    if active {
        set_attribute(&node, "aria-current", "page");
    }
    set(&node, &[("text-decoration-line", "none")]);
    node
}

/// A link to one page. Exactly one link should be `active` in the landmark.
#[allow(non_snake_case)]
#[component]
pub fn PaginationLink(
    #[prop(into)] href: String,
    #[prop(optional)] active: bool,
    #[prop(optional, into)] label: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let node = link(&href, active);
    set(&node, &[("width", "36px"), ("padding", "0px")]);
    if !label.is_empty() {
        name(&node, &label);
    }
    mount(node, children)
}

fn direction(href: &str, label: &str, previous: bool) -> ViewNode {
    adopt_once("div-pagination-responsive", &responsive::SHEET);
    let node = link(href, false);
    let (slot, rel, text) = if previous {
        ("pagination-previous", "prev", "Previous")
    } else {
        ("pagination-next", "next", "Next")
    };
    set_attribute(&node, "data-slot", slot);
    set_attribute(&node, "rel", rel);
    name(&node, label);
    set(
        &node,
        &[
            ("gap", "4px"),
            ("padding-left", "10px"),
            ("padding-right", "10px"),
        ],
    );
    let caption = element("span", "pagination-direction-label", &[]);
    set_attribute(&caption, "data-pagination-direction-label", "");
    mount_view(&caption, view! { {text} });
    let icon = icon_element(Icon::ChevronRight, 16.0);
    if previous {
        set(&icon, &[("transform", "scaleX(-1)")]);
    }
    let mut children = vec![ViewNode::Element(caption), ViewNode::Element(icon)];
    if previous {
        children.reverse();
    }
    mount(node, children)
}

/// The previous-page link. Omit this component when the page has no predecessor.
#[allow(non_snake_case)]
#[component]
pub fn PaginationPrevious(
    #[prop(into)] href: String,
    #[prop(default = String::from("Go to previous page"), into)] label: String,
) -> ViewNode {
    direction(&href, &label, true)
}

/// The next-page link. Omit this component when the page has no successor.
#[allow(non_snake_case)]
#[component]
pub fn PaginationNext(
    #[prop(into)] href: String,
    #[prop(default = String::from("Go to next page"), into)] label: String,
) -> ViewNode {
    direction(&href, &label, false)
}

/// A decorative indication of skipped page links: three dots, or `children`.
#[allow(non_snake_case)]
#[component]
pub fn PaginationEllipsis(#[prop(optional)] children: Vec<ViewNode>) -> ViewNode {
    let node = element(
        "span",
        "pagination-ellipsis",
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

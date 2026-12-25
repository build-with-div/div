//! Label: shadcn/ui `label.tsx` over Radix `Label.Root`, a `<label>`.
//!
//! Classes: `flex items-center gap-2 text-sm leading-none font-medium
//! select-none`. Div has no `user-select` property, which does not
//! change the pixels; the disabled-peer styles are interactive and not
//! built yet.

use div::prelude::*;

use crate::css::element;

/// A shadcn/ui label holding `children`. `html_for` is the id of the control
/// that a click on it reaches (`for`); without it, the control inside it.
#[allow(non_snake_case)]
#[component]
pub fn Label(
    #[prop(optional, into)] html_for: Option<String>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let label = label_element(children);
    if let Some(id) = &html_for {
        label.set_attribute("for", id).expect("set for");
    }
    ViewNode::Element(label)
}

/// The styled `<label>` holding `children`.
pub(crate) fn label_element(children: Vec<ViewNode>) -> Element {
    let label = element(
        "label",
        "label",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("font-size", "14px"),
            // `leading-none` wins over `text-sm`'s line height.
            ("line-height", "1"),
            ("font-weight", "500"),
        ],
    );
    for child in children {
        mount_view(&label, child);
    }
    label
}

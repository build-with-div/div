//! Label: shadcn/ui `label.tsx` over Radix `Label.Root`, a `<label>`.
//!
//! Classes: `flex items-center gap-2 text-sm leading-none font-medium
//! select-none`, `peer-disabled:cursor-not-allowed peer-disabled:opacity-50`
//! after a disabled [`Checkbox`](crate::Checkbox) or
//! [`Switch`](crate::Switch), and `group-data-[disabled=true]:opacity-50
//! group-data-[disabled=true]:pointer-events-none`.

use div::prelude::*;

use crate::css::element;
use crate::states::adopt_once;

div::stylesheet!(disabled {
    .group[data-disabled="true"] .div-label { pointer-events: none; opacity: 0.5 }
    .peer:disabled ~ .div-label { cursor: not-allowed; opacity: 0.5 }
    [data-slot="field"][data-disabled="true"] [data-slot="field-label"] { opacity: 0.5 }
});

/// A shadcn/ui label holding `children`. `html_for` is the id of the control
/// that a click on it reaches (`for`); without it, the control inside it.
///
/// It is faded while a checkbox or switch before it is disabled, and inside
/// an element with the class `group` and `data-disabled="true"`.
#[allow(non_snake_case)]
#[component]
pub fn Label(#[prop(optional, into)] html_for: String, children: Vec<ViewNode>) -> ViewNode {
    let label = label_element(children);
    if !html_for.is_empty() {
        label.set_attribute("for", &html_for).expect("set for");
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
            ("user-select", "none"),
        ],
    );
    adopt_once("div-label", &disabled::SHEET);
    label.add_class("div-label").expect("add the label class");
    for child in children {
        mount_view(&label, child);
    }
    label
}

//! Shared helpers for small semantic components.

use div::prelude::*;

use crate::primitives::roving_focus::set_attribute;

pub(crate) fn mount(root: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

pub(crate) fn name(root: &Element, label: &str) {
    set_attribute(root, "aria-label", label);
}

pub(crate) fn decoration(root: &Element) {
    set_attribute(root, "aria-hidden", "true");
    set_attribute(root, "role", "presentation");
}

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

pub(crate) fn role(root: &Element, role: div::AccessibilityRole) {
    root.set_accessibility_role(role)
        .expect("set platform accessibility role");
}

/// Records the target and controllers even when the caller builds the parts
/// in a different order. Weak elements do not keep a removed subtree alive.
#[derive(Default)]
pub(crate) struct Controls {
    target: std::cell::RefCell<Option<WeakElement>>,
    labelled_by_controller: bool,
    controllers: std::cell::RefCell<Vec<WeakElement>>,
}

impl Controls {
    pub(crate) fn named_target() -> Self {
        Self {
            labelled_by_controller: true,
            ..Self::default()
        }
    }

    pub(crate) fn controller(&self, node: &Element) {
        self.controllers.borrow_mut().push(node.downgrade());
        if let Some(target) = self.target.borrow().as_ref().and_then(WeakElement::upgrade) {
            self.relate(node, &target);
        }
    }

    pub(crate) fn target(&self, node: &Element) {
        self.target.replace(Some(node.downgrade()));
        self.controllers.borrow_mut().retain(|weak| {
            if let Some(controller) = weak.upgrade() {
                self.relate(&controller, node);
                true
            } else {
                false
            }
        });
    }

    fn relate(&self, controller: &Element, target: &Element) {
        controller
            .set_accessibility_relation(
                div::AccessibilityRelation::Controls,
                std::slice::from_ref(target),
            )
            .expect("associate the accessible control with its target");
        if self.labelled_by_controller {
            target
                .set_accessibility_relation(
                    div::AccessibilityRelation::LabelledBy,
                    std::slice::from_ref(controller),
                )
                .expect("name the accessible target after its controller");
        }
    }
}

//! Walk view fragments in source order without consuming the native stack.

use crate::{Element, ViewNode};

pub(crate) fn elements(view: &ViewNode) -> Vec<&Element> {
    let mut pending = vec![view];
    let mut roots = Vec::new();
    while let Some(view) = pending.pop() {
        match view {
            ViewNode::Element(element) => roots.push(element),
            ViewNode::Fragment(children) => pending.extend(children.iter().rev()),
            _ => {}
        }
    }
    roots
}

pub(crate) fn mount(parent: &Element, view: ViewNode) {
    let mut pending = Pending(Vec::new());
    let mut first = Some(view);
    while let Some(view) = first.take().or_else(|| pending.0.pop()) {
        match view {
            ViewNode::Element(el) => parent.append_child(&el).expect("mount element"),
            ViewNode::Text(text) => {
                parent.append_text_node(&text).expect("mount text");
            }
            ViewNode::Fragment(nodes) => pending.0.extend(nodes.into_iter().rev()),
            ViewNode::Empty => {}
            ViewNode::MountFn(f) => f(parent),
        }
    }
}

struct Pending(Vec<ViewNode>);

impl Drop for Pending {
    fn drop(&mut self) {
        // If mounting unwinds, the unmounted remainder can be just as deep.
        while let Some(view) = self.0.pop() {
            if let ViewNode::Fragment(nodes) = view {
                self.0.extend(nodes.into_iter().rev());
            }
        }
    }
}

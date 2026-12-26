//! Walk view fragments in source order without consuming the native stack.

use crate::region::Content;
use crate::{Element, ViewNode};

pub(crate) enum Root<'a> {
    Element(&'a Element),
    Region(&'a crate::region::Region),
}

/// The top-level elements of a view, and the regions that show others.
pub(crate) fn roots(view: &ViewNode) -> Vec<Root<'_>> {
    let mut pending = vec![view];
    let mut roots = Vec::new();
    while let Some(view) = pending.pop() {
        match view {
            ViewNode::Element(element) => roots.push(Root::Element(element)),
            ViewNode::Region(region) => roots.push(Root::Region(region)),
            ViewNode::Fragment(children) => pending.extend(children.iter().rev()),
            _ => {}
        }
    }
    roots
}

/// Take a view apart: `each` gets everything in it but fragments and
/// [`ViewNode::Empty`], in source order.
pub(crate) fn for_each_leaf(view: ViewNode, mut each: impl FnMut(ViewNode)) {
    let mut pending = Pending(Vec::new());
    let mut first = Some(view);
    while let Some(view) = first.take().or_else(|| pending.0.pop()) {
        match view {
            ViewNode::Fragment(nodes) => pending.0.extend(nodes.into_iter().rev()),
            ViewNode::Empty => {}
            leaf => each(leaf),
        }
    }
}

/// Append a view to `parent`. Its nodes go in together, so that styles are
/// computed once.
pub(crate) fn mount(parent: &Element, view: ViewNode) {
    let document = &parent.document;
    document
        .refuse_viewport(parent.handle)
        .expect("mount a view");
    let mut nodes = Vec::new();
    let place = |nodes: &mut Vec<_>| {
        let places: Vec<_> = nodes.drain(..).map(|node| (node, None)).collect();
        if !places.is_empty() {
            document
                .place_nodes(parent.handle, &places)
                .expect("mount a view");
        }
    };
    for_each_leaf(view, |leaf| match leaf {
        ViewNode::MountFn(mount) => {
            place(&mut nodes);
            mount(parent);
        }
        leaf => Content::new(document, leaf).collect(&mut nodes),
    });
    place(&mut nodes);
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

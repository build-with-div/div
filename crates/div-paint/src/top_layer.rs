//! The top layer in paint (RFC 0015 PR 3b; CSS Position 4, "top layer").
//!
//! For layout and paint, `div-engine` moves each rendered top-layer element
//! to the end of the root's children, bottom to top. Each is a stacking
//! context, and paints above all of the root's other stacking contexts,
//! whatever their `z-index`, as Blink appends the top layer's paint layers
//! after the root's z-order lists.

use div_dom::{Document, NodeId};

/// The stacking-order position that sorts a top-layer element after every
/// other child of the root: past any real `(z-index, order)` key, with the
/// top-layer rank keeping bottom-to-top order among them.
pub(crate) fn stacking_key(doc: &Document, node: NodeId) -> Option<(i32, usize)> {
    rank(doc, node).map(|rank| (i32::MAX, usize::MAX / 2 + rank))
}

/// The stacking-order position of a box under the root whose element is a
/// descendant of a top-layer element, with a `z-index` of `auto` or not
/// negative: a fixed-position descendant, whose containing block is the
/// viewport, so its box is a child of the root, while its stacking context
/// is the top-layer element's, as stacking follows the element tree (CSS 2
/// Appendix E). It takes that element's key, and the source order the
/// stacking sort assigns, the element's own preorder rank and then its
/// descendants', paints it after the element and before the next top-layer
/// element.
///
/// A negative `z-index` paints below such an element's in-flow content,
/// inside its stacking context; that is not built, and keeps the root's
/// negative layer.
pub(crate) fn descendant_stacking_key(doc: &Document, node: NodeId) -> Option<(i32, usize)> {
    if node.is_none() || doc.top_layer().is_empty() {
        return None;
    }
    if doc.node(node).style.z_index.is_some_and(|z| z < 0) {
        return None;
    }
    let root = doc.root();
    let mut current = doc.node(node).parent;
    while !current.is_none() && current != root {
        if let Some(key) = stacking_key(doc, current) {
            return Some(key);
        }
        current = doc.node(current).parent;
    }
    None
}

/// Whether `node` is a top-layer element in its top-layer box position: a
/// child of the root that is in the document's top layer.
pub(crate) fn is_top_layer_box(doc: &Document, node: NodeId) -> bool {
    rank(doc, node).is_some()
}

/// The element's index in the top layer, bottom first, if it is a child of
/// the root in the top layer.
fn rank(doc: &Document, node: NodeId) -> Option<usize> {
    if node.is_none() || doc.top_layer().is_empty() || doc.node(node).parent != doc.root() {
        return None;
    }
    doc.top_layer().iter().position(|element| *element == node)
}

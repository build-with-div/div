//! The boxes a box is laid out in, from the inside out (CSS 2.2, section 10.1).

use div_dom::NodeId;
use div_style::Position;

use crate::layout_context::LayoutDocument;

/// The containing blocks of `node`: its parent, the parent's parent and so on.
/// An out-of-flow box on the way skips the ancestors that don't hold it.
pub(crate) fn containing_blocks(
    doc: &dyn LayoutDocument,
    node: NodeId,
) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(Some(node), move |&inner| containing_block(doc, inner)).skip(1)
}

/// The containing blocks of a node of `doc`, from the inside out.
pub fn containing_blocks_in(
    doc: &div_dom::Document,
    node: NodeId,
) -> impl Iterator<Item = NodeId> + '_ {
    containing_blocks(doc, node)
}

fn containing_block(doc: &dyn LayoutDocument, node: NodeId) -> Option<NodeId> {
    let position = doc.node(node).style.position;
    let mut outer = node;
    loop {
        if outer == doc.root() {
            return None;
        }
        outer = doc.node(outer).parent;
        if outer.is_none() {
            return None;
        }
        let style = &doc.node(outer).style;
        let holds_fixed = outer == doc.root()
            || style.has_transform_containing_block()
            || style.has_layout_containment();
        if match position {
            Position::Fixed => holds_fixed,
            Position::Absolute => holds_fixed || style.position.is_positioned(),
            _ => true,
        } {
            return Some(outer);
        }
    }
}

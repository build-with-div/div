//! Runs of text directly inside a flex container.
//!
//! CSS Flexbox 1, section 4: each contiguous sequence of text in a flex
//! container is wrapped in one anonymous block container flex item, however
//! many text nodes it is made of. The item is measured as that one block
//! would be: lines break, and spaces collapse, across its text nodes.

use div_dom::{ElementTag, NodeId};
use div_geometry::MinMaxSizes;

use crate::layout_context::LayoutDocument;

/// Whether a node belongs to a run of text: text itself or a `<br>`.
fn is_part_of_run(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    matches!(doc.node(node).tag, ElementTag::Text | ElementTag::Break)
}

/// Splits the children of a flex container, in document order, into runs of
/// text and single boxes. A `display: none` child makes no box, so it neither
/// appears in the result nor ends a run.
pub(crate) fn split(
    doc: &dyn LayoutDocument,
    children: impl IntoIterator<Item = NodeId>,
) -> Vec<Vec<NodeId>> {
    let mut groups: Vec<Vec<NodeId>> = Vec::new();
    let mut in_run = false;
    for child in children {
        if doc.node(child).style.display == div_style::Display::None {
            continue;
        }
        let is_part = is_part_of_run(doc, child);
        match groups.last_mut() {
            Some(run) if in_run && is_part => run.push(child),
            _ => groups.push(vec![child]),
        }
        in_run = is_part;
    }
    groups
}

/// The rest of the run that `first` belongs to, from `first` on: the group
/// that [`split`] makes, without building those of the other children.
pub(super) fn starting_at(
    doc: &dyn LayoutDocument,
    children: &[NodeId],
    first: NodeId,
) -> Vec<NodeId> {
    children
        .iter()
        .copied()
        .skip_while(|child| *child != first)
        .filter(|child| doc.node(*child).style.display != div_style::Display::None)
        .take_while(|child| is_part_of_run(doc, *child))
        .collect()
}

/// The min- and max-content inline sizes of the anonymous item around `run`.
pub(crate) fn inline_sizes(doc: &dyn LayoutDocument, run: &[NodeId]) -> MinMaxSizes {
    match run {
        [] => MinMaxSizes::zero(),
        [text] => crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout(doc, *text),
        _ => crate::intrinsic_sizing::compute_inline_run_intrinsic_sizes(doc, run),
    }
}

//! Text directly in a grid container.
//!
//! Text that no box interrupts is one anonymous block container and one grid
//! item, whatever number of nodes it comes from. If it holds nothing but
//! white space it makes no item (CSS Grid 2, section 6). `<br>` and `<wbr>`
//! are breaks in the text and not boxes (HTML, Rendering, "Phrasing
//! content"), so they belong to it.

use std::collections::HashMap;

use div_dom::{ElementTag, NodeId};
use div_geometry::{LayoutUnit, LogicalSize, MinMaxSizes, PhysicalSize, WritingModeConverter};

use crate::constraint_space::ConstraintSpace;
use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;

/// The nodes of each anonymous item, by the node that stands for the item.
#[derive(Default)]
pub(super) struct TextRuns(HashMap<NodeId, Vec<NodeId>>);

impl TextRuns {
    /// The text that `node` stands for: none, unless it is an anonymous item.
    pub(super) fn of(&self, node: NodeId) -> &[NodeId] {
        self.0.get(&node).map_or(&[], Vec::as_slice)
    }

    /// Replace every run of text in `children`, the boxes and the text of a
    /// grid container in order, by the node that stands for it.
    pub(super) fn group(doc: &dyn LayoutDocument, children: &[NodeId]) -> (Vec<NodeId>, Self) {
        let mut items = Vec::with_capacity(children.len());
        let mut runs = HashMap::new();
        for group in children.chunk_by(|a, b| is_text(doc, *a) && is_text(doc, *b)) {
            if !is_text(doc, group[0]) {
                items.extend_from_slice(group);
            } else if !crate::flex::is_blank_text_run(doc, group.iter().copied()) {
                // The item has the initial value of what isn't inherited, as
                // text has; a break can have a style of its own.
                let first_text = group
                    .iter()
                    .find(|node| doc.node(**node).tag == ElementTag::Text);
                let node = *first_text.unwrap_or(&group[0]);
                items.push(node);
                runs.insert(node, group.to_vec());
            }
        }
        (items, Self(runs))
    }
}

fn is_text(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    matches!(
        doc.node(node).tag,
        ElementTag::Text | ElementTag::Break | ElementTag::WordBreak
    )
}

/// The min-content and max-content size of an anonymous item in its inline
/// axis, for which `node` stands.
pub(super) fn text_run_sizes(
    doc: &dyn LayoutDocument,
    node: NodeId,
    run: &[NodeId],
) -> MinMaxSizes {
    match run {
        [text] if doc.node(*text).tag == ElementTag::Text => {
            crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout(doc, *text)
        }
        _ => crate::intrinsic_sizing::compute_inline_run_intrinsic_sizes(doc, node, run),
    }
}

/// Lay out an anonymous item, for which `node` stands.
pub(super) fn layout_text_run(
    doc: &dyn LayoutDocument,
    node: NodeId,
    run: &[NodeId],
    space: &ConstraintSpace,
) -> Fragment {
    // The item establishes an inline formatting context. A block layout of
    // the text node would keep its advance for track sizing but have no
    // height and nothing to paint.
    let mut fragment =
        crate::inline::algorithm::inline_layout_for_children_with_layout(doc, node, run, space);
    if !space.writing_direction.is_horizontal() {
        let logical_size = LogicalSize::new(fragment.size.width, fragment.size.height);
        let physical_size = WritingModeConverter::new(
            space.writing_direction,
            PhysicalSize::new(LayoutUnit::zero(), LayoutUnit::zero()),
        )
        .to_physical_size(logical_size);
        for child in &mut fragment.children {
            crate::block::project_logical_child_to_physical(
                child,
                space.writing_direction,
                physical_size,
            );
        }
        fragment.size = physical_size;
    }
    fragment
}

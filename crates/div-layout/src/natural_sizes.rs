//! The natural sizes of a replaced box as layout uses them (CSS 2.2, sections
//! 10.3.2 and 10.6.2; CSS Images 3, section 4.1; CSS Contain 2, section 3.1).
//!
//! `inline-svg-sizes-v1` holds what Chromium does with them. A box that has a
//! ratio and neither a natural width nor a natural height contributes nothing
//! to the size of what shrinks to its contents, and fills the inline axis of
//! what has a size of its own.

use div_dom::{NodeId, ReplacedContent};
use div_geometry::{LayoutUnit, INDEFINITE_SIZE};

use crate::layout_context::LayoutDocument;
use crate::{ConstraintSpace, Fragment};

/// The content of a replaced box with the sizes that size containment gives
/// it (`contain-intrinsic-size`, else zero) in place of its natural ones.
pub(crate) fn natural_content(doc: &dyn LayoutDocument, node_id: NodeId) -> Option<ReplacedContent> {
    let node = doc.node(node_id);
    let mut content = node.replaced?;
    if crate::containment::physical_width_is_contained(&node.style) {
        content.intrinsic_width = Some(crate::containment::physical_width_fallback(&node.style).to_f32());
    }
    if crate::containment::physical_height_is_contained(&node.style) {
        content.intrinsic_height =
            Some(crate::containment::physical_height_fallback(&node.style).to_f32());
    }
    Some(content)
}

/// Whether a replaced box has a ratio, its own or a preferred one, and no
/// natural width or height.
pub(crate) fn has_only_a_ratio(doc: &dyn LayoutDocument, node_id: NodeId) -> bool {
    let positive = |(width, height): (f32, f32)| width > 0.0 && height > 0.0;
    natural_content(doc, node_id).is_some_and(|content| {
        content.intrinsic_width.is_none()
            && content.intrinsic_height.is_none()
            && (content.intrinsic_ratio.is_some_and(positive)
                || doc
                    .node(node_id)
                    .style
                    .aspect_ratio
                    .as_ref()
                    .is_some_and(|ratio| positive(ratio.ratio)))
    })
}

/// Whether a replaced box takes its width from its container: it has only a
/// ratio, and its width is automatic.
pub(crate) fn fills_its_container(doc: &dyn LayoutDocument, node_id: NodeId) -> bool {
    doc.node(node_id).style.width.is_auto() && has_only_a_ratio(doc, node_id)
}

/// A box that [`fills_its_container`], laid out in a container whose content
/// box has these sizes.
pub(crate) fn filling_box(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    container_inline: LayoutUnit,
    container_block: LayoutUnit,
) -> Fragment {
    let style = &doc.node(node_id).style;
    let space = ConstraintSpace::for_block_child_with_writing_direction(
        container_inline,
        INDEFINITE_SIZE,
        container_inline,
        container_block,
        true,
        style.direction.writing_direction(style.writing_mode),
    );
    crate::block::block_layout_with_layout(doc, node_id, &space)
}

//! The size of an absolutely positioned box with vertical lines whose height,
//! its inline size, comes from its content (CSS Positioned Layout 3,
//! section 4, and CSS Writing Modes 4, section 7.3).

use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalSize, INDEFINITE_SIZE};

use crate::block::block_layout_with_layout;
use crate::constraint_space::ConstraintSpace;
use crate::grid::vertical_inline_sizes;
use crate::intrinsic_sizing::{
    compute_logical_intrinsic_inline_sizes_with_block_size,
    has_block_dependent_replaced_descendant, shrink_to_fit_inline_size,
};
use crate::layout_context::LayoutDocument;

/// The border box of `node` when `available` is the height left by its insets
/// and margins: as high as its longest line, within that height, and as wide
/// as its lines are then. `definite_width` is the width its insets or its style
/// give it, which percentages in its content refer to.
pub(crate) fn vertical_fit_content_size(
    doc: &dyn LayoutDocument,
    node: NodeId,
    available: LayoutUnit,
    definite_width: Option<LayoutUnit>,
    containing_block: PhysicalSize,
) -> PhysicalSize {
    let style = &doc.node(node).style;
    let (min, max) = match definite_width {
        Some(width) if has_block_dependent_replaced_descendant(doc, node) => {
            let sizes = compute_logical_intrinsic_inline_sizes_with_block_size(doc, node, width);
            (sizes.min, sizes.max)
        }
        _ => vertical_inline_sizes(doc, node),
    };
    let height = shrink_to_fit_inline_size(min, max, available.clamp_negative_to_zero());
    let mut space = ConstraintSpace::for_block_child_with_writing_direction(
        height,
        INDEFINITE_SIZE,
        containing_block.height,
        containing_block.width,
        true,
        style.direction.writing_direction(style.writing_mode),
    );
    space.is_fixed_inline_size = true;
    let width = block_layout_with_layout(doc, node, &space).size.width;
    PhysicalSize::new(width, height)
}

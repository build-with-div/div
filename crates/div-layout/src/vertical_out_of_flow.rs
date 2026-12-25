//! The size of an absolutely positioned box with vertical lines, where its
//! height, which is its inline size, or its width comes from its content (CSS Positioned Layout 3,
//! section 4, and CSS Writing Modes 4, section 7.3).

use div_dom::NodeId;
use div_geometry::{LayoutUnit, Length, PhysicalSize, INDEFINITE_SIZE};
use div_style::BoxSizing;

use crate::block::{block_layout_with_layout, resolve_border, resolve_margins, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::grid::vertical_inline_sizes;
use crate::intrinsic_sizing::{
    compute_logical_intrinsic_inline_sizes_with_block_size,
    has_block_dependent_replaced_descendant, shrink_to_fit_inline_size,
};
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_length;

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
    let width = width_at_height(doc, node, height, containing_block);
    PhysicalSize::new(width, height)
}

/// How wide the lines of `node`, a box with vertical lines, are together when
/// its border box is `height` high.
fn width_at_height(
    doc: &dyn LayoutDocument,
    node: NodeId,
    height: LayoutUnit,
    containing_block: PhysicalSize,
) -> LayoutUnit {
    let style = &doc.node(node).style;
    let mut space = ConstraintSpace::for_block_child_with_writing_direction(
        height,
        INDEFINITE_SIZE,
        containing_block.height,
        containing_block.width,
        true,
        style.direction.writing_direction(style.writing_mode),
    );
    space.is_fixed_inline_size = true;
    block_layout_with_layout(doc, node, &space).size.width
}

/// The width of a box with vertical lines whose height follows from its style
/// or from both of its insets, if its width is automatic.
pub(crate) fn width_from_lines(
    doc: &dyn LayoutDocument,
    node: NodeId,
    containing_block: PhysicalSize,
) -> Option<LayoutUnit> {
    let style = &doc.node(node).style;
    let fills = !style.left.is_auto() && !style.right.is_auto();
    if style.writing_mode.is_horizontal()
        || doc.node(node).replaced.is_some()
        || style.aspect_ratio.is_some()
        || !(style.width.is_auto() && !fills || style.width.is_content_or_intrinsic())
    {
        return None;
    }
    let zero = LayoutUnit::zero();
    let base = containing_block.height;
    let resolve = |length: &Length| {
        let size = resolve_length(length, base, INDEFINITE_SIZE, INDEFINITE_SIZE);
        (!size.is_indefinite()).then_some(size)
    };
    let edges = resolve_border(style).block_sum()
        + resolve_padding(style, containing_block.width).block_sum();
    let border_box = |length: &Length| {
        let size = resolve(length)?;
        Some(if style.box_sizing == BoxSizing::BorderBox {
            size.max_of(edges)
        } else {
            size + edges
        })
    };
    let height = if style.height.is_auto() {
        let margins = resolve_margins(style, containing_block.width).block_sum();
        base - resolve(&style.top)? - resolve(&style.bottom)? - margins
    } else if style.height.is_content_or_intrinsic() {
        return None;
    } else {
        border_box(&style.height)?
    };
    let height = border_box(&style.max_height).map_or(height, |limit| height.min_of(limit));
    let height = border_box(&style.min_height).map_or(height, |limit| height.max_of(limit));
    Some(width_at_height(
        doc,
        node,
        height.max_of(zero),
        containing_block,
    ))
}

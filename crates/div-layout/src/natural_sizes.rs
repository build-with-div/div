//! The natural sizes of a replaced box as layout uses them (CSS 2.2, sections
//! 10.3.2 and 10.6.2; CSS Images 3, section 4.1; CSS Contain 2, section 3.1).
//!
//! `inline-svg-sizes-v1` holds what Chromium does with them. A box that has a
//! ratio and neither a natural width nor a natural height contributes nothing
//! to the size of what shrinks to its contents, and fills the inline axis of
//! what has a size of its own.

use div_dom::{NodeId, ReplacedContent};
use div_geometry::{LayoutUnit, INDEFINITE_SIZE};
use div_style::{BoxSizing, Length};

use crate::layout_context::LayoutDocument;
use crate::{ConstraintSpace, Fragment};

/// The content of a replaced box with the sizes that size containment gives
/// it (`contain-intrinsic-size`, else zero) in place of its natural ones.
///
/// An `svg` with a `width` or `height` of zero has the ratio of its `viewBox`.
/// Its natural size in the inline axis then decides the other one, and a size
/// it has in the block axis alone is that of both (`zero-height` and the like).
pub(crate) fn natural_content(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
) -> Option<ReplacedContent> {
    let node = doc.node(node_id);
    let mut content = node.replaced?;
    let ratio = content
        .intrinsic_ratio
        .filter(|(width, height)| *width > 0.0 && *height > 0.0);
    let is_zero = |size: Option<f32>| size == Some(0.0);
    if let Some((width, height)) =
        ratio.filter(|_| is_zero(content.intrinsic_width) || is_zero(content.intrinsic_height))
    {
        let from_width = content.intrinsic_width.map(|size| size * height / width);
        let from_height = content.intrinsic_height.map(|size| size * width / height);
        if node.style.writing_mode.is_horizontal() {
            content.intrinsic_height = from_width.or(content.intrinsic_height);
            content.intrinsic_width = content.intrinsic_width.or(from_height);
        } else {
            content.intrinsic_width = from_height.or(content.intrinsic_width);
            content.intrinsic_height = content.intrinsic_height.or(from_width);
        }
    }
    if crate::containment::physical_width_is_contained(&node.style) {
        content.intrinsic_width =
            Some(crate::containment::physical_width_fallback(&node.style).to_f32());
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

/// The main size without edges, before free space is shared, of a flex item
/// that [`fills_its_container`]. The limits of the cross axis count, through
/// the ratio, and those of the main axis don't: they apply when the items
/// grow and shrink (CSS Flexbox 1, sections 9.2 and 9.7;
/// `inline-svg-siblings-v1`, `row max-width`).
pub(crate) fn filling_flex_base(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    container_inline: LayoutUnit,
    container_block: LayoutUnit,
    main_is_horizontal: bool,
) -> LayoutUnit {
    let style = &doc.node(node_id).style;
    let positive = |(width, height): &(f32, f32)| *width > 0.0 && *height > 0.0;
    let preferred = style.aspect_ratio.as_ref();
    let own_ratio = preferred.filter(|ratio| !ratio.auto_flag && positive(&ratio.ratio));
    let natural_ratio = natural_content(doc, node_id)
        .and_then(|content| content.intrinsic_ratio)
        .filter(positive);
    let ratio = own_ratio
        .map(|ratio| ratio.ratio)
        .or(natural_ratio)
        .or(preferred.map(|ratio| ratio.ratio).filter(positive))
        .filter(|_| style.writing_mode.is_horizontal());
    let Some((ratio_width, ratio_height)) = ratio else {
        let laid_out = filling_box(doc, node_id, container_inline, container_block);
        let edges = laid_out.border + laid_out.padding;
        return if main_is_horizontal {
            laid_out.size.width - edges.inline_sum()
        } else {
            laid_out.size.height - edges.block_sum()
        }
        .clamp_negative_to_zero();
    };
    let edges = crate::block::resolve_border(style)
        + crate::block::resolve_padding(style, container_inline);
    let (inline_edges, block_edges) = (edges.inline_sum(), edges.block_sum());
    let border_box = style.box_sizing == BoxSizing::BorderBox;
    let (ratio_inline_edges, ratio_block_edges) = if own_ratio.is_some() && border_box {
        (inline_edges, block_edges)
    } else {
        (LayoutUnit::zero(), LayoutUnit::zero())
    };
    // A minimum wins over a maximum (CSS 2.2, section 10.4).
    let limited = |size: LayoutUnit, minimum: &Length, maximum: &Length, base, edges| {
        let bound = |length: &Length| {
            let bound = crate::block::definite_replaced_dimension(length, base)?;
            Some(if border_box { bound - edges } else { bound }.clamp_negative_to_zero())
        };
        let size = bound(maximum).map_or(size, |maximum| size.min_of(maximum));
        bound(minimum).map_or(size, |minimum| size.max_of(minimum))
    };
    let height_of = |width: LayoutUnit| {
        let height = (width + ratio_inline_edges).to_f32() * ratio_height / ratio_width;
        (LayoutUnit::from_f32(height) - ratio_block_edges).clamp_negative_to_zero()
    };
    let margin = crate::block::resolve_margins(style, container_inline);
    let width = (container_inline - margin.inline_sum() - inline_edges).clamp_negative_to_zero();
    if !main_is_horizontal {
        return height_of(limited(
            width,
            &style.min_width,
            &style.max_width,
            container_inline,
            inline_edges,
        ));
    }
    let height = height_of(width);
    let within = limited(
        height,
        &style.min_height,
        &style.max_height,
        container_block,
        block_edges,
    );
    if within == height {
        return width;
    }
    let width = (within + ratio_block_edges).to_f32() * ratio_width / ratio_height;
    (LayoutUnit::from_f32(width) - ratio_inline_edges).clamp_negative_to_zero()
}

//! The layout of one grid item and the size of the grid container.

use std::sync::Arc;

use div_dom::{ElementTag, NodeId};
use div_geometry::{
    LayoutUnit, Length, LengthType, LogicalSize, PhysicalOffset, PhysicalRect, PhysicalSize,
    WritingModeConverter, INDEFINITE_SIZE,
};
use div_style::{BoxSizing, Display};

use crate::block::{block_layout_with_layout, resolve_border, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_length;

use super::compute_grid_intrinsic_sizes_with_layout;
use super::subgrid::SubgridSpace;
use super::template::RepeatSpace;

pub(super) fn style_axis_size(style: &div_style::ComputedStyle, inline_axis: bool) -> &Length {
    let logical = crate::ResolvedLogicalBox::from_style(style);
    if inline_axis {
        logical.sizes.inline_size
    } else {
        logical.sizes.block_size
    }
}

/// Whether the item is a replaced box or a form control laid out as one.
pub(super) fn is_replaced_box(doc: &dyn LayoutDocument, node_id: NodeId) -> bool {
    let node = doc.node(node_id);
    node.replaced.is_some() || node.is_image_box()
}

pub(super) fn layout_parallel_child(
    doc: &dyn LayoutDocument,
    child_id: NodeId,
    parent_space: &ConstraintSpace,
    available_inline: LayoutUnit,
    available_block: LayoutUnit,
    percentage_inline: LayoutUnit,
    percentage_block: LayoutUnit,
    stretch_inline: bool,
    stretch_block: bool,
    subgrid: Option<&Arc<SubgridSpace>>,
    ratio: (super::ratio::OwnArea, Option<LayoutUnit>),
) -> Fragment {
    let child_style = &doc.node(child_id).style;
    let mut available_inline = if doc.node(child_id).tag == ElementTag::Text && !stretch_inline {
        crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout(doc, child_id)
            .max
            .min_of(available_inline)
    } else {
        available_inline
    };
    let child_logical = crate::ResolvedLogicalBox::from_style(child_style);
    let auto_inline_fit = !stretch_inline && child_logical.sizes.inline_size.is_auto();
    let (area, from_ratio) = ratio;
    if let Some(size) = from_ratio {
        available_inline = size;
    } else if auto_inline_fit && doc.node(child_id).tag != ElementTag::Text {
        // An item of automatic size that isn't stretched is as wide as its
        // content, which can depend on the block size of the item.
        let intrinsic = if child_style.display.is_table_wrapper() {
            let sizes = crate::table::fit_content_inline_sizes(doc, child_id);
            (sizes.min, sizes.max)
        } else if let Some(sizes) = super::ratio::holder_sizes(doc, child_id, area) {
            sizes
        } else if !child_style.writing_mode.is_horizontal() {
            super::vertical_sizes::vertical_inline_sizes(doc, child_id)
        } else if doc.node(child_id).replaced.is_some()
            && !available_block.is_indefinite()
            && (stretch_block || !child_logical.sizes.block_size.is_auto())
        {
            let sizes =
                crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_block_size_with_layout(
                    doc,
                    child_id,
                    available_block,
                    percentage_inline,
                );
            (sizes.min, sizes.max)
        } else {
            let sizes =
                crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout(doc, child_id);
            (sizes.min, sizes.max)
        };
        // A replaced item with a natural ratio alone fills its area (CSS 2.2,
        // section 10.3.2), although its intrinsic contributions are zero.
        let ratio_only = doc.node(child_id).replaced.is_some_and(|content| {
            content.intrinsic_ratio.is_some()
                && content.intrinsic_width.is_none()
                && content.intrinsic_height.is_none()
        });
        if !ratio_only {
            available_inline = crate::intrinsic_sizing::shrink_to_fit_inline_size(
                intrinsic.0,
                intrinsic.1,
                available_inline,
            );
        }
    }
    let subgridded = subgrid.is_some_and(|subgrid| subgrid.columns.is_some());
    if from_ratio.is_none()
        && (stretch_inline || auto_inline_fit)
        && !subgridded
        && doc.node(child_id).tag != ElementTag::Text
    {
        available_inline = constrained_item_size(
            doc,
            child_id,
            parent_space.writing_direction,
            true,
            available_inline,
            percentage_inline,
            percentage_inline,
        );
    }
    let child_direction = child_style
        .direction
        .writing_direction(child_style.writing_mode);
    let orthogonal =
        child_direction.is_horizontal() != parent_space.writing_direction.is_horizontal();
    let mut child_space = ConstraintSpace::for_block_child_from_parent(
        parent_space,
        available_inline,
        available_block,
        percentage_inline,
        percentage_block,
        true,
        child_direction,
    );
    child_space.subgrid = subgrid.map(|subgrid| (child_id, subgrid.clone()));
    if stretch_inline {
        if orthogonal {
            child_space.stretch_block_size = true;
            child_space.is_fixed_block_size = true;
        } else {
            child_space.stretch_inline_size = true;
            child_space.is_fixed_inline_size = true;
        }
    } else if auto_inline_fit {
        if orthogonal {
            child_space.is_fixed_block_size = true;
        } else {
            child_space.is_fixed_inline_size = true;
        }
    }
    if stretch_block {
        if orthogonal {
            child_space.stretch_inline_size = true;
            child_space.is_fixed_inline_size = true;
        } else {
            child_space.stretch_block_size = true;
            child_space.is_fixed_block_size = true;
        }
    }
    if doc.node(child_id).tag == ElementTag::Text {
        layout_grid_text(doc, child_id, &child_space)
    } else {
        block_layout_with_layout(doc, child_id, &child_space)
    }
}

/// Lay out a text node as the anonymous item it generates.
pub(super) fn layout_grid_text(
    doc: &dyn LayoutDocument,
    child_id: NodeId,
    child_space: &ConstraintSpace,
) -> Fragment {
    // Text directly exposed to a Grid container generates an anonymous
    // grid item whose contents establish an inline formatting context.
    // Laying out the Text node as a block would retain its advance for
    // track sizing but produce an empty, zero-height paint fragment.
    let mut fragment = crate::inline::algorithm::inline_layout_for_children_with_layout(
        doc,
        child_id,
        &[child_id],
        child_space,
    );
    if !child_space.writing_direction.is_horizontal() {
        let logical_size = LogicalSize::new(fragment.size.width, fragment.size.height);
        let physical_size = WritingModeConverter::new(
            child_space.writing_direction,
            PhysicalSize::new(LayoutUnit::zero(), LayoutUnit::zero()),
        )
        .to_physical_size(logical_size);
        for child in &mut fragment.children {
            crate::block::project_logical_child_to_physical(
                child,
                child_space.writing_direction,
                physical_size,
            );
        }
        fragment.size = physical_size;
    }
    fragment
}

/// The definite content-box sizes that `[size, min-size, max-size]` give the
/// grid container in one axis. `border_padding` includes the scrollbars, which
/// a content-box size also gives up.
pub(super) fn definite_sizes(
    sizes: [&Length; 3],
    percentage_base: LayoutUnit,
    border_padding: LayoutUnit,
    scrollbars: LayoutUnit,
    box_sizing: BoxSizing,
) -> RepeatSpace {
    let content_size = |length: &Length| {
        let size = resolve_length(length, percentage_base, INDEFINITE_SIZE, INDEFINITE_SIZE);
        let outside = if box_sizing == BoxSizing::BorderBox {
            border_padding
        } else {
            scrollbars
        };
        (!size.is_indefinite()).then(|| (size - outside).clamp_negative_to_zero())
    };
    RepeatSpace {
        available: content_size(sizes[0]).unwrap_or(INDEFINITE_SIZE),
        minimum: content_size(sizes[1]),
        maximum: content_size(sizes[2]),
    }
}

/// The border-box size of an item that would be `size` in one axis of the grid,
/// within its minimum and maximum sizes. Percentages in these resolve against
/// the grid area in that axis, `area`, and percentages in the padding against
/// its inline size.
pub(super) fn constrained_item_size(
    doc: &dyn LayoutDocument,
    node: NodeId,
    writing_direction: div_geometry::WritingDirectionMode,
    columns: bool,
    size: LayoutUnit,
    area: LayoutUnit,
    area_inline: LayoutUnit,
) -> LayoutUnit {
    let style = &doc.node(node).style;
    let border = resolve_border(style).to_logical(writing_direction);
    let padding = resolve_padding(style, area_inline).to_logical(writing_direction);
    let border_padding = if columns {
        border.inline_sum() + padding.inline_sum()
    } else {
        border.block_sum() + padding.block_sum()
    };
    let (minimum, maximum) = if columns == writing_direction.is_horizontal() {
        (&style.min_width, &style.max_width)
    } else {
        (&style.min_height, &style.max_height)
    };
    let limits = definite_sizes(
        [&Length::auto(), minimum, maximum],
        area,
        border_padding,
        LayoutUnit::zero(),
        style.box_sizing,
    );
    let sizes_content = |limit: &Length| limit.is_content_or_intrinsic();
    let is_inline_axis =
        (columns == writing_direction.is_horizontal()) == style.writing_mode.is_horizontal();
    let content = (is_inline_axis && (sizes_content(minimum) || sizes_content(maximum)))
        .then(|| super::vertical_sizes::content_sizes(doc, node));
    // A limit as a border-box size, if it is a size from the content.
    let from_content = |limit: &Length| {
        let (min, max) = content.filter(|_| sizes_content(limit))?;
        Some(match limit.length_type() {
            LengthType::MinContent => min,
            LengthType::MaxContent => max,
            _ => max.min_of(min.max_of(size)),
        })
    };
    let size = limits
        .maximum
        .map(|maximum| maximum + border_padding)
        .or_else(|| from_content(maximum))
        .map_or(size, |maximum| size.min_of(maximum));
    limits
        .minimum
        .map(|minimum| minimum + border_padding)
        .or_else(|| from_content(minimum))
        .map_or(size, |minimum| size.max_of(minimum))
}

/// The content-box block size that a preferred aspect ratio gives a grid of
/// automatic block size.
pub(super) fn block_size_from_ratio(
    style: &div_style::ComputedStyle,
    inline_size: LayoutUnit,
    border_padding_inline: LayoutUnit,
    border_padding_block: LayoutUnit,
) -> Option<LayoutUnit> {
    let preferred = style.aspect_ratio.as_ref()?;
    let (width, height) = preferred.ratio;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let horizontal = crate::ResolvedLogicalBox::from_style(style)
        .writing_direction
        .is_horizontal();
    let scale = |inline_size: LayoutUnit| {
        LayoutUnit::from_f32(if horizontal {
            inline_size.to_f32() * height / width
        } else {
            inline_size.to_f32() * width / height
        })
    };
    let size = if style.box_sizing == BoxSizing::BorderBox && !preferred.auto_flag {
        scale(inline_size) - border_padding_block
    } else {
        scale((inline_size - border_padding_inline).clamp_negative_to_zero())
    };
    Some(size.clamp_negative_to_zero())
}

pub(super) fn clamp_container_axis(
    size: LayoutUnit,
    min: &Length,
    max: &Length,
    percentage_base: LayoutUnit,
    border_padding: LayoutUnit,
    box_sizing: BoxSizing,
) -> LayoutUnit {
    let resolve_bound = |length: &Length, none: LayoutUnit| {
        let raw = resolve_length(length, percentage_base, LayoutUnit::zero(), none);
        if box_sizing == BoxSizing::BorderBox {
            raw
        } else {
            raw + border_padding
        }
    };
    let min = if min.is_auto() || min.is_content_or_intrinsic() {
        LayoutUnit::zero()
    } else {
        resolve_bound(min, LayoutUnit::zero())
    };
    let max = if max.is_none()
        || max.is_content_or_intrinsic()
        || crate::length_resolver::max_size_is_indefinite(max, percentage_base)
    {
        LayoutUnit::max()
    } else {
        resolve_bound(max, LayoutUnit::max())
    }
    // CSS Sizing resolves an over-constrained min/max pair by letting the
    // minimum win. Applying the maximum after the minimum without this
    // normalization incorrectly shrinks `min-width: 200px; max-width: 150px`
    // Grid containers back to 150px.
    .max_of(min);
    size.max_of(min).min_of(max)
}

pub(super) fn resolve_container_inline_size(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    style: &div_style::ComputedStyle,
    space: &ConstraintSpace,
    border_padding: LayoutUnit,
) -> LayoutUnit {
    let logical = crate::ResolvedLogicalBox::from_style(style);
    let preferred = logical.sizes.inline_size;
    let mut size = if space.is_fixed_inline_size || space.stretch_inline_size {
        space.available_inline_size
    } else if preferred.is_auto()
        && !logical.sizes.block_size.is_auto()
        && !logical.sizes.block_size.is_content_or_intrinsic()
        && style
            .aspect_ratio
            .as_ref()
            .is_some_and(|ratio| ratio.ratio.0 > 0.0 && ratio.ratio.1 > 0.0)
    {
        let raw_block = resolve_length(
            logical.sizes.block_size,
            space.percentage_resolution_block_size,
            INDEFINITE_SIZE,
            INDEFINITE_SIZE,
        );
        let content_block = if style.box_sizing == BoxSizing::BorderBox {
            (raw_block
                - resolve_border(style)
                    .to_logical(logical.writing_direction)
                    .block_sum()
                - resolve_padding(style, space.percentage_resolution_inline_size)
                    .to_logical(logical.writing_direction)
                    .block_sum())
            .clamp_negative_to_zero()
        } else {
            raw_block
        };
        let ratio = style.aspect_ratio.as_ref().unwrap().ratio;
        let content_inline = if logical.writing_direction.is_horizontal() {
            LayoutUnit::from_f32(content_block.to_f32() * ratio.0 / ratio.1)
        } else {
            LayoutUnit::from_f32(content_block.to_f32() * ratio.1 / ratio.0)
        };
        content_inline + border_padding
    } else if preferred.is_content_or_intrinsic()
        || (style.display == Display::InlineGrid && preferred.is_auto())
    {
        let (min, max) = if let Some(fallback) = crate::containment::logical_inline_fallback(style)
        {
            let direction = logical.writing_direction;
            let gutters = crate::scrollbars::for_node(space, node_id)
                .map_or(crate::scrollbars::intrinsic_insets(doc, node_id), |bars| {
                    bars.insets
                })
                .to_logical(direction);
            let contained = fallback + border_padding + gutters.inline_sum();
            (contained, contained)
        } else {
            let intrinsic = crate::scrollbars::intrinsic_sizes_for_layout(
                doc,
                node_id,
                space,
                compute_grid_intrinsic_sizes_with_layout(doc, node_id),
            );
            // Intrinsic sizes count percentage padding as zero.
            let padding = logical_inline_edges(style, space.percentage_resolution_inline_size)
                - logical_inline_edges(style, LayoutUnit::zero());
            (
                intrinsic.min_content_inline_size + padding,
                intrinsic.max_content_inline_size + padding,
            )
        };
        match preferred.length_type() {
            LengthType::MinContent => min,
            LengthType::MaxContent => max,
            _ => max.min_of(space.available_inline_size.max_of(min)),
        }
    } else if preferred.is_auto() {
        if space.available_inline_size.is_indefinite() {
            crate::scrollbars::intrinsic_sizes_for_layout(
                doc,
                node_id,
                space,
                compute_grid_intrinsic_sizes_with_layout(doc, node_id),
            )
            .max_content_inline_size
        } else {
            space.available_inline_size
        }
    } else {
        let raw = resolve_length(
            preferred,
            space.percentage_resolution_inline_size,
            space.available_inline_size,
            space.available_inline_size,
        );
        if style.box_sizing == BoxSizing::BorderBox {
            raw
        } else {
            raw + border_padding
        }
    };
    size = clamp_container_axis(
        size,
        logical.sizes.min_inline_size,
        logical.sizes.max_inline_size,
        space.percentage_resolution_inline_size,
        border_padding,
        style.box_sizing,
    );
    size.max_of(border_padding)
}

/// The container's inline border and padding, with percentages of `base`.
fn logical_inline_edges(style: &div_style::ComputedStyle, base: LayoutUnit) -> LayoutUnit {
    let direction = style.direction.writing_direction(style.writing_mode);
    resolve_border(style).to_logical(direction).inline_sum()
        + resolve_padding(style, base)
            .to_logical(direction)
            .inline_sum()
}

pub(super) fn resolve_container_block_size(
    style: &div_style::ComputedStyle,
    space: &ConstraintSpace,
    intrinsic: LayoutUnit,
    border_padding: LayoutUnit,
    inline_size: LayoutUnit,
    border_padding_inline: LayoutUnit,
) -> LayoutUnit {
    let logical = crate::ResolvedLogicalBox::from_style(style);
    let preferred = logical.sizes.block_size;
    let mut size = if space.is_fixed_block_size || space.stretch_block_size {
        space.available_block_size
    } else if preferred.is_auto() || preferred.is_content_or_intrinsic() {
        block_size_from_ratio(style, inline_size, border_padding_inline, border_padding)
            .map_or(intrinsic, |size| intrinsic.max_of(size + border_padding))
    } else {
        let raw = resolve_length(
            preferred,
            space.percentage_resolution_block_size,
            intrinsic,
            intrinsic,
        );
        if style.box_sizing == BoxSizing::BorderBox {
            raw
        } else {
            raw + border_padding
        }
    };
    // In the block axis, min-content and max-content both resolve to the
    // Grid container's max-content block size (the sum of its row tracks).
    // Apply those intrinsic constraints before the ordinary fixed-length
    // clamp below.
    if logical.sizes.min_block_size.is_content_or_intrinsic() {
        size = size.max_of(intrinsic);
    }
    if logical.sizes.max_block_size.is_content_or_intrinsic() {
        size = size.min_of(intrinsic);
    }
    size = clamp_container_axis(
        size,
        logical.sizes.min_block_size,
        logical.sizes.max_block_size,
        space.percentage_resolution_block_size,
        border_padding,
        style.box_sizing,
    );
    size.max_of(border_padding)
}

pub(super) fn overflow_from_children(doc: &dyn LayoutDocument, fragment: &mut Fragment) {
    let border_box = PhysicalRect::new(PhysicalOffset::zero(), fragment.size);
    let mut overflow = border_box;
    for child in &fragment.children {
        overflow = overflow.unite(&PhysicalRect::new(child.offset, child.size));
        if !child.has_overflow_clip {
            if let Some(child_overflow) = child.overflow_rect {
                overflow = overflow.unite(&PhysicalRect::new(
                    PhysicalOffset::new(
                        child.offset.left + child_overflow.offset.left,
                        child.offset.top + child_overflow.offset.top,
                    ),
                    child_overflow.size,
                ));
            }
        }
    }
    if overflow != border_box {
        fragment.overflow_rect = Some(overflow);
    }
    fragment.has_overflow_clip = crate::scroll_area::has_overflow_clip(doc, fragment.node_id);
}

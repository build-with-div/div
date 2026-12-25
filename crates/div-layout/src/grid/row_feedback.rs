//! The second look at the columns once the rows are known: CSS Grid 2,
//! section 12.1, step 3. An item whose contents take their width from its
//! height, through a preferred ratio, asks for another width by then.

use std::collections::HashMap;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, MinMaxSizes};
use div_style::{BoxSizing, ComputedStyle, ItemPosition};

use super::alignment::{resolved_self_alignment, TrackPositions};
use super::placement::GridItem;
use crate::block::{resolve_border, resolve_margins, resolve_padding};
use crate::intrinsic_sizing::{
    compute_intrinsic_inline_sizes_with_block_size_with_layout, IntrinsicSizes,
};
use crate::layout_context::LayoutDocument;

/// The items' contributions with the heights that the rows gave them, or
/// `None` if none has changed.
pub(super) fn contributions_with_rows(
    doc: &dyn LayoutDocument,
    container: &ComputedStyle,
    items: &[GridItem],
    rows: &TrackPositions,
    content_inline: LayoutUnit,
    before: &HashMap<NodeId, IntrinsicSizes>,
) -> Option<HashMap<NodeId, IntrinsicSizes>> {
    let mut changed: Option<HashMap<_, _>> = None;
    for item in items {
        let style = &doc.node(item.node_id).style;
        let Some(first) = before.get(&item.node_id) else {
            continue;
        };
        if !style.writing_mode.is_horizontal()
            || !style.width.is_auto()
            || !has_ratio_from_height(doc, item.node_id)
        {
            continue;
        }
        let area = rows.area(item.row_start, item.row_span).1;
        let Some(height) = used_height(container, style, area, content_inline) else {
            continue;
        };
        let margins = resolve_margins(style, LayoutUnit::zero()).inline_sum();
        let sizes = compute_intrinsic_inline_sizes_with_block_size_with_layout(
            doc,
            item.node_id,
            height,
            content_inline,
        );
        let sizes = MinMaxSizes::new(sizes.min + margins, sizes.max + margins);
        if (sizes.min, sizes.max) == (first.min_content_inline_size, first.max_content_inline_size)
        {
            continue;
        }
        changed.get_or_insert_with(|| before.clone()).insert(
            item.node_id,
            IntrinsicSizes {
                min_content_inline_size: sizes.min,
                max_content_inline_size: sizes.max,
                ..*first
            },
        );
    }
    changed
}

/// The border-box height of an item in its rows if they or a length decide it.
fn used_height(
    container: &ComputedStyle,
    style: &ComputedStyle,
    area: LayoutUnit,
    content_inline: LayoutUnit,
) -> Option<LayoutUnit> {
    if style.height.is_auto() {
        let align = resolved_self_alignment(style.align_self, container.align_items, false);
        let has_auto_margin = style.margin_top.is_auto() || style.margin_bottom.is_auto();
        let margins = resolve_margins(style, content_inline).block_sum();
        return (align == ItemPosition::Stretch && !has_auto_margin)
            .then(|| (area - margins).clamp_negative_to_zero());
    }
    if style.height.is_content_or_intrinsic() || style.height.is_stretch() {
        return None;
    }
    let edges =
        resolve_border(style).block_sum() + resolve_padding(style, content_inline).block_sum();
    let height = crate::resolve_length(&style.height, area, area, area);
    Some(if style.box_sizing == BoxSizing::BorderBox {
        height.max_of(edges)
    } else {
        height + edges
    })
}

/// Whether a descendant with a preferred ratio gets its height from the box
/// through percentages.
fn has_ratio_from_height(doc: &dyn LayoutDocument, node_id: NodeId) -> bool {
    doc.children(node_id).any(|child_id| {
        let style = &doc.node(child_id).style;
        style.height.is_percent()
            && !style.position.is_absolutely_positioned()
            && (style.aspect_ratio.is_some() || has_ratio_from_height(doc, child_id))
    })
}

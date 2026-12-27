//! Boxes in a line that take their inline size from their container.

use std::borrow::Cow;

use super::items::InlineItemType;
use super::items_builder::InlineItemsData;
use crate::block::{resolve_border, resolve_margins, resolve_padding};
use crate::layout_context::LayoutDocument;
use crate::natural_sizes::{filling_box, fills_its_container};
use crate::ConstraintSpace;

/// Give the boxes with only a ratio the width they have in this container
/// (CSS 2.2, section 10.3.2; `inline-svg-sizes-v1`), and those that stretch
/// what their margins leave of it (CSS Sizing 4, section 6.1;
/// `marquee-box-v1`). The items themselves hold what they contribute to a
/// container that shrinks to them.
pub(super) fn fill_line<'a>(
    doc: &dyn LayoutDocument,
    mut data: Cow<'a, InlineItemsData>,
    space: &ConstraintSpace,
) -> Cow<'a, InlineItemsData> {
    let container = space.percentage_resolution_inline_size;
    if container.is_indefinite() {
        return data;
    }
    let horizontal = space.writing_direction.is_horizontal();
    let filled: Vec<_> = data
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.item_type == InlineItemType::AtomicInline)
        .filter_map(|(index, item)| {
            let node = doc.node(item.node_id);
            let own_size = if horizontal {
                &node.style.width
            } else {
                &node.style.height
            };
            let size = if fills_its_container(doc, item.node_id) {
                let block = space.percentage_resolution_block_size;
                let laid_out = filling_box(doc, item.node_id, container, block);
                let edges = laid_out.border + laid_out.padding;
                if horizontal {
                    laid_out.size.width - edges.inline_sum()
                } else {
                    laid_out.size.height - edges.block_sum()
                }
            } else if own_size.is_stretch() && node.replaced.is_none() {
                let edges = resolve_margins(&node.style, container)
                    + resolve_border(&node.style)
                    + resolve_padding(&node.style, container);
                container
                    - if horizontal {
                        edges.inline_sum()
                    } else {
                        edges.block_sum()
                    }
            } else {
                return None;
            };
            Some((index, size.to_f32().max(0.0)))
        })
        .collect();
    for (index, size) in filled {
        data.to_mut().items[index].intrinsic_inline_size = Some((size, size));
    }
    data
}

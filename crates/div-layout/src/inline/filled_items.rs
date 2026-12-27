//! Replaced boxes in a line that take their width from their container.

use std::borrow::Cow;

use super::items::InlineItemType;
use super::items_builder::InlineItemsData;
use crate::layout_context::LayoutDocument;
use crate::natural_sizes::{filling_box, fills_its_container};
use crate::ConstraintSpace;

/// Give the boxes with only a ratio the width they have in this container
/// (CSS 2.2, section 10.3.2; `inline-svg-sizes-v1`). The items themselves hold
/// what they contribute to a container that shrinks to them, which is nothing.
pub(super) fn fill_line<'a>(
    doc: &dyn LayoutDocument,
    mut data: Cow<'a, InlineItemsData>,
    space: &ConstraintSpace,
) -> Cow<'a, InlineItemsData> {
    let container = space.percentage_resolution_inline_size;
    if container.is_indefinite() {
        return data;
    }
    let filling: Vec<usize> = data
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.item_type == InlineItemType::AtomicInline
                && fills_its_container(doc, item.node_id)
        })
        .map(|(index, _)| index)
        .collect();
    for index in filling {
        let node = data.items[index].node_id;
        let laid_out = filling_box(doc, node, container, space.percentage_resolution_block_size);
        let edges = laid_out.border + laid_out.padding;
        let size = if space.writing_direction.is_horizontal() {
            laid_out.size.width - edges.inline_sum()
        } else {
            laid_out.size.height - edges.block_sum()
        }
        .to_f32()
        .max(0.0);
        data.to_mut().items[index].intrinsic_inline_size = Some((size, size));
    }
    data
}

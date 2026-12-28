use crate::{Fragment, FragmentBoxGeometry};
use div_geometry::{
    BoxStrut, LayoutUnit, LogicalBoxStrut, LogicalOffset, LogicalRect, LogicalSize, PhysicalSize,
    WritingDirectionMode, WritingModeConverter,
};

mod stitched_size;
pub(crate) use stitched_size::{populate, record_piece, record_subslice};

/// Retain the completed source before a multicol owner changes its size or
/// projects descendants into continuation-local coordinates. The source tree
/// here is in the fragmenting context's logical `(inline, block)` storage.
pub(crate) fn capture_source(fragment: &mut Fragment, direction: WritingDirectionMode) {
    if fragment.owns_layout_box()
        && !fragment.is_inline_box_fragment
        && fragment.box_geometry.is_none()
    {
        let rect = fragment.border_box_rect();
        let source_size = WritingModeConverter::new(direction, PhysicalSize::zero())
            .to_physical_size(LogicalSize::new(rect.width(), rect.height()));
        let source_fragment_size = WritingModeConverter::new(direction, PhysicalSize::zero())
            .to_physical_size(LogicalSize::new(fragment.size.width, fragment.size.height));
        let source_border_box_rect = WritingModeConverter::new(direction, source_fragment_size)
            .to_physical_rect(LogicalRect::new(
                LogicalOffset::new(rect.x(), rect.y()),
                LogicalSize::new(rect.width(), rect.height()),
            ));
        let physical_edges = |edges: BoxStrut| {
            LogicalBoxStrut::new(edges.left, edges.right, edges.top, edges.bottom)
                .to_physical(direction)
        };
        // Collapsed borders are already retained in their real physical table
        // writing direction; ordinary block/multicol working edges are logical.
        let source_border = if fragment.collapsed_table_border_data.is_some() {
            crate::ScrollArea::source_border(fragment)
        } else {
            physical_edges(crate::ScrollArea::source_border(fragment))
        };
        let source_padding = physical_edges(crate::ScrollArea::source_padding(fragment));
        fragment.box_geometry = Some(FragmentBoxGeometry {
            source_size,
            source_fragment_size,
            source_border_box_rect,
            source_border,
            source_padding,
            stitched_size: source_size,
            writing_direction: direction,
            inline_size: rect.width(),
            block_size: rect.height(),
            consumed_block_size: LayoutUnit::zero(),
            has_next: false,
            is_repeated: false,
            continuation_record: false,
        });
    }
    for child in &mut fragment.children {
        // Promoted/positioned descendants retain physical geometry and are
        // fragmented by their separate layout owner.
        if child.positioned_fragmentation.is_none() {
            capture_source(child, direction);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};
    #[test]
    fn source_principal_origin_and_wrapper_survive_a_real_subslice() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let lu = LayoutUnit::from_i32;
        let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(120), lu(90)));
        fragment.principal_box_rect = Some(div_geometry::PhysicalRect::new(
            div_geometry::PhysicalOffset::new(lu(10), lu(12)),
            PhysicalSize::new(lu(100), lu(68)),
        ));
        let direction = WritingDirectionMode::new(true, false, false, false);
        capture_source(&mut fragment, direction);
        let source = fragment.box_geometry.unwrap();
        fragment.size.height = lu(50);
        fragment.principal_box_rect.as_mut().unwrap().size.height = lu(38);
        record_subslice(&mut fragment, lu(0), true);
        let piece = fragment.box_geometry.unwrap();
        assert_eq!(
            piece.source_fragment_size,
            PhysicalSize::new(lu(120), lu(90))
        );
        assert_eq!(piece.source_border_box_rect, source.source_border_box_rect);
        assert_eq!(piece.source_border_box_rect.y(), lu(12));
        assert_eq!(piece.source_border_box_rect.height(), lu(68));
        assert_eq!(piece.block_size, lu(38));
        assert!(piece.has_next);
    }

    #[test]
    fn unsliced_edges_keep_their_source_writing_direction_after_decoration_removal() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let lu = LayoutUnit::from_i32;
        let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(200)));
        fragment.border = BoxStrut::new(lu(2), lu(7), lu(4), lu(3));
        fragment.padding = BoxStrut::new(lu(6), lu(9), lu(8), lu(5));
        capture_source(
            &mut fragment,
            WritingDirectionMode::new(false, false, false, false),
        );
        fragment.border.bottom = lu(0);
        fragment.padding.bottom = lu(0);
        let data = fragment.box_geometry.unwrap();
        assert_eq!(data.source_size, PhysicalSize::new(lu(200), lu(100)));
        assert_eq!(
            data.source_border,
            BoxStrut::new(lu(3), lu(4), lu(7), lu(2))
        );
        assert_eq!(
            data.source_padding,
            BoxStrut::new(lu(5), lu(8), lu(9), lu(6))
        );
    }
}

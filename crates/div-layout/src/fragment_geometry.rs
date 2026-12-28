//! Layout-owned principal-box size across fragmentainers.
//!
//! Chromium147 LayoutBox::ComputeSize uses the first inline size and each
//! continuation's preceding consumed block size. Repeated and overflow-only
//! continuations stop at the generating box's block end; decoration policy
//! does not supply this geometry.

use crate::fragment_changes::FragmentChanges;
use crate::{Fragment, FragmentBoxGeometry};
use div_dom::NodeId;
use div_geometry::{
    BoxStrut, LayoutUnit, LogicalBoxStrut, LogicalOffset, LogicalRect, LogicalSize, PhysicalSize,
    WritingDirectionMode, WritingModeConverter,
};
use std::collections::HashMap;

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

/// Record the real principal-box part without consulting paint-side first/last
/// flags. Clone decoration can retain both borders on every fragment.
pub(crate) fn record_piece(
    fragment: &mut Fragment,
    direction: WritingDirectionMode,
    consumed: LayoutUnit,
    block_size: LayoutUnit,
    has_next: bool,
) {
    if !fragment.owns_layout_box() || fragment.is_inline_box_fragment {
        return;
    }
    capture_source(fragment, direction);
    let rect = fragment.border_box_rect();
    if let Some(geometry) = fragment.box_geometry.as_mut() {
        geometry.writing_direction = direction;
        geometry.inline_size = rect.width();
        geometry.block_size = block_size;
        geometry.consumed_block_size = consumed;
        geometry.has_next = has_next;
        geometry.continuation_record = true;
    }
}

/// A descendant materialized from an already-owned continuation advances in
/// that node's retained source coordinates, rather than the parent's paint
/// translation or a decoration slice's coordinate system.
pub(crate) fn record_subslice(fragment: &mut Fragment, consumed: LayoutUnit, has_next: bool) {
    if let Some(previous) = fragment.box_geometry {
        let before = if previous.continuation_record {
            previous.consumed_block_size
        } else {
            LayoutUnit::zero()
        };
        let size = fragment.border_box_rect().height();
        record_piece(
            fragment,
            previous.writing_direction,
            before + consumed,
            size,
            has_next,
        );
    }
}

/// A box: its node, and whether it is an anonymous one inside the node's own.
type BoxKey = (NodeId, bool);

fn box_key(fragment: &Fragment) -> BoxKey {
    (fragment.node_id, fragment.anonymous_layout_box.is_some())
}

/// The geometry of the fragments of each box in a tree. Nearly every box has
/// one fragment, which is found by its node's number.
#[derive(Default)]
struct BoxPieces<'a> {
    whole: Vec<[Option<&'a FragmentBoxGeometry>; 2]>,
    /// All fragments of the boxes that have several, in tree order.
    split: HashMap<BoxKey, Vec<FragmentBoxGeometry>>,
}

impl<'a> BoxPieces<'a> {
    fn collect(&mut self, fragment: &'a Fragment) {
        if fragment.owns_layout_box() && !fragment.is_inline_box_fragment {
            if let Some(geometry) = &fragment.box_geometry {
                self.add(box_key(fragment), geometry);
            }
        }
        for child in &fragment.children {
            self.collect(child);
        }
    }

    fn add(&mut self, key: BoxKey, geometry: &'a FragmentBoxGeometry) {
        let (node, anonymous) = key;
        if node.is_none() {
            self.split.entry(key).or_default().push(*geometry);
            return;
        }
        if self.whole.len() <= node.index() {
            self.whole.resize(node.index() + 1, [None; 2]);
        }
        match &mut self.whole[node.index()][usize::from(anonymous)] {
            Some(first) => self
                .split
                .entry(key)
                .or_insert_with(|| vec![**first])
                .push(*geometry),
            free => *free = Some(geometry),
        }
    }

    /// Puts the pieces of each split box in their order.
    fn sort(&mut self) {
        for records in self.split.values_mut() {
            if records.iter().any(|record| record.continuation_record) {
                records.retain(|record| record.continuation_record);
            }
            records.sort_by_key(|record| record.consumed_block_size.raw());
        }
    }

    /// The size of a whole box, over all its fragments.
    fn size(&self, key: BoxKey) -> Option<PhysicalSize> {
        let (node, anonymous) = key;
        let split = (!self.split.is_empty()).then(|| self.split.get(&key));
        if let Some(records) = split.flatten() {
            return Some(stitched_size(records));
        }
        if node.is_none() {
            return None;
        }
        let whole = self.whole.get(node.index())?[usize::from(anonymous)]?;
        Some(stitched_size(std::slice::from_ref(whole)))
    }
}

fn stitched_size(records: &[FragmentBoxGeometry]) -> PhysicalSize {
    let first = records[0];
    let mut block = first.block_size;
    for record in records {
        block = record.consumed_block_size + record.block_size;
        if !record.has_next || record.is_repeated {
            break;
        }
    }
    WritingModeConverter::new(first.writing_direction, PhysicalSize::zero())
        .to_physical_size(LogicalSize::new(first.inline_size, block))
}

/// Finalize once after physical placement. This changes retained metadata only;
/// it does not resize, translate, clip, decorate or reorder a fragment.
pub(crate) fn populate(root: &mut Fragment) {
    let mut pieces = BoxPieces::default();
    pieces.collect(root);
    pieces.sort();
    let published = FragmentChanges::find(root, |fragment| {
        let geometry = fragment
            .box_geometry
            .filter(|_| fragment.owns_layout_box())?;
        let size = pieces.size(box_key(fragment))?;
        (geometry.stitched_size != size).then_some(size)
    });
    drop(pieces);
    published.apply(root, |fragment, size| {
        if let Some(geometry) = fragment.box_geometry.as_mut() {
            geometry.stitched_size = size;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};

    /// Pieces stand in the tree in any order, among boxes with one fragment.
    #[test]
    fn every_piece_of_a_split_box_has_the_size_of_the_whole_box() {
        let mut doc = Document::new();
        let [root, split, single] = [(); 3].map(|()| doc.create_node(ElementTag::Div));
        let lu = LayoutUnit::from_i32;
        let direction = WritingDirectionMode::horizontal_ltr();
        let mut tree = Fragment::new_box(root, PhysicalSize::new(lu(100), lu(300)));
        capture_source(&mut tree, direction);
        let mut add = |node, height, consumed, has_next| {
            let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(80)));
            capture_source(&mut fragment, direction);
            if node == split {
                record_piece(&mut fragment, direction, lu(consumed), lu(height), has_next);
            }
            tree.children.push(fragment);
        };
        add(split, 30, 50, false);
        add(single, 80, 0, false);
        add(split, 50, 0, true);
        populate(&mut tree);
        let height = |fragment: &Fragment| fragment.box_geometry.unwrap().stitched_size.height;
        assert_eq!(height(&tree), lu(300));
        let heights: Vec<_> = tree.children.iter().map(height).collect();
        assert_eq!(heights, [lu(80), lu(80), lu(80)]);

        // The split box shrinks to one piece, and the other one grows.
        tree.children.remove(0);
        let last = &mut tree.children[1];
        last.box_geometry = None;
        capture_source(last, direction);
        record_piece(last, direction, lu(0), lu(20), false);
        tree.children[0].box_geometry.as_mut().unwrap().block_size = lu(95);
        populate(&mut tree);
        let heights: Vec<_> = tree.children.iter().map(height).collect();
        assert_eq!(heights, [lu(95), lu(20)]);
    }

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

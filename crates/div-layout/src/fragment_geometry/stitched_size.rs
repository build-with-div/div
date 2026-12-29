//! The size of a box broken across fragmentainers, joined back into one box.
//!
//! A multi-column container, a page or a nested fragmentation context can
//! split one box into several box fragments (CSS Fragmentation 3, §2). Layout
//! notes on each fragment ("piece") how much of the box's block size the
//! earlier pieces took, how big this piece is and whether the box goes on
//! (§5.3, splitting boxes). Once the whole document is placed, [`populate`]
//! joins each box's pieces back together, as §5.4.1 does for
//! `box-decoration-break: slice` (the pieces laid end to end along the block
//! axis, as one box), and publishes the result on every piece as
//! `stitched_size`: the box's size as one unbroken box, in physical axes.
//!
//! The pinned Chrome 147 recording
//! `tests/fidelity/fixtures/fragmented-box-size-v1/chromium-linux.json`
//! fixes what that size is. Its client sizes for a broken box are the first
//! piece's inline size and the sum of the pieces' block sizes, including the
//! borders and padding a `clone` piece repeats and the space a fixed height
//! keeps after its content has broken.

use std::collections::HashMap;

use crate::fragment_changes::FragmentChanges;
use crate::{Fragment, FragmentBoxGeometry, FragmentTablePart};
use div_dom::NodeId;
use div_geometry::{
    LayoutUnit, LogicalSize, PhysicalSize, WritingDirectionMode, WritingModeConverter,
};

/// Records one piece of a box that a fragmentation context has broken.
///
/// `direction` is the writing direction of the fragmentation context; the
/// sizes are logical in it, because a fragmentation context has a single
/// block flow direction (CSS Fragmentation 3, §2). `consumed` is the block
/// size the earlier pieces of the box took, `block_size` is this piece's
/// block size and `has_next` says whether the box continues in a later
/// fragmentainer (§5.3). The piece's inline size is its border box's.
///
/// Only fragments that own a layout box are recorded; inline box fragments
/// are broken across lines, which CSS Fragmentation 3 leaves to inline
/// layout (§2), and are left alone. A fragment without a record first gets
/// its own unbroken source record; its descendants are not touched. The
/// published `stitched_size` is left as it is until [`populate`] runs.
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
    if fragment.box_geometry.is_none() {
        capture_own_source(fragment, direction);
    }
    let inline_size = fragment.border_box_rect().width();
    if let Some(record) = fragment.box_geometry.as_mut() {
        record.writing_direction = direction;
        record.inline_size = inline_size;
        record.block_size = block_size;
        record.consumed_block_size = consumed;
        record.has_next = has_next;
        record.continuation_record = true;
    }
}

/// Records that a fragment holding a piece record has been cut again: an
/// outer fragmentation context split a piece that an inner one produced
/// (CSS Fragmentation 3, §2.2, nested fragmentation flows).
///
/// `consumed` is measured from the start of the existing piece, so the new
/// piece starts that far into the box after where the existing piece started
/// (§5.3). Its block size is the fragment's border-box block size now. The
/// box goes on after the new piece when the caller says so, and also whenever
/// it went on after the existing piece, since the new piece is part of it.
/// The inline size and the writing direction stay those of the existing
/// record. A fragment without a record is left alone.
pub(crate) fn record_subslice(fragment: &mut Fragment, consumed: LayoutUnit, has_next: bool) {
    let block_size = fragment.border_box_rect().height();
    if let Some(record) = fragment.box_geometry.as_mut() {
        record.consumed_block_size = record.consumed_block_size + consumed;
        record.block_size = block_size;
        record.has_next = has_next || record.has_next;
        record.continuation_record = true;
    }
}

/// Publishes, on every fragment of every box that has piece records, the
/// box's size as one unbroken box (`stitched_size`, physical).
///
/// Called once on the root fragment after the whole document is placed. A box
/// is its node together with whether the fragment is an anonymous layout box,
/// so a node's anonymous wrapper and its principal box are joined separately.
/// A fragment without a node has nothing to be joined with and is its own box.
///
/// The rules:
/// - Only piece records (`continuation_record`) are joined. An unbroken
///   source record describes the box before it was broken, and a box with no
///   piece records already carries its unbroken size from its capture, so it
///   is left alone. A box with pieces publishes their size on all its
///   fragments, including one that still holds its source record.
/// - Pieces that only repeat (`is_repeated`, such as a repeated table header
///   or footer) add nothing. A box made only of such pieces is left alone.
/// - The inline size is the first piece's: the one that starts earliest in
///   the box, then the earliest in tree order (CSS Fragmentation 3, §5.4.1;
///   the oracle's `width` and `clientWidth`).
/// - The block size ends where the box's own border box ends: at the end of
///   the piece after which the box does not go on. Pieces that start at or
///   after that end only carry overflow (CSS Multi-column 1, §8) and do not
///   extend it. Without such a piece, the furthest piece end is used.
/// - Pieces measured along a different block axis than the box's first
///   recorded piece cannot be glued to it, since one fragmentation context has
///   one block flow direction (CSS Fragmentation 3, §2); they add nothing.
/// - The logical size maps to physical width and height through the writing
///   direction of the first recorded piece (CSS Writing Modes 4, §6).
///
/// Nothing else changes: no fragment is resized, moved, clipped or reordered.
/// A tree without piece records is left as it is; the lists of children
/// remember that they have none. Another one is walked twice, and only fragments whose size changes are
/// visited mutably. `FragmentChanges` copies and walks the path from the root
/// to each changed fragment, so the work is linear in the size of the tree
/// plus the lengths of the paths to the changed fragments.
pub(crate) fn populate(root: &mut Fragment) {
    if !crate::fragment_facts::has_pieces(root) {
        return;
    }
    let mut boxes: HashMap<BoxKey, Pieces> = HashMap::new();
    gather(root, &mut boxes);
    let changes = FragmentChanges::find(root, |fragment| {
        let record = fragment.box_geometry.as_ref()?;
        let size = match BoxKey::of(fragment) {
            Some(key) => boxes.get(&key)?.size(),
            None => owns_part(record).then(|| Pieces::new(record).size())?,
        };
        (size != record.stitched_size).then_some(size)
    });
    changes.apply(root, |fragment, size| {
        if let Some(record) = fragment.box_geometry.as_mut() {
            record.stitched_size = size;
        }
    });
}

/// Adds the piece record of `fragment` and of every fragment below it, in
/// tree order, to the box it belongs to.
fn gather(fragment: &Fragment, boxes: &mut HashMap<BoxKey, Pieces>) {
    if let (Some(key), Some(record)) = (BoxKey::of(fragment), fragment.box_geometry.as_ref()) {
        if owns_part(record) {
            boxes
                .entry(key)
                .and_modify(|pieces| pieces.add(record))
                .or_insert_with(|| Pieces::new(record));
        }
    }
    for child in fragment.children.iter() {
        gather(child, boxes);
    }
}

/// Gives `fragment` its unbroken source record without giving one to its
/// descendants, which belong to boxes this piece does not describe.
///
/// The capture reads a captioned table's border and padding from its grid
/// decoration child, where the table keeps its edges. So, while it runs, the
/// fragment holds copies of those children alone, in their order; the copies
/// are dropped afterwards and the real children come back untouched.
fn capture_own_source(fragment: &mut Fragment, direction: WritingDirectionMode) {
    let children = std::mem::take(&mut fragment.children);
    fragment.children = children
        .iter()
        .filter(|child| child.table_part == Some(FragmentTablePart::GridDecoration))
        .cloned()
        .collect();
    super::capture_source(fragment, direction);
    fragment.children = children;
}

/// The identity of a box across its fragments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BoxKey {
    node: NodeId,
    anonymous: bool,
}

impl BoxKey {
    /// The box `fragment` belongs to, or `None` when it has no node to share.
    fn of(fragment: &Fragment) -> Option<Self> {
        (!fragment.node_id.is_none()).then_some(Self {
            node: fragment.node_id,
            anonymous: fragment.anonymous_layout_box.is_some(),
        })
    }
}

/// Whether `record` describes a piece that owns part of its box: a piece
/// record (`continuation_record`) that is not only a repetition.
fn owns_part(record: &FragmentBoxGeometry) -> bool {
    record.continuation_record && !record.is_repeated
}

/// Logical extents gathered from records that share one block axis.
#[derive(Debug, Clone, Copy)]
struct Pieces {
    /// The writing direction of the first record, which the others must
    /// share the block axis of.
    direction: WritingDirectionMode,
    /// Where the earliest piece starts in the box, and its inline size.
    first_start: LayoutUnit,
    inline_size: LayoutUnit,
    /// The nearest end of a piece after which the box does not go on.
    own_end: Option<LayoutUnit>,
    /// The furthest end of any piece.
    reach: LayoutUnit,
}

impl Pieces {
    fn new(record: &FragmentBoxGeometry) -> Self {
        let end = record.consumed_block_size + record.block_size;
        Self {
            direction: record.writing_direction,
            first_start: record.consumed_block_size,
            inline_size: record.inline_size,
            own_end: (!record.has_next).then_some(end),
            reach: end,
        }
    }

    fn add(&mut self, record: &FragmentBoxGeometry) {
        if record.writing_direction.is_horizontal() != self.direction.is_horizontal() {
            return;
        }
        // Ties keep the earlier piece in tree order.
        if record.consumed_block_size < self.first_start {
            self.first_start = record.consumed_block_size;
            self.inline_size = record.inline_size;
        }
        let end = record.consumed_block_size + record.block_size;
        if !record.has_next {
            self.own_end = Some(self.own_end.map_or(end, |own| own.min_of(end)));
        }
        self.reach = self.reach.max_of(end);
    }

    fn size(self) -> PhysicalSize {
        let block_size = self.own_end.unwrap_or(self.reach).clamp_negative_to_zero();
        WritingModeConverter::new(self.direction, PhysicalSize::zero())
            .to_physical_size(LogicalSize::new(self.inline_size, block_size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnonymousLayoutBox, FragmentKind};
    use div_dom::{Document, ElementTag};
    use div_geometry::{PhysicalOffset, PhysicalRect};

    const ORACLE: &str = "../../tests/fidelity/fixtures/fragmented-box-size-v1/chromium-linux.json";

    fn lu(value: i32) -> LayoutUnit {
        LayoutUnit::from_i32(value)
    }

    fn horizontal() -> WritingDirectionMode {
        WritingDirectionMode::horizontal_ltr()
    }

    fn vertical_lr() -> WritingDirectionMode {
        WritingDirectionMode::new(false, false, false, false)
    }

    /// A column box holding `pieces`, as a multicol container lays them out.
    fn column(pieces: Vec<Fragment>) -> Fragment {
        let mut column = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(100), lu(120)));
        column.kind = FragmentKind::ColumnBox;
        for piece in pieces {
            column.children.push(piece);
        }
        column
    }

    /// One piece of `node`, `inline` by `block` in working (logical) storage.
    fn piece(
        node: NodeId,
        inline: i32,
        block: i32,
        consumed: i32,
        has_next: bool,
        direction: WritingDirectionMode,
    ) -> Fragment {
        let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(inline), lu(block)));
        record_piece(&mut fragment, direction, lu(consumed), lu(block), has_next);
        fragment
    }

    fn stitched(fragment: &Fragment) -> PhysicalSize {
        fragment.box_geometry.unwrap().stitched_size
    }

    fn oracle() -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(ORACLE);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        serde_json::from_str(&json).expect("the oracle is JSON")
    }

    fn px(value: &serde_json::Value) -> i32 {
        let number = value.as_f64().expect("a number of px");
        assert_eq!(number.fract(), 0.0, "the oracle's sizes are whole px");
        number as i32
    }

    /// Whether the case's markup makes the element with `id` a table, whose
    /// client size Chrome reports as its border box.
    fn is_table(html: &str, id: &str) -> bool {
        html.contains(&format!("<table id={id} "))
    }

    /// Every element of every recorded case: its pieces are the client rects
    /// Chrome 147 reports, one per fragment, and the stitched border box
    /// `populate` publishes must be the one the recorded client metrics give
    /// (client size plus the client-left/top border on both sides; a table's
    /// client size is already its border box).
    #[test]
    fn chrome_147_client_sizes_are_the_joined_pieces() {
        let oracle = oracle();
        assert_eq!(oracle["chromium"], "147.0.7727.50");
        let cases = oracle["results"].as_array().expect("recorded cases");
        assert_eq!(cases.len(), 38);
        let mut checked = 0;
        for case in cases {
            let name = case["case"].as_str().expect("a case name");
            let html = case["html"].as_str().expect("the case markup");
            let elements = case["elements"].as_object().expect("recorded elements");
            let mut doc = Document::new();
            let mut columns: Vec<Vec<Fragment>> = Vec::new();
            let mut expected = Vec::new();
            for (id, element) in elements {
                let node = doc.create_node(ElementTag::Div);
                let rects = element["client_rects"].as_array().expect("client rects");
                let mut consumed = 0;
                for (index, rect) in rects.iter().enumerate() {
                    let inline = px(&rect[2]);
                    let block = px(&rect[3]);
                    let has_next = index + 1 < rects.len();
                    while columns.len() <= index {
                        columns.push(Vec::new());
                    }
                    columns[index].push(piece(
                        node,
                        inline,
                        block,
                        consumed,
                        has_next,
                        horizontal(),
                    ));
                    consumed += block;
                }
                let client = &element["client"];
                let size = if is_table(html, id) {
                    PhysicalSize::new(lu(px(&client[2])), lu(px(&client[3])))
                } else {
                    PhysicalSize::new(
                        lu(px(&client[2]) + 2 * px(&client[0])),
                        lu(px(&client[3]) + 2 * px(&client[1])),
                    )
                };
                expected.push((node, id.clone(), size));
            }
            let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
            for pieces in columns {
                root.children.push(column(pieces));
            }
            populate(&mut root);
            for (node, id, size) in expected {
                let mut seen = 0;
                for column in root.children.iter() {
                    for fragment in column.children.iter().filter(|f| f.node_id == node) {
                        assert_eq!(stitched(fragment), size, "{name} #{id}");
                        seen += 1;
                    }
                }
                assert!(seen > 0, "{name} #{id} has pieces");
                checked += 1;
            }
        }
        assert_eq!(checked, 114, "every recorded element is checked");
    }

    /// `tall-auto`: an auto-height box around a 300 px child breaks into
    /// 120 + 120 + 60 px pieces; Chrome reports it 100 px by 300 px.
    #[test]
    fn pieces_join_in_the_block_axis_with_the_first_inline_size() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(column(vec![piece(node, 100, 120, 0, true, horizontal())]));
        root.children
            .push(column(vec![piece(node, 100, 120, 120, true, horizontal())]));
        root.children
            .push(column(vec![piece(node, 100, 60, 240, false, horizontal())]));
        populate(&mut root);
        for column in root.children.iter() {
            assert_eq!(
                stitched(&column.children[0]),
                PhysicalSize::new(lu(100), lu(300))
            );
        }
    }

    /// The inline size is the first piece's even when a later piece is wider
    /// and comes first in tree order (CSS Fragmentation 3, §5.4.1).
    #[test]
    fn the_earliest_piece_in_the_box_gives_the_inline_size() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(piece(node, 90, 50, 70, false, horizontal()));
        root.children
            .push(piece(node, 60, 70, 0, true, horizontal()));
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(60), lu(120)));
        }
    }

    /// `fixed-overflowing-content`: a 150 px box's content runs into a third
    /// column. A piece that starts at the box's end only carries overflow and
    /// does not make the box taller, even with a positive block size.
    #[test]
    fn overflow_only_pieces_do_not_extend_the_box() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(piece(node, 100, 120, 0, true, horizontal()));
        root.children
            .push(piece(node, 100, 30, 120, false, horizontal()));
        root.children
            .push(piece(node, 100, 60, 150, false, horizontal()));
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(100), lu(150)));
        }
    }

    /// A repeated table header or footer is drawn again in later fragments
    /// but is not more of the box.
    #[test]
    fn repeated_pieces_add_nothing() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(piece(node, 100, 30, 0, false, horizontal()));
        let mut repeated = piece(node, 140, 30, 30, false, horizontal());
        repeated.box_geometry.as_mut().unwrap().is_repeated = true;
        root.children.push(repeated);
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(100), lu(30)));
        }
    }

    /// A box made only of repeated pieces has no piece of its own to join.
    #[test]
    fn a_box_of_only_repeated_pieces_keeps_its_size() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        let mut repeated = piece(node, 100, 30, 0, false, horizontal());
        repeated.box_geometry.as_mut().unwrap().is_repeated = true;
        repeated.box_geometry.as_mut().unwrap().stitched_size = PhysicalSize::new(lu(7), lu(9));
        root.children.push(repeated);
        populate(&mut root);
        assert_eq!(stitched(&root.children[0]), PhysicalSize::new(lu(7), lu(9)));
    }

    /// A node's anonymous wrapper and its principal box are different boxes.
    #[test]
    fn an_anonymous_wrapper_is_joined_apart_from_its_principal_box() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        let mut wrapper = Fragment::new_box(node, PhysicalSize::new(lu(80), lu(40)));
        wrapper.box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
        wrapper.anonymous_layout_box = Some(AnonymousLayoutBox::FieldsetContent { owner: node });
        record_piece(&mut wrapper, horizontal(), lu(0), lu(40), true);
        let mut wrapper_tail = wrapper.clone();
        wrapper_tail.size.height = lu(15);
        record_piece(&mut wrapper_tail, horizontal(), lu(40), lu(15), false);
        let principal = piece(node, 100, 120, 0, true, horizontal());
        let principal_tail = piece(node, 100, 10, 120, false, horizontal());
        root.children.push(column(vec![principal, wrapper]));
        root.children
            .push(column(vec![principal_tail, wrapper_tail]));
        populate(&mut root);
        for column in root.children.iter() {
            assert_eq!(
                stitched(&column.children[0]),
                PhysicalSize::new(lu(100), lu(130))
            );
            assert_eq!(
                stitched(&column.children[1]),
                PhysicalSize::new(lu(80), lu(55))
            );
        }
    }

    /// In a vertical fragmentation context the block axis is physical x, so
    /// the joined block size is the stitched width (CSS Writing Modes 4, §6).
    #[test]
    fn vertical_pieces_join_along_the_physical_width() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(piece(node, 100, 94, 0, true, vertical_lr()));
        root.children
            .push(piece(node, 100, 94, 94, false, vertical_lr()));
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(188), lu(100)));
        }
    }

    /// One fragmentation context has one block flow direction (CSS
    /// Fragmentation 3, §2): a record measured along the other axis is not
    /// glued to the box.
    #[test]
    fn records_along_another_block_axis_are_not_glued() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children
            .push(piece(node, 100, 120, 0, true, horizontal()));
        root.children
            .push(piece(node, 100, 40, 120, false, horizontal()));
        root.children
            .push(piece(node, 100, 500, 0, false, vertical_lr()));
        populate(&mut root);
        assert_eq!(
            stitched(&root.children[0]),
            PhysicalSize::new(lu(100), lu(160))
        );
    }

    /// Records deep in the tree, under other boxes' pieces, are found and
    /// joined; unbroken boxes keep the size of their source record.
    #[test]
    fn nested_boxes_are_joined_and_unbroken_ones_keep_their_source() {
        let mut doc = Document::new();
        let outer = doc.create_node(ElementTag::Div);
        let inner = doc.create_node(ElementTag::Div);
        let whole = doc.create_node(ElementTag::Div);
        let mut first = piece(outer, 100, 120, 0, true, horizontal());
        first
            .children
            .push(piece(inner, 82, 105, 0, true, horizontal()));
        let mut unbroken = Fragment::new_box(whole, PhysicalSize::new(lu(30), lu(10)));
        super::super::capture_source(&mut unbroken, horizontal());
        first.children.push(unbroken);
        let mut second = piece(outer, 100, 110, 120, false, horizontal());
        second
            .children
            .push(piece(inner, 82, 95, 105, false, horizontal()));
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children.push(column(vec![first]));
        root.children.push(column(vec![second]));
        populate(&mut root);
        let first = &root.children[0].children[0];
        let second = &root.children[1].children[0];
        assert_eq!(stitched(first), PhysicalSize::new(lu(100), lu(230)));
        assert_eq!(stitched(second), PhysicalSize::new(lu(100), lu(230)));
        assert_eq!(
            stitched(&first.children[0]),
            PhysicalSize::new(lu(82), lu(200))
        );
        assert_eq!(
            stitched(&second.children[0]),
            PhysicalSize::new(lu(82), lu(200))
        );
        assert_eq!(
            stitched(&first.children[1]),
            PhysicalSize::new(lu(30), lu(10))
        );
    }

    /// Once a box has pieces, its unbroken source record (which describes it
    /// before it was broken, here without the borders a `clone` piece repeats)
    /// no longer counts.
    #[test]
    fn pieces_replace_the_unbroken_source_record() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut source = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(298)));
        super::super::capture_source(&mut source, horizontal());
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children.push(source);
        root.children
            .push(piece(node, 100, 120, 0, true, horizontal()));
        root.children
            .push(piece(node, 100, 120, 120, true, horizontal()));
        root.children
            .push(piece(node, 100, 82, 240, false, horizontal()));
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(100), lu(322)));
        }
    }

    /// A box that was never broken has no piece to join: each of its
    /// fragments keeps the unbroken size its capture gave it.
    #[test]
    fn boxes_without_pieces_keep_their_captured_sizes() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        for height in [40, 25] {
            let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(height)));
            super::super::capture_source(&mut fragment, horizontal());
            root.children.push(fragment);
        }
        populate(&mut root);
        assert_eq!(
            stitched(&root.children[0]),
            PhysicalSize::new(lu(100), lu(40))
        );
        assert_eq!(
            stitched(&root.children[1]),
            PhysicalSize::new(lu(100), lu(25))
        );
    }

    /// A fragment without a node has nothing to share and is its own box.
    #[test]
    fn a_fragment_without_a_node_is_its_own_box() {
        let mut fragment = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(50), lu(20)));
        fragment.box_geometry = Some(FragmentBoxGeometry {
            source_size: PhysicalSize::new(lu(50), lu(20)),
            source_fragment_size: PhysicalSize::new(lu(50), lu(20)),
            source_border_box_rect: PhysicalRect::new(
                PhysicalOffset::zero(),
                PhysicalSize::new(lu(50), lu(20)),
            ),
            source_border: div_geometry::BoxStrut::zero(),
            source_padding: div_geometry::BoxStrut::zero(),
            stitched_size: PhysicalSize::new(lu(50), lu(20)),
            writing_direction: horizontal(),
            inline_size: lu(50),
            block_size: lu(20),
            consumed_block_size: lu(30),
            has_next: false,
            is_repeated: false,
            continuation_record: true,
        });
        let mut root = Fragment::new_box(NodeId::NONE, PhysicalSize::new(lu(320), lu(120)));
        root.children.push(fragment.clone());
        root.children.push(fragment);
        populate(&mut root);
        for fragment in root.children.iter() {
            assert_eq!(stitched(fragment), PhysicalSize::new(lu(50), lu(50)));
        }
    }

    /// `record_piece` describes the piece, captures a missing record for the
    /// fragment alone, and leaves the published size to `populate`.
    #[test]
    fn record_piece_describes_the_piece_and_keeps_the_published_size() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let child_node = doc.create_node(ElementTag::Div);
        let mut fragment = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(120)));
        fragment.children.push(Fragment::new_box(
            child_node,
            PhysicalSize::new(lu(10), lu(10)),
        ));
        record_piece(&mut fragment, vertical_lr(), lu(40), lu(80), true);
        let record = fragment.box_geometry.unwrap();
        assert!(record.continuation_record);
        assert!(record.has_next);
        assert_eq!(record.writing_direction, vertical_lr());
        assert_eq!(record.inline_size, lu(100));
        assert_eq!(record.block_size, lu(80));
        assert_eq!(record.consumed_block_size, lu(40));
        assert_eq!(record.stitched_size, PhysicalSize::new(lu(120), lu(100)));
        assert!(fragment.children[0].box_geometry.is_none());
    }

    /// A captioned table keeps its border and padding on its grid decoration
    /// child. Capturing a piece without a record must take the same edges the
    /// whole fragment's capture takes, and still give no child a record.
    #[test]
    fn record_piece_takes_a_captioned_tables_edges_from_its_grid() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Div);
        let caption = doc.create_node(ElementTag::Div);
        let mut fragment = Fragment::new_box(table, PhysicalSize::new(lu(100), lu(120)));
        fragment.children.push(Fragment::new_box(
            caption,
            PhysicalSize::new(lu(100), lu(20)),
        ));
        let mut grid = Fragment::new_box(table, PhysicalSize::new(lu(100), lu(100)));
        grid.box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
        grid.table_part = Some(FragmentTablePart::GridDecoration);
        grid.border = div_geometry::BoxStrut::new(lu(2), lu(2), lu(2), lu(2));
        grid.padding = div_geometry::BoxStrut::new(lu(1), lu(3), lu(5), lu(7));
        grid.offset.top = lu(20);
        fragment.children.push(grid);

        let mut whole = fragment.clone();
        super::super::capture_source(&mut whole, horizontal());
        let whole = whole.box_geometry.unwrap();

        record_piece(&mut fragment, horizontal(), lu(0), lu(120), true);
        let record = fragment.box_geometry.unwrap();
        assert_eq!(
            record.source_border,
            div_geometry::BoxStrut::new(lu(2), lu(2), lu(2), lu(2))
        );
        assert_eq!(record.source_border, whole.source_border);
        assert_eq!(record.source_padding, whole.source_padding);
        assert_eq!(fragment.children.len(), 2);
        assert_eq!(fragment.children[0].node_id, caption);
        assert_eq!(
            fragment.children[1].table_part,
            Some(FragmentTablePart::GridDecoration)
        );
        assert!(fragment.children[0].box_geometry.is_none());
        assert!(fragment.children[1].box_geometry.is_none());
    }

    /// Inline box fragments and fragments that own no layout box are not
    /// recorded.
    #[test]
    fn record_piece_skips_inline_and_helper_fragments() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut inline = Fragment::new_box(node, PhysicalSize::new(lu(10), lu(10)));
        inline.is_inline_box_fragment = true;
        record_piece(&mut inline, horizontal(), lu(0), lu(10), true);
        assert!(inline.box_geometry.is_none());
        let mut helper = Fragment::new_box(node, PhysicalSize::new(lu(10), lu(10)));
        helper.box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
        record_piece(&mut helper, horizontal(), lu(0), lu(10), true);
        assert!(helper.box_geometry.is_none());
    }

    /// A subslice starts `consumed` into the existing piece, takes the border
    /// box's current block size, and keeps the box going on when the existing
    /// piece did.
    #[test]
    fn record_subslice_continues_from_the_existing_piece() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let mut fragment = piece(node, 100, 120, 200, true, horizontal());
        fragment.size.height = lu(45);
        record_subslice(&mut fragment, lu(75), false);
        let record = fragment.box_geometry.unwrap();
        assert_eq!(record.consumed_block_size, lu(275));
        assert_eq!(record.block_size, lu(45));
        assert_eq!(record.inline_size, lu(100));
        assert!(record.has_next);
        assert!(record.continuation_record);

        let mut last = piece(node, 100, 120, 200, false, horizontal());
        last.size.height = lu(20);
        record_subslice(&mut last, lu(100), false);
        assert!(!last.box_geometry.unwrap().has_next);

        let mut unrecorded = Fragment::new_box(node, PhysicalSize::new(lu(10), lu(10)));
        record_subslice(&mut unrecorded, lu(5), true);
        assert!(unrecorded.box_geometry.is_none());
    }
}

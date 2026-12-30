//! How far the content of a scroll box reaches with its children's margins,
//! which a script and a reader can scroll to
//! (`tests/fidelity/fixtures/scroll-child-margins-v1`).

use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalRect};
use div_style::{Display, Float, WritingMode};

use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;

/// The box of `child`, whose border box is at `offset` in `parent`, with the
/// margins that count for the scroll range of `parent`: all four of a flex
/// item, and those that a block or a float asks for, even if it is too wide
/// for them. The end margin of a block has collapsed with those of its last
/// children, and an empty block is already where its margins end.
pub(crate) fn margin_box(
    doc: &dyn LayoutDocument,
    parent: &Fragment,
    child: &Fragment,
    offset: PhysicalOffset,
) -> PhysicalRect {
    let style = &doc.node(parent.node_id).style;
    let margin = if matches!(style.display, Display::Flex | Display::InlineFlex) {
        child.margin
    } else {
        let child_style = &doc.node(child.node_id).style;
        let horizontal = style.writing_mode.is_horizontal();
        let line_size = if horizontal {
            parent.size.width - parent.border.inline_sum() - parent.padding.inline_sum()
        } else {
            parent.size.height - parent.border.block_sum() - parent.padding.block_sum()
        };
        let mut margin = crate::block::resolve_margins(child_style, line_size);
        let (block_size, start, end) = match style.writing_mode {
            WritingMode::HorizontalTb => (child.size.height, &mut margin.top, &mut margin.bottom),
            WritingMode::VerticalRl | WritingMode::SidewaysRl => {
                (child.size.width, &mut margin.right, &mut margin.left)
            }
            WritingMode::VerticalLr | WritingMode::SidewaysLr => {
                (child.size.width, &mut margin.left, &mut margin.right)
            }
        };
        let is_empty = block_size == LayoutUnit::zero()
            && child_style.float == Float::None
            && !crate::block::establishes_new_fc_for_node(doc, child.node_id);
        if is_empty {
            (*start, *end) = (LayoutUnit::zero(), LayoutUnit::zero());
        } else {
            let mut strut = child.end_margin_strut;
            strut.append_normal(*end);
            *end = strut.sum();
        }
        margin
    };
    PhysicalRect::from_xywh(
        offset.left - margin.left,
        offset.top - margin.top,
        child.size.width + margin.left + margin.right,
        child.size.height + margin.top + margin.bottom,
    )
}

//! `justify-self` and `align-self` of an absolutely positioned box between two
//! insets (CSS Positioned Layout 3, section 4.4).

use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalSize, WritingDirectionMode};
use div_style::{ItemPosition, OverflowAlignment};

use crate::grid::{item_alignment, runs_forward};
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_margin_or_padding;
use crate::out_of_flow::OutOfFlowCandidate;

/// How far a box of `size` moves from the start of the space between its
/// insets. Without two insets, with an automatic size or with automatic
/// margins in an axis it stays there.
pub(crate) fn inset_alignment_shift(
    doc: &dyn LayoutDocument,
    candidate: &OutOfFlowCandidate,
    containing_block: WritingDirectionMode,
    size: PhysicalSize,
    margins: &BoxStrut,
) -> PhysicalOffset {
    let style = &candidate.style;
    let mut result = PhysicalOffset::zero();
    if candidate.containing_block_node.is_none() {
        return result;
    }
    let container = &doc.node(candidate.containing_block_node).style;
    let block = candidate.containing_block_size;
    for horizontal in [true, false] {
        let columns = horizontal == containing_block.is_horizontal();
        let own = if columns {
            style.justify_self
        } else {
            style.align_self
        };
        if matches!(
            own.position,
            ItemPosition::Auto
                | ItemPosition::Normal
                | ItemPosition::Stretch
                | ItemPosition::Legacy
        ) {
            continue;
        }
        let (insets, length, margin, automatic, space, used) = if horizontal {
            (
                (&style.left, &style.right),
                &style.width,
                margins.left + margins.right,
                style.margin_left.is_auto() || style.margin_right.is_auto(),
                block.width,
                size.width,
            )
        } else {
            (
                (&style.top, &style.bottom),
                &style.height,
                margins.top + margins.bottom,
                style.margin_top.is_auto() || style.margin_bottom.is_auto(),
                block.height,
                size.height,
            )
        };
        if insets.0.is_auto() || insets.1.is_auto() || length.is_auto() || automatic {
            continue;
        }
        let before = resolve_margin_or_padding(insets.0, space);
        let after = resolve_margin_or_padding(insets.1, space);
        let free = space - before - after - margin - used;
        let free = if own.overflow == OverflowAlignment::Unsafe {
            free
        } else {
            free.clamp_negative_to_zero()
        };
        let shift = match item_alignment(style, container, containing_block, columns, false) {
            ItemPosition::Center => free / 2,
            ItemPosition::End | ItemPosition::LastBaseline => free,
            _ => LayoutUnit::zero(),
        };
        let shift = if runs_forward(containing_block, columns) {
            shift
        } else {
            LayoutUnit::zero() - shift
        };
        if horizontal {
            result.left = shift;
        } else {
            result.top = shift;
        }
    }
    result
}

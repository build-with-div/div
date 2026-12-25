//! `justify-self` and `align-self` of an absolutely positioned box between two
//! insets (CSS Positioned Layout 3, section 4).

use std::borrow::Cow;

use div_geometry::{
    BoxStrut, LayoutUnit, Length, PhysicalOffset, PhysicalSize, WritingDirectionMode,
};
use div_style::{
    ComputedStyle, ComputedStyleBuilder, ItemAlignment, ItemPosition, OverflowAlignment,
};

use crate::grid::{item_alignment, runs_forward};
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_margin_or_padding;
use crate::out_of_flow::OutOfFlowCandidate;

/// The alignment in a physical axis, unless it is `normal` or an inset is
/// `auto`: then the box starts where its insets and margins say.
fn own_alignment(
    style: &ComputedStyle,
    containing_block: WritingDirectionMode,
    horizontal: bool,
) -> Option<ItemAlignment> {
    let own = if horizontal == containing_block.is_horizontal() {
        style.justify_self
    } else {
        style.align_self
    };
    let insets = if horizontal {
        (&style.left, &style.right)
    } else {
        (&style.top, &style.bottom)
    };
    let is_normal = matches!(
        own.position,
        ItemPosition::Auto | ItemPosition::Normal | ItemPosition::Legacy
    );
    (!is_normal && !insets.0.is_auto() && !insets.1.is_auto()).then_some(own)
}

/// The box with `fit-content` for each automatic size that its alignment
/// keeps from filling the space between the insets.
pub(crate) fn sized_for_alignment<'a>(
    doc: &dyn LayoutDocument,
    candidate: &'a OutOfFlowCandidate,
    containing_block: WritingDirectionMode,
) -> Cow<'a, OutOfFlowCandidate> {
    let style = &candidate.style;
    if candidate.containing_block_node.is_none() || doc.node(candidate.node_id).replaced.is_some() {
        return Cow::Borrowed(candidate);
    }
    let shrinks = |horizontal: bool, size: &Length, other: &Length| {
        // The other size gives this one through the aspect ratio.
        let has_ratio = style.aspect_ratio.is_some() && !other.is_auto();
        size.is_auto()
            && !has_ratio
            && own_alignment(style, containing_block, horizontal)
                .is_some_and(|own| own.position != ItemPosition::Stretch)
    };
    let (width, height) = (
        shrinks(true, &style.width, &style.height),
        shrinks(false, &style.height, &style.width),
    );
    if !width && !height {
        return Cow::Borrowed(candidate);
    }
    let mut sized = ComputedStyleBuilder::from(style);
    if width {
        sized.width = Length::fit_content();
    }
    if height {
        sized.height = Length::fit_content();
    }
    let mut candidate = candidate.clone();
    candidate.style = sized.build();
    Cow::Owned(candidate)
}

/// How far a box of `size` moves from the start of the space between its
/// insets. Without two insets or with automatic margins in an axis it stays.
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
        let Some(own) = own_alignment(style, containing_block, horizontal) else {
            continue;
        };
        let (insets, automatic, space, used) = if horizontal {
            (
                (&style.left, &style.right),
                style.margin_left.is_auto() || style.margin_right.is_auto(),
                block.width,
                size.width + margins.left + margins.right,
            )
        } else {
            (
                (&style.top, &style.bottom),
                style.margin_top.is_auto() || style.margin_bottom.is_auto(),
                block.height,
                size.height + margins.top + margins.bottom,
            )
        };
        if automatic {
            continue;
        }
        let columns = horizontal == containing_block.is_horizontal();
        let forward = runs_forward(containing_block, columns);
        let insets = (
            resolve_margin_or_padding(insets.0, space),
            resolve_margin_or_padding(insets.1, space),
        );
        let (before, after) = if forward {
            insets
        } else {
            (insets.1, insets.0)
        };
        let position = item_alignment(style, container, containing_block, columns, false);
        let shift = shift_in_axis(position, own.overflow, (before, after), space, used);
        let shift = if forward {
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

/// The shift of a margin box of the size `used`, away from the start inset.
fn shift_in_axis(
    position: ItemPosition,
    overflow: OverflowAlignment,
    (before, after): (LayoutUnit, LayoutUnit),
    space: LayoutUnit,
    used: LayoutUnit,
) -> LayoutUnit {
    let zero = LayoutUnit::zero();
    let free = space - before - after - used;
    if free < zero && overflow == OverflowAlignment::Safe {
        return zero;
    }
    let aligned = match position {
        ItemPosition::Center => free / 2,
        ItemPosition::End | ItemPosition::LastBaseline => free,
        _ => zero,
    };
    if free >= zero || overflow == OverflowAlignment::Unsafe {
        return aligned;
    }
    // A box that overflows its insets stays in the area of the insets and the
    // containing block together, first of all at its start (CSS Align 3,
    // section 4.4).
    let limits = (before.min_of(zero), space.max_of(space - after));
    (before + aligned).min_of(limits.1 - used).max_of(limits.0) - before
}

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

/// The box in the area that the engine gave it beside its anchor (CSS Anchor
/// Positioning 1, section 3.1), which is then its containing block.
pub(crate) fn in_anchor_area(candidate: &OutOfFlowCandidate) -> Cow<'_, OutOfFlowCandidate> {
    let Some(anchored) = &candidate.style.anchored else {
        return Cow::Borrowed(candidate);
    };
    if candidate.containing_block_node.is_none()
        || (anchored.area == [0.0; 4] && anchored.shift == [0.0; 2])
    {
        return Cow::Borrowed(candidate);
    }
    let [top, right, bottom, left] = anchored.area.map(LayoutUnit::from_f32);
    let mut candidate = candidate.clone();
    let size = &mut candidate.containing_block_size;
    size.width = (size.width - left - right).clamp_negative_to_zero();
    size.height = (size.height - top - bottom).clamp_negative_to_zero();
    let [right_by, down_by] = anchored.shift.map(LayoutUnit::from_f32);
    candidate.containing_block_offset.left += left + right_by;
    candidate.containing_block_offset.top += top + down_by;
    // Without an inset the box is where it would be statically, plus the
    // shift, and that is not measured from the containing block.
    candidate.static_position.left += right_by;
    candidate.static_position.top += down_by;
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
        // Beside an anchor the box may leave its area for the containing block.
        let anchored = style.anchored.as_deref();
        let around = anchored.map_or((LayoutUnit::zero(), LayoutUnit::zero()), |anchored| {
            let [top, right, bottom, left] = anchored.area.map(LayoutUnit::from_f32);
            match (horizontal, forward) {
                (true, true) => (left, right),
                (true, false) => (right, left),
                (false, true) => (top, bottom),
                (false, false) => (bottom, top),
            }
        });
        let center = anchored
            .and_then(|anchored| anchored.center)
            .filter(|_| own.position == ItemPosition::AnchorCenter)
            .map(|center| {
                // To the nearest layout unit, as recorded for an anchor of a
                // fractional size.
                let center = center[usize::from(!horizontal)] * 64.0;
                let center = LayoutUnit::from_raw(center.round() as i32);
                if forward {
                    center
                } else {
                    space - center
                }
            });
        let place = Place {
            insets: (before, after),
            around,
            space,
            used,
        };
        let shift = place.shift(position, own.overflow, center);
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

/// The room of a box in one axis, from the containing block's start.
struct Place {
    insets: (LayoutUnit, LayoutUnit),
    /// How far the containing block goes on before and after an anchor's
    /// area.
    around: (LayoutUnit, LayoutUnit),
    space: LayoutUnit,
    /// The size of the margin box.
    used: LayoutUnit,
}

impl Place {
    /// The shift of the margin box, away from the start inset. `center` is
    /// where `anchor-center` puts its middle.
    fn shift(
        &self,
        position: ItemPosition,
        overflow: OverflowAlignment,
        center: Option<LayoutUnit>,
    ) -> LayoutUnit {
        let zero = LayoutUnit::zero();
        let (before, after) = self.insets;
        let free = self.space - before - after - self.used;
        if free < zero && overflow == OverflowAlignment::Safe {
            return zero;
        }
        let aligned = match position {
            ItemPosition::Center | ItemPosition::AnchorCenter => match center {
                Some(center) => center - self.used / 2 - before,
                None => free / 2,
            },
            ItemPosition::End | ItemPosition::LastBaseline => free,
            _ => zero,
        };
        if overflow == OverflowAlignment::Unsafe {
            return aligned;
        }
        if free >= zero {
            return aligned.min_of(free).max_of(zero);
        }
        // A box that overflows its insets stays in the area of the insets and
        // the containing block together, first of all at its start (CSS Align
        // 3, section 4.4).
        let limits = (
            before.min_of(zero - self.around.0),
            (self.space + self.around.1).max_of(self.space - after),
        );
        (before + aligned)
            .min_of(limits.1 - self.used)
            .max_of(limits.0)
            - before
    }
}

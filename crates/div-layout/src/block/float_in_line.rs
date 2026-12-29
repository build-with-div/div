//! Floats whose place in the source is after some text of a line.
//!
//! A float is placed beside the top of the line that it interrupts, when
//! there is room next to the text before it (CSS 2.2, section 9.5.1, rules 6
//! and 7). When its `clear` property, an earlier float or a lack of room keeps
//! it from the top of that line, Chrome 147 places it below the line, never
//! beside the line's lower part (`tests/fidelity/fixtures/inline-gaps-v1/
//! floats-linux.json`: `float-inside-line`, `clear-right-inside-line`,
//! `below-an-earlier-float`, `no-room-beside-float` and
//! `after-block-inside-line`).

use div_dom::NodeId;
use div_geometry::LayoutUnit;
use div_style::{BoxSizing, Clear, ComputedStyle};

use super::{
    clear_type_from_style, inline_size_in_parent_axes, resolve_border,
    resolve_margins_in_parent_axes, resolve_padding, uses_margin_reduced_inherited_exclusions,
};
use crate::constraint_space::ConstraintSpace;
use crate::exclusions::ExclusionSpace;
use crate::inline::algorithm::InlineFloatSourcePosition;
use crate::inline::line_width::compute_line_availability;
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_length;

/// Whether `float` goes below the line that it interrupts.
///
/// `line_top` is the top of that line in the coordinates of `floats`, the
/// floats placed so far. `available` is the inline size of the container.
pub(super) fn starts_below_its_line(
    doc: &dyn LayoutDocument,
    float: NodeId,
    source: &InlineFloatSourcePosition,
    line_top: LayoutUnit,
    available: LayoutUnit,
    space: &ConstraintSpace,
    floats: &ExclusionSpace,
) -> bool {
    if source.preceding_inline_size <= LayoutUnit::zero() {
        return false;
    }
    let style = &doc.node(float).style;
    let clears = style.clear != Clear::None
        && floats.clearance_offset(clear_type_from_style(style.clear)) > line_top;
    // No float is above an earlier one (rule 5).
    if clears || floats.last_float_block_start() > line_top {
        return true;
    }
    // Floats of an outer block keep that block's inline coordinates there.
    let room = if uses_margin_reduced_inherited_exclusions(space) {
        available
    } else {
        compute_line_availability(Some(floats), line_top, available, LayoutUnit::zero())
            .available_inline_size
    };
    source.preceding_inline_size + margin_box_inline_size(doc, float, style, available, space)
        > room
}

/// The inline size that the float's margin box is going to have.
fn margin_box_inline_size(
    doc: &dyn LayoutDocument,
    float: NodeId,
    style: &ComputedStyle,
    available: LayoutUnit,
    space: &ConstraintSpace,
) -> LayoutUnit {
    let margin = resolve_margins_in_parent_axes(style, available, space.writing_direction);
    let specified = inline_size_in_parent_axes(style, space.writing_direction);
    let border_box = if specified.is_auto() {
        crate::out_of_flow::compute_shrink_to_fit_width_with_layout(doc, float, available)
    } else {
        let zero = LayoutUnit::zero();
        let size = resolve_length(specified, available, zero, zero);
        if style.box_sizing == BoxSizing::BorderBox {
            size
        } else {
            let border = resolve_border(style);
            let padding = resolve_padding(style, available);
            size + if space.writing_direction.is_horizontal() {
                border.left + border.right + padding.left + padding.right
            } else {
                border.top + border.bottom + padding.top + padding.bottom
            }
        }
    };
    (margin.left + border_box + margin.right).clamp_negative_to_zero()
}

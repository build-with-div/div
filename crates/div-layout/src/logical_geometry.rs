//! Shared computed-style projection into logical layout coordinates.
//!
//! `ComputedStyle` intentionally keeps CSS physical properties and fragments
//! intentionally keep physical geometry. Layout algorithms consume this view
//! between those boundaries so writing-mode conversion happens once and is not
//! reimplemented by block, flex, fragmentation, and positioned layout.

use div_geometry::{LayoutUnit, Length, LogicalBoxStrut, LogicalSize, PhysicalSize};
use div_style::ComputedStyle;

use crate::ConstraintSpace;

/// Four computed length values addressed by logical edge.
#[derive(Debug, Clone, Copy)]
pub struct LogicalLengthSides<'a> {
    pub inline_start: &'a Length,
    pub inline_end: &'a Length,
    pub block_start: &'a Length,
    pub block_end: &'a Length,
}

/// Computed min/preferred/max sizes addressed by logical axis.
#[derive(Debug, Clone, Copy)]
pub struct LogicalSizeLengths<'a> {
    pub inline_size: &'a Length,
    pub block_size: &'a Length,
    pub min_inline_size: &'a Length,
    pub min_block_size: &'a Length,
    pub max_inline_size: &'a Length,
    pub max_block_size: &'a Length,
}

/// One authoritative logical view of the physical fields in `ComputedStyle`.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedLogicalBox<'a> {
    pub writing_direction: div_geometry::WritingDirectionMode,
    pub sizes: LogicalSizeLengths<'a>,
    pub margins: LogicalLengthSides<'a>,
    pub padding: LogicalLengthSides<'a>,
    pub insets: LogicalLengthSides<'a>,
    pub border: LogicalBoxStrut,
}

impl<'a> ResolvedLogicalBox<'a> {
    pub fn from_style(style: &'a ComputedStyle) -> Self {
        let writing_direction = style.direction.writing_direction(style.writing_mode);
        let sizes = if writing_direction.is_horizontal() {
            LogicalSizeLengths {
                inline_size: &style.width,
                block_size: &style.height,
                min_inline_size: &style.min_width,
                min_block_size: &style.min_height,
                max_inline_size: &style.max_width,
                max_block_size: &style.max_height,
            }
        } else {
            LogicalSizeLengths {
                inline_size: &style.height,
                block_size: &style.width,
                min_inline_size: &style.min_height,
                min_block_size: &style.min_width,
                max_inline_size: &style.max_height,
                max_block_size: &style.max_width,
            }
        };
        Self {
            writing_direction,
            sizes,
            margins: logical_length_sides(
                &style.margin_top,
                &style.margin_right,
                &style.margin_bottom,
                &style.margin_left,
                writing_direction,
            ),
            padding: logical_length_sides(
                &style.padding_top,
                &style.padding_right,
                &style.padding_bottom,
                &style.padding_left,
                writing_direction,
            ),
            insets: logical_length_sides(
                &style.top,
                &style.right,
                &style.bottom,
                &style.left,
                writing_direction,
            ),
            border: div_geometry::BoxStrut::new(
                LayoutUnit::from_i32(style.effective_border_top()),
                LayoutUnit::from_i32(style.effective_border_right()),
                LayoutUnit::from_i32(style.effective_border_bottom()),
                LayoutUnit::from_i32(style.effective_border_left()),
            )
            .to_logical(writing_direction),
        }
    }

    /// Convert a completed logical border-box size to fragment storage.
    #[inline]
    pub fn physical_size(self, size: LogicalSize) -> PhysicalSize {
        if self.writing_direction.is_horizontal() {
            PhysicalSize::new(size.inline_size, size.block_size)
        } else {
            PhysicalSize::new(size.block_size, size.inline_size)
        }
    }
}

/// Build the constraint space for a normal-flow child from values expressed
/// in the parent's logical axes.
///
/// Keeping this boundary next to the computed-style projection makes it hard
/// for block, flex, and fragmentation callers to forget the child's computed
/// writing direction or to transpose only one of the available/percentage
/// size pairs.
#[allow(clippy::too_many_arguments)]
pub fn block_child_constraint_space(
    parent: &ConstraintSpace,
    child_style: &ComputedStyle,
    available_inline_size: LayoutUnit,
    available_block_size: LayoutUnit,
    percentage_inline_size: LayoutUnit,
    percentage_block_size: LayoutUnit,
    is_new_formatting_context: bool,
) -> ConstraintSpace {
    child_space_in(
        Parent::Box,
        parent,
        child_style,
        available_inline_size,
        available_block_size,
        percentage_inline_size,
        percentage_block_size,
        is_new_formatting_context,
    )
}

/// What the parent of a child is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// The initial containing block. The flow root of the document fills it,
    /// also when its lines run in the other direction.
    Viewport,
    Box,
}

/// `block_child_constraint_space` for a child of `kind`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn child_space_in(
    kind: Parent,
    parent: &ConstraintSpace,
    child_style: &ComputedStyle,
    available_inline_size: LayoutUnit,
    available_block_size: LayoutUnit,
    percentage_inline_size: LayoutUnit,
    percentage_block_size: LayoutUnit,
    is_new_formatting_context: bool,
) -> ConstraintSpace {
    let child_direction = child_style
        .direction
        .writing_direction(child_style.writing_mode);
    let mut child_space = ConstraintSpace::for_block_child_from_parent(
        parent,
        available_inline_size,
        available_block_size,
        percentage_inline_size,
        percentage_block_size,
        is_new_formatting_context,
        child_direction,
    );

    // Percentage margins and padding resolve against the containing block's
    // logical inline size, even when the child establishes an orthogonal
    // writing mode. Width/height percentage bases transpose with physical
    // axes above; retain the containing inline measure for edge resolution
    // when this simplified constraint space has to serve both purposes.
    let edge_uses_percentage = [
        &child_style.margin_top,
        &child_style.margin_right,
        &child_style.margin_bottom,
        &child_style.margin_left,
        &child_style.padding_top,
        &child_style.padding_right,
        &child_style.padding_bottom,
        &child_style.padding_left,
    ]
    .iter()
    .any(|length| length.is_percent() || length.is_calculated());
    let is_orthogonal = parent.writing_direction.is_horizontal() != child_direction.is_horizontal();
    let child_logical = ResolvedLogicalBox::from_style(child_style);
    if is_orthogonal && edge_uses_percentage {
        child_space.percentage_resolution_inline_size = percentage_inline_size;
        if child_logical.sizes.block_size.is_auto() {
            // A cyclic percentage edge can make an orthogonal block's
            // intrinsic block contribution equal the containing block's
            // resolved inline size. Once that size is definite, stretch the
            // child's auto logical block-size to the same physical measure.
            child_space.stretch_block_size = true;
        }
    }

    let is_document_flow_root = kind == Parent::Viewport
        && child_style.display == div_style::Display::FlowRoot
        && !child_style.legacy_webkit_box;
    if is_orthogonal && is_document_flow_root && child_logical.sizes.block_size.is_auto() {
        child_space.stretch_block_size = true;
    }
    // Any other orthogonal block-level box is as long as its lines need, and
    // its automatic block size follows its content (CSS Writing Modes 4,
    // section 7.3).
    if is_orthogonal
        && !is_document_flow_root
        && child_style.display.is_block_level()
        // An orthogonal float normally shrink-wraps an automatic physical
        // width and height. A flex float with a definite logical block-size,
        // however, retains the containing block's definite logical inline
        // opportunity so its row can flex and wrap within that measure.
        && (child_style.float == div_style::Float::None
            || !child_style.display.is_flex()
            || child_logical.sizes.block_size.is_auto())
        && child_logical.sizes.inline_size.is_auto()
    {
        child_space.available_inline_size = div_geometry::INDEFINITE_SIZE;
    }

    child_space
}

/// Build a flex-item constraint space from sizes resolved in the flex
/// container's logical axes.
pub fn flex_child_constraint_space(
    parent: &ConstraintSpace,
    child_style: &ComputedStyle,
    available_inline_size: LayoutUnit,
    available_block_size: LayoutUnit,
    percentage_inline_size: LayoutUnit,
    percentage_block_size: LayoutUnit,
) -> ConstraintSpace {
    let child_direction = child_style
        .direction
        .writing_direction(child_style.writing_mode);
    ConstraintSpace::for_flex_child_from_parent(
        parent,
        available_inline_size,
        available_block_size,
        percentage_inline_size,
        percentage_block_size,
        child_direction,
    )
}

pub(crate) fn logical_length_sides<'a>(
    top: &'a Length,
    right: &'a Length,
    bottom: &'a Length,
    left: &'a Length,
    writing_direction: div_geometry::WritingDirectionMode,
) -> LogicalLengthSides<'a> {
    if writing_direction.is_horizontal() {
        let (inline_start, inline_end) = if writing_direction.is_rtl() {
            (right, left)
        } else {
            (left, right)
        };
        LogicalLengthSides {
            inline_start,
            inline_end,
            block_start: top,
            block_end: bottom,
        }
    } else {
        let inline_reversed = writing_direction.is_flipped_lines() ^ writing_direction.is_rtl();
        let (inline_start, inline_end) = if inline_reversed {
            (bottom, top)
        } else {
            (top, bottom)
        };
        let (block_start, block_end) = if writing_direction.is_flipped_blocks() {
            (right, left)
        } else {
            (left, right)
        };
        LogicalLengthSides {
            inline_start,
            inline_end,
            block_start,
            block_end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::Length;
    use div_style::{BorderStyle, Direction, WritingMode};

    fn px(length: &Length) -> f32 {
        length.value()
    }

    /// The WPT test css-flexbox/gap-001-lr has vertical lines on its body, whose
    /// box fills the viewport; `multicol-sizes-v1` has such a box in a block,
    /// which fits its content.
    #[test]
    fn only_the_document_fills_the_viewport_across_its_lines() {
        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.writing_mode = WritingMode::VerticalLr);
        style.update_derived(|computed| computed.display = div_style::Display::FlowRoot);
        let (width, height) = (LayoutUnit::from_i32(800), LayoutUnit::from_i32(600));
        let parent = ConstraintSpace::for_root(width, height);
        let space =
            |kind| child_space_in(kind, &parent, &style, width, height, width, height, true);
        let document = space(Parent::Viewport);
        assert!(document.stretch_block_size);
        assert_eq!(document.available_inline_size, height);
        let block = space(Parent::Box);
        assert!(!block.stretch_block_size);
        assert!(block.available_inline_size.is_indefinite());
    }

    fn distinctive_style(writing_mode: WritingMode, direction: Direction) -> ComputedStyle {
        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.writing_mode = writing_mode);
        style.update_derived(|computed| computed.direction = direction);
        style.update_derived(|computed| computed.width = Length::px(10.0));
        style.update_derived(|computed| computed.height = Length::px(20.0));
        style.update_derived(|computed| computed.min_width = Length::px(30.0));
        style.update_derived(|computed| computed.min_height = Length::px(40.0));
        style.update_derived(|computed| computed.max_width = Length::px(50.0));
        style.update_derived(|computed| computed.max_height = Length::px(60.0));
        style.update_derived(|computed| computed.margin_top = Length::px(1.0));
        style.update_derived(|computed| computed.margin_right = Length::px(2.0));
        style.update_derived(|computed| computed.margin_bottom = Length::px(3.0));
        style.update_derived(|computed| computed.margin_left = Length::px(4.0));
        style.update_derived(|computed| computed.border_top_width = 5);
        style.update_derived(|computed| computed.border_right_width = 6);
        style.update_derived(|computed| computed.border_bottom_width = 7);
        style.update_derived(|computed| computed.border_left_width = 8);
        style.update_derived(|computed| computed.border_top_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_right_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_bottom_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_left_style = BorderStyle::Solid);
        style
    }

    #[test]
    fn horizontal_projection_is_a_strict_no_op_for_sizes() {
        let style = distinctive_style(WritingMode::HorizontalTb, Direction::Ltr);
        let logical = ResolvedLogicalBox::from_style(&style);
        assert_eq!(px(logical.sizes.inline_size), 10.0);
        assert_eq!(px(logical.sizes.block_size), 20.0);
        assert_eq!(px(logical.sizes.min_inline_size), 30.0);
        assert_eq!(px(logical.sizes.min_block_size), 40.0);
        assert_eq!(px(logical.sizes.max_inline_size), 50.0);
        assert_eq!(px(logical.sizes.max_block_size), 60.0);
        assert_eq!(px(logical.margins.inline_start), 4.0);
        assert_eq!(px(logical.margins.block_start), 1.0);
    }

    #[test]
    fn vertical_rl_projection_swaps_axes_and_maps_edges() {
        let style = distinctive_style(WritingMode::VerticalRl, Direction::Ltr);
        let logical = ResolvedLogicalBox::from_style(&style);
        assert_eq!(px(logical.sizes.inline_size), 20.0);
        assert_eq!(px(logical.sizes.block_size), 10.0);
        assert_eq!(px(logical.margins.inline_start), 1.0);
        assert_eq!(px(logical.margins.inline_end), 3.0);
        assert_eq!(px(logical.margins.block_start), 2.0);
        assert_eq!(px(logical.margins.block_end), 4.0);
        assert_eq!(logical.border.inline_start, LayoutUnit::from_i32(5));
        assert_eq!(logical.border.block_start, LayoutUnit::from_i32(6));
    }

    #[test]
    fn sideways_lr_rtl_combines_line_flip_and_direction() {
        let style = distinctive_style(WritingMode::SidewaysLr, Direction::Rtl);
        let logical = ResolvedLogicalBox::from_style(&style);
        assert_eq!(px(logical.margins.inline_start), 1.0);
        assert_eq!(px(logical.margins.inline_end), 3.0);
        assert_eq!(px(logical.margins.block_start), 4.0);
        assert_eq!(px(logical.margins.block_end), 2.0);
    }

    #[test]
    fn completed_logical_size_converts_to_physical_fragment_size() {
        let style = distinctive_style(WritingMode::VerticalLr, Direction::Ltr);
        let logical = ResolvedLogicalBox::from_style(&style);
        let physical = logical.physical_size(LogicalSize::new(
            LayoutUnit::from_i32(120),
            LayoutUnit::from_i32(80),
        ));
        assert_eq!(physical.width, LayoutUnit::from_i32(80));
        assert_eq!(physical.height, LayoutUnit::from_i32(120));
    }

    #[test]
    fn block_child_boundary_uses_computed_direction_and_transposes_both_bases() {
        let parent =
            ConstraintSpace::for_root(LayoutUnit::from_i32(800), LayoutUnit::from_i32(600));
        let child_style = distinctive_style(WritingMode::VerticalRl, Direction::Rtl);
        let child = block_child_constraint_space(
            &parent,
            &child_style,
            LayoutUnit::from_i32(700),
            LayoutUnit::from_i32(500),
            LayoutUnit::from_i32(600),
            LayoutUnit::from_i32(400),
            false,
        );

        assert_eq!(child.available_inline_size, LayoutUnit::from_i32(500));
        assert_eq!(child.available_block_size, LayoutUnit::from_i32(700));
        assert_eq!(
            child.percentage_resolution_inline_size,
            LayoutUnit::from_i32(400)
        );
        assert_eq!(
            child.percentage_resolution_block_size,
            LayoutUnit::from_i32(600)
        );
        assert!(child.writing_direction.is_flipped_blocks());
        assert!(child.writing_direction.is_rtl());
    }

    #[test]
    fn flex_child_boundary_preserves_parallel_axes() {
        let parent_direction = Direction::Ltr.writing_direction(WritingMode::VerticalLr);
        let parent = ConstraintSpace::for_root_with_writing_direction(
            LayoutUnit::from_i32(800),
            LayoutUnit::from_i32(600),
            parent_direction,
        );
        let child_style = distinctive_style(WritingMode::SidewaysRl, Direction::Rtl);
        let child = flex_child_constraint_space(
            &parent,
            &child_style,
            LayoutUnit::from_i32(500),
            LayoutUnit::from_i32(700),
            LayoutUnit::from_i32(400),
            LayoutUnit::from_i32(600),
        );

        assert_eq!(child.available_inline_size, LayoutUnit::from_i32(500));
        assert_eq!(child.available_block_size, LayoutUnit::from_i32(700));
        assert_eq!(
            child.percentage_resolution_inline_size,
            LayoutUnit::from_i32(400)
        );
        assert_eq!(
            child.percentage_resolution_block_size,
            LayoutUnit::from_i32(600)
        );
        assert!(child.writing_direction.is_flipped_blocks());
        assert!(child.writing_direction.is_rtl());
    }
}

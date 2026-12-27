//! Laying out one grid item in its area (CSS Grid 2, section 6.2 and 11).

use std::sync::Arc;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, WritingDirectionMode, INDEFINITE_SIZE};
use div_style::{ComputedStyle, ItemPosition};

use crate::block::{block_layout_with_layout, resolve_margins};
use crate::constraint_space::ConstraintSpace;
use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;

use super::container::{constrained_item_size, is_replaced_box, layout_parallel_child};
use super::ratio::{used_inline_size, InlineSpace, OwnArea};
use super::self_alignment::item_alignment;
use super::subgrid::{subgridded_axes, with_subgrid, SubgridSpace};
use super::text_run::{layout_text_run, text_run_sizes};

/// How an item sits in its area, in the axes of the grid.
pub(super) struct ItemSpace {
    pub(super) margins: div_geometry::LogicalBoxStrut,
    /// The area without the margins.
    pub(super) available_inline: LayoutUnit,
    pub(super) available_block: LayoutUnit,
    pub(super) justify: ItemPosition,
    pub(super) align: ItemPosition,
    pub(super) stretch_inline: bool,
    pub(super) stretch_block: bool,
    /// `justify-self` and `align-self` are `normal` on a box with a preferred
    /// ratio: it fills the axis if no size in the other one is definite.
    fills: (bool, bool),
}

/// Which margins of an item are `auto`: inline start and end, block start and
/// end.
pub(super) fn auto_margins(style: &ComputedStyle, direction: WritingDirectionMode) -> [bool; 4] {
    let mut inline = (style.margin_left.is_auto(), style.margin_right.is_auto());
    let mut block = (style.margin_top.is_auto(), style.margin_bottom.is_auto());
    if !direction.is_horizontal() {
        (inline, block) = (block, inline);
        if direction.is_flipped_blocks() {
            block = (block.1, block.0);
        }
    }
    if !super::subgrid::runs_forward(direction, true) {
        inline = (inline.1, inline.0);
    }
    [inline.0, inline.1, block.0, block.1]
}

impl ItemSpace {
    /// `area` is the inline and the block size of the item's area. An area
    /// that isn't known yet is indefinite.
    pub(super) fn new(
        doc: &dyn LayoutDocument,
        node: NodeId,
        direction: WritingDirectionMode,
        container: &ComputedStyle,
        area: (LayoutUnit, LayoutUnit),
    ) -> Self {
        let style = &doc.node(node).style;
        let base = if area.0.is_indefinite() {
            LayoutUnit::zero()
        } else {
            area.0
        };
        let margins = resolve_margins(style, base).to_logical(direction);
        let available = |area: LayoutUnit, margins: LayoutUnit| {
            if area.is_indefinite() {
                INDEFINITE_SIZE
            } else {
                (area - margins).clamp_negative_to_zero()
            }
        };
        // A form control stretches like any other box, also where its content
        // is laid out as a replaced one.
        let is_replaced = is_replaced_box(doc, node) && doc.node(node).form_control.is_none();
        let normal_uses_start = is_replaced || style.aspect_ratio.is_some();
        let justify = item_alignment(style, container, direction, true, normal_uses_start);
        let align = item_alignment(style, container, direction, false, normal_uses_start);
        let (inline_size, block_size) = if direction.is_horizontal() {
            (&style.width, &style.height)
        } else {
            (&style.height, &style.width)
        };
        let automatic = auto_margins(style, direction);
        let fills = |columns: bool, margins: [bool; 2]| {
            !is_replaced
                && style.aspect_ratio.is_some()
                && margins == [false, false]
                && item_alignment(style, container, direction, columns, false)
                    == ItemPosition::Stretch
        };
        let fills = (
            fills(true, [automatic[0], automatic[1]]),
            fills(false, [automatic[2], automatic[3]]),
        );
        let parallel = style.writing_mode.is_horizontal() == direction.is_horizontal();
        let own = subgridded_axes(doc, node);
        let subgridded = if parallel { own } else { (own.1, own.0) };
        Self {
            margins,
            available_inline: available(area.0, margins.inline_sum()),
            available_block: available(area.1, margins.block_sum()),
            justify,
            align,
            fills,
            // A subgrid always fills its area in the axes it takes from the
            // grid (section 9).
            stretch_inline: subgridded.0
                || justify == ItemPosition::Stretch
                    && inline_size.is_auto()
                    && !automatic[0]
                    && !automatic[1],
            stretch_block: subgridded.1
                || align == ItemPosition::Stretch
                    && block_size.is_auto()
                    && !automatic[2]
                    && !automatic[3],
        }
    }
}

/// Lay out an item in its area. `text` is what an anonymous item holds.
pub(super) fn layout_grid_child(
    doc: &dyn LayoutDocument,
    node: NodeId,
    text: &[NodeId],
    parent_space: &ConstraintSpace,
    container: &ComputedStyle,
    area: (LayoutUnit, LayoutUnit),
    subgrid: Option<Arc<SubgridSpace>>,
) -> Fragment {
    let direction = parent_space.writing_direction;
    let item = ItemSpace::new(doc, node, direction, container, area);
    let style = &doc.node(node).style;
    let stretch_inline = item.stretch_inline && !area.0.is_indefinite();
    let stretch_block = item.stretch_block && !area.1.is_indefinite();
    let own = subgridded_axes(doc, node);
    let limited = |columns: bool, size: LayoutUnit| {
        let area_size = if columns { area.0 } else { area.1 };
        let parallel = style.writing_mode.is_horizontal() == direction.is_horizontal();
        if if columns == parallel { own.0 } else { own.1 } {
            return size;
        }
        constrained_item_size(doc, node, direction, columns, size, area_size, area.0)
    };
    let available_block = if stretch_block {
        limited(false, item.available_block)
    } else {
        item.available_block
    };
    let parallel = style.writing_mode.is_horizontal() == direction.is_horizontal();
    let (own_area, inline_space, stretches) = if parallel {
        (
            OwnArea {
                inline: area.0,
                block: area.1,
                stretched_block: stretch_block.then_some(item.available_block),
            },
            (item.available_inline, item.fills.0),
            stretch_inline,
        )
    } else {
        (
            OwnArea {
                inline: area.1,
                block: area.0,
                stretched_block: stretch_inline.then_some(item.available_inline),
            },
            (item.available_block, item.fills.1),
            stretch_block,
        )
    };
    let from_ratio = if stretches {
        None
    } else {
        let space = if inline_space.1 {
            InlineSpace::Fill(inline_space.0)
        } else {
            InlineSpace::Fit(inline_space.0)
        };
        used_inline_size(doc, node, own_area, space)
    };
    with_subgrid(node, subgrid.as_ref(), || {
        if style.writing_mode.is_horizontal() == direction.is_horizontal() {
            return layout_parallel_child(
                doc,
                node,
                text,
                parent_space,
                item.available_inline,
                available_block,
                area.0,
                area.1,
                stretch_inline,
                stretch_block,
                subgrid.as_ref(),
                (own_area, from_ratio),
            );
        }
        // A perpendicular item: its inline axis is the grid's block axis.
        let own_direction = style.direction.writing_direction(style.writing_mode);
        let mut fixed_inline = stretch_block;
        let mut own_inline = available_block;
        let inline_size = if own_direction.is_horizontal() {
            &style.width
        } else {
            &style.height
        };
        if let Some(size) = from_ratio {
            own_inline = size;
            fixed_inline = true;
        } else if !stretch_block && inline_size.is_auto() && doc.node(node).replaced.is_none() {
            let (min, max) = if !text.is_empty() {
                let sizes = text_run_sizes(doc, node, text);
                (sizes.min, sizes.max)
            } else if own_direction.is_horizontal() {
                let sizes =
                    crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout(doc, node);
                (sizes.min, sizes.max)
            } else {
                super::vertical_sizes::vertical_inline_sizes(doc, node)
            };
            own_inline = if own_inline.is_indefinite() {
                max
            } else {
                crate::intrinsic_sizing::shrink_to_fit_inline_size(min, max, own_inline)
            };
            own_inline = limited(false, own_inline);
            fixed_inline = true;
        }
        let own_block = if stretch_inline {
            limited(true, item.available_inline)
        } else {
            INDEFINITE_SIZE
        };
        let mut space = ConstraintSpace::for_block_child_with_writing_direction(
            own_inline,
            own_block,
            area.1,
            area.0,
            true,
            own_direction,
        );
        space.first_line_context = parent_space.first_line_context.clone();
        space.subgrid = subgrid.as_ref().map(|subgrid| (node, subgrid.clone()));
        space.is_fixed_inline_size = fixed_inline;
        space.stretch_inline_size = stretch_block;
        space.is_fixed_block_size = stretch_inline;
        space.stretch_block_size = stretch_inline;
        if !text.is_empty() {
            return layout_text_run(doc, node, text, &space);
        }
        block_layout_with_layout(doc, node, &space)
    })
}

//! Items whose inline size follows from their block size.
//!
//! A box with an aspect ratio and a definite block size takes its inline size
//! through the ratio (CSS Sizing 4, section 5.1), and one that holds a canvas
//! or an image with a percentage block size gets its content's width the same
//! way. In a grid the block size can come from the rows, so the columns are
//! sized with the sizes of the rows (CSS Grid 2, section 12.1).
//!
//! Every size here is in the item's own axes.

use div_dom::{ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length, LengthType, WritingDirectionMode, INDEFINITE_SIZE};
use div_style::{BoxSizing, ComputedStyle, Display, ItemPosition};

use crate::block::{resolve_border, resolve_padding};
use crate::intrinsic_sizing::{
    compute_intrinsic_inline_sizes_with_block_size_with_layout,
    compute_logical_intrinsic_inline_sizes_with_block_size,
    has_block_dependent_replaced_descendant, shrink_to_fit_inline_size,
};
use crate::layout_context::LayoutDocument;

use super::container::{definite_sizes, is_replaced_box};
use super::self_alignment::item_alignment;
use super::template::RepeatSpace;
use super::vertical_sizes::content_sizes;

/// The area of an item in the item's axes.
#[derive(Clone, Copy)]
pub(super) struct OwnArea {
    /// The basis for percentages.
    pub(super) inline: LayoutUnit,
    pub(super) block: LayoutUnit,
    /// The block size without the margins, if the item is stretched to it.
    pub(super) stretched_block: Option<LayoutUnit>,
}

/// How a box of automatic inline size uses the inline size of its area.
#[derive(Clone, Copy)]
pub(super) enum InlineSpace {
    /// `normal` alignment fills it, unless the block size decides.
    Fill(LayoutUnit),
    /// The other alignments leave the box as wide as its content.
    Fit(LayoutUnit),
}

struct RatioBox<'a> {
    doc: &'a dyn LayoutDocument,
    node: NodeId,
    /// The inline size for a block size of one.
    inline_per_block: f32,
    /// The ratio is that of the border box.
    of_border_box: bool,
    inline_edges: LayoutUnit,
    block_edges: LayoutUnit,
    /// The preferred, minimum and maximum size of the content box.
    inline: RepeatSpace,
    block: RepeatSpace,
    replaced: bool,
    automatic_minimum: bool,
}

/// Whether the content of an item of this inline size decides how wide it is.
/// A percentage depends on the size of the grid itself.
fn follows_content(length: &Length) -> bool {
    length.is_auto() || length.is_content_or_intrinsic() || is_percentage(length)
}

fn is_percentage(length: &Length) -> bool {
    length.is_percent() || length.length_type() == LengthType::Calculated
}

fn own_direction(style: &ComputedStyle) -> WritingDirectionMode {
    style.direction.writing_direction(style.writing_mode)
}

/// The natural ratio of a replaced box, or the preferred one, and whether it
/// is that of the border box.
fn used_ratio(doc: &dyn LayoutDocument, node: NodeId) -> Option<((f32, f32), bool)> {
    let item = doc.node(node);
    let positive = |ratio: &(f32, f32)| ratio.0 > 0.0 && ratio.1 > 0.0;
    let natural = item
        .replaced
        .and_then(|content| content.intrinsic_ratio)
        .filter(positive);
    let preferred = item.style.aspect_ratio.as_ref();
    match preferred.filter(|ratio| positive(&ratio.ratio)) {
        Some(ratio) if ratio.auto_flag => Some((natural.unwrap_or(ratio.ratio), false)),
        Some(ratio) => Some((ratio.ratio, item.style.box_sizing == BoxSizing::BorderBox)),
        None => natural.map(|ratio| (ratio, false)),
    }
}

impl<'a> RatioBox<'a> {
    fn new(doc: &'a dyn LayoutDocument, node: NodeId, area: OwnArea) -> Option<Self> {
        let style = &doc.node(node).style;
        let direction = own_direction(style);
        let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
        if !follows_content(sizes.inline_size) {
            return None;
        }
        let ((width, height), of_border_box) = used_ratio(doc, node)?;
        let base = if area.inline.is_indefinite() {
            LayoutUnit::zero()
        } else {
            area.inline
        };
        let border = resolve_border(style).to_logical(direction);
        let padding = resolve_padding(style, base).to_logical(direction);
        let inline_edges = border.inline_sum() + padding.inline_sum();
        let block_edges = border.block_sum() + padding.block_sum();
        let limits = |sizes: [&Length; 3], base: LayoutUnit, edges: LayoutUnit| {
            definite_sizes(sizes, base, edges, LayoutUnit::zero(), style.box_sizing)
        };
        Some(Self {
            doc,
            node,
            inline_per_block: if direction.is_horizontal() {
                width / height
            } else {
                height / width
            },
            of_border_box,
            inline_edges,
            block_edges,
            inline: limits(
                [
                    sizes.inline_size,
                    sizes.min_inline_size,
                    sizes.max_inline_size,
                ],
                area.inline,
                inline_edges,
            ),
            block: limits(
                [sizes.block_size, sizes.min_block_size, sizes.max_block_size],
                area.block,
                block_edges,
            ),
            replaced: is_replaced_box(doc, node),
            automatic_minimum: sizes.min_inline_size.is_auto(),
        })
    }

    /// The content-box inline size that a content-box block size gives.
    fn transferred(&self, block: LayoutUnit) -> LayoutUnit {
        let (inside, outside) = if self.of_border_box {
            (self.block_edges, self.inline_edges)
        } else {
            (LayoutUnit::zero(), LayoutUnit::zero())
        };
        let size = LayoutUnit::from_f32((block + inside).to_f32() * self.inline_per_block);
        (size - outside).clamp_negative_to_zero()
    }

    fn limited(&self, size: LayoutUnit) -> LayoutUnit {
        size.min_of(self.inline.maximum.unwrap_or(LayoutUnit::max()))
            .max_of(self.inline.minimum.unwrap_or(LayoutUnit::zero()))
    }

    /// `size` within the limits of both axes. Those of the block axis come
    /// through the ratio (CSS Sizing 4, section 5.2).
    fn limited_by_both(&self, size: LayoutUnit) -> LayoutUnit {
        let mut size = size;
        if let Some(maximum) = self.block.maximum {
            let maximum = self
                .transferred(maximum)
                .max_of(self.inline.minimum.unwrap_or(LayoutUnit::zero()));
            size = size.min_of(maximum);
        }
        // Without a minimum the box is still as high as its own edges.
        let minimum = self
            .transferred(self.block.minimum.unwrap_or(LayoutUnit::zero()))
            .min_of(self.inline.maximum.unwrap_or(LayoutUnit::max()));
        size = size.max_of(minimum);
        self.limited(size)
    }

    /// The content-box inline size if the block size is definite. A box that
    /// isn't replaced stays as wide as its content by default.
    fn from_block_size(&self, stretched: Option<LayoutUnit>) -> Option<LayoutUnit> {
        let style = &self.doc.node(self.node).style;
        let automatic = crate::ResolvedLogicalBox::from_style(style)
            .sizes
            .block_size
            .is_auto();
        let block = if !self.block.available.is_indefinite() {
            self.block.available
        } else {
            (stretched.filter(|_| automatic)? - self.block_edges).clamp_negative_to_zero()
        };
        let block = block
            .min_of(self.block.maximum.unwrap_or(LayoutUnit::max()))
            .max_of(self.block.minimum.unwrap_or(LayoutUnit::zero()));
        let mut size = self.transferred(block);
        if !self.replaced
            && self.automatic_minimum
            && !crate::scroll_area::is_scroll_container(self.doc, self.node)
        {
            size = size.max_of(self.content().0);
        }
        Some(self.limited(size))
    }

    /// The min-content and max-content size of the content box.
    fn content(&self) -> (LayoutUnit, LayoutUnit) {
        let (min, max) = content_sizes(self.doc, self.node);
        let inside = |size: LayoutUnit| (size - self.inline_edges).clamp_negative_to_zero();
        (inside(min), inside(max))
    }
}

/// Whether an item is stretched to the block size of its area as far as its
/// contribution to the columns is concerned, where `normal` stretches every
/// box that isn't replaced. `block_axis_is_columns` is for perpendicular items.
pub(super) fn contribution_stretches(
    doc: &dyn LayoutDocument,
    node: NodeId,
    container: &ComputedStyle,
    direction: WritingDirectionMode,
    block_axis_is_columns: bool,
) -> bool {
    let style = &doc.node(node).style;
    let replaced = is_replaced_box(doc, node) && doc.node(node).form_control.is_none();
    let automatic = super::item_layout::auto_margins(style, direction);
    let margins = if block_axis_is_columns {
        [automatic[0], automatic[1]]
    } else {
        [automatic[2], automatic[3]]
    };
    margins == [false, false]
        && item_alignment(style, container, direction, block_axis_is_columns, replaced)
            == ItemPosition::Stretch
}

/// Whether the inline contribution of an item changes with the block size of
/// its area.
pub(super) fn depends_on_area(doc: &dyn LayoutDocument, node: NodeId, stretches: bool) -> bool {
    if doc.node(node).tag == ElementTag::Text {
        return false;
    }
    let style = &doc.node(node).style;
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    if !follows_content(sizes.inline_size) {
        return false;
    }
    let follows_area = stretches && sizes.block_size.is_auto()
        || [sizes.block_size, sizes.min_block_size, sizes.max_block_size]
            .into_iter()
            .any(is_percentage);
    follows_area && (used_ratio(doc, node).is_some() || holds_dependent_box(doc, node))
}

fn holds_dependent_box(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    !doc.node(node).style.display.is_grid()
        && (has_block_dependent_replaced_descendant(doc, node) || holds_ratio_box(doc, node))
}

/// Whether a box with a preferred ratio follows the block size of `node`, and
/// nothing else in between is as wide as text or floats beside each other.
fn holds_ratio_box(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    let display = doc.node(node).style.display;
    if !(display.is_flex() || display == Display::Block || display == Display::FlowRoot) {
        return false;
    }
    let mut found = false;
    for child in doc.children(node) {
        let child_node = doc.node(child);
        let style = &child_node.style;
        if style.display == Display::None || style.position.is_absolutely_positioned() {
            continue;
        }
        if child_node.tag == ElementTag::Text
            || style.display.is_inline_level()
            || style.float != div_style::Float::None
        {
            return false;
        }
        let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
        let depends = [sizes.block_size, sizes.min_block_size, sizes.max_block_size]
            .into_iter()
            .any(is_percentage);
        found |= depends && (style.aspect_ratio.is_some() || holds_ratio_box(doc, child));
    }
    found
}

/// The border-box block size of an item, if it is definite in `area`.
fn definite_block_size(
    doc: &dyn LayoutDocument,
    node: NodeId,
    area: OwnArea,
) -> Option<LayoutUnit> {
    let style = &doc.node(node).style;
    let direction = own_direction(style);
    let base = if area.inline.is_indefinite() {
        LayoutUnit::zero()
    } else {
        area.inline
    };
    let edges = resolve_border(style).to_logical(direction).block_sum()
        + resolve_padding(style, base)
            .to_logical(direction)
            .block_sum();
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    let block = definite_sizes(
        [sizes.block_size, sizes.min_block_size, sizes.max_block_size],
        area.block,
        edges,
        LayoutUnit::zero(),
        style.box_sizing,
    );
    let size = if !block.available.is_indefinite() {
        block.available
    } else {
        let stretched = area
            .stretched_block
            .filter(|_| sizes.block_size.is_auto())?;
        (stretched - edges).clamp_negative_to_zero()
    };
    Some(
        size.min_of(block.maximum.unwrap_or(LayoutUnit::max()))
            .max_of(block.minimum.unwrap_or(LayoutUnit::zero()))
            + edges,
    )
}

/// The min-content and max-content size of an item that holds a box whose
/// width follows from a percentage of the item's block size.
pub(super) fn holder_sizes(
    doc: &dyn LayoutDocument,
    node: NodeId,
    area: OwnArea,
) -> Option<(LayoutUnit, LayoutUnit)> {
    if doc.node(node).tag == ElementTag::Text || !holds_dependent_box(doc, node) {
        return None;
    }
    let block = definite_block_size(doc, node, area)?;
    let base = if area.inline.is_indefinite() {
        LayoutUnit::zero()
    } else {
        area.inline
    };
    let sizes = if own_direction(&doc.node(node).style).is_horizontal() {
        compute_intrinsic_inline_sizes_with_block_size_with_layout(doc, node, block, base)
    } else {
        compute_logical_intrinsic_inline_sizes_with_block_size(doc, node, block)
    };
    Some((sizes.min, sizes.max))
}

/// The border-box inline size of a replaced item whose minimum or maximum
/// block size is a percentage of its area.
fn replaced_sizes(doc: &dyn LayoutDocument, node: NodeId, area: OwnArea) -> Option<LayoutUnit> {
    let style = &doc.node(node).style;
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    if area.block.is_indefinite()
        || !own_direction(style).is_horizontal()
        || ![sizes.min_block_size, sizes.max_block_size]
            .into_iter()
            .any(is_percentage)
    {
        return None;
    }
    let area_inline = if area.inline.is_indefinite() {
        LayoutUnit::zero()
    } else {
        area.inline
    };
    if !area.inline.is_indefinite() && crate::natural_sizes::fills_its_container(doc, node) {
        let laid_out = crate::natural_sizes::filling_box(doc, node, area_inline, area.block);
        return Some(laid_out.size.width);
    }
    let sizes = compute_intrinsic_inline_sizes_with_block_size_with_layout(
        doc,
        node,
        area.block,
        area_inline,
    );
    Some(sizes.max)
}

/// The border-box min-content and max-content contribution of an item, where
/// the block size of its area has a part in them.
pub(super) fn inline_contribution(
    doc: &dyn LayoutDocument,
    node: NodeId,
    area: OwnArea,
) -> Option<(LayoutUnit, LayoutUnit)> {
    if doc.node(node).tag == ElementTag::Text {
        return None;
    }
    let area = OwnArea {
        inline: INDEFINITE_SIZE,
        ..area
    };
    let Some(item) = RatioBox::new(doc, node, area) else {
        let style = &doc.node(node).style;
        let direction = own_direction(style);
        let inline_size = crate::ResolvedLogicalBox::from_style(style)
            .sizes
            .inline_size;
        if !follows_content(inline_size) {
            return None;
        }
        let (min, max) = holder_sizes(doc, node, area)?;
        let limited = |size: LayoutUnit| {
            super::container::constrained_item_size(
                doc,
                node,
                direction,
                true,
                size,
                INDEFINITE_SIZE,
                LayoutUnit::zero(),
            )
        };
        return Some((limited(min), limited(max)));
    };
    if let Some(size) = item.from_block_size(area.stretched_block) {
        let size = size + item.inline_edges;
        return Some((size, size));
    }
    if item.replaced {
        return replaced_sizes(doc, node, area).map(|size| (size, size));
    }
    let (min, max) = item.content();
    Some((
        item.limited_by_both(min) + item.inline_edges,
        item.limited_by_both(max) + item.inline_edges,
    ))
}

/// The border-box inline size of an item with a ratio in its area.
pub(super) fn used_inline_size(
    doc: &dyn LayoutDocument,
    node: NodeId,
    area: OwnArea,
    space: InlineSpace,
) -> Option<LayoutUnit> {
    if doc.node(node).tag == ElementTag::Text {
        return None;
    }
    let style = &doc.node(node).style;
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    if !sizes.inline_size.is_auto() {
        return None;
    }
    let item = RatioBox::new(doc, node, area)?;
    if let Some(size) = item.from_block_size(area.stretched_block) {
        return Some(size + item.inline_edges);
    }
    if item.replaced {
        return replaced_sizes(doc, node, area);
    }
    let size = match space {
        InlineSpace::Fill(available) if !available.is_indefinite() => {
            (available - item.inline_edges).clamp_negative_to_zero()
        }
        InlineSpace::Fill(_) => item.content().1,
        InlineSpace::Fit(available) => {
            let (min, max) = item.content();
            if available.is_indefinite() {
                max
            } else {
                let available = (available - item.inline_edges).clamp_negative_to_zero();
                shrink_to_fit_inline_size(min, max, available)
            }
        }
    };
    Some(item.limited_by_both(size) + item.inline_edges)
}

/// The sizes of a grid with a ratio in its inline axis, where definite sizes
/// in the block axis count through the ratio.
pub(super) fn repeat_space(
    style: &ComputedStyle,
    inline: RepeatSpace,
    block: RepeatSpace,
    inline_edges: LayoutUnit,
    block_edges: LayoutUnit,
) -> RepeatSpace {
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    let ratio = style.aspect_ratio.as_ref();
    let Some(ratio) = ratio.filter(|ratio| ratio.ratio.0 > 0.0 && ratio.ratio.1 > 0.0) else {
        return inline;
    };
    if !sizes.inline_size.is_auto() {
        return inline;
    }
    let inline_per_block = if own_direction(style).is_horizontal() {
        ratio.ratio.0 / ratio.ratio.1
    } else {
        ratio.ratio.1 / ratio.ratio.0
    };
    let of_border_box = !ratio.auto_flag && style.box_sizing == BoxSizing::BorderBox;
    let transferred = |size: LayoutUnit| {
        let (inside, outside) = if of_border_box {
            (block_edges, inline_edges)
        } else {
            (LayoutUnit::zero(), LayoutUnit::zero())
        };
        let size = LayoutUnit::from_f32((size + inside).to_f32() * inline_per_block);
        (size - outside).clamp_negative_to_zero()
    };
    let minimum = block
        .minimum
        .map(|minimum| transferred(minimum).min_of(inline.maximum.unwrap_or(LayoutUnit::max())));
    let maximum = block.maximum.map(transferred);
    RepeatSpace {
        available: if inline.available.is_indefinite() && !block.available.is_indefinite() {
            transferred(block.available)
        } else {
            inline.available
        },
        minimum: match (inline.minimum, minimum) {
            (Some(own), Some(other)) => Some(own.max_of(other)),
            (own, other) => own.or(other),
        },
        maximum: match (inline.maximum, maximum) {
            (Some(own), Some(other)) => Some(own.min_of(other)),
            (own, other) => own.or(other),
        },
    }
}

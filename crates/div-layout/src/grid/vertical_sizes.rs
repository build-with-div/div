//! The intrinsic sizes of a box with a vertical writing mode in its inline
//! axis, which is its height (CSS Sizing 3, section 5).

use div_dom::{ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length, LengthType, INDEFINITE_SIZE};
use div_style::{BoxSizing, ComputedStyle, Display};

use crate::block::{block_layout_with_layout, resolve_border, resolve_margins, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_layout;
use crate::layout_context::LayoutDocument;

/// The min-content and the max-content size.
type Sizes = (LayoutUnit, LayoutUnit);

/// The border-box heights of `node`, a box with a vertical writing mode.
pub(super) fn vertical_inline_sizes(doc: &dyn LayoutDocument, node: NodeId) -> Sizes {
    let style = &doc.node(node).style;
    let edges = resolve_border(style).block_sum()
        + resolve_padding(style, LayoutUnit::zero()).block_sum();
    let border_box = |length: &Length| fixed_border_box(style, length, edges);
    let (mut min, mut max) = match border_box(&style.height) {
        Some(size) => (size, size),
        None => {
            let sizes = content_sizes(doc, node, edges);
            match style.height.length_type() {
                LengthType::MinContent => (sizes.0, sizes.0),
                LengthType::MaxContent => (sizes.1, sizes.1),
                _ => sizes,
            }
        }
    };
    if let Some(limit) = border_box(&style.max_height) {
        (min, max) = (min.min_of(limit), max.min_of(limit));
    }
    if let Some(limit) = border_box(&style.min_height) {
        (min, max) = (min.max_of(limit), max.max_of(limit));
    }
    (min, max)
}

fn fixed_border_box(style: &ComputedStyle, length: &Length, edges: LayoutUnit) -> Option<LayoutUnit> {
    length.is_fixed().then(|| {
        let size = LayoutUnit::from_f32(length.value());
        if style.box_sizing == BoxSizing::BorderBox {
            size.max_of(edges)
        } else {
            size + edges
        }
    })
}

fn content_sizes(doc: &dyn LayoutDocument, node: NodeId, edges: LayoutUnit) -> Sizes {
    let data = doc.node(node);
    let is_block_container = matches!(
        data.style.display,
        Display::Block | Display::InlineBlock | Display::FlowRoot | Display::ListItem
    );
    let own = || {
        let sizes = compute_intrinsic_inline_sizes_with_layout(doc, node);
        (sizes.min, sizes.max)
    };
    if data.tag == ElementTag::Text || data.replaced.is_some() || !is_block_container {
        return own();
    }
    let children: Vec<NodeId> = doc
        .children(node)
        .filter(|child| {
            let style = &doc.node(*child).style;
            style.display != Display::None && !style.position.is_absolutely_positioned()
        })
        .collect();
    let has_boxes = children.iter().any(|child| {
        doc.node(*child).tag != ElementTag::Text && doc.node(*child).style.display != Display::Inline
    });
    if !has_boxes {
        return own();
    }
    // Boxes in a line follow each other in it, and blocks lie side by side.
    let mut line: Sizes = (LayoutUnit::zero(), LayoutUnit::zero());
    let mut widest: Sizes = line;
    for child in children {
        let style = &doc.node(child).style;
        let text = doc.node(child).tag == ElementTag::Text;
        let in_line = text
            || matches!(
                style.display,
                Display::Inline
                    | Display::InlineBlock
                    | Display::InlineFlex
                    | Display::InlineGrid
                    | Display::InlineTable
            );
        let sizes = child_sizes(doc, child);
        if in_line {
            line = (line.0.max_of(sizes.0), line.1 + sizes.1);
        } else {
            line = (LayoutUnit::zero(), LayoutUnit::zero());
            widest = (widest.0.max_of(sizes.0), widest.1.max_of(sizes.1));
        }
        widest = (widest.0.max_of(line.0), widest.1.max_of(line.1));
    }
    (widest.0 + edges, widest.1 + edges)
}

/// The margin-box heights of a child.
fn child_sizes(doc: &dyn LayoutDocument, child: NodeId) -> Sizes {
    let data = doc.node(child);
    if data.tag == ElementTag::Text {
        let sizes = compute_intrinsic_inline_sizes_with_layout(doc, child);
        return (sizes.min, sizes.max);
    }
    let margins = resolve_margins(&data.style, LayoutUnit::zero()).block_sum();
    let (min, max) = if data.style.writing_mode.is_horizontal() {
        let edges = resolve_border(&data.style).block_sum()
            + resolve_padding(&data.style, LayoutUnit::zero()).block_sum();
        let height = fixed_border_box(&data.style, &data.style.height, edges).unwrap_or_else(|| {
            let widths = compute_intrinsic_inline_sizes_with_layout(doc, child);
            let mut space = ConstraintSpace::for_block_child_with_writing_direction(
                widths.max,
                INDEFINITE_SIZE,
                LayoutUnit::zero(),
                INDEFINITE_SIZE,
                true,
                data.style.direction.writing_direction(data.style.writing_mode),
            );
            space.is_fixed_inline_size = data.style.width.is_auto();
            block_layout_with_layout(doc, child, &space).size.height
        });
        (height, height)
    } else {
        vertical_inline_sizes(doc, child)
    };
    (min + margins, max + margins)
}

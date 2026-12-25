//! The intrinsic sizes of a box with a vertical writing mode in its inline
//! axis, which is its height (CSS Sizing 3, section 5).

use div_dom::NodeId;
use div_geometry::{LayoutUnit, Length, LengthType};
use div_style::{BoxSizing, ComputedStyle};

use crate::block::{resolve_border, resolve_padding};
use crate::intrinsic_sizing::compute_logical_intrinsic_inline_sizes;
use crate::layout_context::LayoutDocument;

use super::compute_grid_intrinsic_sizes_with_layout;

/// The min-content and the max-content size.
type Sizes = (LayoutUnit, LayoutUnit);

/// The border-box heights of `node`, a box with a vertical writing mode.
pub(crate) fn vertical_inline_sizes(doc: &dyn LayoutDocument, node: NodeId) -> Sizes {
    let style = &doc.node(node).style;
    let edges =
        resolve_border(style).block_sum() + resolve_padding(style, LayoutUnit::zero()).block_sum();
    let border_box = |length: &Length| fixed_border_box(style, length, edges);
    let (mut min, mut max) = match border_box(&style.height) {
        Some(size) => (size, size),
        None => {
            let sizes = content_sizes(doc, node);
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

fn fixed_border_box(
    style: &ComputedStyle,
    length: &Length,
    edges: LayoutUnit,
) -> Option<LayoutUnit> {
    length.is_fixed().then(|| {
        let size = LayoutUnit::from_f32(length.value());
        if style.box_sizing == BoxSizing::BorderBox {
            size.max_of(edges)
        } else {
            size + edges
        }
    })
}

/// The border-box sizes in the inline axis that the content of `node` gives.
pub(super) fn content_sizes(doc: &dyn LayoutDocument, node: NodeId) -> Sizes {
    if doc.node(node).style.display.is_grid() {
        let sizes = compute_grid_intrinsic_sizes_with_layout(doc, node);
        return (sizes.min_content_inline_size, sizes.max_content_inline_size);
    }
    let sizes = compute_logical_intrinsic_inline_sizes(doc, node);
    (sizes.min, sizes.max)
}

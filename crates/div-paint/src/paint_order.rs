//! Ordinary child phases shared by fragment painting and input ordering.

use div_dom::{Document, NodeId};
use div_style::{Display, Float, Position, Transform2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InFlowPaintPhase {
    BlockBackground,
    Float,
    Atomic,
    StackingContext,
}

/// The phase in which the box of `node_id` is painted among its siblings.
pub fn in_flow_paint_phase(node_id: NodeId, doc: &Document) -> InFlowPaintPhase {
    let style = &doc.node(node_id).style;
    if is_grid_item_with_z_index(node_id, doc)
        || style.position != Position::Static
        || style.opacity < 1.0
        || style.transform != Transform2D::IDENTITY
        || style.filter_blur > 0.0
        || style.filter_grayscale > 0.0
        || style.clip_path_inset.is_some()
        || !style.mask_layers.is_empty()
        || style.has_paint_containment()
    {
        InFlowPaintPhase::StackingContext
    } else if style.float != Float::None {
        InFlowPaintPhase::Float
    } else if style.display.is_inline_level() || style.display.is_flex() || style.display.is_grid()
    {
        InFlowPaintPhase::Atomic
    } else {
        InFlowPaintPhase::BlockBackground
    }
}

/// Whether the box is a grid item with a `z-index`. The item then takes part
/// in z-axis ordering and is a stacking context, even with `position: static`
/// (CSS Grid 2, section 6.5).
pub fn is_grid_item_with_z_index(node_id: NodeId, doc: &Document) -> bool {
    if doc.node(node_id).style.z_index.is_none() {
        return false;
    }
    let mut parent_id = doc.node(node_id).parent;
    while !parent_id.is_none() && doc.node(parent_id).style.display == Display::Contents {
        parent_id = doc.node(parent_id).parent;
    }
    !parent_id.is_none() && doc.node(parent_id).style.display.is_grid()
}

//! Ordinary child phases shared by fragment painting and input ordering.

use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::{AppliedTransform, ComputedStyle, Display, Float, Position, Transform2D};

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
        || has_stacking_effect(style)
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

/// Whether an effect of the style makes the box a stacking context, whatever
/// its position is.
pub fn has_stacking_effect(style: &ComputedStyle) -> bool {
    style.opacity < 1.0
        || style.transform != Transform2D::IDENTITY
        || style.has_compositing_effect()
        || !style.perspective.is_none()
        || style.transform_style == div_style::TransformStyle::Preserve3d
        || style.filter_blur > 0.0
        || style.filter_grayscale > 0.0
        || style.has_clip_path()
        || style.has_mask()
        || style.has_paint_containment()
}

/// The children of `node` in the order in which they are painted: the items of
/// a flex container or a grid follow their `order`, and children with
/// `display: contents` are replaced by theirs. An absolutely positioned child
/// counts as `order: 0` (CSS Grid 2, section 6.3; CSS Flexbox 1, section 5.4).
pub fn source_children(doc: &Document, node: NodeId) -> Vec<NodeId> {
    fn flatten(doc: &Document, node: NodeId, output: &mut Vec<NodeId>) {
        for child in doc.children(node) {
            match doc.node(child).style.display {
                Display::None => {}
                Display::Contents => flatten(doc, child, output),
                _ => output.push(child),
            }
        }
    }
    let display = doc.node(node).style.display;
    if !display.is_flex() && !display.is_grid() {
        return doc.children(node).collect();
    }
    let mut children = Vec::new();
    flatten(doc, node, &mut children);
    children.sort_by_key(|child| {
        let style = &doc.node(*child).style;
        if style.position.is_absolutely_positioned() {
            0
        } else {
            style.order
        }
    });
    children
}

/// Whether the box is a grid item with a `z-index`. The item then takes part
/// in z-axis ordering and is a stacking context, even with `position: static`
/// (CSS Grid 2, section 6.5).
pub fn is_grid_item_with_z_index(node_id: NodeId, doc: &Document) -> bool {
    doc.node(node_id).style.z_index.is_some()
        && container(node_id, doc).is_some_and(Display::is_grid)
}

/// Whether the box is an item of a flex container or a grid with a `z-index`
/// (CSS Flexbox 1, section 5.4).
pub fn is_item_with_z_index(node_id: NodeId, doc: &Document) -> bool {
    doc.node(node_id).style.z_index.is_some()
        && container(node_id, doc).is_some_and(|display| display.is_grid() || display.is_flex())
}

/// The `display` of the box around `node_id`.
fn container(node_id: NodeId, doc: &Document) -> Option<Display> {
    let mut parent_id = doc.node(node_id).parent;
    while !parent_id.is_none() && doc.node(parent_id).style.display == Display::Contents {
        parent_id = doc.node(parent_id).parent;
    }
    (!parent_id.is_none()).then(|| doc.node(parent_id).style.display)
}

/// How near the centre of `child` is in the scene `parent` maps into, in
/// steps of 1/256 pixel; `around` is the corner its offset counts from. The
/// scene's planes are ordered by it, so two that cross are not cut apart.
pub fn scene_depth(parent: AppliedTransform, child: &Fragment, around: PhysicalOffset) -> i64 {
    let mut to_scene = parent.concat(AppliedTransform::translation(
        (around.left + child.offset.left).to_f32(),
        (around.top + child.offset.top).to_f32(),
    ));
    if let Some(transform) = &child.resolved_transform {
        to_scene = to_scene.concat(transform.local_applied);
    }
    let (x, y) = (
        child.size.width.to_f64() / 2.0,
        child.size.height.to_f64() / 2.0,
    );
    let m = &to_scene.matrix.0;
    let z = m[2] * x + m[6] * y + m[14];
    let w = m[3] * x + m[7] * y + m[15];
    (z / w * 256.0).round() as i64
}

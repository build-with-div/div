//! Offset metrics: `offsetParent`, `offsetLeft`, `offsetTop`, `offsetWidth`
//! and `offsetHeight`, as CSSOM View section 7 (extensions to the
//! `HTMLElement` interface) defines them.
//!
//! Every value is untransformed layout geometry: transforms and scroll
//! offsets do not move it. The rules below follow the specification where
//! pinned Chromium 147 agrees with it, and Chromium's observed
//! behavior where it does not (`tests/fidelity/fixtures/offset-metrics-v1`,
//! recorded by `tools/qualification/capture_offset_metrics_oracle.py`):
//!
//! - an ancestor that contains positioned descendants (a transform or layout
//!   or paint containment) is an offset parent as well as a positioned one;
//! - a fixed-position element's offset parent is the nearest ancestor that
//!   contains fixed descendants, or none;
//! - offsets from an inline offset parent start at its border edge, not its
//!   padding edge;
//! - the width and height bound every box fragment of the element, in each
//!   column, and the left and top come from the first one;
//! - every value rounds its layout unit half up, also when negative.
//!
//! The engine's root node is the viewport, above `<html>`. It has no offset
//! parent, its size is the viewport's, and offsets from it start at the
//! initial containing block's origin. An element whose offset parent would
//! be the viewport is measured from there: divui reports `<body>` as that
//! offset parent (CSSOM View), and no offset parent for `<html>` and
//! `<body>`, whose sizes are their own border boxes.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, NodeId};
use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect};
use div_layout::{Fragment, ScrollArea};
use div_style::{ComputedStyle, Display, Position};

/// An element's offset parent and integer offset dimensions, as returned by
/// [`Engine::offset_metrics`]: the values behind `offsetParent`,
/// `offsetLeft`, `offsetTop`, `offsetWidth` and `offsetHeight`. All zero,
/// with no parent, for an element without a layout box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OffsetMetrics {
    /// The element that `left` and `top` are measured from. `None` for the
    /// root, an element without a layout box and a fixed-position element no
    /// ancestor contains.
    pub parent: Option<NodeHandle>,
    /// From the parent's padding edge (border edge for an inline parent or
    /// the root) to the left border edge of the element's first box.
    pub left: i32,
    /// The same distance to the top border edge of the first box.
    pub top: i32,
    /// Width of the box bounding all of the element's fragments.
    pub width: i32,
    /// Height of the box bounding all of the element's fragments.
    pub height: i32,
}

/// The border boxes of `node`'s fragments in tree order, in untransformed and
/// unscrolled layout coordinates from the root fragment's origin.
fn collect_border_boxes(
    fragment: &Fragment,
    node: NodeId,
    origin: PhysicalOffset,
    out: &mut Vec<(PhysicalRect, bool)>,
) {
    let here = PhysicalOffset::new(
        origin.left + fragment.offset.left,
        origin.top + fragment.offset.top,
    );
    if fragment.node_id == node && fragment.owns_element_box() {
        let local = fragment.border_box_rect();
        out.push((
            PhysicalRect::new(
                PhysicalOffset::new(here.left + local.offset.left, here.top + local.offset.top),
                local.size,
            ),
            fragment.is_inline_box_fragment,
        ));
    }
    for child in &fragment.children {
        collect_border_boxes(child, node, here, out);
    }
}

/// The first fragment of `node` that owns its box, for its used border.
fn first_owned_fragment(fragment: &Fragment, node: NodeId) -> Option<&Fragment> {
    if fragment.node_id == node && fragment.owns_element_box() {
        return Some(fragment);
    }
    fragment
        .children
        .iter()
        .find_map(|child| first_owned_fragment(child, node))
}

fn contains_fixed_descendants(style: &ComputedStyle) -> bool {
    style.has_transform_containing_block()
        || style.has_layout_containment()
        || style.has_paint_containment()
}

fn bounds(rects: &[(PhysicalRect, bool)]) -> PhysicalRect {
    let first = rects[0].0;
    let (mut left, mut top) = (first.x(), first.y());
    let (mut right, mut bottom) = (first.right(), first.bottom());
    for (rect, _) in &rects[1..] {
        left = left.min_of(rect.x());
        top = top.min_of(rect.y());
        right = right.max_of(rect.right());
        bottom = bottom.max_of(rect.bottom());
    }
    PhysicalRect::from_xywh(left, top, right - left, bottom - top)
}

impl Engine {
    /// Resolve pending style and layout, then measure `handle`'s offset
    /// parent and offset dimensions. A detached element, an element without a
    /// layout box (`display: none` or `contents`, or inside one) and the root
    /// return no parent; the viewport's size is the viewport's, and
    /// `<html>`'s is its own border box.
    pub fn offset_metrics(&mut self, handle: NodeHandle) -> Result<OffsetMetrics, EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok(OffsetMetrics::default());
        }
        self.update()?;
        Ok(self.retained_offset_metrics(node))
    }

    fn retained_offset_metrics(&self, node: NodeId) -> OffsetMetrics {
        let Some(root_fragment) = self.latest_fragment.as_ref() else {
            return OffsetMetrics::default();
        };
        let root = self.document.root();
        if node == root {
            return OffsetMetrics {
                parent: None,
                left: 0,
                top: 0,
                width: LayoutUnit::from_f64(self.viewport.logical_width()).round_i32(),
                height: LayoutUnit::from_f64(self.viewport.logical_height()).round_i32(),
            };
        }
        let mut rects = Vec::new();
        collect_border_boxes(root_fragment, node, PhysicalOffset::zero(), &mut rects);
        if rects.is_empty() {
            return OffsetMetrics::default();
        }
        let size = bounds(&rects).size;
        let parent = self.offset_parent(node);
        let origin = match parent {
            None => PhysicalOffset::zero(),
            Some(parent) => self.offset_origin(root_fragment, parent, root),
        };
        let first = rects[0].0.offset;
        // CSSOM rounds the value in CSS pixels.
        let css = |value: LayoutUnit| self.css_layout_unit(node, value).round_i32();
        OffsetMetrics {
            parent: parent
                .and_then(|parent| self.node_slots.get(&parent))
                .map(|index| self.handle_for_slot(*index)),
            left: css(first.left - origin.left),
            top: css(first.top - origin.top),
            width: css(size.width),
            height: css(size.height),
        }
    }

    /// The nearest ancestor that offsets are measured from, skipping any
    /// ancestor without a box.
    fn offset_parent(&self, node: NodeId) -> Option<NodeId> {
        let root = self.document.root();
        let style = &self.document.node(node).style;
        let fixed = style.position == Position::Fixed;
        let static_position = style.position == Position::Static;
        let mut ancestor = self.document.node(node).parent;
        while !ancestor.is_none() {
            let data = self.document.node(ancestor);
            let ancestor_style = &data.style;
            if ancestor == root {
                return (!fixed).then_some(root);
            }
            if ancestor_style.display != Display::Contents {
                if contains_fixed_descendants(ancestor_style) {
                    return Some(ancestor);
                }
                if !fixed {
                    if ancestor_style.position.is_positioned() {
                        return Some(ancestor);
                    }
                    if static_position
                        && matches!(
                            data.tag,
                            ElementTag::Table | ElementTag::TableCell | ElementTag::TableHeaderCell
                        )
                    {
                        return Some(ancestor);
                    }
                }
            }
            ancestor = data.parent;
        }
        None
    }

    /// Where offsets from `parent` start: the padding edge of its first box,
    /// the border edge of its first inline box, or the root's border edge.
    fn offset_origin(
        &self,
        root_fragment: &Fragment,
        parent: NodeId,
        root: NodeId,
    ) -> PhysicalOffset {
        if parent == root {
            return PhysicalOffset::zero();
        }
        let mut rects = Vec::new();
        collect_border_boxes(root_fragment, parent, PhysicalOffset::zero(), &mut rects);
        let Some(&(rect, inline)) = rects.first() else {
            return PhysicalOffset::zero();
        };
        if inline {
            return rect.offset;
        }
        let border = first_owned_fragment(root_fragment, parent)
            .map_or(BoxStrut::zero(), ScrollArea::used_border);
        PhysicalOffset::new(rect.offset.left + border.left, rect.offset.top + border.top)
    }
}

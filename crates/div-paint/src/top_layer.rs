//! The top layer's paint (CSS Position 4, "Top Layer"; HTML Standard,
//! "The dialog element" rendering section).
//!
//! The page is painted without its top-layer elements. Then each one is
//! painted in top-layer order, bottom to top: first its `::backdrop`,
//! which covers the viewport, then the element and any of its
//! descendants laid out outside it, such as a `position: fixed` child. Neither is clipped,
//! made transparent or transformed by the element's ancestors; each is
//! its own stacking context above everything else on the page.

use crate::paint_record::PaintCanvas;
use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::Visibility;
use skia_safe::Rect;
use std::cell::RefCell;
use std::collections::HashSet;

pub(crate) mod shared_backdrop;

thread_local! {
    /// Every node of the top layer's elements while the page below them is
    /// painted.
    static DEFERRED: RefCell<HashSet<NodeId>> = RefCell::new(HashSet::new());
}

/// Whether the page pass leaves `node` to the top-layer pass.
pub(crate) fn is_deferred(node: NodeId) -> bool {
    DEFERRED.with(|deferred| {
        let deferred = deferred.borrow();
        !deferred.is_empty() && deferred.contains(&node)
    })
}

/// Clears the deferred nodes when the page pass ends, also on unwind.
struct PagePass;

impl PagePass {
    fn start(layers: &[HashSet<NodeId>]) -> Self {
        DEFERRED.with(|deferred| {
            *deferred.borrow_mut() = layers.iter().flatten().copied().collect();
        });
        Self
    }
}

impl Drop for PagePass {
    fn drop(&mut self) {
        DEFERRED.with(|deferred| deferred.borrow_mut().clear());
    }
}

/// The nodes each top-layer element brings to its layer: itself and its
/// descendants, less those of top-layer elements inside it, which bring
/// their own.
fn layer_nodes(doc: &Document) -> Vec<HashSet<NodeId>> {
    let top: HashSet<NodeId> = doc.top_layer().iter().map(|entry| entry.node).collect();
    doc.top_layer()
        .iter()
        .map(|entry| {
            let mut nodes = HashSet::new();
            let mut pending = vec![entry.node];
            while let Some(node) = pending.pop() {
                nodes.insert(node);
                pending.extend(doc.children(node).filter(|child| !top.contains(child)));
            }
            nodes
        })
        .collect()
}

/// Paint the page, then the top layer over it.
pub(crate) fn paint_page_and_top_layer(
    canvas: &(dyn PaintCanvas + 'static),
    fragment: &Fragment,
    doc: &Document,
    width: f32,
    height: f32,
) {
    let layers = layer_nodes(doc);
    {
        let _page = PagePass::start(&layers);
        crate::painter::paint_document_fragments(canvas, fragment, doc, PhysicalOffset::zero());
    }
    for (entry, nodes) in doc.top_layer().iter().zip(&layers) {
        let Some((panel, _)) = find_fragment(fragment, entry.node, PhysicalOffset::zero()) else {
            continue;
        };
        let _group = shared_backdrop::begin(canvas, doc, panel, nodes, &entry.used_backdrop);
        paint_backdrop(canvas, doc, &entry.used_backdrop, width, height);
        paint_layer(canvas, fragment, doc, nodes, PhysicalOffset::zero());
    }
}

/// The fragments of one layer's nodes, in tree order: the element's own,
/// and those of descendants laid out elsewhere, such as a `position: fixed`
/// child the root holds.
fn paint_layer(
    canvas: &(dyn PaintCanvas + 'static),
    fragment: &Fragment,
    doc: &Document,
    nodes: &HashSet<NodeId>,
    parent_offset: PhysicalOffset,
) {
    if nodes.contains(&fragment.node_id) {
        crate::painter::paint_fragment_tracked(canvas, fragment, doc, parent_offset);
        return;
    }
    let offset = PhysicalOffset::new(
        parent_offset.left + fragment.offset.left,
        parent_offset.top + fragment.offset.top,
    );
    for child in &fragment.children {
        paint_layer(canvas, child, doc, nodes, offset);
    }
}

/// A `::backdrop`, at its box in the viewport. `style` is its used style, in
/// device pixels like the viewport.
fn paint_backdrop(
    canvas: &(dyn PaintCanvas + 'static),
    doc: &Document,
    style: &div_style::ComputedStyle,
    width: f32,
    height: f32,
) {
    if style.display == div_style::Display::None
        || style.visibility != Visibility::Visible
        || style.opacity <= 0.0
    {
        return;
    }
    let (x, y, box_width, box_height) = div_dom::backdrop_rect(style, width, height);
    let rect = Rect::from_xywh(x, y, box_width, box_height);
    let filtered = crate::effects::begin_backdrop_box(canvas, style, rect);
    let layered = filtered || style.opacity < 1.0;
    if layered && !filtered {
        canvas.save_layer_opacity_f(style.opacity);
    }
    if style.background_color.a > 0.0 {
        let mut paint = skia_safe::Paint::default();
        crate::painter::set_paint_css_color_with_alpha(&mut paint, &style.background_color, 1.0);
        canvas.draw_rect(rect, &paint);
    }
    crate::painter::paint_background_layers(canvas, doc, None, style, rect, 1.0, None, false);
    if layered {
        canvas.restore();
    }
}

/// The first fragment of `node`, with the absolute offset of its parent.
fn find_fragment(
    fragment: &Fragment,
    node: NodeId,
    parent_offset: PhysicalOffset,
) -> Option<(&Fragment, PhysicalOffset)> {
    if fragment.node_id == node {
        return Some((fragment, parent_offset));
    }
    let offset = PhysicalOffset::new(
        parent_offset.left + fragment.offset.left,
        parent_offset.top + fragment.offset.top,
    );
    fragment
        .children
        .iter()
        .find_map(|child| find_fragment(child, node, offset))
}

#[cfg(test)]
mod tests {
    use div_dom::{Document, ElementTag, TopLayerBox};
    use div_geometry::{Length, ViewportMetrics};
    use div_style::{ComputedStyle, Display};

    /// A top layer is part of the frame's one paint: the image caches count
    /// paints to know which images are still in use.
    #[test]
    fn a_frame_with_top_layers_is_one_paint() {
        let mut document = Document::new();
        let root = document.root();
        let mut boxes = Vec::new();
        for _ in 0..3 {
            let node = document.create_node(ElementTag::Div);
            document.node_mut(node).style = document.node(node).style.derive(|style| {
                style.display = Display::Block;
                style.width = Length::px(20.0);
                style.height = Length::px(20.0);
            });
            document.append_child(root, node);
            boxes.push(TopLayerBox::new(node, ComputedStyle::initial(), 1.0));
        }
        document.set_top_layer(boxes);
        let viewport = ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap();
        let before = crate::image_resource::paints_begun();
        crate::record_document(&document, viewport).unwrap();
        assert_eq!(crate::image_resource::paints_begun(), before + 1);
    }
}

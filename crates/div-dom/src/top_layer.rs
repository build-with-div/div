//! The document's top layer as layout and paint see it (CSS Position 4,
//! "Top Layer"): its elements bottom to top, each with its `::backdrop`
//! style. The engine keeps the list current before each layout.

use crate::{Document, NodeId};
use div_geometry::Length;
use div_style::ComputedStyle;

/// The border box of a `::backdrop` as `(x, y, width, height)` in viewport
/// coordinates. Its containing block is the viewport whether it is fixed
/// or absolute, as for any top-layer box (CSS Position 4). The user agent
/// gives it `inset: 0`, so it covers the viewport unless an author places
/// or sizes it. Borders and padding are not drawn.
///
/// The viewport and `style`, the backdrop's used style, are in the device
/// pixels the document is laid out in.
pub fn backdrop_rect(
    style: &ComputedStyle,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32, f32, f32) {
    let (x, width) = axis(style.left, style.right, style.width, viewport_width);
    let (y, height) = axis(style.top, style.bottom, style.height, viewport_height);
    (x, y, width, height)
}

/// One axis of an absolutely positioned box with no margins: its start and
/// size from its two insets and its size.
fn axis(start: Length, end: Length, size: Length, available: f32) -> (f32, f32) {
    let resolve = |length: Length| -> Option<f32> {
        if length.is_fixed() {
            Some(length.value())
        } else if length.is_percent() {
            Some(length.value() * available / 100.0)
        } else if length.is_calculated() {
            Some(length.calculated(available))
        } else {
            None
        }
    };
    let start = resolve(start);
    let end = resolve(end);
    match resolve(size) {
        Some(size) => {
            let size = size.max(0.0);
            match (start, end) {
                (Some(start), _) => (start, size),
                (None, Some(end)) => (available - end - size, size),
                (None, None) => (0.0, size),
            }
        }
        None => {
            let start = start.unwrap_or(0.0);
            let end = end.unwrap_or(0.0);
            (start, (available - start - end).max(0.0))
        }
    }
}

/// One element of the top layer and its `::backdrop`'s style.
#[derive(Debug, Clone)]
pub struct TopLayerBox {
    pub node: NodeId,
    /// The computed style, in CSS pixels.
    pub backdrop: ComputedStyle,
    /// The used style, in the device pixels of layout and paint.
    pub used_backdrop: ComputedStyle,
}

impl TopLayerBox {
    /// `node` with its `::backdrop`'s computed style, in a document whose
    /// root zoom is `zoom`.
    pub fn new(node: NodeId, backdrop: ComputedStyle, zoom: f64) -> Self {
        let used_backdrop = if zoom == 1.0 {
            backdrop.clone()
        } else {
            backdrop.zoomed(zoom)
        };
        Self {
            node,
            backdrop,
            used_backdrop,
        }
    }
}

impl Document {
    /// The top layer, bottom to top.
    pub fn top_layer(&self) -> &[TopLayerBox] {
        &self.top_layer
    }

    /// Replace the top layer.
    pub fn set_top_layer(&mut self, boxes: Vec<TopLayerBox>) {
        // Being in it is an input of the box's layout: only the root holds
        // such a box. The order and the backdrops are not.
        let images = self.images_of_backdrops();
        let before = std::mem::replace(&mut self.top_layer, boxes);
        self.note_style_images(&images, &self.images_of_backdrops());
        for entry in &before {
            if !self.is_in_top_layer(entry.node) {
                self.nodes.changed(entry.node);
            }
        }
        for index in 0..self.top_layer.len() {
            let node = self.top_layer[index].node;
            if !before.iter().any(|entry| entry.node == node) {
                self.nodes.changed(node);
            }
        }
    }

    /// Whether `node` is in the top layer.
    pub fn is_in_top_layer(&self, node: NodeId) -> bool {
        self.top_layer.iter().any(|entry| entry.node == node)
    }
}

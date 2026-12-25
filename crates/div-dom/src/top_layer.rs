//! The document's top layer as layout and paint see it (CSS Position 4,
//! "Top Layer"): its elements bottom to top, each with its `::backdrop`
//! style. The engine keeps the list current before each layout.

use crate::{Document, NodeId};
use div_style::ComputedStyle;

/// One element of the top layer and its `::backdrop`'s style.
#[derive(Debug, Clone)]
pub struct TopLayerBox {
    pub node: NodeId,
    pub backdrop: ComputedStyle,
}

impl Document {
    /// The top layer, bottom to top.
    pub fn top_layer(&self) -> &[TopLayerBox] {
        &self.top_layer
    }

    /// Replace the top layer.
    pub fn set_top_layer(&mut self, boxes: Vec<TopLayerBox>) {
        self.top_layer = boxes;
    }

    /// Whether `node` is in the top layer.
    pub fn is_in_top_layer(&self, node: NodeId) -> bool {
        self.top_layer.iter().any(|entry| entry.node == node)
    }
}

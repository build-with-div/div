//! Native element tree — lightweight arena-allocated nodes.
//!
//! This replaces Blink's full DOM with a minimal tree structure that stores:
//! - Parent/child relationships
//! - ComputedStyle per node
//! - Element type tag (div, span, text, etc.)
//!
//! No parsing, no DOM API, no event handling — just a tree of styled nodes
//! that the layout algorithm traverses.

mod attributes;
mod top_layer;
mod tree;

pub use attributes::Attributes;
pub use top_layer::{backdrop_rect, TopLayerBox};

pub use tree::{
    CanvasFrame, CanvasSlotId, ContainerQueryProperty, ContainerQueryRule, Document, ElementTag,
    EncodedImageResource, FormControlRole, LocalName, NodeData, NodeId, PseudoElementKind,
    ReplacedContent, ReplacedResourceKind, ScrollButtonDirection,
};

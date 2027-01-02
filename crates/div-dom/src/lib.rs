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
mod browser_control;
mod date_field;
mod generated_text;
mod identity;
mod image_density;
mod image_registry;
mod layout_changes;
mod list_ordinals;
mod namespace;
mod scroll_bar;
mod selected_text;
mod shared_styles;
mod style_images;
mod top_layer;
mod tree;
mod video_frames;

pub use attributes::{Attribute, Attributes};
pub use browser_control::{
    moving_bar_start, BrowserControl, ControlPart, ControlPicker, PROGRESS_ROUND, PROGRESS_STEP,
};
pub use date_field::{DateField, DateKey, DateKind, DatePart, DateSteps, DateUnit};
pub use layout_changes::{while_laying_out, with_current_paint, LayoutChange};
pub use namespace::{
    attribute_name_parts, element_name_parts, is_valid_element_name, AttributeNamespace, NameError,
    Namespace,
};
pub use scroll_bar::{OverlayBar, OverlayBars, ScrollBarHighlight, ScrollBarLook, ScrollBarPart};
pub use selected_text::{
    ComposedPieces, ComposedText, PageCaret, PageCaretOwner, SelectedText, SelectionColors,
};
pub use shared_styles::{one_allocation, same_style, SharedStyles};
pub use style_images::visit_style_images;
pub use top_layer::{backdrop_rect, TopLayerBox};

#[doc(hidden)]
pub use tree::StyleQuery;
pub use tree::{
    CanvasFrame, CanvasSlotId, ContainerQueryProperty, ContainerQueryRule, Document, ElementTag,
    EncodedImageResource, FormControlRole, LocalName, NodeData, NodeId, OverriddenStyle,
    PseudoElementKind, ReplacedContent, ReplacedResourceKind, ScrollButtonDirection, TextCaret,
};

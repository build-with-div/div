//! Which scrolls move content past a background that is fixed to the
//! viewport. The painted contents then change, not only their place.

use div_layout::Fragment;
use div_style::{BackgroundAttachment, ComputedStyle};

use crate::Engine;

fn has_fixed_background(style: &ComputedStyle) -> bool {
    style
        .background_layers
        .iter()
        .any(|layer| layer.attachment == BackgroundAttachment::Fixed)
}

impl Engine {
    /// Whether something that scrolls in `scroller` has a fixed background:
    /// a box inside it or, for the page itself, its canvas.
    pub(crate) fn scrolls_under_fixed_background(&self, scroller: &Fragment) -> bool {
        let canvas = || {
            self.document
                .canvas_background_source()
                .is_some_and(|source| has_fixed_background(&self.document.node(source).style))
        };
        if scroller.viewport_scrollport.is_some() && canvas() {
            return true;
        }
        let mut stack: Vec<&Fragment> = scroller.children.iter().collect();
        while let Some(fragment) = stack.pop() {
            if !fragment.node_id.is_none()
                && has_fixed_background(&self.document.node(fragment.node_id).style)
            {
                return true;
            }
            stack.extend(&fragment.children);
        }
        false
    }
}

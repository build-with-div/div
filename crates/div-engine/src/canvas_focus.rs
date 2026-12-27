//! Where a canvas draws the focus of its fallback content, which has no box
//! of its own: HTML, `drawFocusIfNeeded()`, "inform the user that the focus is
//! at the location given by the intended path".

use crate::{Engine, NodeHandle};
use accesskit::Rect;
use div_dom::NodeId;

/// A canvas and a rectangle in it, in parts of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FocusPlace {
    canvas: NodeHandle,
    rect: [f64; 4],
}

impl Engine {
    /// Say where `canvas` shows `element`, one of its descendants: left, top,
    /// right and bottom in parts of its width and height.
    pub fn set_canvas_focus_place(
        &mut self,
        canvas: NodeHandle,
        element: NodeHandle,
        rect: [f64; 4],
    ) {
        let place = FocusPlace { canvas, rect };
        if self.canvas_focus_places.get(&element) == Some(&place) {
            return;
        }
        let gone: Vec<_> = self
            .canvas_focus_places
            .keys()
            .filter(|element| self.resolve(**element).is_err())
            .copied()
            .collect();
        for element in gone {
            self.canvas_focus_places.remove(&element);
        }
        self.canvas_focus_places.insert(element, place);
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
    }

    /// The place of an element that a canvas has drawn the focus of.
    pub(crate) fn canvas_focus_bounds(&self, node: NodeId) -> Option<Rect> {
        if self.canvas_focus_places.is_empty() {
            return None;
        }
        let handle = self.handle_for_slot(*self.node_slots.get(&node)?);
        let place = self.canvas_focus_places.get(&handle)?;
        let canvas = self.resolve(place.canvas).ok()?;
        let mut parent = self.document.node(node).parent;
        while parent != canvas {
            if parent.is_none() {
                return None;
            }
            parent = self.document.node(parent).parent;
        }
        // The bitmap fills the content box.
        let style = &self.document.node(canvas).style;
        let bounds = self.node_bounds(canvas)?;
        let parent = self.document.node(canvas).parent;
        let width = self.node_bounds(parent).map_or(0.0, |parent| parent.width);
        let padding = |length| crate::scroll_button::length_pixels(length, width);
        let left = style.effective_border_left() as f32 + padding(style.padding_left);
        let right = style.effective_border_right() as f32 + padding(style.padding_right);
        let top = style.effective_border_top() as f32 + padding(style.padding_top);
        let bottom = style.effective_border_bottom() as f32 + padding(style.padding_bottom);
        let content = self.css_rect(div_compositor::SceneRect {
            x: bounds.x + left,
            y: bounds.y + top,
            width: (bounds.width - left - right).max(0.0),
            height: (bounds.height - top - bottom).max(0.0),
        });
        let x = |part: f64| f64::from(content.x) + part * f64::from(content.width);
        let y = |part: f64| f64::from(content.y) + part * f64::from(content.height);
        let [left, top, right, bottom] = place.rect;
        Some(Rect::new(x(left), y(top), x(right), y(bottom)))
    }
}

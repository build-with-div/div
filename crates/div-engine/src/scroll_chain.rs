//! Which scroll containers a wheel, a pan or a scrolling key over an element
//! moves: those that the element's box is in (CSS Overscroll Behavior 1,
//! section 3, "Scroll chaining and boundary default actions").
use crate::Engine;
use div_dom::{Namespace, NodeId};

impl Engine {
    /// Whether the content that `owner` scrolls holds `target`.
    ///
    /// A shape in an SVG, an element in a `foreignObject` and one with
    /// `display: contents` have no box of their own in the page's layout.
    /// They move with their nearest ancestor that has one.
    pub(crate) fn scrolls_with(&self, owner: NodeId, target: NodeId) -> bool {
        let Some(root) = self.layout_of(owner) else {
            return false;
        };
        let mut node = target;
        while !node.is_none() {
            if root.contains_element_box(node) {
                return root.scroll_box_contains_element(owner, node);
            }
            node = self.document.node(node).parent;
        }
        false
    }

    /// Whether a scrolling key can start from `node`: it has a box, or is
    /// part of an SVG that has one.
    pub(crate) fn can_start_scrolling(&self, node: NodeId) -> bool {
        let Some(root) = self.layout_of(node) else {
            return false;
        };
        let mut node = node;
        while !node.is_none() {
            if root.contains_element_box(node) {
                return true;
            }
            if self.document.node(node).namespace != Namespace::Svg {
                return false;
            }
            node = self.document.node(node).parent;
        }
        false
    }
}

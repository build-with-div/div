//! The `inert` attribute: an element that has it, and all that is in it,
//! can't be focused, isn't hit by the pointer, can't be selected and isn't
//! found (HTML "inert"; form-extras-v1, `inert`). A modal dialog makes the
//! rest of the document inert in the same way (`dialog.rs`).

use div_dom::NodeId;

use crate::{Engine, NodeHandle};

impl Engine {
    /// Whether `handle` or an element it is in has the `inert` attribute.
    pub(crate) fn has_inert_attribute(&self, handle: NodeHandle) -> bool {
        self.resolve(handle)
            .is_ok_and(|node| self.node_has_inert_attribute(node))
    }

    /// Whether `node` or an element it is in has the `inert` attribute.
    pub(crate) fn node_has_inert_attribute(&self, mut node: NodeId) -> bool {
        while !node.is_none() {
            let data = self.document.node(node);
            if data.tag != div_dom::ElementTag::Text
                && data.pseudo_kind.is_none()
                && self.document.attribute(node, "inert").is_some()
            {
                return true;
            }
            node = data.parent;
        }
        false
    }
}

//! The HTML textarea's default (child text) and its separate editor value.

use div_dom::{ElementTag, FormControlRole, NodeId};

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// The default restored by a form reset. HTML's textarea takes the
    /// concatenated data of its direct Text children, not descendant text.
    pub(crate) fn default_text(&self, handle: NodeHandle) -> Result<Option<String>, EngineError> {
        let Some(control) = self.control_state(handle)? else {
            return Ok(None);
        };
        if control.role != FormControlRole::TextArea {
            return Ok(control.default_value.clone());
        }
        let node = self.resolve(handle)?;
        let mut text = String::new();
        for child in self.document.children(node) {
            let data = self.document.node(child);
            if data.tag == ElementTag::Text && data.pseudo_kind.is_none() {
                text.push_str(data.text.as_deref().unwrap_or_default());
            }
        }
        Ok(Some(text))
    }

    pub(crate) fn text_children_changed(&mut self, parent: NodeId) -> Result<(), EngineError> {
        if parent.is_none() || self.document.node(parent).tag != ElementTag::TextArea {
            return Ok(());
        }
        let Some(&index) = self.node_slots.get(&parent) else {
            return Ok(());
        };
        if self.controls[&index].value_dirty {
            return Ok(());
        }
        let handle = self.handle_for_slot(index);
        let text = self.sanitized_value(handle, self.default_text(handle)?.unwrap_or_default())?;
        if let Some(control) = self.controls.get_mut(&index) {
            control.clear_composition();
            control.set_default_text(text.clone());
        }
        self.publish_control_value(parent, text);
        self.sync_selection_attributes(handle);
        Ok(())
    }

    pub(crate) fn publish_control_value(&mut self, node: NodeId, value: String) {
        if self.document.node(node).tag == ElementTag::TextArea {
            self.document.node_mut(node).textarea_value = Some(value);
        } else {
            self.write_engine_attribute(node, "value", Some(&value));
        }
    }
}

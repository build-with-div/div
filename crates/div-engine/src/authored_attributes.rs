//! A control's attributes as its author wrote them.
//!
//! The engine keeps a control's live value in its `value` attribute, and
//! whether an option is selected in its `selected` attribute. In a browser
//! neither changes the attribute (HTML, "The input element", the value modes),
//! so markup made from the element must not show them: what a user typed is
//! not part of a page's HTML.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, FormControlRole};

impl Engine {
    /// Whether the author gave this control no `value` attribute, so that the
    /// one it has is the engine's. A text area never has one of the engine's.
    pub(crate) fn has_no_authored_value(&self, handle: NodeHandle) -> bool {
        self.controls.get(&handle.index).is_some_and(|control| {
            control.role != FormControlRole::TextArea && control.default_value.is_none()
        })
    }

    /// [`Engine::attributes`] with the authored `value` and `selected`.
    pub(crate) fn authored_attributes(
        &self,
        handle: NodeHandle,
    ) -> Result<Vec<(String, String)>, EngineError> {
        let mut attributes = self.attributes(handle)?;
        let Some(control) = self.controls.get(&handle.index) else {
            return Ok(attributes);
        };
        if control.role != FormControlRole::TextArea {
            let authored = control.default_value.as_ref();
            attributes.retain(|(name, _)| name != "value" || authored.is_some());
            for (name, value) in &mut attributes {
                if let (true, Some(authored)) = (name == "value", authored) {
                    value.clone_from(authored);
                }
            }
        }
        if self.element_tag(handle)? == ElementTag::Option {
            let shown = attributes.iter().any(|(name, _)| name == "selected");
            if shown && !control.default_selected {
                attributes.retain(|(name, _)| name != "selected");
            } else if !shown && control.default_selected {
                attributes.push(("selected".to_owned(), String::new()));
            }
        }
        Ok(attributes)
    }
}

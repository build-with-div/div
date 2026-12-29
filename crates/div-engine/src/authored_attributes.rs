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
    /// Whether the control has a value beside its `value` attribute: HTML's
    /// modes "value" and "filename", and a select. Setting the value of any
    /// other control sets the attribute.
    fn has_its_own_value(&self, handle: NodeHandle) -> bool {
        use FormControlRole as Role;
        self.controls.get(&handle.index).is_some_and(|control| {
            matches!(
                control.role,
                Role::TextInput
                    | Role::Range
                    | Role::ColorInput
                    | Role::DateInput
                    | Role::FileInput
                    | Role::Select
            )
        }) && !matches!(self.input_type(handle), Ok(Some("hidden" | "image")))
    }

    /// Whether the author gave this control no `value` attribute, so that the
    /// one it has is the engine's.
    pub(crate) fn has_no_authored_value(&self, handle: NodeHandle) -> bool {
        self.has_its_own_value(handle) && self.controls[&handle.index].default_value.is_none()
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
        if self.has_its_own_value(handle) {
            let place = attributes.iter().position(|(name, _)| name == "value");
            match (place, &control.default_value) {
                (Some(place), Some(authored)) => attributes[place].1.clone_from(authored),
                (Some(place), None) => {
                    attributes.remove(place);
                }
                // The live value was empty before the attribute was set.
                (None, Some(authored)) => {
                    attributes.push(("value".to_owned(), authored.clone()));
                }
                (None, None) => {}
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

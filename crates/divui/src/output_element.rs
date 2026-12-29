//! The `output` element: the result of a calculation or of what the user
//! did (HTML Standard, "The output element").
//!
//! Its value is its text. Once code gives it a value, the text it had is its
//! default, which it shows again when its form is reset. It is a polite live
//! region, so a screen reader says a new value. It takes no input, and a
//! form does not submit it.
//!
//! ```
//! # fn main() -> Result<(), div::Error> {
//! use div::prelude::*;
//!
//! # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0)?)?;
//! let total = Element::create(app.document(), "output")?;
//! total.set_text("0")?;
//! total.set_control_value("42")?;
//! assert_eq!(total.control_value()?.as_deref(), Some("42"));
//! assert_eq!(total.default_value()?, "0");
//! # Ok(())
//! # }
//! ```

use super::Document;
use crate::element::Element;
use crate::style::Error;
use div_dom::ElementTag;
use div_engine::NodeHandle;

impl Document {
    pub(crate) fn is_output(&self, target: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| engine.is_output(target))??)
    }

    /// The text that a reset gives back.
    fn output_default(&self, target: NodeHandle) -> Result<String, Error> {
        let kept = self
            .inner
            .form_events
            .output_defaults
            .borrow()
            .get(&target)
            .cloned();
        match kept {
            Some(text) => Ok(text),
            None => Ok(self.with_engine(|engine| engine.text_content(target))??),
        }
    }

    pub(crate) fn set_output_value(&self, target: NodeHandle, value: &str) -> Result<(), Error> {
        let default = self.output_default(target)?;
        self.inner
            .form_events
            .output_defaults
            .borrow_mut()
            .insert(target, default);
        self.replace_element_text(target, value)
    }

    fn set_output_default(&self, target: NodeHandle, text: &str) -> Result<(), Error> {
        if let Some(default) = self
            .inner
            .form_events
            .output_defaults
            .borrow_mut()
            .get_mut(&target)
        {
            text.clone_into(default);
            return Ok(());
        }
        self.replace_element_text(target, text)
    }

    /// Give the `output` elements of `form` their defaults back. One that code
    /// gave no value keeps its content, elements included, as in pinned
    /// Chromium 147 (`details-and-sources-v1`, `output.kept`), where the HTML
    /// Standard writes its text anew.
    pub(super) fn reset_outputs(&self, form: NodeHandle) -> Result<(), Error> {
        let defaults = &self.inner.form_events.output_defaults;
        if defaults.borrow().is_empty() {
            return Ok(());
        }
        for output in self.with_engine(|engine| engine.form_outputs(form))?? {
            let default = defaults.borrow_mut().remove(&output);
            if let Some(default) = default {
                self.replace_element_text(output, &default)?;
            }
        }
        Ok(())
    }

    pub(crate) fn forget_outputs(&self, removed: &[NodeHandle]) {
        let mut defaults = self.inner.form_events.output_defaults.borrow_mut();
        if !defaults.is_empty() {
            for handle in removed {
                defaults.remove(handle);
            }
        }
    }
}

impl Element {
    /// The value a reset of the form gives back, as the DOM's
    /// `defaultValue`: the text of an `output` before code gave it a value,
    /// the text of a `textarea`, and the `value` attribute of an `input`. An
    /// error on any other element.
    pub fn default_value(&self) -> Result<String, Error> {
        if self.document.is_output(self.handle)? {
            return self.document.output_default(self.handle);
        }
        self.default_owner()?;
        let text = self
            .document
            .with_engine(|engine| engine.default_text(self.handle))??;
        Ok(text.unwrap_or_default())
    }

    /// Set [`Self::default_value`]. An `output` shows it unless code gave it
    /// a value, and a field unless its value was changed.
    pub fn set_default_value(&self, value: &str) -> Result<(), Error> {
        if self.document.is_output(self.handle)? {
            return self.document.set_output_default(self.handle, value);
        }
        match self.default_owner()? {
            ElementTag::TextArea => self.set_text(value),
            _ => self.set_attribute("value", value),
        }
    }

    fn default_owner(&self) -> Result<ElementTag, Error> {
        let tag = self
            .document
            .with_engine(|engine| engine.element_tag(self.handle))??;
        if matches!(tag, ElementTag::Input | ElementTag::TextArea) {
            Ok(tag)
        } else {
            Err(Error::InvalidArgument(
                "only an `output`, an `input` and a `textarea` have a default value",
            ))
        }
    }
}

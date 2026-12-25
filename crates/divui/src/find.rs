//! Finding text in the page, as `window.find()` does.

use crate::{Document, Error};

/// How [`Document::find`] looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindOptions {
    /// Tell capitals from small letters.
    pub case_sensitive: bool,
    /// Look before the selection instead of after it.
    pub backwards: bool,
    /// Go on from the other end of the page.
    pub wrap: bool,
}

impl Document {
    /// Find `text` in the page after the selection (before it, backwards)
    /// and select it, as `window.find()` does. Inert content isn't found,
    /// nor the values of form fields. Returns whether it was found.
    pub fn find(&self, text: &str, options: FindOptions) -> Result<bool, Error> {
        self.with_engine_mut(|engine| {
            engine.find_text(
                text,
                options.case_sensitive,
                options.backwards,
                options.wrap,
            )
        })
    }
}

//! An element's `::backdrop` while it is in the top layer (CSS Position 4).

use crate::element::Element;
use crate::style::Error;
use div_style::{ComputedStyle, Style};

impl Element {
    /// Style this element's `::backdrop`, replacing declarations set
    /// before. The backdrop covers the viewport right below the element
    /// while it is in the top layer, as a modal dialog is; a press on it
    /// targets the element. A dialog's backdrop is `rgba(0, 0, 0, 0.1)`
    /// unless its background is set here.
    pub fn set_backdrop_style(&self, style: &Style) -> Result<(), Error> {
        if let Some(limit) = div_style::runtime_style_limit(style) {
            return Err(Error::Engine(div_engine::EngineError::InvalidInput(limit)));
        }
        self.document
            .with_engine_mut(|engine| engine.set_backdrop_style(self.handle, style))
    }

    /// The computed style of this element's `::backdrop`, or `None` while
    /// the element is not in the top layer.
    pub fn backdrop_style(&self) -> Result<Option<ComputedStyle>, Error> {
        self.document
            .with_engine_mut(|engine| engine.backdrop_style(self.handle))
    }
}

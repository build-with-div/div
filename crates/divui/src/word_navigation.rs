use crate::{Document, Error};

impl Document {
    /// Apps follow their host's keyboard conventions. A standalone document
    /// has no window and retains the engine's portable navigation defaults.
    pub(crate) fn use_platform_word_navigation(&self) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_windows_word_navigation(cfg!(windows));
            Ok(())
        })
    }
}

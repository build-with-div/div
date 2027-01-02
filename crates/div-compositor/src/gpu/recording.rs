//! What a worker may draw ahead of the window that asks for the graphics card.

use crate::{SceneSnapshot, SoftwareCompositor};

impl SoftwareCompositor {
    #[doc(hidden)]
    pub fn last_window_recording(&self) -> Option<SceneSnapshot> {
        self.last_frame.as_ref().map(|f| f.scene.clone())
    }
}

//! The callback has run, so its successor may already be queued.
//! Only the current frame's output matters for this decision.

use super::{App, Shown};
use div_platform::PlatformApplication;

impl App {
    pub(super) fn unchanged_frame(&self) -> bool {
        let Some(shown) = self.shown.get() else {
            return false;
        };
        !self.needs_redraw()
            && !self.document.drag_active()
            && self
                .document
                .with_engine(|engine| {
                    engine.is_scene_current(shown.scene) && Shown::now(engine, shown.scene) == shown
                })
                .unwrap_or(false)
    }
}

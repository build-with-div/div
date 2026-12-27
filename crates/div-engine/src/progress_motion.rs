//! The moving bar of a progress element without a value.
//!
//! HTML section 15.5.13 leaves an indeterminate bar to the browser. Chromium's
//! runs from one end to the other and back in steps, from the moment it is
//! shown, with reduced motion too (tests/fidelity/fixtures/progress-motion-v1).

use crate::{Engine, EngineError, FormControlRole, NodeHandle};
use div_dom::{PROGRESS_ROUND, PROGRESS_STEP};

impl Engine {
    /// How far the bar of this control is in its round, if it has a moving one.
    pub(crate) fn moving_bar(&mut self, handle: NodeHandle) -> Result<Option<u32>, EngineError> {
        let role = self.controls.get(&handle.index).map(|control| control.role);
        if role != Some(FormControlRole::Progress) {
            return Ok(None);
        }
        let mut shown = self.attribute(handle, "value")?.is_none();
        for ancestor in self.path_to_root(handle)? {
            let style = &self.document.node(self.resolve(ancestor)?).style;
            shown &= style.display != div_style::Display::None;
        }
        let now = self.animation_time();
        let Some(control) = self.controls.get_mut(&handle.index) else {
            return Ok(None);
        };
        if !shown {
            control.moving_since = None;
            return Ok(None);
        }
        let since = *control.moving_since.get_or_insert(now);
        let gone = (now - since).max(0.0).rem_euclid(f64::from(PROGRESS_ROUND)) as u32;
        Ok(Some(gone - gone % PROGRESS_STEP))
    }

    /// Whether a bar moves, which needs a frame after this one.
    pub(crate) fn has_moving_bar(&self) -> bool {
        self.browser_defaults()
            && self
                .controls
                .values()
                .any(|control| control.moving_since.is_some())
    }
}

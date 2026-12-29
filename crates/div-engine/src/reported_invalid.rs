//! A failed constraint check is observable by assistive technology
//! even when the author handles the invalid event. It does not by itself
//! count as user interaction for CSS :user-invalid.
use crate::{Engine, EngineError, NodeHandle};
use div_style::InvalidationClass;

impl Engine {
    #[doc(hidden)]
    pub fn note_invalid_check(&mut self, field: NodeHandle) -> Result<(), EngineError> {
        self.resolve(field)?;
        self.set_invalid_reported(field, true);
        Ok(())
    }

    pub(crate) fn set_invalid_reported(&mut self, field: NodeHandle, reported: bool) {
        if let Some(state) = self.controls.get_mut(&field.index) {
            if state.invalid_reported != reported {
                state.invalid_reported = reported;
                self.mark_dirty(InvalidationClass::Accessibility);
            }
        }
    }

    pub(crate) fn reported_invalid(&self, field: NodeHandle) -> bool {
        self.control(field)
            .is_some_and(|state| state.invalid_reported)
            && self.will_validate(field).unwrap_or(false)
            && self.validity(field).is_ok_and(|v| !v.valid())
    }
}

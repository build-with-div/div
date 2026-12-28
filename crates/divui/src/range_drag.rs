//! What a pointer does to an `<input type="range">` once the listeners have
//! seen the event: `input` for each new value, and one `change` at the release
//! when the value isn't the one it had at the press
//! (`tests/fidelity/fixtures/native-popups-v1`, `range_click`, `range_drag`).

use super::Document;
use crate::events::Event;
use crate::style::Error;
use crate::Modifiers;
use div_engine::PointerUpdate;

impl Document {
    /// A range that a script disabled or removed while the pointer holds its
    /// thumb sends its `change` and lets the pointer go
    /// (`tests/fidelity/fixtures/pointer-leave-v1`, `range-disabled`). Called
    /// before each event, which then reports the lost capture.
    pub(crate) fn let_go_of_closed_range(
        &self,
        pointer_id: u64,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if !self.with_engine(|engine| engine.holds_closed_range(pointer_id))? {
            return Ok(());
        }
        let changed =
            self.with_engine_mut(|engine| Ok(engine.end_closed_range_drag(pointer_id)))?;
        if let Some(range) = changed {
            if self.target_is_live(range)? {
                self.dispatch_to(range, &Event::keyboard("change", 0, None, modifiers))?;
            }
        }
        Ok(())
    }

    /// Do what `update` asks for on a range.
    pub(crate) fn apply_range_drag(
        &self,
        update: &PointerUpdate,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if let Some((range, fraction)) = update.range_value {
            if self.target_is_live(range)?
                && self.with_engine_mut(|engine| engine.set_range_fraction(range, fraction))?
            {
                self.dispatch_to(range, &Event::keyboard("input", 0, None, modifiers))?;
            }
        }
        if let Some(range) = update.range_change {
            if self.target_is_live(range)? {
                self.dispatch_to(range, &Event::keyboard("change", 0, None, modifiers))?;
            }
        }
        Ok(())
    }
}

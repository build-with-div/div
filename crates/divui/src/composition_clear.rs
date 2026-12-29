use super::{Document, Error, NodeHandle};

impl Document {
    /// An explicit empty preview has already sent compositionupdate and
    /// beforeinput for the deletion. A native cancellation may instead
    /// arrive as a single empty commit with the preview still visible.
    pub(super) fn clear_was_announced(&self, target: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| {
            engine.control_state(target).map(|state| {
                state
                    .and_then(|s| s.composition)
                    .is_some_and(|(start, end)| start == end)
            })
        })??)
    }
}

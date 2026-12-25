//! What `cursor: auto` shows: the I-beam over text that can be selected, as
//! browsers show it, and the arrow elsewhere.

use div_style::UserSelect;

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// Whether `cursor: auto` at `(x, y)`, in CSS pixels, over `target` (what
    /// the point hits) is the text cursor: the point is on one of the
    /// target's own lines of text, that text can be selected, and the target
    /// is not part of a control, which keeps the arrow.
    pub fn auto_cursor_is_text(
        &mut self,
        target: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(target)?;
        if self.is_in_control(node) || self.effective_user_select(node).0 == UserSelect::None {
            return Ok(false);
        }
        for child in self.children(target)? {
            let Ok(text) = self.text_data(child) else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            let end = text.len();
            let rects = self.text_range_rects(child, 0, end)?;
            if rects.iter().any(|rect| {
                x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
            }) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

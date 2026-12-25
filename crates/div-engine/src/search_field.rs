//! The clear button of a search field (form-extras-v1, `search`).

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// Whether a point, in CSS pixels, is on the clear button of a search
    /// field that has a value and can change.
    pub fn search_cancel_at(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<bool, EngineError> {
        if self.input_type(handle)? != Some("search") || !self.is_changeable(handle)? {
            return Ok(false);
        }
        let Some(bounds) = self.bounds(handle)? else {
            return Ok(false);
        };
        let node = self.resolve(handle)?;
        let button = self.reveal_fragment(node).and_then(|fragment| {
            div_layout::spin_button::search_cancel_button(&self.document, fragment)
        });
        let Some((left, top, right, bottom)) = button else {
            return Ok(false);
        };
        if div_layout::text_control::text_control_value(&self.document, node).is_empty() {
            return Ok(false);
        }
        let css = |value: f32| self.css_px(f64::from(value)) as f32;
        let (across, down) = (x - bounds.x, y - bounds.y);
        Ok((css(left)..css(right)).contains(&across) && down >= css(top) && down < css(bottom))
    }
}

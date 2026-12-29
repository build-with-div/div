use super::*;

impl Engine {
    /// A secondary press preserves the selection under it. On macOS an
    /// editing host selects a word at a fresh point, without arming a drag.
    pub fn context_page_press(
        &mut self,
        target: NodeHandle,
        point: (f32, f32),
    ) -> Result<Option<PagePress>, EngineError> {
        let press = self.page_press(target, point, 1, false, false)?;
        if !cfg!(target_os = "macos") || press.is_none() || self.editing_host_of(target)?.is_none()
        {
            return Ok(press);
        }
        let mut word = self.page_press(target, point, 2, false, true)?;
        if let Some((_, origin)) = word.as_mut().and_then(|word| word.change.as_mut()) {
            origin.held = false;
        }
        Ok(word)
    }
}

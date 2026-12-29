use super::*;

impl Engine {
    /// Place the caret for a context menu without starting a drag. An existing
    /// selection wins anywhere inside its painted rectangles.
    pub fn place_text_context_menu(
        &mut self,
        field: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<(), EngineError> {
        if !self.is_text_control(field) || self.is_effectively_disabled(field)? {
            return Ok(());
        }
        let Some((offset, upstream, false)) = self.text_offset_at(field, x, y)? else {
            return Ok(());
        };
        let control = &self.controls[&field.index];
        let (start, end) = if cfg!(target_os = "macos") {
            text_entry::word_at(&control.value, offset, control.password)
        } else {
            (offset, offset)
        };
        self.select_text(field, start, end, start == end && upstream, None)?;
        Ok(())
    }
}

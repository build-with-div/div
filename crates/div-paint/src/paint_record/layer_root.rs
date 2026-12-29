//! A nested layer can establish its own opaque backing. Its ceiling is
//! the recording surface, even when the enclosing layer needs grey text.

use super::{canvas_id, SkiaCanvas, LCD_TEXT_LAYERS};

pub(crate) fn picture_allows_lcd(canvas: &SkiaCanvas) -> bool {
    let id = canvas_id(canvas);
    LCD_TEXT_LAYERS.with_borrow(|layers| {
        layers
            .iter()
            .find(|layer| layer.canvas == id)
            .is_some_and(|layer| layer.lcd_surface)
    })
}

//! The shadow attributes (HTML Standard §4.12.5.1.15, "Shadows").
//!
//! Upstream file (Chromium 147.0.7727.50, BSD-3-Clause):
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_rendering_context_2d_state.cc`.

use super::{parse_canvas_color, serialize_canvas_color, CanvasRenderingContext2D};
use crate::shadow::Shadow;

impl CanvasRenderingContext2D {
    /// `shadowColor`: the serialized shadow colour, `rgba(0, 0, 0, 0)` at first.
    pub fn shadow_color(&self) -> String {
        serialize_canvas_color(self.state().shadow.color)
    }

    /// Sets `shadowColor`; a string that is not a colour is ignored.
    pub fn set_shadow_color(&mut self, color: &str) {
        if let Some(color) = parse_canvas_color(color) {
            self.state_mut().shadow.color = color;
        }
    }

    /// `shadowBlur`, in canvas pixels, unaffected by the transform.
    pub fn shadow_blur(&self) -> f64 {
        f64::from(self.state().shadow.blur)
    }

    /// Sets `shadowBlur`; negative and non-finite values are ignored.
    pub fn set_shadow_blur(&mut self, blur: f64) {
        let shadow = &mut self.state_mut().shadow;
        if let Some(blur) = Shadow::blur_value(shadow.blur, blur) {
            shadow.blur = blur;
        }
    }

    /// `shadowOffsetX`, in canvas pixels, unaffected by the transform.
    pub fn shadow_offset_x(&self) -> f64 {
        f64::from(self.state().shadow.offset_x)
    }

    /// Sets `shadowOffsetX`; non-finite values are ignored.
    pub fn set_shadow_offset_x(&mut self, offset: f64) {
        let shadow = &mut self.state_mut().shadow;
        if let Some(offset) = Shadow::offset_value(shadow.offset_x, offset) {
            shadow.offset_x = offset;
        }
    }

    /// `shadowOffsetY`, in canvas pixels, unaffected by the transform.
    pub fn shadow_offset_y(&self) -> f64 {
        f64::from(self.state().shadow.offset_y)
    }

    /// Sets `shadowOffsetY`; non-finite values are ignored.
    pub fn set_shadow_offset_y(&mut self, offset: f64) {
        let shadow = &mut self.state_mut().shadow;
        if let Some(offset) = Shadow::offset_value(shadow.offset_y, offset) {
            shadow.offset_y = offset;
        }
    }
}

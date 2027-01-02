//! At fractional scale an aliased arrow can have an entire edge through
//! pixel centres. Rounded thumb masks also differ at integer scales.
//! Apply processor coverage in the strips and keep the document on the device.

use super::*;
use div_layout::ViewportScrollport;
use skia_safe::{surfaces, FilterMode};

impl RecordedPicture {
    /// Draw viewport ink on an acquired buffer without reading back the page.
    #[doc(hidden)]
    pub fn replay_window_controls(
        &self,
        target: &mut Surface,
        port: Option<ViewportScrollport>,
        window_scale: f64,
    ) -> Result<(), String> {
        let (Some(overlay), Some(port)) = (&self.viewport_overlay, port) else {
            return self.replay_gpu_controls(target);
        };
        let (width, height, scale) = raster_size(self)?;
        // Engine layout can bake the window scale into the recording's
        // coordinates. The picture then draws at 1 even on a scaled display.
        let has_thumb = (port.vertical_scrollbar
            && port.content_rect.height() > port.client_rect.height())
            || (port.horizontal_scrollbar && port.content_rect.width() > port.client_rect.width());
        if !has_thumb && scale.fract() == 0.0 && window_scale.fract() == 0.0 {
            return self.replay_gpu_controls(target);
        }
        let edge = |visible: bool, position: f32, limit: i32| {
            if visible {
                ((position * scale).floor() as i32)
                    .saturating_sub(1)
                    .clamp(0, limit)
            } else {
                limit
            }
        };
        // Overlay bars lie inside the client area.
        let inside = if port.overlay_scrollbars {
            port.scrollbar_thickness.to_f32()
        } else {
            0.0
        };
        let x = edge(
            port.vertical_scrollbar,
            port.client_rect.right().to_f32() - inside,
            width,
        );
        let y = edge(
            port.horizontal_scrollbar,
            port.client_rect.bottom().to_f32() - inside,
            height,
        );
        // The vertical strip includes the corner. Disjoint strips avoid
        // blending a translucent corner twice.
        for (left, top, w, h) in [(x, 0, width - x, height), (0, y, x, height - y)] {
            if w == 0 || h == 0 {
                continue;
            }
            let mut strip =
                surfaces::raster_n32_premul((w, h)).ok_or("scrollbar allocation failed")?;
            let canvas = strip.canvas();
            canvas.clear(Color::TRANSPARENT);
            canvas.translate((-(left as f32), -(top as f32)));
            canvas.scale((scale, scale));
            canvas.draw_picture(overlay, None, None);
            strip.draw(
                target.canvas(),
                (left as f32, top as f32),
                FilterMode::Nearest,
                None,
            );
        }
        if !replays_untiled(self)?
            && height as f32 > self.viewport.logical_height() as f32 * scale + f32::EPSILON
        {
            let row = target
                .image_snapshot_with_bounds(IRect::from_wh(width, 1))
                .ok_or("viewport scanline copy failed")?;
            target
                .canvas()
                .draw_image(row, (0., (height - 1) as f32), None);
        }
        Ok(())
    }
}

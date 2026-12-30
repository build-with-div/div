//! Replay the document into one retained surface, independent of presentation.

use crate::render::{compose_viewport_overlay, raster_size, replays_untiled};
use crate::RecordedPicture;
mod clip;
mod controls;
mod samples;
use skia_safe::{ClipOp, Color, IRect, Surface};

impl RecordedPicture {
    /// Update a retained document surface. Damage is in physical pixels.
    /// Returns the clip actually painted, or None for unchanged content.
    #[doc(hidden)]
    pub fn replay_gpu_content(
        &self,
        surface: &mut Surface,
        damage: &[IRect],
    ) -> Result<Option<IRect>, String> {
        let (width, height, scale) = raster_size(self)?;
        if (surface.width(), surface.height()) != (width, height) {
            return Err("document surface and recording sizes differ".into());
        }
        let viewport = IRect::from_wh(width, height);
        let mut parts = damage.iter().filter_map(|r| IRect::intersect(r, &viewport));
        let Some(first) = parts.next() else {
            return Ok(None);
        };
        let clip = parts.fold(first, union);
        let clip = clip::expand(&self.chunks, scale, viewport, clip);
        let canvas = surface.canvas();
        let save = canvas.save();
        canvas.clip_irect(clip, ClipOp::Intersect);
        canvas.clear(Color::WHITE);
        canvas.scale((scale, scale));
        canvas.draw_picture(&self.content_picture, None, None);
        canvas.restore_to_count(save);
        samples::resolve(self, surface, scale, clip)?;
        Ok(Some(clip))
    }

    /// Paint controls on a fresh copy of the document. Only the tiled
    /// raster policy closes a fractional last scanline.
    #[doc(hidden)]
    pub fn replay_gpu_controls(&self, target: &mut Surface) -> Result<(), String> {
        if !replays_untiled(self)? {
            compose_viewport_overlay(self, target);
        } else if let Some(overlay) = &self.viewport_overlay {
            let scale = self.viewport.device_scale_factor() as f32;
            let canvas = target.canvas();
            let save = canvas.save();
            canvas.scale((scale, scale));
            canvas.draw_picture(overlay, None, None);
            canvas.restore_to_count(save);
        }
        Ok(())
    }
}

fn union(a: IRect, b: IRect) -> IRect {
    IRect::from_ltrb(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

//! Ganesh can move a stroke by a device pixel when projecting text.
//! For small projected runs, draw their ink region with the processor's
//! text rasterizer. Replay the original stacking order under that clip.
use super::*;
use crate::render::{raster_tile_index, RASTER_TILE_SIZE_PX, RASTER_TILE_STEP_PX};

#[derive(Default)]
pub(super) struct Runs {
    rects: Vec<IRect>,
    pixels: i64,
}

impl Runs {
    pub(super) fn add(&mut self, bounds: Rect, target: &Surface) {
        let viewport = Rect::from_wh(target.width() as f32, target.height() as f32);
        let mut ink = bounds.with_outset((2., 2.));
        if !ink.is_finite() || !ink.intersect(viewport) {
            return;
        }
        let rect: IRect = ink.round_out();
        // Bound the total processor paint to four tiles even if a glyph
        // approaches the camera. Decide before clipping to damage so a
        // partial redraw selects exactly the same runs as a full draw.
        let area = i64::from(rect.width()) * i64::from(rect.height());
        if area + self.pixels <= 4 * i64::from(RASTER_TILE_SIZE_PX).pow(2) {
            self.pixels += area;
            self.rects.push(rect);
        }
    }

    pub(super) fn resolve(
        self,
        recording: &RecordedPicture,
        target: &mut Surface,
        scale: f32,
        clip: IRect,
    ) -> Result<(), String> {
        if self.rects.is_empty() {
            return Ok(());
        }
        let untiled = replays_untiled(recording)?;
        // Direct raster configurations can have arbitrarily large untiled
        // windows. Never allocate a window-sized scratch image for them.
        let extent = if untiled {
            let limit = RASTER_TILE_SIZE_PX * 2;
            if target.width() > limit || target.height() > limit {
                return Ok(());
            }
            (target.width(), target.height())
        } else {
            (RASTER_TILE_SIZE_PX, RASTER_TILE_SIZE_PX)
        };
        let mut scratch = None;
        for rect in self.rects {
            let Some(update) = IRect::intersect(&rect, &clip) else {
                continue;
            };
            // Translating the projection to an arbitrary patch origin can
            // change glyph coverage. Match the normal raster tile origin.
            let tiles = |a, b| {
                if untiled {
                    0..=0
                } else {
                    raster_tile_index(a)..=raster_tile_index(b - 1)
                }
            };
            for y in tiles(update.top, update.bottom) {
                for x in tiles(update.left, update.right) {
                    let (left, top) = (x * RASTER_TILE_STEP_PX, y * RASTER_TILE_STEP_PX);
                    let tile = if untiled {
                        IRect::from_wh(target.width(), target.height())
                    } else {
                        IRect::from_ltrb(
                            left + i32::from(x > 0),
                            top + i32::from(y > 0),
                            left.saturating_add(RASTER_TILE_SIZE_PX - 1),
                            top.saturating_add(RASTER_TILE_SIZE_PX - 1),
                        )
                    };
                    let Some(area) = IRect::intersect(&rect, &tile) else {
                        continue;
                    };
                    let local = IRect::from_xywh(
                        area.left - left,
                        area.top - top,
                        area.width(),
                        area.height(),
                    );
                    let patch = match &mut scratch {
                        Some(patch) => patch,
                        None => scratch.insert(
                            create_raster_surface(
                                extent.0,
                                extent.1,
                                recording.raster_configuration,
                                recording.lcd_surface,
                            )
                            .ok_or("projected text allocation failed")?,
                        ),
                    };
                    let canvas = patch.canvas();
                    let saved = canvas.save();
                    // The normal rasterizer draws through a one-pixel
                    // overlap at tile seams. Keep that coverage for glyphs
                    // crossing the edge, then upload only the owned pixels.
                    canvas.clip_irect(
                        IRect::from_ltrb(
                            local.left - 1,
                            local.top - 1,
                            local.right + 1,
                            local.bottom + 1,
                        ),
                        ClipOp::Intersect,
                    );
                    canvas.clear(Color::WHITE);
                    canvas.translate((-(left as f32), -(top as f32)));
                    canvas.scale((scale, scale));
                    canvas.draw_picture(&recording.content_picture, None, None);
                    canvas.restore_to_count(saved);
                    let image = patch
                        .image_snapshot_with_bounds(local)
                        .ok_or("projected text crop failed")?;
                    let canvas = target.canvas();
                    let saved = canvas.save();
                    canvas.clip_irect(update, ClipOp::Intersect);
                    canvas.draw_image(image, (area.left as f32, area.top as f32), None);
                    canvas.restore_to_count(saved);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::ViewportMetrics;
    use skia_safe::{surfaces, IPoint};

    #[test]
    fn bounds_and_damage_limit_uploads_across_tile_seams() {
        let vp = ViewportMetrics::from_logical_size(640., 480., 1.).unwrap();
        let (_, mut recording) = crate::record_document(&div_dom::Document::new(), vp).unwrap();
        recording.direct_replay = false;
        assert!(!replays_untiled(&recording).unwrap());
        let mut target = surfaces::raster_n32_premul((640, 480)).unwrap();
        target.canvas().clear(Color::MAGENTA);
        let mut runs = Runs::default();
        runs.add(Rect::from_wh(640., 480.), &target);
        runs.add(Rect::from_xywh(700., 0., 4., 8.), &target);
        assert!(runs.rects.is_empty());
        runs.add(Rect::from_xywh(250., 250., 10., 10.), &target);
        assert_eq!(runs.pixels, 14 * 14);
        runs.resolve(
            &recording,
            &mut target,
            1.,
            IRect::from_ltrb(200, 253, 257, 300),
        )
        .unwrap();
        let image = target.image_snapshot();
        let pixels = image.peek_pixels().unwrap();
        for y in 246..265 {
            for x in 246..265 {
                let updated = (248..257).contains(&x) && (253..262).contains(&y);
                let expected = if updated {
                    Color::WHITE
                } else {
                    Color::MAGENTA
                };
                assert_eq!(pixels.get_color(IPoint::new(x, y)), expected, "({x},{y})");
            }
        }
    }
}

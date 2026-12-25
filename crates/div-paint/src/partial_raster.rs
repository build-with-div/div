//! Partial raster (RFC 0006 A2).
//!
//! A [`RetainedRaster`] keeps the last frame's tiles and, for the next
//! recording, rasters again only the tiles whose visible rect meets the
//! damage. Every physical pixel belongs to exactly one tile, and a tile is
//! always rastered whole from the new recording, so a damaged tile ends with
//! the pixels a full raster gives it. An undamaged tile keeps the previous
//! frame's pixels, which equal the full raster's wherever the damage covers
//! every changed pixel (RFC 0006 A1's damage gate). A recording that rasters
//! untiled is rastered whole, as is any change of viewport, scale, raster
//! configuration or raster strategy.
//!
//! Viewport controls are drawn over the tiles, so when a recording has them
//! the tiles are kept in their own surface and the controls are composed
//! over a copy each frame.

use skia_safe::{IRect, Surface};

use crate::render::{
    compose_viewport_overlay, raster_size, rasterize_picture, replay_tiles, replays_untiled,
    viewport_surface,
};
use crate::RecordedPicture;

/// What [`RetainedRaster::update`] rastered.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterUpdate {
    /// The tiles rastered again, or `None` after a full raster.
    pub tiles: Option<usize>,
    /// The physical pixels rastered again, or `None` after a full raster.
    pub pixels: Option<u64>,
    /// The physical rects whose pixels can differ from the previous frame,
    /// or `None` when any pixel can.
    pub changed: Option<Vec<IRect>>,
}

impl RasterUpdate {
    fn full() -> Self {
        Self {
            tiles: None,
            pixels: None,
            changed: None,
        }
    }
}

/// The recording properties a retained raster depends on. A change to any
/// of them rasters the next frame in full.
#[derive(Clone, Copy, PartialEq)]
struct RasterKey {
    viewport: div_geometry::ViewportMetrics,
    raster_configuration: div_geometry::RasterConfiguration,
    lcd_surface: bool,
    direct_replay: bool,
    content_requires_tiling: bool,
}

impl RasterKey {
    fn of(recording: &RecordedPicture) -> Self {
        Self {
            viewport: recording.viewport,
            raster_configuration: recording.raster_configuration,
            lcd_surface: recording.lcd_surface,
            direct_replay: recording.direct_replay,
            content_requires_tiling: recording.content_requires_tiling,
        }
    }
}

/// The raster of the last frame, kept so the next frame rasters only its
/// damaged tiles.
#[doc(hidden)]
pub struct RetainedRaster {
    key: RasterKey,
    untiled: bool,
    /// The document tiles; with no viewport controls, the whole frame.
    content: Surface,
    /// The tiles with the viewport controls composed over them.
    composed: Option<Surface>,
}

impl RetainedRaster {
    /// Rasters `recording` in full.
    pub fn new(recording: &RecordedPicture) -> Result<Self, String> {
        crate::initialize_skia();
        let key = RasterKey::of(recording);
        if replays_untiled(recording)? {
            return Ok(Self {
                key,
                untiled: true,
                content: rasterize_picture(recording)?,
                composed: None,
            });
        }
        let mut content = viewport_surface(recording)?;
        replay_tiles(recording, &mut content, &|visible| vec![visible], false)?;
        let mut raster = Self {
            key,
            untiled: false,
            content,
            composed: None,
        };
        raster.compose(recording)?;
        Ok(raster)
    }

    /// Rasters `recording`, which follows the last recording, given the
    /// physical rects that can differ between the two, and content that
    /// moved as a whole: inside `shift`'s clip, a pixel outside the damage
    /// is the last frame's pixel `shift`'s offset before it. The moved
    /// pixels are copied, and only the parts of tiles that meet `damage`, or
    /// that the shift brings in from outside its clip, are rastered again.
    pub fn update(
        &mut self,
        recording: &RecordedPicture,
        damage: &[IRect],
        shift: Option<(IRect, (i32, i32))>,
    ) -> Result<RasterUpdate, String> {
        if RasterKey::of(recording) != self.key || self.untiled {
            *self = Self::new(recording)?;
            return Ok(RasterUpdate::full());
        }
        let mut damage: Vec<IRect> = damage.iter().copied().filter(|r| !r.is_empty()).collect();
        let mut shifted = None;
        if let Some((clip, (dx, dy))) = shift {
            let moved = IRect::from_ltrb(
                clip.left + dx,
                clip.top + dy,
                clip.right + dx,
                clip.bottom + dy,
            );
            // Pixels whose source lies inside the clip are copied; the rest
            // of the clip is rastered again.
            if let Some(kept) = IRect::intersect(&clip, &moved).filter(|r| !r.is_empty()) {
                let image = self.content.image_snapshot();
                let canvas = self.content.canvas();
                canvas.save();
                canvas.clip_irect(kept, skia_safe::ClipOp::Intersect);
                let mut copy = skia_safe::Paint::default();
                copy.set_blend_mode(skia_safe::BlendMode::Src);
                canvas.draw_image(&image, (dx as f32, dy as f32), Some(&copy));
                canvas.restore();
                shifted = Some(kept);
            }
            damage.extend(subtract(clip, shifted));
        }
        let drawn = if damage.is_empty() {
            Vec::new()
        } else {
            // A tile clipped to its damaged parts gives each pixel there the
            // whole tile's bytes, unless a layer's dither or filter depends
            // on where the clip cuts it; then the tile is rastered whole.
            let whole_tiles = recording.chunks.clip_sensitive;
            replay_tiles(
                recording,
                &mut self.content,
                &|tile| {
                    let parts: Vec<IRect> = damage
                        .iter()
                        .filter(|rect| overlaps(&tile, rect))
                        .copied()
                        .collect();
                    if whole_tiles && !parts.is_empty() {
                        vec![tile]
                    } else {
                        parts
                    }
                },
                true,
            )?
        };
        let pixels = pixel_count(&drawn);
        let tiles = drawn_tiles(&drawn);
        let closed = self.compose(recording)?;
        let mut changed = drawn;
        changed.extend(shifted);
        // The viewport controls are drawn over a copy of the tiles each
        // frame. Outside the tiles rastered again they differ from the last
        // frame's only where they changed, which the damage covers as it
        // covers every other changed pixel (RFC 0006 A1).
        if self.composed.is_some() {
            changed.extend(damage.iter().copied());
        }
        if closed {
            let (width, height, _) = raster_size(recording)?;
            changed.push(IRect::from_xywh(0, height - 1, width, 1));
        }
        Ok(RasterUpdate {
            tiles: Some(tiles),
            pixels: Some(pixels),
            changed: Some(changed),
        })
    }

    /// The frame's pixels.
    pub fn surface(&mut self) -> &mut Surface {
        self.composed.as_mut().unwrap_or(&mut self.content)
    }

    /// Draws the viewport controls and the scanline closure, over a copy of
    /// the tiles when the recording has controls. Returns whether the last
    /// scanline was rewritten.
    fn compose(&mut self, recording: &RecordedPicture) -> Result<bool, String> {
        if recording.viewport_overlay.is_none() {
            self.composed = None;
            return Ok(compose_viewport_overlay(recording, &mut self.content));
        }
        let mut composed = match self.composed.take() {
            Some(surface) => surface,
            None => viewport_surface(recording)?,
        };
        let pixels = self
            .content
            .peek_pixels()
            .ok_or_else(|| "tile surface has no pixels".to_string())?;
        // Both surfaces have the same image info, so this copies the bytes.
        composed.write_pixels_from_pixmap(&pixels, (0, 0));
        let closed = compose_viewport_overlay(recording, &mut composed);
        self.composed = Some(composed);
        Ok(closed)
    }
}

/// `rect` without `hole` (which lies inside it), as up to four rects.
fn subtract(rect: IRect, hole: Option<IRect>) -> Vec<IRect> {
    let Some(hole) = hole else {
        return vec![rect];
    };
    [
        IRect::from_ltrb(rect.left, rect.top, rect.right, hole.top),
        IRect::from_ltrb(rect.left, hole.bottom, rect.right, rect.bottom),
        IRect::from_ltrb(rect.left, hole.top, hole.left, hole.bottom),
        IRect::from_ltrb(hole.right, hole.top, rect.right, hole.bottom),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect()
}

fn overlaps(a: &IRect, b: &IRect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// The pixels of `rects`, counting each once.
fn pixel_count(rects: &[IRect]) -> u64 {
    let mut region = skia_safe::Region::new();
    for rect in rects {
        region.op_rect(rect, skia_safe::region::RegionOp::Union);
    }
    skia_safe::region::Iterator::new(&region)
        .map(|rect| rect.width() as u64 * rect.height() as u64)
        .sum()
}

/// The tiles that `rects`, rastered parts of tiles, fall in.
fn drawn_tiles(rects: &[IRect]) -> usize {
    let step = crate::render::RASTER_TILE_STEP_PX;
    let mut tiles: Vec<(i32, i32)> = rects
        .iter()
        .map(|rect| (rect.left.max(1) - 1, rect.top.max(1) - 1))
        .map(|(x, y)| (x / step, y / step))
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    tiles.len()
}

//! Partial raster (RFC 0006 A2).
//!
//! [`RetainedRaster`] and [`FrameRaster`] keep the last frame's tiles and
//! raster again only the parts that meet the damage. Every physical pixel
//! belongs to exactly one tile. When a clip can change how the picture
//! draws, replay the whole tile. An undamaged tile keeps the previous
//! frame's pixels, which equal the full raster's wherever the damage covers
//! every changed pixel (RFC 0006 A1's damage gate). A recording that rasters
//! untiled is rastered whole, as is any change of viewport, scale, raster
//! configuration or raster strategy, and a recording with a backdrop that the
//! tiles cannot give.
//!
//! [`RetainedRaster`] exposes a native surface and composes viewport
//! controls over a copy. The software compositor uses [`FrameRaster`],
//! which keeps only the RGBA frame and the pixels under the controls.

use skia_safe::{IRect, Surface};

use crate::backdrop_raster::Patches;
use crate::render::{
    compose_viewport_overlay, raster_size, rasterize_picture, replay_tiles, replays_untiled,
    viewport_surface, TileClip,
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
    /// Whether some pixels are not the tiles' (see `backdrop_raster`).
    patched: bool,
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
                patched: false,
                content: rasterize_picture(recording)?,
                composed: None,
            });
        }
        let mut content = viewport_surface(recording)?;
        let patches = Patches::of(recording)?;
        patches.raster_content(recording, &mut content)?;
        let mut raster = Self {
            key,
            untiled: false,
            patched: !patches.is_empty(),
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
        if RasterKey::of(recording) != self.key
            || self.untiled
            || self.patched
            || !Patches::of(recording)?.is_empty()
        {
            *self = Self::new(recording)?;
            return Ok(RasterUpdate::full());
        }
        let (damage, _) = move_content(damage, shift, |kept, dx, dy| {
            let image = self.content.image_snapshot();
            let canvas = self.content.canvas();
            canvas.save();
            canvas.clip_irect(kept, skia_safe::ClipOp::Intersect);
            let mut copy = skia_safe::Paint::default();
            copy.set_blend_mode(skia_safe::BlendMode::Src);
            canvas.draw_image(&image, (dx as f32, dy as f32), Some(&copy));
            canvas.restore();
        });
        let drawn = replay_damage(recording, &mut self.content, &damage)?;
        let closed = self.compose(recording)?;
        report_update(
            recording,
            drawn,
            shift.map(|(clip, _)| clip),
            damage,
            closed,
        )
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

mod frame;
pub use frame::FrameRaster;

/// Return the damage including newly exposed strips, and the part that moved.
fn move_content(
    damage: &[IRect],
    shift: Option<(IRect, (i32, i32))>,
    mut copy: impl FnMut(IRect, i32, i32),
) -> (Vec<IRect>, Option<IRect>) {
    let mut damage: Vec<IRect> = damage.iter().copied().filter(|r| !r.is_empty()).collect();
    let mut shifted = None;
    if let Some((clip, (dx, dy))) = shift {
        let moved = IRect::from_ltrb(
            clip.left.saturating_add(dx),
            clip.top.saturating_add(dy),
            clip.right.saturating_add(dx),
            clip.bottom.saturating_add(dy),
        );
        // Pixels whose source lies inside the clip are copied; the rest
        // of the clip is rastered again.
        if let Some(kept) = IRect::intersect(&clip, &moved).filter(|r| !r.is_empty()) {
            copy(kept, dx, dy);
            shifted = Some(kept);
        }
        if let Some(kept) = shifted {
            damage.extend(subtract(clip, kept));
        } else {
            damage.push(clip);
        }
    }
    (damage, shifted)
}

fn replay_damage(
    recording: &RecordedPicture,
    content: &mut Surface,
    damage: &[IRect],
) -> Result<Vec<IRect>, String> {
    let drawn = if damage.is_empty() {
        Vec::new()
    } else {
        // A tile clipped to its damaged parts gives each pixel there the
        // whole tile's bytes, unless a layer's dither or filter depends
        // on where the clip cuts it; then the tile is rastered whole.
        let whole_tiles = recording.chunks.clip_sensitive;
        // Some draws' pixels depend on where the clip cuts them: a tile
        // whose clip would cut one other than the full raster does is
        // rastered whole, as the full raster rasters it.
        let scale = recording.viewport.device_scale_factor() as f32;
        let dependent: Vec<(IRect, IRect)> = recording
            .chunks
            .dependent
            .iter()
            .map(|dependent| {
                let out = |rect: &skia_safe::Rect| {
                    IRect::from_ltrb(
                        (rect.left * scale).floor() as i32,
                        (rect.top * scale).floor() as i32,
                        (rect.right * scale).ceil() as i32,
                        (rect.bottom * scale).ceil() as i32,
                    )
                };
                let inside = &dependent.inside;
                let inside = IRect::from_ltrb(
                    (inside.left * scale).ceil() as i32,
                    (inside.top * scale).ceil() as i32,
                    (inside.right * scale).floor() as i32,
                    (inside.bottom * scale).floor() as i32,
                );
                (out(&dependent.bounds), inside)
            })
            .collect();
        replay_tiles(recording, content, &|tile| {
            // One rectangle around all affected parts. A disjoint
            // clip can change Skia's antialiasing inside the region.
            let mut bounds = None;
            for part in damage {
                // Most changes are far from this tile on a large surface.
                if !overlaps(part, &tile) {
                    continue;
                }
                let Some(inside) = IRect::intersect(part, &tile) else {
                    continue;
                };
                if whole_tiles || inside == tile {
                    return Some(TileClip::Whole);
                }
                bounds = Some(bounds.map_or(inside, |old| IRect::join(&old, &inside)));
            }
            Some(enclose(tile, bounds?, &dependent, |i| {
                let edge = &recording.chunks.dependent[i];
                edge.layered && edge.curved
            }))
        })?
    };
    Ok(drawn)
}

/// Keep the complete edges of a clip-sensitive draw. A whole tile
/// includes its bleed pixels, even when those pixels lie beyond the
/// visible part of the last tile. Include the same pixels in the
/// replay but write back only the part this tile owns.
///
/// Enlarging the clip can touch another draw. Bound the search and
/// fall back to the original complete tile if the edges still change.
fn enclose(
    tile: IRect,
    damage: IRect,
    dependent: &[(IRect, IRect)],
    needs_layer_origin: impl Fn(usize) -> bool,
) -> TileClip {
    let mut clip = damage;
    let mut anchor = false;
    if dependent.is_empty() {
        return TileClip::Part(clip);
    }
    let holds = |outer: &IRect, inner: &IRect| {
        outer.left <= inner.left
            && outer.top <= inner.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
    };
    let full = crate::render::raster_tile_bounds(tile);
    for _ in 0..3 {
        let old = clip;
        for (i, (bounds, inside)) in dependent.iter().enumerate() {
            if !overlaps(&clip, bounds) || (!inside.is_empty() && holds(inside, &clip)) {
                continue;
            }
            // A smaller tile clip can move a layer's origin even if
            // the entire curve fits. Its coverage then rounds differently.
            anchor |= needs_layer_origin(i);
            if holds(&clip, bounds) {
                continue;
            }
            if let Some(region) = IRect::intersect(&full, bounds) {
                clip = IRect::join(&clip, &region);
                if holds(&clip, &tile) {
                    return TileClip::Whole;
                }
            }
        }
        if old == clip {
            if anchor {
                // Retain the origin but stop at the far edges of the
                // enclosed draws. Only the damage needs copying back.
                clip.left = full.left;
                clip.top = full.top;
                return TileClip::Anchored { clip, damage };
            }
            return TileClip::Part(clip);
        }
    }
    TileClip::Whole
}

fn report_update(
    recording: &RecordedPicture,
    drawn: Vec<IRect>,
    scroll_clip: Option<IRect>,
    damage: Vec<IRect>,
    closed: bool,
) -> Result<RasterUpdate, String> {
    // replay_tiles returns exactly one nonoverlapping rect per drawn tile.
    let pixels = drawn
        .iter()
        .map(|r| r.width() as u64 * r.height() as u64)
        .sum();
    let tiles = drawn.len();

    let mut changed = drawn;
    // Overlay changes can reach outside the repainted tiles. The damage
    // covers those pixels too, even when the content did not move.
    if recording.viewport_overlay.is_some() {
        changed.extend(damage.iter().copied());
    }
    if closed {
        let (width, height, _) = raster_size(recording)?;
        changed.push(IRect::from_xywh(0, height - 1, width, 1));
    }
    // The copied area and the exposed strips together can change the
    // entire clip, even when only a few tiles were replayed.
    if let Some(clip) = scroll_clip {
        cover_shift(&mut changed, clip);
    }
    Ok(RasterUpdate {
        tiles: Some(tiles),
        pixels: Some(pixels),
        changed: Some(changed),
    })
}

// The presenter transfers the entire scroll clip. Keep only the
// parts of replayed tiles and overlays outside that clip. Every
// piece added at the end is disjoint from the clip.
fn cover_shift(changed: &mut Vec<IRect>, clip: IRect) {
    let mut i = 0;
    while i < changed.len() {
        let Some(inside) = IRect::intersect(&changed[i], &clip) else {
            i += 1;
            continue;
        };
        let tile = changed.swap_remove(i);
        if tile != inside {
            changed.extend(subtract(tile, inside));
        }
    }
    changed.push(clip);
}

/// The up to four parts of the rectangle outside a hole it contains.
fn subtract(rect: IRect, hole: IRect) -> impl Iterator<Item = IRect> {
    [
        IRect::from_ltrb(rect.left, rect.top, rect.right, hole.top),
        IRect::from_ltrb(rect.left, hole.bottom, rect.right, rect.bottom),
        IRect::from_ltrb(rect.left, hole.top, hole.left, hole.bottom),
        IRect::from_ltrb(hole.right, hole.top, rect.right, hole.bottom),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
}

fn overlaps(a: &IRect, b: &IRect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

#[test]
fn presentation_covers_the_whole_scroll_clip_once_and_keeps_crossing_tiles() {
    let clip = IRect::from_xywh(10, 20, 100, 50);
    let left = IRect::from_xywh(9, 22, 2, 2);
    let side = IRect::from_xywh(134, 0, 30, 110);
    let mut copied = None;
    let (damage, kept) = move_content(&[left, side], Some((clip, (0, -5))), |rect, _, _| {
        copied = Some(rect)
    });
    assert_eq!(copied, Some(IRect::from_xywh(10, 20, 100, 45)));
    assert_eq!(kept, copied);
    assert_eq!(damage, [left, side, IRect::from_xywh(10, 65, 100, 5)]);
    let mut reported = damage;
    reported.push(IRect::from_xywh(30, 40, 2, 3));
    cover_shift(&mut reported, clip);
    assert_eq!(reported.len(), 3);
    assert!(reported.contains(&IRect::from_xywh(9, 22, 1, 2)));
    assert!(reported.contains(&side));
    assert!(reported.contains(&clip));
}

#[test]
fn a_scroll_clip_inside_a_replayed_tile_is_reported_only_once() {
    let tile = IRect::from_xywh(2, 1, 12, 9);
    let clip = IRect::from_xywh(5, 3, 8, 6);
    let mut damage = vec![tile, clip];
    cover_shift(&mut damage, clip);
    assert_eq!(damage.len(), 5);
    for y in 0..12 {
        for x in 0..16 {
            let pixel = IRect::from_xywh(x, y, 1, 1);
            let times = damage.iter().filter(|rect| overlaps(rect, &pixel)).count();
            assert_eq!(times, usize::from(overlaps(&tile, &pixel)));
        }
    }
}

#[test]
fn a_partial_replay_includes_the_bleed_but_stops_at_the_next_tile() {
    let tile = IRect::from_ltrb(0, 255, 255, 509);
    let corner = IRect::from_ltrb(15, 242, 69, 296);
    let patch = IRect::from_ltrb(23, 260, 50, 280);
    let sensitive = (corner, IRect::default());
    let clipped =
        |dependencies: &[(IRect, IRect)]| match enclose(tile, patch, dependencies, |_| false) {
            TileClip::Part(actual) => actual,
            TileClip::Whole | TileClip::Anchored { .. } => {
                panic!("expected a single bounded rectangle")
            }
        };
    assert_eq!(clipped(&[sensitive]), IRect::from_ltrb(15, 254, 69, 296));
    assert_eq!(clipped(&[(corner, patch)]), patch);
    let near = IRect::from_ltrb(65, 288, 91, 330);
    assert_eq!(
        clipped(&[(near, IRect::default()), sensitive]),
        IRect::from_ltrb(15, 254, 91, 330)
    );
    let far = IRect::from_ltrb(90, 320, 120, 365);
    assert!(matches!(
        enclose(
            tile,
            patch,
            &[(far, IRect::default()), (near, IRect::default()), sensitive],
            |_| false
        ),
        TileClip::Whole
    ));
    assert!(matches!(
        enclose(tile, patch, &[(tile, IRect::default())], |_| false),
        TileClip::Whole
    ));
}

#[test]
fn a_layered_curve_keeps_the_tile_origin_even_when_the_damage_contains_it() {
    let tile = IRect::from_ltrb(255, 509, 509, 763);
    let patch = IRect::from_ltrb(310, 576, 361, 619);
    let curve = IRect::from_ltrb(311, 580, 360, 618);
    let edges = [(curve, IRect::default())];

    assert!(matches!(
        enclose(tile, patch, &edges, |_| false),
        TileClip::Part(clip) if clip == patch
    ));
    let TileClip::Anchored { clip, damage } = enclose(tile, patch, &edges, |_| true) else {
        panic!("expected the original raster origin and a partial transfer");
    };
    assert_eq!(clip, IRect::from_ltrb(254, 508, 361, 619));
    assert_eq!(damage, patch);
}

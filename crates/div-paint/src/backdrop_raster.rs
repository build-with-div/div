//! Backdrops that a raster tile cannot give.
//!
//! A `backdrop-filter` with a blur or a shadow makes a pixel from the pixels
//! around it, and its input is all that is painted behind the element (Filter
//! Effects 2, `backdrop-filter`). A raster tile holds only its own part of
//! that. So where such a backdrop is on more than one tile, or reads past the
//! tile it is on, the tiles' pixels are replaced with those of one raster
//! that holds everything the backdrop reads. The other pixels stay the tiles'.

use skia_safe::image_filter::MapDirection;
use skia_safe::{BlendMode, ClipOp, Color, IRect, ImageFilter, Matrix, Paint, Rect, Surface};

use crate::damage::UNBOUNDED;
use crate::render::{
    create_raster_surface, raster_size, raster_tile_index, replay_tiles, RASTER_TILE_SIZE_PX,
    RASTER_TILE_STEP_PX,
};
use crate::RecordedPicture;

/// A filtered backdrop whose pixels come from the pixels around them, in the
/// recording's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BackdropReach {
    /// Where its pixels show.
    shows: Rect,
    /// What they are made from.
    reads: Rect,
}

impl BackdropReach {
    /// The reach of `filter` on the backdrop of the box `area`, or `None` when
    /// each pixel is made from itself alone or none of them is inside `clip`.
    pub(crate) fn new(
        filter: &ImageFilter,
        area: Rect,
        matrix: &Matrix,
        clip: Rect,
    ) -> Option<Self> {
        let perspective = matrix.has_perspective();
        let flat = if perspective {
            Matrix::new_identity()
        } else {
            *matrix
        };
        let inputs =
            |output: IRect| filter.filter_bounds(output, &flat, MapDirection::Reverse, None);
        let center = flat.map_rect(area).0.center();
        let pixel = IRect::from_xywh(center.x.floor() as i32, center.y.floor() as i32, 1, 1);
        if inputs(pixel) == pixel {
            return None;
        }
        if perspective {
            return Some(Self {
                shows: clip,
                reads: UNBOUNDED,
            });
        }
        let mut shows = matrix.map_rect(area).0;
        if !shows.intersect(clip) {
            return None;
        }
        let mut reads = Rect::from(inputs(whole_pixels(&shows, 1.0)));
        reads.join(shows);
        Some(Self { shows, reads })
    }

    /// The reach as part of a picture that is drawn with `matrix` in `clip`.
    pub(crate) fn mapped(&self, matrix: &Matrix, clip: Rect) -> Option<Self> {
        if matrix.has_perspective() {
            return Some(Self {
                shows: clip,
                reads: UNBOUNDED,
            });
        }
        let mut shows = matrix.map_rect(self.shows).0;
        let reads = matrix.map_rect(self.reads).0;
        shows.intersect(clip).then_some(Self { shows, reads })
    }

    /// The reach inside a layer that `filter` draws, and so spreads, in `clip`.
    pub(crate) fn spread(&self, filter: &ImageFilter, matrix: &Matrix, clip: Rect) -> Option<Self> {
        let mut shows = if matrix.has_perspective() {
            UNBOUNDED
        } else {
            let output = whole_pixels(&self.shows, 1.0);
            Rect::from(filter.filter_bounds(output, matrix, MapDirection::Forward, None))
        };
        shows.intersect(clip).then_some(Self {
            shows,
            reads: self.reads,
        })
    }
}

/// One raster beside the tiles, in physical pixels.
struct Patch {
    /// What it holds: everything the backdrops in it read.
    held: IRect,
    /// The parts it gives the page.
    shows: Vec<IRect>,
}

/// The parts of `recording` that its tiles would get wrong.
pub(crate) struct Patches(Vec<Patch>);

/// A backdrop's part of the window, in physical pixels.
struct Placed {
    shows: IRect,
    /// What it shows and what it reads.
    needs: IRect,
}

impl Patches {
    pub(crate) fn of(recording: &RecordedPicture) -> Result<Self, String> {
        let (width, height, scale) = raster_size(recording)?;
        let window = IRect::from_wh(width, height);
        let placed: Vec<Placed> = recording
            .chunks
            .backdrops
            .iter()
            .filter_map(|reach| {
                let physical = |rect: &Rect| IRect::intersect(&whole_pixels(rect, scale), &window);
                let shows = physical(&reach.shows)?;
                let needs =
                    physical(&reach.reads).map_or(shows, |reads| IRect::join(&reads, &shows));
                Some(Placed { shows, needs })
            })
            .collect();
        Ok(Self(patches(&placed)))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the patches replace all of `rect`.
    fn cover(&self, rect: &IRect) -> bool {
        let mut shows = self.0.iter().flat_map(|patch| &patch.shows);
        shows.any(|shows| holds(shows, rect))
    }

    /// Rasters the document content of `recording`, tiles and patches, into
    /// `surface`.
    pub(crate) fn raster_content(
        &self,
        recording: &RecordedPicture,
        surface: &mut Surface,
    ) -> Result<(), String> {
        let select = |tile: IRect| {
            if self.cover(&tile) {
                Vec::new()
            } else {
                vec![tile]
            }
        };
        replay_tiles(recording, surface, &select, false)?;
        for patch in &self.0 {
            patch.draw(recording, surface)?;
        }
        Ok(())
    }
}

impl Patch {
    fn draw(&self, recording: &RecordedPicture, surface: &mut Surface) -> Result<(), String> {
        let (_, _, scale) = raster_size(recording)?;
        let held = self.held;
        let mut raster = create_raster_surface(
            held.width(),
            held.height(),
            recording.raster_configuration,
            recording.lcd_surface,
        )
        .ok_or_else(|| "Failed to create a backdrop's raster".to_string())?;
        let canvas = raster.canvas();
        canvas.clear(Color::WHITE);
        canvas.translate((-held.left as f32, -held.top as f32));
        canvas.scale((scale, scale));
        canvas.draw_picture(&recording.content_picture, None, None);
        let image = raster.image_snapshot();
        let mut copy = Paint::default();
        copy.set_blend_mode(BlendMode::Src);
        let target = surface.canvas();
        for shows in &self.shows {
            target.save();
            target.clip_irect(shows, ClipOp::Intersect);
            target.draw_image(&image, (held.left as f32, held.top as f32), Some(&copy));
            target.restore();
        }
        Ok(())
    }
}

/// The patches for `backdrops`, which are in paint order.
fn patches(backdrops: &[Placed]) -> Vec<Patch> {
    let mut patches: Vec<Patch> = Vec::new();
    for backdrop in backdrops {
        // One that a single tile holds is still wrong there when it reads the
        // pixels of an earlier one that is.
        let reads_patched = || {
            let mut shows = patches.iter().flat_map(|patch| &patch.shows);
            shows.any(|shows| IRect::intersects(shows, &backdrop.needs))
        };
        if !one_tile_holds(backdrop) || reads_patched() {
            patches.push(Patch {
                held: backdrop.needs,
                shows: vec![backdrop.shows],
            });
        }
    }
    // A patch also holds what the other backdrops in it read, and patches
    // that meet are one.
    loop {
        let mut grown = false;
        for patch in &mut patches {
            for backdrop in backdrops {
                if IRect::intersects(&patch.held, &backdrop.shows)
                    && !holds(&patch.held, &backdrop.needs)
                {
                    patch.held = IRect::join(&patch.held, &backdrop.needs);
                    grown = true;
                }
            }
        }
        let mut apart: Vec<Patch> = Vec::new();
        for patch in patches {
            match apart
                .iter_mut()
                .find(|other| IRect::intersects(&other.held, &patch.held))
            {
                Some(other) => {
                    other.held = IRect::join(&other.held, &patch.held);
                    other.shows.extend(patch.shows);
                    grown = true;
                }
                None => apart.push(patch),
            }
        }
        patches = apart;
        if !grown {
            return patches;
        }
    }
}

/// Whether one tile shows all of `backdrop` and holds all it reads.
fn one_tile_holds(backdrop: &Placed) -> bool {
    let shows = &backdrop.shows;
    let (column, row) = (raster_tile_index(shows.left), raster_tile_index(shows.top));
    if column != raster_tile_index(shows.right - 1) || row != raster_tile_index(shows.bottom - 1) {
        return false;
    }
    let tile = IRect::from_xywh(
        column * RASTER_TILE_STEP_PX,
        row * RASTER_TILE_STEP_PX,
        RASTER_TILE_SIZE_PX,
        RASTER_TILE_SIZE_PX,
    );
    holds(&tile, &backdrop.needs)
}

/// The pixels that `rect`, drawn at `scale`, touches.
fn whole_pixels(rect: &Rect, scale: f32) -> IRect {
    IRect::from_ltrb(
        (rect.left * scale).floor() as i32,
        (rect.top * scale).floor() as i32,
        (rect.right * scale).ceil() as i32,
        (rect.bottom * scale).ceil() as i32,
    )
}

fn holds(outer: &IRect, inner: &IRect) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && inner.right <= outer.right
        && inner.bottom <= outer.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(shows: [i32; 4], needs: [i32; 4]) -> Placed {
        let rect = |[l, t, r, b]: [i32; 4]| IRect::from_ltrb(l, t, r, b);
        Placed {
            shows: rect(shows),
            needs: rect(needs),
        }
    }

    fn held(backdrops: &[Placed]) -> Vec<(IRect, usize)> {
        patches(backdrops)
            .iter()
            .map(|patch| (patch.held, patch.shows.len()))
            .collect()
    }

    /// What one tile gives right stays that tile's, byte for byte.
    #[test]
    fn a_backdrop_that_one_tile_holds_is_left_to_the_tile() {
        let same = |area| placed(area, area);
        assert!(held(&[]).is_empty());
        assert!(held(&[same([0, 0, 255, 255])]).is_empty());
        assert!(held(&[same([255, 255, 509, 509])]).is_empty());
        assert!(held(&[same([10, 10, 80, 60]), same([40, 20, 120, 85])]).is_empty());
        // The tile holds one pixel more than it shows.
        assert!(held(&[placed([200, 0, 255, 50], [200, 0, 256, 50])]).is_empty());
        assert_eq!(
            held(&[placed([200, 0, 255, 50], [200, 0, 257, 50])]).len(),
            1
        );
        assert_eq!(held(&[same([200, 0, 256, 50])]).len(), 1);
        assert_eq!(held(&[same([0, 200, 50, 256])]).len(), 1);
        assert_eq!(
            held(&[placed([255, 0, 300, 50], [253, 0, 300, 50])]).len(),
            1
        );
    }

    #[test]
    fn a_patch_holds_all_that_the_backdrops_in_it_read() {
        let header = || placed([0, 0, 1100, 60], [0, 0, 1100, 60]);
        let menu = || placed([20, 40, 120, 200], [20, 40, 120, 200]);
        let whole = IRect::from_ltrb(0, 0, 1100, 200);
        // The menu reads the header behind it.
        assert_eq!(held(&[header(), menu()]), [(whole, 2)]);
        // The header reads the menu behind it; the menu alone is right.
        assert_eq!(held(&[menu(), header()]), [(whole, 1)]);
        // Two that don't meet have a raster each.
        let footer = placed([0, 640, 1100, 700], [0, 640, 1100, 700]);
        assert_eq!(held(&[header(), footer]).len(), 2);
    }
}

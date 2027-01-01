//! Retain the presenter's RGBA bytes, borrowing them for each Skia draw.
//! The surface never outlives the exclusive borrow. Tiles and patches
//! are drawn in native order, with conversion to RGBA during the blit.
//! Direct replays and viewport controls keep their native surface type.

use div_geometry::PixelBuffer;
use skia_safe::{surfaces, Color, ColorSpace, ColorType, IRect, ImageInfo, Surface};

use super::{move_content, replay_damage, report_update, Patches, RasterKey, RasterUpdate};
use crate::render::{
    compose_viewport_overlay, raster_size, raster_surface_properties, replays_untiled,
};
use crate::RecordedPicture;

/// A software window's last frame. A presenter can hold an immutable copy
/// across updates. Without a reader, even a scroll updates the bytes in place.
#[doc(hidden)]
pub struct FrameRaster {
    key: RasterKey,
    partial: bool,
    pixels: PixelBuffer,
    underlay: Vec<Strip>,
}

struct Strip {
    rect: IRect,
    bytes: Vec<u8>,
}

impl FrameRaster {
    pub fn new(recording: &RecordedPicture) -> Result<Self, String> {
        crate::initialize_skia();
        Self::full(recording, None)
    }

    pub fn pixels(&self) -> &PixelBuffer {
        &self.pixels
    }

    fn full(recording: &RecordedPicture, room: Option<Vec<u8>>) -> Result<Self, String> {
        let (width, height, scale) = raster_size(recording)?;
        crate::image_memory::check_size(width, height)?;
        let len = width as usize * height as usize * 4;
        let mut pixels = room.filter(|v| v.len() == len).unwrap_or_default();
        if pixels.is_empty() {
            pixels
                .try_reserve_exact(len)
                .map_err(|_| "failed to allocate frame")?;
            pixels.resize(len, 0);
        }
        let tiled = !replays_untiled(recording)?;
        let partial = with_surface(
            recording,
            &mut pixels,
            if tiled {
                ColorType::RGBA8888
            } else {
                ColorType::N32
            },
            |surface| {
                if !tiled {
                    let canvas = surface.canvas();
                    canvas.clear(Color::WHITE);
                    canvas.scale((scale, scale));
                    canvas.draw_picture(&recording.picture, None, None);
                    return Ok(false);
                }
                // Tiles and backdrop patches replace every visible pixel.
                // Only translucent tiles need the white canvas underneath.
                let patches = Patches::of(recording)?;
                patches.raster_content(recording, surface)?;
                Ok(patches.is_empty())
            },
        )?;
        if !tiled {
            convert_order(&mut pixels, ColorType::N32);
        }
        let mut frame = Self {
            key: RasterKey::of(recording),
            partial,
            pixels: pixels.into(),
            underlay: Vec::new(),
        };
        if tiled {
            frame.compose(recording)?;
        }
        Ok(frame)
    }

    pub fn update(
        &mut self,
        recording: &RecordedPicture,
        damage: &[IRect],
        shift: Option<(IRect, (i32, i32))>,
    ) -> Result<RasterUpdate, String> {
        self.update_with_destinations(recording, damage, shift, None)
    }

    /// A vertical shift may touch only the destinations listed when
    /// their union covers every change relative to the unmoved frame.
    /// The damage argument still covers what needs to be rastered again.
    #[doc(hidden)]
    pub fn update_with_destinations(
        &mut self,
        recording: &RecordedPicture,
        damage: &[IRect],
        shift: Option<(IRect, (i32, i32))>,
        destinations: Option<&[IRect]>,
    ) -> Result<RasterUpdate, String> {
        if !self.partial
            || self.key != RasterKey::of(recording)
            || !Patches::of(recording)?.is_empty()
        {
            self.partial = false;
            let room = std::mem::take(&mut self.pixels).into_only();
            *self = Self::full(recording, room)?;
            return Ok(RasterUpdate::full());
        }
        if damage.is_empty() && shift.is_none() {
            // In particular, avoid detaching a frame still held by a reader.
            return report_update(recording, Vec::new(), None, Vec::new(), false);
        }
        let (width, height, _) = raster_size(recording)?;
        let stride = width as usize * 4;
        let pixels = &mut *self.pixels;
        for strip in &self.underlay {
            for (row, saved) in rows(pixels, stride, strip.rect)
                .zip(strip.bytes.chunks_exact(strip.rect.width() as usize * 4))
            {
                row.copy_from_slice(saved);
            }
        }
        let shift = shift.and_then(|(clip, delta)| {
            IRect::intersect(&clip, &IRect::from_wh(width, height)).map(|r| (r, delta))
        });
        let (mut damage, kept) = move_content(damage, shift, |kept, dx, dy| {
            if let (Some(bounds), 0) = (destinations, dx) {
                scroll_destinations(pixels, stride, kept, dy, bounds);
            } else {
                scroll(pixels, stride, kept, dx, dy)
            }
        });
        // The list of destinations bounds all changes from the
        // unmoved scene. Outside it the pixels are already correct,
        // even in the strip where a scroll had no source to copy.
        if let (Some((_, (0, dy))), Some(bounds)) = (shift, destinations) {
            if dy != 0
                && kept.is_some()
                && self.underlay.is_empty()
                && recording.viewport_overlay.is_none()
            {
                trim_exposed(&mut damage, bounds);
            }
        }
        let drawn = with_surface(recording, pixels, ColorType::RGBA8888, |surface| {
            replay_damage(recording, surface, &damage)
        })?;
        let closed = self.compose(recording)?;
        report_update(
            recording,
            drawn,
            shift.map(|(clip, _)| clip),
            damage,
            closed,
        )
    }

    fn compose(&mut self, recording: &RecordedPicture) -> Result<bool, String> {
        let (width, height, scale) = raster_size(recording)?;
        let close =
            height as f32 > recording.viewport.logical_height() as f32 * scale + f32::EPSILON;
        if recording.viewport_overlay.is_none() && !close {
            self.underlay.clear();
            return Ok(false);
        }
        let stride = width as usize * 4;
        let viewport = IRect::from_wh(width, height);
        let mut region = skia_safe::Region::new();
        let mut add = |rect: IRect| {
            if let Some(bounds) = IRect::intersect(&rect, &viewport) {
                region.op_rect(bounds, skia_safe::region::RegionOp::Union);
            }
        };
        if recording.viewport_overlay.is_some() {
            for rect in &recording.overlay_ink {
                add(IRect::from_ltrb(
                    (rect.left * scale).floor() as i32,
                    (rect.top * scale).floor() as i32,
                    (rect.right * scale).ceil() as i32,
                    (rect.bottom * scale).ceil() as i32,
                ));
            }
        }
        if close {
            add(IRect::from_wh(width, 1));
            add(IRect::from_xywh(0, height - 1, width, 1));
        }
        // Keep only what will be covered, so controls can move or disappear.
        // Use disjoint spans for corners and the first and last scanlines.
        let pixels = &mut *self.pixels;
        let mut count = 0;
        for rect in skia_safe::region::Iterator::new(&region) {
            if count == self.underlay.len() {
                self.underlay.push(Strip {
                    rect,
                    bytes: Vec::new(),
                });
            }
            let strip = &mut self.underlay[count];
            strip.rect = rect;
            strip.bytes.clear();
            if self.partial {
                let len = rect.width() as usize * rect.height() as usize * 4;
                if strip.bytes.capacity() / 2 > len {
                    strip.bytes = Vec::new();
                }
                strip
                    .bytes
                    .try_reserve_exact(len)
                    .map_err(|_| "failed to save pixels under viewport controls")?;
            }
            for row in rows(pixels, stride, rect) {
                if self.partial {
                    strip.bytes.extend_from_slice(row);
                }
                convert_order(row, ColorType::N32);
            }
            count += 1;
        }
        self.underlay.truncate(count);
        let closed = with_surface(recording, pixels, ColorType::N32, |surface| {
            Ok(compose_viewport_overlay(recording, surface))
        })?;
        if ColorType::N32 == ColorType::BGRA8888 {
            for strip in &self.underlay {
                for row in rows(pixels, stride, strip.rect) {
                    convert_order(row, ColorType::N32);
                }
            }
        }
        Ok(closed)
    }
}

fn with_surface<T>(
    recording: &RecordedPicture,
    pixels: &mut [u8],
    order: ColorType,
    draw: impl FnOnce(&mut Surface) -> Result<T, String>,
) -> Result<T, String> {
    let (width, height, _) = raster_size(recording)?;
    let info = ImageInfo::new_n32_premul((width, height), Some(ColorSpace::new_srgb()))
        .with_color_type(order);
    let props = raster_surface_properties(recording.raster_configuration, recording.lcd_surface);
    let mut surface = surfaces::wrap_pixels(&info, pixels, width as usize * 4, props.as_ref())
        .ok_or("failed to wrap frame pixels")?;
    draw(&mut surface)
}

fn rows(pixels: &mut [u8], stride: usize, rect: IRect) -> impl Iterator<Item = &mut [u8]> {
    pixels[rect.top as usize * stride..rect.bottom as usize * stride]
        .chunks_exact_mut(stride)
        .map(move |row| &mut row[rect.left as usize * 4..rect.right as usize * 4])
}

/// The same operation in either direction. Work on words so the compiler
/// can vectorize the red/blue exchange, preserving green and alpha.
fn convert_order(pixels: &mut [u8], native: ColorType) {
    if native == ColorType::BGRA8888 {
        for pixel in pixels.chunks_exact_mut(4) {
            let word = u32::from_le_bytes(pixel.try_into().unwrap());
            let rgba = (word & 0xff00_ff00) | (word.rotate_left(16) & 0x00ff_00ff);
            pixel.copy_from_slice(&rgba.to_le_bytes());
        }
    }
}

/// A vertical move appends one exposed strip. The scene may
/// already have included that same rectangle in its damage.
fn trim_exposed(damage: &mut Vec<IRect>, bounds: &[IRect]) {
    let Some(&strip) = damage.last() else {
        return;
    };
    if bounds.len() > 128 {
        return;
    }
    damage.retain(|r| *r != strip);
    damage.extend(bounds.iter().filter_map(|r| IRect::intersect(&strip, r)));
}

/// Visit rows in copy order. Two rectangles may overlap, so copying
/// one complete rectangle at a time could overwrite the source rows
/// for a later one. On a single row overlap just copies the same bytes.
fn scroll_destinations(
    pixels: &mut [u8],
    stride: usize,
    kept: IRect,
    dy: i32,
    destinations: &[IRect],
) {
    let mut spans = destinations
        .iter()
        .filter_map(|r| IRect::intersect(r, &kept))
        .map(|r| {
            let (first, end) = if dy > 0 {
                (kept.bottom - r.bottom, kept.bottom - r.top)
            } else {
                (r.top - kept.top, r.bottom - kept.top)
            };
            (first, end, r.left as usize * 4, r.right as usize * 4)
        })
        .collect::<Vec<_>>();
    spans.sort_unstable_by_key(|s| s.0);
    let mut active = Vec::new();
    let mut next = spans.into_iter().peekable();
    for i in 0..kept.height() {
        active.retain(|&(end, _, _)| i < end);
        while let Some((_, end, x, right)) = next.next_if(|s| s.0 == i) {
            active.push((end, x, right));
        }
        let y = if dy > 0 {
            kept.bottom - i - 1
        } else {
            kept.top + i
        };
        let source = (y - dy) as usize * stride;
        let target = y as usize * stride;
        for &(_, x, right) in &active {
            pixels.copy_within(source + x..source + right, target + x);
        }
    }
}

/// Move bottom-up for a downward scroll. copy_within handles horizontal
/// overlap and a single move suffices for a full-width vertical scroll.
fn scroll(pixels: &mut [u8], stride: usize, kept: IRect, dx: i32, dy: i32) {
    let source = (kept.top - dy) as usize * stride + (kept.left - dx) as usize * 4;
    let dest = kept.top as usize * stride + kept.left as usize * 4;
    let len = kept.width() as usize * 4;
    let height = kept.height() as usize;
    if len == stride {
        pixels.copy_within(source..source + len * height, dest);
    } else {
        for i in 0..height {
            let offset = if dy > 0 { height - 1 - i } else { i } * stride;
            pixels.copy_within(source + offset..source + offset + len, dest + offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rasterize_picture, record_document};
    use div_dom::Document;
    use div_geometry::ViewportMetrics;
    use div_style::{Color, Overflow};

    fn reference(recording: &RecordedPicture) -> Vec<u8> {
        let image = rasterize_picture(recording).unwrap().image_snapshot();
        let info = image.image_info().with_color_type(ColorType::RGBA8888);
        let stride = info.width() as usize * 4;
        let mut pixels = vec![0; stride * info.height() as usize];
        assert!(image.read_pixels(
            &info,
            &mut pixels,
            stride,
            (0, 0),
            skia_safe::image::CachingHint::Disallow
        ));
        pixels
    }

    #[test]
    fn both_native_orders_round_trip_premultiplied_pixels() {
        let rgba = [37, 82, 15, 117, 0, 0, 0, 0, 0, 60, 255, 255];
        for order in [ColorType::RGBA8888, ColorType::BGRA8888] {
            let mut bytes = rgba;
            convert_order(&mut bytes, order);
            if order == ColorType::RGBA8888 {
                assert_eq!(bytes, rgba);
            } else {
                assert_eq!(bytes, [15, 82, 37, 117, 0, 0, 0, 0, 255, 60, 0, 255]);
            }
            convert_order(&mut bytes, order);
            assert_eq!(bytes, rgba);
        }
    }

    #[test]
    fn translucent_tiles_replace_damaged_pixels_over_white() {
        let viewport = ViewportMetrics::from_logical_size(765., 541., 1.).unwrap();
        let (_, mut recording) = record_document(&Document::new(), viewport).unwrap();
        let mut recorder = skia_safe::PictureRecorder::new();
        recorder
            .begin_recording(skia_safe::Rect::from_wh(765., 541.), true)
            .clear(skia_safe::Color::from_argb(127, 241, 37, 60));
        recording.content_picture = recorder.finish_recording_as_picture(None).unwrap();
        let expected = reference(&recording);
        assert_eq!(expected[3], 255);
        assert!(expected[0] > expected[2]);
        let mut frame = FrameRaster::new(&recording).unwrap();
        assert!(frame.pixels() == &expected);

        // Cross a tile corner. Both the fresh and retained paths need
        // to blend over white even if these bytes held something else.
        let damaged = IRect::from_xywh(249, 252, 35, 11);
        for row in rows(&mut frame.pixels, 765 * 4, damaged) {
            row.fill(17);
        }
        let update = frame.update(&recording, &[damaged, damaged], None).unwrap();
        assert_eq!(update.tiles, Some(4));
        assert_eq!(update.pixels, Some(35 * 11));
        assert!(frame.pixels() == &expected);
    }

    #[test]
    fn a_scroll_clips_the_exposed_strip_but_keeps_unrelated_damage() {
        let clip = IRect::from_xywh(10, 8, 200, 120);
        let outside = IRect::from_xywh(0, 0, 12, 6);
        let other = IRect::from_xywh(16, 18, 4, 4);
        let columns = [
            IRect::from_xywh(5, 1, 30, 150),
            IRect::from_xywh(190, 0, 40, 130),
        ];
        for (dy, y) in [(6, 8), (-6, 122)] {
            let exposed = IRect::from_xywh(10, y, 200, 6);
            let (mut damage, kept) = move_content(
                &[outside, exposed, other],
                Some((clip, (0, dy))),
                |_, _, _| {},
            );
            assert!(kept.is_some());
            assert_eq!(damage, [outside, exposed, other, exposed]);
            let mut fallback = damage.clone();
            trim_exposed(&mut fallback, &[columns[0]; 129]);
            assert_eq!(fallback, damage);
            trim_exposed(&mut damage, &columns);
            assert_eq!(
                damage,
                [
                    outside,
                    other,
                    IRect::from_xywh(10, y, 25, 6),
                    IRect::from_xywh(190, y, 20, 6),
                ]
            );
        }
    }

    #[test]
    fn overlapping_destinations_move_once_and_leave_the_gaps_alone() {
        let stride = 16 * 4;
        let source = (0..stride * 28)
            .map(|i| (i * 13 + 5) as u8)
            .collect::<Vec<_>>();
        let a = IRect::from_xywh(2, 0, 5, 28);
        let b = IRect::from_xywh(1, 10, 15, 3);
        let c = IRect::from_xywh(11, 7, 3, 14);
        let kept = IRect::from_xywh(3, 5, 10, 18);
        for dy in [-5, -1, 1, 5] {
            for rects in [[a, b, c], [c, b, a], [b, b, a]] {
                let mut pixels = source.clone();
                scroll_destinations(&mut pixels, stride, kept, dy, &rects);
                for y in 0..28 {
                    for x in 0..16 {
                        let inside =
                            |r: &IRect| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
                        let from = if inside(&kept) && rects.iter().any(inside) {
                            y - dy
                        } else {
                            y
                        };
                        let start = from as usize * stride + x as usize * 4;
                        let pixel = y as usize * stride + x as usize * 4;
                        assert_eq!(pixels[pixel..pixel + 4], source[start..start + 4]);
                    }
                }
            }
        }
    }

    #[test]
    fn a_full_width_scroll_moves_whole_scanlines() {
        let old: Vec<u8> = (0..240).collect();
        for dy in [-1, 1] {
            let mut pixels = old.clone();
            let kept = IRect::from_xywh(0, dy.max(0), 10, 5);
            scroll(&mut pixels, 40, kept, 0, dy);
            let (src, dest) = if dy > 0 { (0, 40) } else { (40, 0) };
            assert_eq!(pixels[dest..dest + 200], old[src..src + 200]);
        }
    }

    #[test]
    fn scroll_copies_overlapping_rows_and_columns_like_a_snapshot() {
        let old: Vec<u8> = (0..240).collect();
        let clip = IRect::from_ltrb(1, 1, 9, 5);
        for dx in -9..=9 {
            for dy in -5..=5 {
                let mut pixels = old.clone();
                let (damage, kept) = move_content(&[], Some((clip, (dx, dy))), |kept, x, y| {
                    scroll(&mut pixels, 40, kept, x, y)
                });
                for y in 0..6 {
                    for x in 0..10 {
                        let inside = |x, y| (1..9).contains(&x) && (1..5).contains(&y);
                        let covered = |rect: &IRect| {
                            rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom
                        };
                        let moved = inside(x, y) && inside(x - dx, y - dy);
                        assert_eq!(kept.as_ref().is_some_and(covered), moved);
                        assert_eq!(damage.iter().any(covered), inside(x, y) && !moved);
                        let dest = (y * 40 + x * 4) as usize;
                        let src = if moved {
                            ((y - dy) * 40 + (x - dx) * 4) as usize
                        } else {
                            dest
                        };
                        assert_eq!(pixels[dest..dest + 4], old[src..src + 4]);
                    }
                }
            }
        }
    }

    #[test]
    fn controls_keep_only_their_underlay_and_old_frames_stay_unchanged() {
        for scale in [1., 1.25, 1.5, 2.] {
            let viewport = ViewportMetrics::from_logical_size(813., 603., scale).unwrap();
            let mut doc = Document::new();
            let root = doc.root();
            doc.set_raster_context(doc.raster_configuration(), scale);
            doc.update_resolved_style(root, |style| {
                style.background_color = Color::from_rgba8(99, 24, 120, 255);
                style.overflow_x = Overflow::Scroll;
                style.overflow_y = Overflow::Scroll;
                style.scrollbar_track_color = Some(Color::from_rgba8(17, 230, 50, 130));
            });
            let (_, first) = record_document(&doc, viewport).unwrap();
            assert!(first.viewport_overlay_picture().is_some());
            let mut frame = FrameRaster::new(&first).unwrap();
            let old = frame.pixels().clone();
            let expected = reference(&first);
            assert_eq!(
                old.as_ref().iter().zip(&expected).position(|(a, b)| a != b),
                None
            );
            let bytes: usize = frame.underlay.iter().map(|s| s.bytes.capacity()).sum();
            assert!(
                bytes > 0 && bytes < old.len() / 5,
                "{bytes} for {} at {scale}",
                old.len()
            );
            frame.update(&first, &[], None).unwrap();
            assert_eq!(old.as_ptr(), frame.pixels().as_ptr());
            let area = IRect::from_xywh(1, 3, 26, 15);
            frame
                .update(
                    &first,
                    &[area, area, IRect::from_xywh(10, 11, 81, 65)],
                    None,
                )
                .unwrap();
            assert_ne!(old.as_ptr(), frame.pixels().as_ptr());
            let at = frame.pixels().as_ptr();
            assert!(*frame.pixels() == old);
            // A translucent control must not accumulate over the last frame.
            frame.update(&first, &[area], None).unwrap();
            assert_eq!(at, frame.pixels().as_ptr());
            assert!(*frame.pixels() == old);
            let held = frame.pixels().clone();
            doc.update_resolved_style(root, |style| {
                style.background_color = Color::from_rgba8(53, 76, 218, 255);
                style.overflow_x = Overflow::Hidden;
                style.overflow_y = Overflow::Hidden;
            });
            let (_, second) = record_document(&doc, viewport).unwrap();
            assert!(second.viewport_overlay_picture().is_none());
            let (width, height, _) = raster_size(&second).unwrap();
            frame
                .update(&second, &[IRect::from_wh(width, height)], None)
                .unwrap();
            assert!(frame.pixels().as_ref() == reference(&second));
            assert!(held == expected && old == expected);
            assert_ne!(frame.pixels().as_ptr(), held.as_ptr());
            if scale == 1. || scale == 2. {
                assert!(frame.underlay.is_empty());
            }
            // Reintroducing controls after a plain frame also starts clean.
            frame
                .update(&first, &[IRect::from_wh(width, height)], None)
                .unwrap();
            assert!(*frame.pixels() == held);
        }
    }
}

//! Presenting with damage (RFC 0006 A3).
//!
//! An application can say which rects of a [`SoftwareFrame`] can differ
//! from the frame it returned before. A presenter whose buffer still holds
//! an earlier frame then copies only the rects that changed since that
//! frame, instead of the whole frame. Everything here falls back to a full
//! copy when it cannot prove that a partial copy gives the same buffer: the
//! first frame, a size change, an application that gives no damage, a
//! buffer of unknown age, and any frame that was rendered but not presented.
// Only the native runtime presents.
#![cfg_attr(
    not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows")
    )),
    allow(dead_code)
)]

use crate::{PlatformError, SoftwareFrame};
use std::collections::VecDeque;

/// A rect of physical pixels in a [`SoftwareFrame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// How many presented frames' damage a presenter keeps: enough for a
/// buffer up to this many frames old, as a triple-buffered surface has.
const KEPT_FRAMES: usize = 3;

/// The damage of the frames a presenter presented, newest last, so it can
/// bring a buffer of any recent age up to date.
#[derive(Debug, Default)]
pub(crate) struct DamageHistory {
    /// Each presented frame's damage against the frame presented before
    /// it, or `None` when unknown.
    frames: VecDeque<Option<Vec<DamageRect>>>,
    /// The size of the presented frames.
    size: Option<(u32, u32)>,
    /// The application was asked for a frame that has not been presented.
    pending: bool,
}

impl DamageHistory {
    /// Call before asking the application for a frame. If the frame asked
    /// for last time was never presented (an error, or a window with no
    /// area), the application's damage no longer describes what this
    /// presenter shows, so the history is dropped.
    pub(crate) fn start(&mut self) {
        if self.pending {
            self.clear();
        }
        self.pending = true;
    }

    /// The rects to copy into a buffer that holds the frame presented `age`
    /// frames ago (0: unknown contents) so that it holds `frame`, or `None`
    /// to copy all of it.
    pub(crate) fn region(&self, frame: &SoftwareFrame, age: u8) -> Option<Vec<DamageRect>> {
        if age == 0 || self.size != Some((frame.width, frame.height)) {
            return None;
        }
        let earlier = usize::from(age) - 1;
        if earlier > self.frames.len() {
            return None;
        }
        let mut region = clip(frame.damage.as_deref()?, frame.width, frame.height);
        for damage in self.frames.iter().skip(self.frames.len() - earlier) {
            region.extend(clip(damage.as_deref()?, frame.width, frame.height));
        }
        Some(region)
    }

    /// Call once `frame` is presented, whole or in part.
    pub(crate) fn presented(&mut self, frame: &SoftwareFrame) {
        if self.size != Some((frame.width, frame.height)) {
            self.clear();
            self.size = Some((frame.width, frame.height));
        }
        // The first frame after a clear follows a frame this history did not
        // see, so its damage cannot bring an older buffer up to date.
        let damage = if self.frames.is_empty() {
            None
        } else {
            frame.damage.clone()
        };
        self.frames.push_back(damage);
        while self.frames.len() > KEPT_FRAMES {
            self.frames.pop_front();
        }
        self.pending = false;
    }

    /// Forget every presented frame, so the next present is a full copy.
    pub(crate) fn clear(&mut self) {
        self.frames.clear();
        self.size = None;
    }
}

/// `rects` limited to a `width` by `height` frame, without empty rects.
pub(crate) fn clip(rects: &[DamageRect], width: u32, height: u32) -> Vec<DamageRect> {
    rects
        .iter()
        .filter_map(|rect| {
            let right = rect.x.saturating_add(rect.width).min(width);
            let bottom = rect.y.saturating_add(rect.height).min(height);
            (rect.x < right && rect.y < bottom).then(|| DamageRect {
                x: rect.x,
                y: rect.y,
                width: right - rect.x,
                height: bottom - rect.y,
            })
        })
        .collect()
}

/// Copies `frame`'s RGBA pixels into `destination`, a buffer of
/// `destination_width` by `destination_height` pixels in the presenters'
/// 0RGB layout: all of them with `None`, or only the pixels in `rects`.
pub(crate) fn copy_frame_rects(
    frame: &SoftwareFrame,
    destination_width: u32,
    destination_height: u32,
    destination: &mut [u32],
    rects: Option<&[DamageRect]>,
) -> Result<(), PlatformError> {
    if frame.width != destination_width
        || frame.height != destination_height
        || frame.width == 0
        || frame.height == 0
        || frame.stride < frame.width as usize * 4
        || frame.pixels.len() < frame.stride * frame.height as usize
        || destination.len() < destination_width as usize * destination_height as usize
    {
        return Err(PlatformError::Presentation(
            "application returned an invalid software frame".into(),
        ));
    }
    let whole = [DamageRect {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    }];
    let rects = match rects {
        Some(rects) => clip(rects, frame.width, frame.height),
        None => whole.to_vec(),
    };
    let width = destination_width as usize;
    for rect in rects {
        for y in rect.y as usize..(rect.y + rect.height) as usize {
            let source = &frame.pixels[y * frame.stride..];
            let row = &mut destination[y * width..(y + 1) * width];
            for x in rect.x as usize..(rect.x + rect.width) as usize {
                let red = u32::from(source[x * 4]);
                let green = u32::from(source[x * 4 + 1]);
                let blue = u32::from(source[x * 4 + 2]);
                row[x] = blue | (green << 8) | (red << 16);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::ViewportMetrics;

    fn frame(width: u32, height: u32, seed: u8, damage: Option<Vec<DamageRect>>) -> SoftwareFrame {
        let stride = width as usize * 4 + 8;
        let pixels = (0..stride * height as usize)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect();
        SoftwareFrame {
            width,
            height,
            viewport: ViewportMetrics::from_physical_size(width, height, 1.0).unwrap(),
            stride,
            pixels,
            damage,
        }
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> DamageRect {
        DamageRect {
            x,
            y,
            width,
            height,
        }
    }

    /// `next` with only the pixels in `rects` taken from `changed`.
    fn patched(
        base: &SoftwareFrame,
        changed: &SoftwareFrame,
        rects: &[DamageRect],
    ) -> SoftwareFrame {
        let mut next = base.clone();
        for r in rects {
            for y in r.y as usize..(r.y + r.height) as usize {
                let row = y * base.stride;
                let span = row + r.x as usize * 4..row + (r.x + r.width) as usize * 4;
                next.pixels[span.clone()].copy_from_slice(&changed.pixels[span]);
            }
        }
        next.damage = Some(rects.to_vec());
        next
    }

    fn full_copy(frame: &SoftwareFrame) -> Vec<u32> {
        let mut buffer = vec![0; (frame.width * frame.height) as usize];
        copy_frame_rects(frame, frame.width, frame.height, &mut buffer, None).unwrap();
        buffer
    }

    #[test]
    fn a_full_copy_converts_every_pixel() {
        let frame = frame(3, 2, 7, None);
        let buffer = full_copy(&frame);
        for y in 0..2usize {
            for x in 0..3usize {
                let p = &frame.pixels[y * frame.stride + x * 4..];
                let expected = u32::from(p[2]) | (u32::from(p[1]) << 8) | (u32::from(p[0]) << 16);
                assert_eq!(buffer[y * 3 + x], expected);
            }
        }
    }

    #[test]
    fn copying_the_damage_onto_the_previous_frame_equals_a_full_copy() {
        let first = frame(37, 23, 1, None);
        let other = frame(37, 23, 99, None);
        let rects = [rect(0, 0, 1, 1), rect(5, 3, 10, 4), rect(30, 20, 20, 20)];
        let second = patched(&first, &other, &clip(&rects, 37, 23));
        let mut buffer = full_copy(&first);
        copy_frame_rects(&second, 37, 23, &mut buffer, second.damage.as_deref()).unwrap();
        assert_eq!(buffer, full_copy(&second));
        // Without the damage, a pixel outside it would be stale.
        let mut stale = full_copy(&first);
        copy_frame_rects(&second, 37, 23, &mut stale, Some(&[rect(5, 3, 10, 4)])).unwrap();
        assert_ne!(stale, full_copy(&second));
    }

    #[test]
    fn rects_are_clipped_and_empty_ones_dropped() {
        assert_eq!(
            clip(
                &[rect(8, 8, 10, 10), rect(2, 2, 0, 5), rect(20, 0, 1, 1)],
                10,
                9
            ),
            vec![rect(8, 8, 2, 1)]
        );
        assert_eq!(clip(&[rect(u32::MAX, 0, u32::MAX, 1)], 10, 9), vec![]);
    }

    #[test]
    fn a_mismatched_or_short_frame_is_rejected() {
        let frame = frame(4, 2, 0, None);
        assert!(copy_frame_rects(&frame, 4, 3, &mut [0; 12], None).is_err());
        assert!(copy_frame_rects(&frame, 4, 2, &mut [0; 7], None).is_err());
    }

    #[test]
    fn the_history_gives_a_full_copy_until_it_knows_the_buffer() {
        let mut history = DamageHistory::default();
        let a = frame(8, 8, 0, None);
        let b = frame(8, 8, 0, Some(vec![rect(1, 1, 2, 2)]));
        history.start();
        assert_eq!(history.region(&a, 1), None, "first frame");
        history.presented(&a);
        history.start();
        assert_eq!(history.region(&b, 0), None, "unknown buffer contents");
        assert_eq!(history.region(&b, 1), Some(vec![rect(1, 1, 2, 2)]));
        assert_eq!(history.region(&a, 1), None, "frame without damage");
        assert_eq!(history.region(&b, 2), None, "older than the first frame");
        let resized = frame(9, 8, 0, Some(vec![]));
        assert_eq!(history.region(&resized, 1), None, "size change");
    }

    #[test]
    fn an_older_buffer_gets_the_damage_of_every_frame_since() {
        let mut history = DamageHistory::default();
        let damage = |n: u32| Some(vec![rect(n, n, 1, 1)]);
        for n in 0..4 {
            history.start();
            history.presented(&frame(8, 8, 0, damage(n)));
        }
        // Presented: 0 (first, unknown), 1, 2, 3; the next frame has 4.
        let next = frame(8, 8, 0, damage(4));
        assert_eq!(history.region(&next, 1), Some(vec![rect(4, 4, 1, 1)]));
        assert_eq!(
            history.region(&next, 2),
            Some(vec![rect(4, 4, 1, 1), rect(3, 3, 1, 1)])
        );
        assert_eq!(
            history.region(&next, 3),
            Some(vec![rect(4, 4, 1, 1), rect(2, 2, 1, 1), rect(3, 3, 1, 1)])
        );
        // A buffer holding frame 0 needs the damage of frames 1 to 4.
        assert_eq!(
            history.region(&next, 4),
            Some(vec![
                rect(4, 4, 1, 1),
                rect(1, 1, 1, 1),
                rect(2, 2, 1, 1),
                rect(3, 3, 1, 1)
            ])
        );
        // Only three frames' damage is kept.
        assert_eq!(history.region(&next, 5), None);
    }

    #[test]
    fn a_frame_rendered_but_not_presented_drops_the_history() {
        let mut history = DamageHistory::default();
        let b = frame(8, 8, 0, Some(vec![rect(1, 1, 2, 2)]));
        history.start();
        history.presented(&frame(8, 8, 0, None));
        history.start();
        history.presented(&b);
        assert_eq!(history.region(&b, 1), Some(vec![rect(1, 1, 2, 2)]));
        // The application rendered a frame that was not presented.
        history.start();
        history.start();
        assert_eq!(history.region(&b, 1), None);
        history.presented(&b);
        history.start();
        assert_eq!(
            history.region(&b, 2),
            None,
            "the first frame after the drop"
        );
        assert_eq!(history.region(&b, 1), Some(vec![rect(1, 1, 2, 2)]));
    }
}

//! Presenting with damage (RFC 0006 A3).
//!
//! An application can say which rects of a [`SoftwareFrame`] can differ
//! from the frame it returned before. On a system that preserves the
//! displayed pixels, the presenter can update just those rects after
//! a successful presentation at the same size. Present the whole frame
//! on first use, after a size change, with unknown damage or after a
//! frame was rendered but never presented.
// Only the native runtime presents.
#![cfg_attr(
    not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows")
    )),
    allow(dead_code)
)]

use crate::{PlatformError, SoftwareFrame};

/// A rect of physical pixels in a [`SoftwareFrame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The last presentation, for determining what has changed on screen.
#[derive(Debug, Default)]
pub(crate) struct DamageHistory {
    /// The last frame's damage against its predecessor. An older buffer
    /// needs a full copy if no predecessor was seen or the damage is unknown.
    last: Option<Box<[DamageRect]>>,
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

    /// The window system kept the last presentation. Return no region
    /// when the frame must be presented in full.
    pub(crate) fn changed<'a>(
        &self,
        frame: &'a SoftwareFrame,
    ) -> Option<impl Iterator<Item = DamageRect> + 'a> {
        if self.size != Some((frame.width, frame.height)) {
            return None;
        }
        Some(clipped_rects(
            frame.damage.as_deref()?,
            frame.width,
            frame.height,
        ))
    }

    /// The rects to copy into a buffer that holds the frame presented `age`
    /// frames ago (0: unknown contents) so that it holds `frame`, or `None`
    /// to copy all of it.
    pub(crate) fn region(&self, frame: &SoftwareFrame, age: u8) -> Option<Vec<DamageRect>> {
        if !(1..=2).contains(&age) {
            return None;
        }
        let mut region: Vec<_> = self.changed(frame)?.collect();
        if age == 2 {
            region.extend(clipped_rects(
                self.last.as_deref()?,
                frame.width,
                frame.height,
            ));
        }
        Some(region)
    }

    /// Call once `frame` is presented, whole or in part.
    pub(crate) fn presented(&mut self, frame: SoftwareFrame) {
        // The first frame at a new size has no predecessor. Otherwise
        // take its damage without keeping the pixels or spare capacity.
        let size = Some((frame.width, frame.height));
        self.last = if self.size == size {
            frame.damage.map(Vec::into_boxed_slice)
        } else {
            None
        };
        self.size = size;
        self.pending = false;
    }

    /// Call when the window gets a size. The window system drops the pixels
    /// that a smaller window cuts off, so once the window had another size
    /// than the presented frame, that frame is no longer whole on screen,
    /// even when the window is back at its size before the next frame.
    pub(crate) fn window_sized(&mut self, width: u32, height: u32) {
        if self.size.is_some_and(|size| size != (width, height)) {
            self.clear();
        }
    }

    /// Forget every presented frame, so the next present is a full copy.
    pub(crate) fn clear(&mut self) {
        self.last = None;
        self.size = None;
    }
}

/// `rects` limited to a `width` by `height` frame, without empty rects.
#[cfg(test)]
fn clip(rects: &[DamageRect], width: u32, height: u32) -> Vec<DamageRect> {
    clipped_rects(rects, width, height).collect()
}

pub(crate) fn clipped_rects(
    rects: &[DamageRect],
    width: u32,
    height: u32,
) -> impl Iterator<Item = DamageRect> + '_ {
    rects.iter().filter_map(move |rect| {
        let right = rect.x.saturating_add(rect.width).min(width);
        let bottom = rect.y.saturating_add(rect.height).min(height);
        (rect.x < right && rect.y < bottom).then(|| DamageRect {
            x: rect.x,
            y: rect.y,
            width: right - rect.x,
            height: bottom - rect.y,
        })
    })
}

pub(crate) fn validate_pixels(
    frame: &SoftwareFrame,
    destination_width: u32,
    destination_height: u32,
) -> Result<(), PlatformError> {
    if frame.width != destination_width
        || frame.height != destination_height
        || frame.width == 0
        || frame.height == 0
        || frame.stride < (frame.width as usize).saturating_mul(4)
        || frame.pixels.len() < frame.stride.saturating_mul(frame.height as usize)
    {
        return Err(PlatformError::Presentation(
            "application returned an invalid software frame".into(),
        ));
    }
    Ok(())
}

/// Convert a clipped rect to packed rows of `HIGH`, red, green and blue.
/// Destination starts at its top left, with a stride measured in pixels.
pub(crate) fn copy_rows<const HIGH: u8>(
    frame: &SoftwareFrame,
    rect: DamageRect,
    destination: &mut [u32],
    stride: usize,
) {
    let left = rect.x as usize;
    let width = rect.width as usize;
    for row in 0..rect.height as usize {
        let start = (rect.y as usize + row) * frame.stride + left * 4;
        let input = &frame.pixels[start..][..width * 4];
        let output = &mut destination[row * stride..][..width];
        for (out, rgba) in output.iter_mut().zip(input.chunks_exact(4)) {
            *out = u32::from_be_bytes([HIGH, rgba[0], rgba[1], rgba[2]]);
        }
    }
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
    validate_pixels(frame, destination_width, destination_height)?;
    if destination.len() < (destination_width as usize).saturating_mul(destination_height as usize)
    {
        return Err(PlatformError::Presentation(
            "application returned an invalid software frame".into(),
        ));
    }
    let width = destination_width as usize;
    let mut copy = |rect: DamageRect| {
        let offset = rect.y as usize * width + rect.x as usize;
        copy_rows::<0>(frame, rect, &mut destination[offset..], width);
    };
    match rects {
        None => copy(DamageRect {
            x: 0,
            y: 0,
            width: frame.width,
            height: frame.height,
        }),
        Some(rects) => {
            for rect in clipped_rects(rects, frame.width, frame.height) {
                copy(rect);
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
            .collect::<Vec<u8>>()
            .into();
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
    fn an_overflowing_stride_is_rejected_before_writing() {
        let mut frame = frame(3, 2, 7, None);
        frame.stride = usize::MAX / 2 + 1;
        let mut output = [u32::MAX; 6];
        assert!(copy_frame_rects(&frame, 3, 2, &mut output, None).is_err());
        assert_eq!(output, [u32::MAX; 6]);
    }

    #[test]
    fn clipped_rows_skip_padding_and_keep_the_other_pixels() {
        for width in 1..=35 {
            let frame = frame(width, 7, 19, None);
            let mut actual = vec![u32::MAX; (width * 7) as usize + 1];
            let mut expected = actual.clone();
            for y in 1..6 {
                for x in width / 3..width {
                    let start = y as usize * frame.stride + x as usize * 4;
                    let rgba = &frame.pixels[start..];
                    expected[(y * width + x) as usize] =
                        u32::from(rgba[0]) << 16 | u32::from(rgba[1]) << 8 | u32::from(rgba[2]);
                }
            }
            let damage = [rect(width / 3, 1, u32::MAX, 5), rect(width, 0, 12, 7)];
            copy_frame_rects(&frame, width, 7, &mut actual, Some(&damage)).unwrap();
            assert_eq!(actual, expected);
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
        history.presented(a.clone());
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
            history.presented(frame(8, 8, 0, damage(n)));
        }
        // Presented: 0 (first, unknown), 1, 2, 3; the next frame has 4.
        let next = frame(8, 8, 0, damage(4));
        assert_eq!(history.region(&next, 1), Some(vec![rect(4, 4, 1, 1)]));
        assert_eq!(
            history.region(&next, 2),
            Some(vec![rect(4, 4, 1, 1), rect(3, 3, 1, 1)])
        );
        // Only one frame's damage is kept.
        assert_eq!(history.region(&next, 3), None);
    }

    #[test]
    fn a_window_that_was_another_size_between_two_frames_is_presented_whole() {
        let damage = || Some(vec![rect(1, 1, 1, 1)]);
        let mut history = DamageHistory::default();
        history.window_sized(8, 6);
        for seed in 0..2 {
            history.start();
            history.presented(frame(8, 6, seed, damage()));
        }

        // The size it has already, as after a change of its scale factor.
        history.window_sized(8, 6);
        history.start();
        assert_eq!(
            history.region(&frame(8, 6, 2, damage()), 1),
            damage(),
            "nothing was cut off"
        );
        history.presented(frame(8, 6, 2, damage()));

        history.window_sized(8, 4);
        history.window_sized(8, 6);
        history.start();
        assert_eq!(history.region(&frame(8, 6, 3, damage()), 1), None);
        history.presented(frame(8, 6, 3, damage()));

        history.start();
        assert_eq!(
            history.region(&frame(8, 6, 4, damage()), 1),
            damage(),
            "the whole frame is on screen again"
        );
    }

    #[test]
    fn a_frame_rendered_but_not_presented_drops_the_history() {
        let mut history = DamageHistory::default();
        let b = frame(8, 8, 0, Some(vec![rect(1, 1, 2, 2)]));
        history.start();
        history.presented(frame(8, 8, 0, None));
        history.start();
        history.presented(b.clone());
        assert_eq!(history.region(&b, 1), Some(vec![rect(1, 1, 2, 2)]));
        // The application rendered a frame that was not presented.
        history.start();
        history.start();
        assert_eq!(history.region(&b, 1), None);
        history.presented(b.clone());
        history.start();
        assert_eq!(
            history.region(&b, 2),
            None,
            "the first frame after the drop"
        );
        assert_eq!(history.region(&b, 1), Some(vec![rect(1, 1, 2, 2)]));
    }

    /// A small deterministic generator, so every run sees the same frames.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % u64::from(n)) as u32
        }
    }

    /// The screen of a window system that keeps a window's pixels: a full
    /// present shows the whole buffer, a partial one only the damage.
    #[derive(Default)]
    struct Screen {
        size: Option<(u32, u32)>,
        pixels: Vec<u32>,
    }

    /// `frame` as the presenters' buffer holds it after a full copy.
    fn buffer(frame: &SoftwareFrame) -> Vec<u32> {
        let mut pixels = vec![0; (frame.width * frame.height) as usize];
        copy_frame_rects(frame, frame.width, frame.height, &mut pixels, None).unwrap();
        pixels
    }

    /// Runs `steps` frames of a simulated application through the software
    /// presenter's full copy and present choice, as `present_software` makes
    /// it, with `partial` deciding whether a frame with damage is presented
    /// in part. The application changes random rects and reports them,
    /// sometimes past the frame's edge; some frames have no damage; the size
    /// changes now and then; and some frames are rendered but not presented.
    /// Returns the partial and full presents, or the first step whose screen
    /// differs from its frame.
    fn simulate(
        seed: u64,
        steps: usize,
        partial: impl Fn(&DamageHistory, &SoftwareFrame, &Screen) -> bool,
    ) -> Result<(usize, usize), String> {
        let mut rng = Rng(seed);
        let mut history = DamageHistory::default();
        let mut screen = Screen::default();
        let mut rendered: Option<SoftwareFrame> = None;
        let mut size = (8, 6);
        let (mut partials, mut fulls) = (0, 0);
        for step in 0..steps {
            if rng.below(20) == 0 {
                size = if size == (8, 6) { (7, 6) } else { (8, 6) };
            }
            history.start();
            let current = match rendered.as_ref().filter(|r| (r.width, r.height) == size) {
                Some(previous) => {
                    let mut next = previous.clone();
                    let mut damage = Vec::new();
                    for _ in 0..rng.below(4) {
                        let x = rng.below(size.0);
                        let y = rng.below(size.1);
                        let r = rect(
                            x,
                            y,
                            1 + rng.below(size.0 - x + 2),
                            1 + rng.below(size.1 - y + 2),
                        );
                        for py in r.y..(r.y + r.height).min(size.1) {
                            for px in r.x..(r.x + r.width).min(size.0) {
                                let i = py as usize * next.stride + px as usize * 4;
                                for channel in 0..3 {
                                    next.pixels[i + channel] = rng.below(256) as u8;
                                }
                            }
                        }
                        damage.push(r);
                    }
                    next.damage = (rng.below(10) != 0).then_some(damage);
                    next
                }
                None => {
                    // After a size change the application's damage describes
                    // nothing the presenter shows; it may still give some.
                    let damage = (rng.below(2) == 0).then(|| vec![rect(0, 0, 1, 1)]);
                    frame(size.0, size.1, rng.below(256) as u8, damage)
                }
            };
            rendered = Some(current.clone());
            if rng.below(15) == 0 {
                // Rendered, never presented: an error, or a window with no area.
                continue;
            }
            let pixels = buffer(&current);
            match current.damage.as_deref() {
                Some(damage) if partial(&history, &current, &screen) => {
                    if screen.size != Some(size) {
                        return Err(format!(
                            "step {step}: partial present onto a {:?} screen",
                            screen.size
                        ));
                    }
                    for r in clip(damage, size.0, size.1) {
                        for y in r.y..r.y + r.height {
                            for x in r.x..r.x + r.width {
                                let i = (y * size.0 + x) as usize;
                                screen.pixels[i] = pixels[i];
                            }
                        }
                    }
                    partials += 1;
                }
                _ => {
                    screen.size = Some(size);
                    screen.pixels = pixels.clone();
                    fulls += 1;
                }
            }
            history.presented(current);
            if screen.pixels != pixels {
                return Err(format!("step {step}: the screen differs from the frame"));
            }
        }
        Ok((partials, fulls))
    }

    fn seed(n: u64) -> u64 {
        n.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// T3 (logic on simulated buffers, never backend evidence): presenting
    /// only the damage when `region(frame, 1)` is `Some`, as
    /// `present_software` does, shows every presented frame exactly.
    #[test]
    fn presenting_only_the_damage_at_age_one_shows_every_frame() {
        let (mut partials, mut fulls) = (0, 0);
        for n in 1..=8 {
            let (p, f) = simulate(seed(n), 2_000, |history, frame, _| {
                history.region(frame, 1).is_some()
            })
            .unwrap();
            partials += p;
            fulls += f;
        }
        assert!(
            partials > 1_000 && fulls > 1_000,
            "{partials} partial and {fulls} full presents"
        );
    }

    /// The control for the test above: a choice that looks only at the
    /// damage and the screen's size, not at the history, presents in part
    /// after a frame that was rendered but not presented, and the
    /// simulation catches it.
    #[test]
    fn the_simulation_catches_a_partial_present_without_the_history() {
        let caught = (1..=8).any(|n| {
            simulate(seed(n), 2_000, |_, frame, screen| {
                screen.size == Some((frame.width, frame.height))
            })
            .is_err()
        });
        assert!(caught);
    }
}

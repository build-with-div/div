//! The frame of one native scrollbar: the rectangle its track, buttons and
//! thumb are drawn in.
//!
//! CSS Overflow 3 §4.1 places a scrollbar's reserved space between the inner
//! border edge and the outer padding edge of its scroll container, so the
//! bars of an element scroller sit just inside its borders: the vertical bar
//! along the right edge (the left edge in a right-to-left horizontal writing
//! mode), the horizontal bar along the bottom edge. Where both bars show,
//! they meet in the scroll corner (CSS Overflow 3 §4), which belongs to
//! neither bar, so each bar is shortened by the other's thickness. The
//! thickness itself comes from `scrollbar-width` (CSS Scrollbars 1 §3), already
//! resolved by layout into `ViewportScrollport::scrollbar_thickness`.
//!
//! An element's bars are laid out in whole pixels: in its border box snapped
//! to whole pixels at its paint offset. The pinned Chrome 147 frames in
//! `tests/fidelity/fixtures/fractional-edges-v1` show this: at device scale
//! 1.25 a 100 x 70 CSS px scroller at CSS (10, 5) covers device pixels
//! 13..138 x 6..94 exactly, with no partially covered edge, although its
//! layout box is 12.5..137.5 x 6.25..93.75.

use super::ElementScrollbarPlacement;
use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
use div_layout::ViewportScrollport;

/// The frame of one scrollbar of `scrollport`.
///
/// For the viewport (`element` is `None`) the frame hangs off the client
/// area, in the client area's coordinates; for an element scroller it is laid
/// out in whole pixels inside the snapped border box and returned relative to
/// the unsnapped border-box origin, so that adding `element.offset` gives the
/// snapped position. `horizontal` selects the bar; `vertical_on_left` puts the
/// vertical bar on the left edge.
pub(super) fn native_scrollbar_frame(
    scrollport: div_layout::ViewportScrollport,
    element: Option<super::ElementScrollbarPlacement>,
    horizontal: bool,
    vertical_on_left: bool,
) -> div_geometry::PhysicalRect {
    match element {
        None => viewport_frame(scrollport, horizontal, vertical_on_left),
        Some(placement) => element_frame(scrollport, placement, horizontal, vertical_on_left),
    }
}

/// A viewport's scrollbar lies outside its client area, along the client
/// area's bottom edge (horizontal) or its right or left edge (vertical), and
/// spans the client area's length (CSS Overflow 3 §4.1: the bars take their
/// room from the box, so the client area ends where a bar begins). An overlay
/// bar lies inside the client area, and where both show they leave the corner.
fn viewport_frame(
    scrollport: ViewportScrollport,
    horizontal: bool,
    vertical_on_left: bool,
) -> PhysicalRect {
    let thickness = scrollport.scrollbar_thickness;
    let mut client = scrollport.client_rect;
    if scrollport.overlay_scrollbars {
        let inside = (client.size, client.bottom());
        let without = |length: LayoutUnit| (length - thickness).clamp_negative_to_zero();
        if has_both_bars(scrollport) {
            client.size = PhysicalSize::new(without(inside.0.width), without(inside.0.height));
            if vertical_on_left {
                client.offset.left = client.offset.left + thickness;
            }
        }
        return if horizontal {
            PhysicalRect::from_xywh(client.x(), inside.1 - thickness, client.width(), thickness)
        } else {
            let x = if vertical_on_left {
                scrollport.client_rect.x()
            } else {
                scrollport.client_rect.right() - thickness
            };
            PhysicalRect::from_xywh(x, client.y(), thickness, client.height())
        };
    }
    if horizontal {
        return PhysicalRect::from_xywh(client.x(), client.bottom(), client.width(), thickness);
    }
    let x = if vertical_on_left {
        client.x() - thickness
    } else {
        client.right()
    };
    PhysicalRect::from_xywh(x, client.y(), thickness, client.height())
}

/// Whether two bars meet in a corner. An overlay bar is not there for an
/// `overflow: scroll` without anything to scroll.
fn has_both_bars(scrollport: ViewportScrollport) -> bool {
    let (client, content) = (scrollport.client_rect.size, scrollport.content_rect.size);
    let there = |present: bool, content: LayoutUnit, client: LayoutUnit| {
        present && (!scrollport.overlay_scrollbars || content.round_i32() > client.round_i32())
    };
    there(scrollport.horizontal_scrollbar, content.width, client.width)
        && there(scrollport.vertical_scrollbar, content.height, client.height)
}

/// A border box snapped to whole pixels at its paint offset: the snapped
/// origin and size, as `(left, top)` and `(width, height)`.
///
/// Each edge rounds on its own. The origin is the offset rounded; the size is
/// where the far edge rounds to, less the rounded origin, measured from the
/// offset's fraction so that a whole-pixel move of the box keeps its size. A
/// box more than 1/16 px long never snaps to zero length. This is the
/// rounding of Chromium 147's `SnapSizeToPixel` (`layout_unit.h`), which
/// `painter.rs` also uses for border boxes (`snapped_border_contour_rect`),
/// and the fractional-edges-v1 Chrome frames show it (a 125 x 87.5 box at 12.5, 6.25 covers 13..138 x 6..94). It is
/// computed in integers, so it stays exact at offsets past 2^24 px, where a
/// float rectangle loses whole pixels.
pub(super) fn snapped_border_box(
    offset: PhysicalOffset,
    size: PhysicalSize,
) -> ((i32, i32), (i32, i32)) {
    let axis = |origin: LayoutUnit, length: LayoutUnit| {
        let fraction = origin.fraction();
        let mut snapped = (fraction + length).round_i32() - fraction.round_i32();
        if snapped == 0 && length.raw().unsigned_abs() > 4 {
            snapped = length.raw().signum();
        }
        (origin.round_i32(), snapped)
    };
    let (left, width) = axis(offset.left, size.width);
    let (top, height) = axis(offset.top, size.height);
    ((left, top), (width, height))
}

/// One edge interval along a bar's length, in whole pixels of the snapped
/// border box.
struct Run {
    /// The edge the bar starts from when it has room.
    start: i32,
    /// The edge the bar must not pass.
    end: i32,
    /// Whether the scroll corner is at `end` rather than at `start`.
    corner_at_end: bool,
}

impl Run {
    /// The bar's offset and length along this interval. A bar never has a
    /// negative length; when it has no room it collapses to zero length on
    /// the side of the scroll corner, which is where it ends when it has
    /// room. Pinned by the baseline test
    /// `element_scrollbar_frames_use_blink_integer_geometry` in `painter.rs`.
    fn place(&self) -> (i32, i32) {
        let length = self.end.saturating_sub(self.start).max(0);
        if self.corner_at_end {
            (self.end.saturating_sub(length), length)
        } else {
            (self.start, length)
        }
    }
}

/// An element scroller's scrollbar, laid out in whole pixels inside the
/// border box snapped at `placement.offset` (CSS Box 3 §2.1 for the border
/// and padding edges; CSS Overflow 3 §4.1 for the bars' place between them).
fn element_frame(
    scrollport: ViewportScrollport,
    placement: ElementScrollbarPlacement,
    horizontal: bool,
    vertical_on_left: bool,
) -> PhysicalRect {
    let (origin, size) = snapped_border_box(placement.offset, scrollport.layout_box_rect.size);
    // Computed border widths are whole pixels; a fractional one keeps only
    // its whole pixels, so the bar never covers part of a border pixel.
    let border = placement.border;
    let (top, right, bottom, left) = (
        border.top.floor_i32(),
        border.right.floor_i32(),
        border.bottom.floor_i32(),
        border.left.floor_i32(),
    );
    let thickness = scrollport.scrollbar_thickness.round_i32().max(0);
    // CSS Overflow 3 §4: with both bars the scroll corner takes the square
    // where they meet.
    let corner = if placement.resizer || has_both_bars(scrollport) {
        thickness
    } else {
        0
    };
    let inner_right = size.0.saturating_sub(right);
    let inner_bottom = size.1.saturating_sub(bottom);
    let (x, y, width, height) = if horizontal {
        let run = if vertical_on_left {
            Run {
                start: left.saturating_add(corner),
                end: inner_right,
                corner_at_end: false,
            }
        } else {
            Run {
                start: left,
                end: inner_right.saturating_sub(corner),
                corner_at_end: corner > 0,
            }
        };
        let (x, length) = run.place();
        (x, inner_bottom.saturating_sub(thickness), length, thickness)
    } else {
        let run = Run {
            start: top,
            end: inner_bottom.saturating_sub(corner),
            corner_at_end: corner > 0,
        };
        let (y, length) = run.place();
        let x = if vertical_on_left {
            left
        } else {
            inner_right.saturating_sub(thickness)
        };
        (x, y, thickness, length)
    };
    // Back to the unsnapped border-box origin: the snapped origin is
    // `origin`, the unsnapped one `placement.offset`.
    PhysicalRect::from_xywh(
        LayoutUnit::from_i32(origin.0.saturating_add(x)) - placement.offset.left,
        LayoutUnit::from_i32(origin.1.saturating_add(y)) - placement.offset.top,
        LayoutUnit::from_i32(width),
        LayoutUnit::from_i32(height),
    )
}

#[cfg(test)]
mod tests {
    use super::super::ElementScrollbarPlacement;
    use super::native_scrollbar_frame;
    use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
    use div_layout::ViewportScrollport;
    use div_style::Overflow;

    fn lu(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    /// An element scroller of `width` x `height` with the given bars, whose
    /// client area is what the bars leave of the border box.
    fn port(
        width: f64,
        height: f64,
        thickness: i32,
        horizontal: bool,
        vertical: bool,
    ) -> ViewportScrollport {
        let t = LayoutUnit::from_i32(thickness);
        let zero = LayoutUnit::zero();
        let client = PhysicalRect::from_xywh(
            zero,
            zero,
            (lu(width) - if vertical { t } else { zero }).clamp_negative_to_zero(),
            (lu(height) - if horizontal { t } else { zero }).clamp_negative_to_zero(),
        );
        ViewportScrollport {
            layout_box_rect: PhysicalRect::from_xywh(zero, zero, lu(width), lu(height)),
            client_rect: client,
            content_rect: client,
            horizontal_scrollbar: horizontal,
            vertical_scrollbar: vertical,
            scrollbar_thickness: t,
            overlay_scrollbars: false,
            overflow_x: Overflow::Scroll,
            overflow_y: Overflow::Scroll,
            negative_x: false,
            negative_y: false,
        }
    }

    fn placement(left: f64, top: f64, border: BoxStrut) -> Option<ElementScrollbarPlacement> {
        Some(ElementScrollbarPlacement {
            border,
            offset: PhysicalOffset::new(lu(left), lu(top)),
            resizer: false,
        })
    }

    /// The frame as (x, y, width, height) in pixels, absolute: the element
    /// offset added back, as the painter does.
    fn absolute(
        port: ViewportScrollport,
        element: Option<ElementScrollbarPlacement>,
        horizontal: bool,
        on_left: bool,
    ) -> (f32, f32, f32, f32) {
        let frame = native_scrollbar_frame(port, element, horizontal, on_left);
        let offset = element.map_or(PhysicalOffset::zero(), |e| e.offset);
        (
            (offset.left + frame.x()).to_f32(),
            (offset.top + frame.y()).to_f32(),
            frame.width().to_f32(),
            frame.height().to_f32(),
        )
    }

    #[test]
    fn element_bars_sit_inside_the_borders_and_leave_the_corner() {
        // CSS Overflow 3 §4.1: between the inner border edge and the padding
        // box; §4: the corner square belongs to neither bar.
        let border = BoxStrut::new(lu(2.0), lu(3.0), lu(4.0), lu(5.0));
        let both = port(100.0, 80.0, 15, true, true);
        let at = placement(10.0, 20.0, border);
        assert_eq!(absolute(both, at, false, false), (92.0, 22.0, 15.0, 59.0));
        assert_eq!(absolute(both, at, true, false), (15.0, 81.0, 77.0, 15.0));
        // Right to left: the vertical bar and the corner move to the left.
        assert_eq!(absolute(both, at, false, true), (15.0, 22.0, 15.0, 59.0));
        assert_eq!(absolute(both, at, true, true), (30.0, 81.0, 77.0, 15.0));
        // A single bar runs the whole inner edge.
        let vertical = port(100.0, 80.0, 15, false, true);
        assert_eq!(
            absolute(vertical, at, false, false),
            (92.0, 22.0, 15.0, 74.0)
        );
        let horizontal = port(100.0, 80.0, 15, true, false);
        assert_eq!(
            absolute(horizontal, at, true, false),
            (15.0, 81.0, 92.0, 15.0)
        );
        assert_eq!(
            absolute(horizontal, at, true, true),
            (15.0, 81.0, 92.0, 15.0)
        );
    }

    #[test]
    fn element_bars_are_whole_pixels_of_the_snapped_border_box() {
        // A box at a fractional offset is snapped first; the frame keeps
        // whole-pixel edges and is reported against the unsnapped origin.
        let both = port(125.0, 87.5, 19, true, true);
        let at = placement(12.5, 6.25, BoxStrut::zero());
        assert_eq!(absolute(both, at, false, false), (119.0, 6.0, 19.0, 69.0));
        assert_eq!(absolute(both, at, true, false), (13.0, 75.0, 106.0, 19.0));
        let relative = native_scrollbar_frame(both, at, false, false);
        assert_eq!(relative.x(), lu(106.5));
        assert_eq!(relative.y(), lu(-0.25));
    }

    #[test]
    fn a_bar_without_room_has_zero_length_never_a_negative_one() {
        let tiny = port(10.0, 10.0, 15, true, true);
        let at = placement(0.0, 0.0, BoxStrut::zero());
        for horizontal in [false, true] {
            for on_left in [false, true] {
                let (_, _, width, height) = absolute(tiny, at, horizontal, on_left);
                assert!(width >= 0.0 && height >= 0.0);
                if horizontal {
                    assert_eq!((width, height), (0.0, 15.0));
                } else {
                    assert_eq!((width, height), (15.0, 0.0));
                }
            }
        }
        // Borders wider than the box leave no room either.
        let wide = BoxStrut::all(lu(30.0));
        let single = port(40.0, 40.0, 15, false, true);
        let (_, _, _, height) = absolute(single, placement(0.0, 0.0, wide), false, false);
        assert_eq!(height, 0.0);
    }

    #[test]
    fn viewport_bars_hang_off_the_client_area() {
        let mut viewport = port(320.0, 240.0, 15, true, true);
        viewport.client_rect = PhysicalRect::from_xywh(lu(0.0), lu(0.0), lu(305.0), lu(225.0));
        assert_eq!(
            absolute(viewport, None, false, false),
            (305.0, 0.0, 15.0, 225.0)
        );
        assert_eq!(
            absolute(viewport, None, true, false),
            (0.0, 225.0, 305.0, 15.0)
        );
        viewport.client_rect = PhysicalRect::from_xywh(lu(15.0), lu(0.0), lu(305.0), lu(225.0));
        assert_eq!(
            absolute(viewport, None, false, true),
            (0.0, 0.0, 15.0, 225.0)
        );
    }

    #[test]
    fn whole_pixels_stay_exact_far_from_the_origin() {
        // 16 777 217 px is past the last whole number a float holds exactly.
        let far = LayoutUnit::from_i32(16_777_217);
        let at = Some(ElementScrollbarPlacement {
            border: BoxStrut::zero(),
            offset: PhysicalOffset::new(far, far),
            resizer: false,
        });
        let bar = port(100.0, 15.0, 15, false, true);
        let frame = native_scrollbar_frame(bar, at, false, false);
        assert_eq!(
            (frame.x(), frame.y(), frame.width(), frame.height()),
            (lu(85.0), lu(0.0), lu(15.0), lu(15.0))
        );
    }

    #[test]
    fn snapped_border_box_rounds_each_edge_with_a_nonempty_minimum() {
        let snap = |left: f64, width: f64| {
            let ((x, _), (w, _)) = super::snapped_border_box(
                PhysicalOffset::new(lu(left), lu(0.0)),
                PhysicalSize::new(lu(width), lu(1.0)),
            );
            (x, w)
        };
        assert_eq!(snap(12.5, 125.0), (13, 125));
        assert_eq!(snap(0.75, 14.25), (1, 14));
        assert_eq!(snap(0.25, 14.25), (0, 15));
        assert_eq!(snap(0.0, 5.0 / 64.0), (0, 1));
        assert_eq!(snap(0.0, 4.0 / 64.0), (0, 0));
        assert_eq!(snap(0.0, -5.0 / 64.0), (0, -1));
    }

    #[test]
    fn extreme_operands_do_not_panic() {
        let mut huge = port(1.0, 1.0, 15, true, true);
        huge.layout_box_rect.size = PhysicalSize::new(LayoutUnit::max(), LayoutUnit::min());
        huge.scrollbar_thickness = LayoutUnit::max();
        let border = BoxStrut::new(
            LayoutUnit::min(),
            LayoutUnit::max(),
            LayoutUnit::min(),
            LayoutUnit::max(),
        );
        for offset in [LayoutUnit::min(), LayoutUnit::max(), lu(-0.5)] {
            let at = Some(ElementScrollbarPlacement {
                border,
                offset: PhysicalOffset::new(offset, offset),
                resizer: false,
            });
            for horizontal in [false, true] {
                for on_left in [false, true] {
                    let frame = native_scrollbar_frame(huge, at, horizontal, on_left);
                    assert!(frame.width() >= LayoutUnit::zero());
                    assert!(frame.height() >= LayoutUnit::zero());
                }
            }
        }
    }

    /// The device-pixel box of everything that is not the white page in a
    /// pinned Chrome frame: the fixture's scrollers draw nothing but their
    /// scrollbars and corner, so this is the union of their frames.
    fn chrome_ink(name: &str) -> (u32, u32, u32, u32) {
        let path = format!(
            "{}/../../tests/fidelity/fixtures/fractional-edges-v1/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut reader = png::Decoder::new(file)
            .read_info()
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut buffer = vec![0; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buffer)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(info.bit_depth, png::BitDepth::Eight, "{path}");
        let channels = info.color_type.samples();
        let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..info.height {
            for x in 0..info.width {
                let at = y as usize * info.line_size + x as usize * channels;
                if buffer[at..at + 3] != [255, 255, 255] {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        (left, top, right, bottom)
    }

    /// The fixture's scroller (`pages.txt`): CSS left 10, top 5, 100 x 70,
    /// no border, at each recorded device scale. Layout works in device
    /// pixels, and a bar is 15 CSS px (10 when thin) rounded to whole
    /// device pixels.
    #[test]
    fn element_bar_frames_match_chrome_scroller_ink() {
        let pages: [(&str, f64, bool); 5] = [
            ("scroller-forced", 15.0, true),
            ("scroller-light", 15.0, true),
            ("scroller-forced-thin", 10.0, true),
            ("scroller-thin", 10.0, true),
            ("scroller-long-thumb", 15.0, false),
        ];
        for scale in [1.0_f64, 1.25, 1.5, 2.0] {
            for (page, css_thickness, horizontal) in pages {
                let thickness = (css_thickness * scale).round() as i32;
                let scroller = port(100.0 * scale, 70.0 * scale, thickness, horizontal, true);
                let at = placement(10.0 * scale, 5.0 * scale, BoxStrut::zero());
                let mut ink = absolute(scroller, at, false, false);
                if horizontal {
                    let bar = absolute(scroller, at, true, false);
                    // The corner fills the square between the bars' ends.
                    let right = (ink.0 + ink.2).max(bar.0 + bar.2);
                    let bottom = (ink.1 + ink.3).max(bar.1 + bar.3);
                    ink.0 = ink.0.min(bar.0);
                    ink.1 = ink.1.min(bar.1);
                    ink = (ink.0, ink.1, right - ink.0, bottom - ink.1);
                }
                let expected = chrome_ink(&format!("{page}-{scale}.png"));
                let actual = (
                    ink.0 as u32,
                    ink.1 as u32,
                    (ink.0 + ink.2) as u32,
                    (ink.1 + ink.3) as u32,
                );
                assert_eq!(actual, expected, "{page} at {scale}");
            }
        }
    }
}

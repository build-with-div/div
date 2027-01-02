//! The geometry of an element scroller's overflow controls, its scrollbars,
//! scroll corner and resizer, taken together as one frame.
//!
//! The controls are laid out in whole pixels in the scroller's border box
//! snapped at the paint offset of its first fragment (see `scrollbar_frame`).
//! The scroll corner is the square where the two bars meet (CSS Overflow 3
//! §4) and where a resizer (CSS UI 4 `resize`) sits; its sides are the bars'
//! thicknesses (CSS Scrollbars 1 §3). The union of the corner and the bar
//! frames is the controls' frame. When that frame reaches outside the snapped
//! border box, the painter clips the controls to the border box, so the
//! border box (CSS Box 3 §2.1) bounds what the controls may paint.

use super::scrollbar_frame::snapped_border_box;
use super::{
    snapped_border_contour_rect, OverflowControlFrame, OverflowControlsFrameGeometry,
    OverflowControlsFrameInputs,
};
use skia_safe::IRect;

impl super::OverflowControlsFrameGeometry {
    /// Resolve the scroll corner, the controls' frame and the border clip of
    /// one element scroller's overflow controls.
    ///
    /// The space is the border box snapped to whole pixels at
    /// `first_offset`, with its origin at the snapped top left. The clip, when
    /// there is one, is the border box snapped at `current_offset`, in paint
    /// coordinates.
    pub(super) fn resolve(input: super::OverflowControlsFrameInputs) -> Self {
        let (_, size) = snapped_border_box(input.first_offset, input.stitched_size);
        // The geometry is filled in step by step: the corner, then the frame
        // it and the bars make, then the clip that frame calls for.
        let mut geometry = OverflowControlsFrameGeometry {
            corner: (input.can_resize || input.has_scroll_corner)
                .then(|| scroll_corner(&input, size)),
            controls_bounds: None,
            border_clip: None,
        };
        geometry.controls_bounds = [
            geometry.corner,
            frame(input.horizontal),
            frame(input.vertical),
        ]
        .into_iter()
        .flatten()
        .filter(|rect| !is_empty(rect))
        .reduce(unite);
        geometry.border_clip = geometry
            .controls_bounds
            .filter(|bounds| !within(bounds, size))
            .map(|_| snapped_border_contour_rect(input.current_offset, input.stitched_size, false));
        geometry
    }
}

fn frame(bar: Option<OverflowControlFrame>) -> Option<IRect> {
    bar.map(|bar| bar.rect)
}

/// The scroll corner (CSS Overflow 3 §4) in the snapped border-box space.
///
/// It is as wide as the vertical bar is thick and as tall as the horizontal
/// bar is thick. With only one bar both sides take that bar's thickness, and
/// with none (a resizer alone) the theme's thickness. It sits at the bottom
/// of the box, just inside the bottom border, at the end where the vertical
/// bar is: just inside the right border, or the left one when the vertical
/// bar is on the left. Its sides may reach outside a box too small for it.
fn scroll_corner(input: &OverflowControlsFrameInputs, size: (i32, i32)) -> IRect {
    let thickness = |bar: OverflowControlFrame| bar.thickness.max(0);
    let theme = input.theme_auto_thickness.max(0);
    let (width, height) = match (input.vertical, input.horizontal) {
        (Some(vertical), Some(horizontal)) => (thickness(vertical), thickness(horizontal)),
        (Some(bar), None) | (None, Some(bar)) => (thickness(bar), thickness(bar)),
        (None, None) => (theme, theme),
    };
    // Computed border widths are whole pixels; keep only whole pixels of a
    // fractional one, as the bars do.
    let border = input.border;
    let bottom = size.1.saturating_sub(border.bottom.floor_i32());
    let left = if input.vertical_on_left {
        border.left.floor_i32()
    } else {
        size.0
            .saturating_sub(border.right.floor_i32())
            .saturating_sub(width)
    };
    let top = bottom.saturating_sub(height);
    IRect::new(
        left,
        top,
        left.saturating_add(width),
        top.saturating_add(height),
    )
}

/// A rectangle with no area adds nothing to the controls' frame.
fn is_empty(rect: &IRect) -> bool {
    rect.right <= rect.left || rect.bottom <= rect.top
}

/// The smallest rectangle containing both (neither is empty).
fn unite(a: IRect, b: IRect) -> IRect {
    IRect::new(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

/// Whether `bounds` lies inside the snapped border box, whose origin is the
/// space's origin and whose size is `size`.
fn within(bounds: &IRect, size: (i32, i32)) -> bool {
    bounds.left >= 0 && bounds.top >= 0 && bounds.right <= size.0 && bounds.bottom <= size.1
}

#[cfg(test)]
mod tests {
    use super::super::{
        snapped_native_scrollbar_frame, OverflowControlFrame, OverflowControlsFrameGeometry,
        OverflowControlsFrameInputs,
    };
    use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
    use div_layout::ViewportScrollport;
    use div_style::Overflow;
    use skia_safe::{IRect, Rect};

    fn lu(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    fn inputs(width: f64, height: f64) -> OverflowControlsFrameInputs {
        OverflowControlsFrameInputs {
            stitched_size: PhysicalSize::new(lu(width), lu(height)),
            first_offset: PhysicalOffset::zero(),
            current_offset: PhysicalOffset::zero(),
            border: BoxStrut::zero(),
            horizontal: None,
            vertical: None,
            theme_auto_thickness: 15,
            vertical_on_left: false,
            can_resize: false,
            has_scroll_corner: false,
        }
    }

    fn bar(x: i32, y: i32, width: i32, height: i32, thickness: i32) -> OverflowControlFrame {
        OverflowControlFrame {
            rect: IRect::from_xywh(x, y, width, height),
            thickness,
        }
    }

    #[test]
    fn corner_exists_only_for_a_resizer_or_two_bars() {
        let mut operands = inputs(100.0, 60.0);
        operands.vertical = Some(bar(85, 0, 15, 60, 15));
        let single = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(single.corner, None);
        assert_eq!(
            single.controls_bounds,
            Some(IRect::from_xywh(85, 0, 15, 60))
        );
        assert_eq!(single.border_clip, None);
        operands.horizontal = Some(bar(0, 45, 85, 15, 15));
        operands.vertical = Some(bar(85, 0, 15, 45, 15));
        operands.has_scroll_corner = true;
        let both = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(both.corner, Some(IRect::from_xywh(85, 45, 15, 15)));
        assert_eq!(both.controls_bounds, Some(IRect::from_xywh(0, 0, 100, 60)));
        assert_eq!(both.border_clip, None);
    }

    #[test]
    fn corner_sides_are_the_bar_thicknesses_inside_the_borders() {
        let mut operands = inputs(50.0, 40.0);
        operands.border = BoxStrut::new(lu(1.0), lu(2.0), lu(3.0), lu(4.0));
        operands.can_resize = true;
        // A resizer alone takes the theme's thickness.
        operands.theme_auto_thickness = 12;
        let alone = OverflowControlsFrameGeometry::resolve(operands).corner;
        assert_eq!(alone, Some(IRect::from_xywh(36, 25, 12, 12)));
        // Two bars: as wide as the vertical, as tall as the horizontal one.
        operands.vertical = Some(bar(41, 1, 7, 29, 7));
        operands.horizontal = Some(bar(4, 30, 37, 7, 9));
        operands.has_scroll_corner = true;
        let both = OverflowControlsFrameGeometry::resolve(operands).corner;
        assert_eq!(both, Some(IRect::from_xywh(41, 28, 7, 9)));
        operands.vertical_on_left = true;
        let left = OverflowControlsFrameGeometry::resolve(operands).corner;
        assert_eq!(left, Some(IRect::from_xywh(4, 28, 7, 9)));
    }

    #[test]
    fn controls_outside_the_snapped_border_box_clip_to_it() {
        // 9.5 x 9.5 at 0.25 snaps to 10 x 10 at 0 (whole pixels; CSS Box 3
        // §2.1 border box). A 10 px corner fits; an 11 px one does not.
        let mut operands = inputs(9.5, 9.5);
        operands.first_offset = PhysicalOffset::new(lu(0.25), lu(0.25));
        operands.current_offset = PhysicalOffset::new(lu(20.5), lu(30.25));
        operands.can_resize = true;
        operands.theme_auto_thickness = 10;
        let fits = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(fits.corner, Some(IRect::from_xywh(0, 0, 10, 10)));
        assert_eq!(fits.border_clip, None);
        operands.theme_auto_thickness = 11;
        let protrudes = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(protrudes.corner, Some(IRect::from_xywh(-1, -1, 11, 11)));
        // The clip is the border box snapped where this fragment paints.
        assert_eq!(
            protrudes.border_clip,
            Some(Rect::from_xywh(21.0, 30.0, 9.0, 10.0))
        );
    }

    #[test]
    fn empty_frames_add_nothing_and_negative_operands_do_not_panic() {
        let mut operands = inputs(30.0, 30.0);
        operands.horizontal = Some(bar(-5, 0, 0, 15, 15));
        operands.vertical = Some(bar(0, -5, 15, 0, 15));
        let geometry = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(geometry.controls_bounds, None);
        assert_eq!(geometry.border_clip, None);
        operands.stitched_size = PhysicalSize::new(LayoutUnit::min(), LayoutUnit::max());
        operands.border = BoxStrut::all(LayoutUnit::max());
        operands.theme_auto_thickness = i32::MIN;
        operands.can_resize = true;
        operands.horizontal = Some(bar(i32::MIN, i32::MIN, 0, 0, i32::MAX));
        operands.vertical = None;
        operands.first_offset = PhysicalOffset::new(LayoutUnit::max(), LayoutUnit::min());
        operands.current_offset = operands.first_offset;
        let corner = OverflowControlsFrameGeometry::resolve(operands)
            .corner
            .unwrap();
        assert!(corner.right >= corner.left && corner.bottom >= corner.top);
    }

    #[test]
    fn whole_pixels_stay_exact_far_from_the_origin() {
        // 16 777 217 px is past the last whole number a float holds exactly.
        let mut operands = inputs(100.0, 15.0);
        let far = LayoutUnit::from_i32(16_777_217);
        operands.first_offset = PhysicalOffset::new(far, far);
        operands.current_offset = operands.first_offset;
        operands.can_resize = true;
        let geometry = OverflowControlsFrameGeometry::resolve(operands);
        assert_eq!(geometry.corner, Some(IRect::from_xywh(85, 0, 15, 15)));
        assert_eq!(geometry.border_clip, None);
    }

    /// The device-pixel box of everything that is not the white page in a
    /// pinned Chrome frame of `tests/fidelity/fixtures/fractional-edges-v1`.
    /// Its scrollers draw nothing but their bars and scroll corner.
    fn chrome_ink(name: &str) -> IRect {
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
        let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MAX, 0, 0);
        for y in 0..info.height as usize {
            for x in 0..info.width as usize {
                let at = y * info.line_size + x * channels;
                if buffer[at..at + 3] != [255, 255, 255] {
                    left = left.min(x as i32);
                    top = top.min(y as i32);
                    right = right.max(x as i32 + 1);
                    bottom = bottom.max(y as i32 + 1);
                }
            }
        }
        IRect::new(left, top, right, bottom)
    }

    /// The fixture's scrollers (`pages.txt`: CSS left 10, top 5, 100 x 70,
    /// no border) at each recorded device scale, laid out in device pixels
    /// with bars of 15 CSS px (10 when thin) rounded to whole device pixels.
    /// The controls' frame, placed at the snapped paint offset, is exactly
    /// Chrome's painted controls, and it stays inside the border box.
    #[test]
    fn controls_frame_matches_chrome_scroller_ink() {
        let pages: [(&str, f64, bool); 5] = [
            ("scroller-forced", 15.0, true),
            ("scroller-dark", 15.0, true),
            ("scroller-forced-thin", 10.0, true),
            ("scroller-thin", 10.0, true),
            ("scroller-long-thumb", 15.0, false),
        ];
        for scale in [1.0_f64, 1.25, 1.5, 2.0] {
            for (page, css_thickness, horizontal) in pages {
                let thickness = LayoutUnit::from_i32((css_thickness * scale).round() as i32);
                let size = PhysicalSize::new(lu(100.0 * scale), lu(70.0 * scale));
                let client = PhysicalRect::new(
                    PhysicalOffset::zero(),
                    PhysicalSize::new(
                        size.width - thickness,
                        size.height - if horizontal { thickness } else { lu(0.0) },
                    ),
                );
                let port = ViewportScrollport {
                    layout_box_rect: PhysicalRect::new(PhysicalOffset::zero(), size),
                    client_rect: client,
                    content_rect: client,
                    horizontal_scrollbar: horizontal,
                    vertical_scrollbar: true,
                    scrollbar_thickness: thickness,
                    overlay_scrollbars: false,
                    overflow_x: Overflow::Auto,
                    overflow_y: Overflow::Auto,
                    negative_x: false,
                    negative_y: false,
                };
                let offset = PhysicalOffset::new(lu(10.0 * scale), lu(5.0 * scale));
                let frame = |is_horizontal| {
                    snapped_native_scrollbar_frame(
                        port,
                        Some(BoxStrut::zero()),
                        is_horizontal,
                        false,
                        offset,
                    )
                };
                let geometry =
                    OverflowControlsFrameGeometry::resolve(OverflowControlsFrameInputs {
                        stitched_size: size,
                        first_offset: offset,
                        current_offset: offset,
                        border: BoxStrut::zero(),
                        horizontal: horizontal.then(|| frame(true)),
                        vertical: Some(frame(false)),
                        theme_auto_thickness: 15,
                        vertical_on_left: false,
                        can_resize: false,
                        has_scroll_corner: horizontal,
                    });
                let bounds = geometry.controls_bounds.unwrap();
                let placed = IRect::from_xywh(
                    bounds.left + offset.left.round_i32(),
                    bounds.top + offset.top.round_i32(),
                    bounds.width(),
                    bounds.height(),
                );
                assert_eq!(
                    placed,
                    chrome_ink(&format!("{page}-{scale}.png")),
                    "{page} at {scale}"
                );
                assert_eq!(geometry.border_clip, None, "{page} at {scale}");
                assert_eq!(geometry.corner.is_some(), horizontal, "{page} at {scale}");
            }
        }
    }
}

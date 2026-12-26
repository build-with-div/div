//! Which part of a canvas can show, so that a picture drawn far larger than
//! the window is made only there.
//!
//! The answer errs on the large side and may be unknown. What is made with it
//! has the same pixels as the whole picture would have where the canvas can
//! show them.

use std::cell::Cell;

use skia_safe::{IRect, Rect};

type Canvas = dyn crate::paint_record::PaintCanvas;

/// The most device pixels of a picture that are always made as a whole: twice
/// a 1920 by 1080 window. Such a picture stays the same while it scrolls.
pub(crate) const WHOLE_PIXELS: i64 = 1 << 22;

/// The visible part of a larger picture grows to a multiple of this many
/// pixels on each side, so that short scroll steps need no new pixels.
pub(crate) const PART_STEP: i32 = 512;

/// Room around the visible part, for edges that a display's scale or a
/// filter kernel moves by a pixel.
const ROOM: f32 = 2.0;

thread_local! {
    /// How many layers around the current drawing filter it.
    static FILTERS: Cell<usize> = const { Cell::new(0) };
    /// The part that shows of a layer recorded as a whole: its canvas and the
    /// part in that canvas's device pixels.
    static LAYER_VIEW: Cell<Option<(usize, Rect)>> = const { Cell::new(None) };
}

/// While this lives, a filter around the drawing can bring pixels into view
/// that the clip cuts off, so no visible part is known.
pub(crate) struct FilterScope(bool);

impl FilterScope {
    pub(crate) fn new(filters: bool) -> Self {
        if filters {
            FILTERS.set(FILTERS.get() + 1);
        }
        Self(filters)
    }
}

impl Drop for FilterScope {
    fn drop(&mut self) {
        if self.0 {
            FILTERS.set(FILTERS.get() - 1);
        }
    }
}

/// While this lives, only a part of what is recorded on a layer's own canvas
/// shows, although the canvas has no clip for it.
pub(crate) struct LayerViewScope(Option<(usize, Rect)>);

impl LayerViewScope {
    pub(crate) fn new(layer: &Canvas, view: Option<Rect>) -> Self {
        Self(LAYER_VIEW.replace(view.map(|view| (address(layer), view))))
    }
}

impl Drop for LayerViewScope {
    fn drop(&mut self) {
        LAYER_VIEW.set(self.0);
    }
}

fn address(canvas: &Canvas) -> usize {
    canvas.raw_tracking_target() as *const skia_safe::Canvas as usize
}

/// The part of the canvas that can show, in its current coordinates, or
/// `None` if that is not known.
pub(crate) fn local_rect(canvas: &Canvas) -> Option<Rect> {
    if FILTERS.get() > 0 {
        return None;
    }
    let raw = canvas.raw_tracking_target();
    // What is drawn now depends on the clip and the matrix.
    crate::paint_program::record_query(raw);
    let matrix = raw.local_to_device_as_3x3();
    if matrix.has_perspective() {
        return None;
    }
    let mut shown = raw.device_clip_bounds().map(Rect::from).unwrap_or_default();
    if let Some((layer, view)) = LAYER_VIEW.get() {
        if layer == address(canvas) && !shown.intersect(view) {
            shown = Rect::default();
        }
    }
    if shown.is_empty() {
        return Some(Rect::default());
    }
    let local = matrix
        .invert()?
        .map_rect(shown.with_outset((ROOM, ROOM)))
        .0
        .with_outset((ROOM, ROOM));
    local.is_finite().then_some(local)
}

/// The part of a picture that has to be made. `whole` is the picture in
/// pixels of `scale` to the canvas's unit. `None` means that nothing of it
/// shows.
pub(crate) fn needed(canvas: &Canvas, whole: IRect, scale: f32) -> Option<IRect> {
    if i64::from(whole.width()) * i64::from(whole.height()) <= WHOLE_PIXELS {
        return Some(whole);
    }
    let Some(shown) = local_rect(canvas) else {
        return Some(whole);
    };
    if shown.is_empty() {
        return None;
    }
    let (left, right) = needed_span((whole.left, whole.right), shown.left, shown.right, scale)?;
    let (top, bottom) = needed_span((whole.top, whole.bottom), shown.top, shown.bottom, scale)?;
    Some(IRect::from_ltrb(left, top, right, bottom))
}

/// One axis of [`needed`]: whole steps from the picture's own start.
fn needed_span(
    (start, end): (i32, i32),
    shown_start: f32,
    shown_end: f32,
    scale: f32,
) -> Option<(i32, i32)> {
    let step = f64::from(PART_STEP);
    let steps = |edge: f32| (f64::from(edge) * f64::from(scale) - f64::from(start)) / step;
    let from = f64::from(start) + steps(shown_start).floor().max(0.0) * step;
    let to = (f64::from(start) + steps(shown_end).ceil() * step).min(f64::from(end));
    (from < to).then_some((from as i32, to as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{surfaces, ClipOp};

    fn canvas_part(paint: impl FnOnce(&Canvas)) {
        let mut surface = surfaces::raster_n32_premul((400, 300)).expect("surface");
        paint(surface.canvas());
    }

    #[test]
    fn a_small_picture_is_whole_and_a_large_one_is_cut_to_what_shows() {
        canvas_part(|canvas| {
            canvas.translate((-5_000.0, 0.0));
            let small = IRect::from_wh(4_096, 1_024);
            assert_eq!(needed(canvas, small, 1.0), Some(small));
            let large = IRect::from_wh(20_480, 1_025);
            assert_eq!(
                needed(canvas, large, 1.0),
                Some(IRect::from_ltrb(4_608, 0, 5_632, 512))
            );
            // At a scale of 2 the same place is twice as far into the picture.
            assert_eq!(
                needed(canvas, large, 2.0),
                Some(IRect::from_ltrb(9_728, 0, 11_264, 1_024))
            );
            assert_eq!(needed(canvas, IRect::from_wh(4_097, 1_024), 1.0), None);
        });
    }

    #[test]
    fn a_filter_and_perspective_leave_the_visible_part_unknown() {
        canvas_part(|canvas| {
            let large = IRect::from_wh(20_000, 20_000);
            {
                let _filter = FilterScope::new(true);
                assert_eq!(needed(canvas, large, 1.0), Some(large));
            }
            assert_ne!(needed(canvas, large, 1.0), Some(large));
            let mut tilted = skia_safe::Matrix::new_identity();
            tilted.set_persp_x(0.001);
            canvas.concat(&tilted);
            assert_eq!(needed(canvas, large, 1.0), Some(large));
        });
    }

    #[test]
    fn a_layer_shows_only_its_view_and_an_empty_clip_nothing() {
        canvas_part(|canvas| {
            let large = IRect::from_wh(20_000, 20_000);
            {
                let _view = LayerViewScope::new(canvas, Some(Rect::from_wh(50.0, 60.0)));
                assert_eq!(local_rect(canvas), Some(Rect::new(-4.0, -4.0, 54.0, 64.0)));
            }
            assert_eq!(
                local_rect(canvas),
                Some(Rect::new(-4.0, -4.0, 404.0, 304.0))
            );
            canvas.clip_rect(Rect::new(10.0, 10.0, 10.0, 20.0), ClipOp::Intersect, false);
            assert_eq!(needed(canvas, large, 1.0), None);
        });
    }
}

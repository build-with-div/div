//! Native control parts under the root zoom (RFC 0011).
//!
//! Layout and paint run in device pixels, so the theme's own CSS pixel sizes
//! are multiplied by the document's zoom. A line follows the rule for border
//! widths (CSS Values 4, "snap a length as a border width"): whole device
//! pixels, rounded down, at least one.

use div_dom::Document;
use skia_safe::Rect;

type Canvas = dyn crate::paint_record::PaintCanvas;

/// The device-pixel width of a theme line that is one CSS pixel wide.
pub(crate) fn line_width(doc: &Document) -> f32 {
    (doc.zoom().floor() as f32).max(1.0)
}

/// The device-pixel corner radius of a button or text field frame, two CSS
/// pixels zoomed and rounded down to whole device pixels: the pinned Chrome
/// draws the same corner at 1.25 as at 1, and at 1.75 as at 1.5 (record
/// docs/progress/2026-12-26-theme-corner-radius.md).
pub(crate) fn frame_corner_radius(doc: &Document) -> f32 {
    doc.zoomed(2.0).floor()
}

/// Draws a part whose motif is given in CSS pixels, magnified around a point
/// that keeps its device position. Nothing is recorded at a zoom of 1.
pub(crate) struct ThemeScale<'a> {
    canvas: &'a Canvas,
    saved_count: Option<usize>,
}

impl<'a> ThemeScale<'a> {
    pub(crate) fn around(canvas: &'a Canvas, doc: &Document, (x, y): (f32, f32)) -> Self {
        let zoom = doc.zoom() as f32;
        let saved_count = (zoom != 1.0).then(|| {
            let count = canvas.save_count();
            canvas.save();
            canvas.translate((x, y));
            canvas.scale((zoom, zoom));
            canvas.translate((-x, -y));
            count
        });
        Self {
            canvas,
            saved_count,
        }
    }

    /// [`Self::around`] the origin of `rect`, with the rectangle that covers
    /// it once magnified.
    pub(crate) fn over(canvas: &'a Canvas, doc: &Document, rect: Rect) -> (Self, Rect) {
        let zoom = doc.zoom() as f32;
        (
            Self::around(canvas, doc, (rect.left, rect.top)),
            Rect::from_xywh(
                rect.left,
                rect.top,
                rect.width() / zoom,
                rect.height() / zoom,
            ),
        )
    }
}

impl Drop for ThemeScale<'_> {
    fn drop(&mut self) {
        if let Some(count) = self.saved_count {
            self.canvas.restore_to_count(count);
        }
    }
}

//! The background of a table's row or section in a cell that goes on over a
//! page: it is where the cell's own is, and not behind a repeated header or
//! footer.

use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use skia_safe::{ClipOp, Rect};

/// Call `paint` for each part of `cell` that is on a page, cut to that part.
/// A cell that is whole is painted once, as it is. Keep the tracking
/// canvas even in that case. Borrowing the raw canvas invalidates
/// damage tracking for the entire picture before this function runs.
pub(crate) fn for_each_part(
    canvas: &dyn crate::paint_record::PaintCanvas,
    cell: &Fragment,
    offset: PhysicalOffset,
    paint: &dyn Fn(),
) {
    if cell.decoration_clip_rects.is_empty() {
        return paint();
    }
    for part in &cell.decoration_clip_rects {
        let rect = Rect::from_xywh(
            offset.left.to_f32() + part.offset.left.to_f32(),
            offset.top.to_f32() + part.offset.top.to_f32(),
            part.size.width.to_f32(),
            part.size.height.to_f32(),
        );
        canvas.save();
        canvas.clip_rect(rect, ClipOp::Intersect, false);
        paint();
        canvas.restore();
    }
}

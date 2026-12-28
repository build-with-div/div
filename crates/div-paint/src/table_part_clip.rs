//! The background of a table's row or section in a cell that goes on over a
//! page: it is where the cell's own is, and not behind a repeated header or
//! footer.

use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use skia_safe::{AutoCanvasRestore, Canvas, ClipOp, PathBuilder, Rect};

/// Clip to the parts of `cell` that are on the pages until the guard is
/// dropped. A cell that is whole has none, and nothing is clipped.
pub(crate) fn clip_to_parts<'a>(
    canvas: &'a Canvas,
    cell: &Fragment,
    offset: PhysicalOffset,
) -> Option<skia_safe::canvas::AutoRestoredCanvas<'a>> {
    let parts = &cell.decoration_clip_rects;
    if parts.is_empty() {
        return None;
    }
    let rects = parts.iter().map(|part| {
        Rect::from_xywh(
            offset.left.to_f32() + part.offset.left.to_f32(),
            offset.top.to_f32() + part.offset.top.to_f32(),
            part.size.width.to_f32(),
            part.size.height.to_f32(),
        )
    });
    let guard = AutoCanvasRestore::guard(canvas, true);
    let mut path = PathBuilder::new();
    for rect in rects {
        path.add_rect(rect, None, None);
    }
    canvas.clip_path(&path.detach(), ClipOp::Intersect, false);
    Some(guard)
}

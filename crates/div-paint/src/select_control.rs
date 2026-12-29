//! Selects painted without the browser preset use the same display size
//! as the layout and browser control paths.

use super::*;
use div_layout::browser_control::is_list_box;

pub(super) fn paint(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let list_box = is_list_box(doc, fragment.node_id);
    paint_select_contents(canvas, fragment, doc, offset, opacity, list_box);
    if !doc.node(fragment.node_id).form_control_native_appearance {
        return;
    }
    if list_box {
        if doc.zoom() == 1.0 {
            paint_native_listbox_corners(canvas, fragment, offset, opacity);
        }
    } else {
        select_arrow::paint_select_arrow(
            canvas,
            offset,
            fragment.size,
            fragment.border.right,
            doc.zoom(),
            opacity,
        );
    }
}

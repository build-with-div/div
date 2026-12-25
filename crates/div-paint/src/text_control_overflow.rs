//! Presentation-only overflow in a single-line editor. Focused controls
//! retain their complete value for caret movement, selection and scrolling.

use div_layout::text_control::editor_ellipsis_boundary;
use div_style::{Overflow, TextOverflow};

use super::*;

pub(super) fn enabled(style: &ComputedStyle) -> bool {
    style.text_overflow == TextOverflow::Ellipsis
        && style.writing_mode.is_horizontal()
        && matches!(style.overflow_x, Overflow::Hidden | Overflow::Clip)
}

pub(super) fn paint_unselected(
    canvas: &Canvas,
    doc: &Document,
    editor: &TextControlEditor,
    origin: (f32, f32),
    visible: (f32, f32),
    style: &ComputedStyle,
    text: &str,
    enabled: bool,
) {
    if enabled && !editor.multiline {
        let font = doc.resolve_font(crate::text_painter::style_to_font_description(style));
        let marker = TextShaper::new().shape("…", &font, TextDirection::Ltr);
        let width = marker.width();
        if let Some(edge) = editor_ellipsis_boundary(&editor.layout, text, width) {
            let x = origin.0;
            let clip = if editor.layout.rtl {
                Rect::from_ltrb(x + edge, visible.0, x + editor.layout.width, visible.1)
            } else {
                Rect::from_ltrb(x, visible.0, x + edge, visible.1)
            };
            canvas.save();
            canvas.clip_rect(clip, ClipOp::Intersect, false);
            paint_lines(canvas, editor, origin, visible, style);
            canvas.restore();
            let marker_x = if editor.layout.rtl {
                edge - width
            } else {
                edge
            };
            crate::text_painter::paint_text_tracked(
                canvas,
                &marker,
                (x + marker_x, origin.1 + editor.layout.baseline),
                style,
            );
            return;
        }
    }
    paint_lines(canvas, editor, origin, visible, style);
}

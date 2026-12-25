//! Painting of a selected piece of text: the highlight, then the letters in
//! it in the selection's colours, and the others as they are.

use div_dom::SelectedText;
use div_style::ComputedStyle;
use skia_safe::{ClipOp, Paint, PaintStyle, Rect};

use crate::painter::set_paint_css_color_with_alpha;

type Canvas = dyn crate::paint_record::PaintCanvas;

/// `paint` draws the piece's text in the style it is given. `origin` is the
/// top left corner of the text's fragment.
pub(crate) fn paint_selected(
    canvas: &Canvas,
    selected: &SelectedText,
    origin: (f32, f32),
    style: &ComputedStyle,
    paint: impl Fn(&Canvas, &ComputedStyle),
) {
    let [left, top, right, bottom] = selected.rect;
    let highlight = Rect::from_ltrb(
        (origin.0 + left).round(),
        (origin.1 + top).round(),
        (origin.0 + right).round(),
        (origin.1 + bottom).round(),
    );
    if highlight.is_empty() {
        return paint(canvas, style);
    }
    if selected.background.a > 0.0 {
        let mut fill = Paint::default();
        fill.set_style(PaintStyle::Fill);
        fill.set_anti_alias(false);
        set_paint_css_color_with_alpha(&mut fill, &selected.background, 1.0);
        canvas.draw_rect(highlight, &fill);
    }
    let Some(color) = selected.color else {
        return paint(canvas, style);
    };
    // Letters that stand out of the line are selected with it.
    const BEYOND: f32 = 100_000.0;
    let letters = if selected.vertical {
        highlight.with_outset((BEYOND, 0.0))
    } else {
        highlight.with_outset((0.0, BEYOND))
    };
    canvas.save();
    canvas.clip_rect(letters, ClipOp::Difference, false);
    paint(canvas, style);
    canvas.restore();
    let changed = style.derive(|style| {
        style.color = color;
        style.text_fill_color = div_style::StyleColor::CurrentColor;
    });
    canvas.save();
    canvas.clip_rect(letters, ClipOp::Intersect, false);
    paint(canvas, &changed);
    canvas.restore();
}

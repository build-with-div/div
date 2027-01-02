//! Painting of a selected piece of text: the highlight, then the letters in
//! it in the selection's colours, and the others as they are.

use div_dom::{Document, SelectedText};
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::Fragment;
use div_style::ComputedStyle;
use skia_safe::{ClipOp, Paint, PaintStyle, Rect};

use crate::painter::set_paint_css_color_with_alpha;

type Canvas = dyn crate::paint_record::PaintCanvas;

/// The composed part of a line of text.
pub(crate) struct Composed {
    /// The top left corner of the line's letters, or in vertical text the top
    /// right one.
    pub corner: (f32, f32),
    /// Where the part starts and ends, from there along the line.
    pub part: (f32, f32),
    /// The height of the font's box.
    pub height: f32,
    pub vertical: bool,
}

/// The line under composed text, `width` thick and in the letters' colour. It
/// leaves out a device pixel at both ends (`composition-underline-v1`).
pub(crate) fn paint_composed(
    canvas: &Canvas,
    text: &Composed,
    style: &ComputedStyle,
    width: f32,
    opacity: f32,
) {
    let mut line = Paint::default();
    line.set_style(PaintStyle::Fill);
    line.set_anti_alias(true);
    let color = style.text_fill_color.resolve(&style.color);
    set_paint_css_color_with_alpha(&mut line, &color, opacity);
    // The part is widened to whole layout units first.
    let from = LayoutUnit::from_f32_floor(text.part.0).to_f32() + 1.0;
    let to = LayoutUnit::from_f32_ceil(text.part.1).to_f32() - 1.0;
    if from >= to {
        return;
    }
    canvas.save();
    // Letters stand on whole pixels.
    canvas.translate((text.corner.0, text.corner.1.round()));
    if text.vertical {
        canvas.rotate(90.0, None);
    }
    canvas.draw_rect(
        Rect::from_ltrb(from, text.height - width, to, text.height),
        &line,
    );
    canvas.restore();
}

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
    let changed = style.derive(|style| {
        style.color = color;
        style.text_fill_color = div_style::StyleColor::CurrentColor;
    });
    // Of a piece that is selected in part, only what lies in the highlight
    // changes: letters that stand out of it, or their smoothed edges, do not
    // (`letters_out_of_the_highlight` in `text_selection_oracle.rs`).
    if selected.whole {
        return paint(canvas, &changed);
    }
    canvas.save();
    canvas.clip_rect(highlight, ClipOp::Difference, false);
    paint(canvas, style);
    canvas.restore();
    canvas.save();
    canvas.clip_rect(highlight, ClipOp::Intersect, false);
    paint(canvas, &changed);
    canvas.restore();
}

/// The line under the composed part of a fragment of an editing host's text.
pub(crate) fn paint_composed_fragment(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
    style: &ComputedStyle,
) {
    let Some(composed) = doc.composed_text(fragment.node_id, fragment.text_start) else {
        return;
    };
    let font = doc.resolve_font(crate::text_painter::style_to_font_description(style));
    let metrics = font.font_metrics().copied().unwrap_or_default();
    let beyond = if composed.vertical {
        fragment.size.width.to_f32()
    } else {
        0.0
    };
    let text = Composed {
        corner: (offset.left.to_f32() + beyond, offset.top.to_f32()),
        part: (composed.from, composed.to),
        height: metrics.int_ascent() + metrics.int_descent(),
        vertical: composed.vertical,
    };
    let width = crate::theme_zoom::line_width(doc);
    paint_composed(canvas, &text, style, width, 1.0);
}

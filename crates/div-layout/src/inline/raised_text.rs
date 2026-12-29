//! How far `vertical-align` moves the baseline of an inline box, for a caller
//! outside line layout.

use div_dom::Document;
use div_style::{ComputedStyle, VerticalAlign};
use div_text::{used_line_height, FontMetrics};

use super::algorithm::{compute_baseline_shift, compute_line_height_metrics};
use super::items_builder::style_to_font_description;

/// How far the baseline of an inline box is under that of its parent, or
/// `None` for `top` and `bottom`, which depend on the whole line. The text of
/// the line has to run horizontally.
pub fn baseline_shift(
    doc: &Document,
    style: &ComputedStyle,
    parent: &ComputedStyle,
) -> Option<f32> {
    match style.vertical_align {
        VerticalAlign::Baseline => return Some(0.0),
        VerticalAlign::Top | VerticalAlign::Bottom => return None,
        _ => {}
    }
    let metrics = |style: &ComputedStyle| -> FontMetrics {
        let font = doc.resolve_font(style_to_font_description(style));
        font.font_metrics().copied().unwrap_or_default()
    };
    let (own, around) = (metrics(style), metrics(parent));
    let line = compute_line_height_metrics(&own, &style.line_height, style.font_size);
    Some(compute_baseline_shift(
        &style.vertical_align,
        parent.font_size,
        around.ascent,
        around.descent,
        around.x_height,
        line.ascent,
        line.descent,
        used_line_height(&own, &style.line_height, style.font_size),
    ))
}

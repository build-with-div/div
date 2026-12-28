//! How far under the baseline an underline stands (CSS Text Decoration 4,
//! sections 2.6 and 2.7). The rounding is fitted to pinned Chromium 147: the
//! group `underlines` of `tests/fidelity/fixtures/text-details-v1`.

use div_geometry::Length;
use div_style::{ComputedStyle, TextDecoration};
use div_text::font::FontMetrics;

/// The `text-underline-offset`, or `None` for `auto`.
fn offset(decoration: &TextDecoration) -> Option<f32> {
    let offset = &decoration.underline_offset;
    if offset.is_percent() {
        Some(offset.value() / 100.0 * decoration.font_size)
    } else if offset.is_fixed() {
        Some(offset.value())
    } else {
        None
    }
}

/// From the baseline to the top of the underline of the given `thickness`.
/// `metrics` and `style` are those of the text that the line is drawn on.
pub(crate) fn gap(
    decoration: &TextDecoration,
    metrics: &FontMetrics,
    style: &ComputedStyle,
    thickness: f32,
) -> f32 {
    let offset = offset(decoration);
    // The line follows the font of the element that has the decoration.
    let scale = if style.font_size > 0.0 {
        decoration.font_size / style.font_size
    } else {
        1.0
    };
    let position = decoration.underline_position;
    if position.is_under() {
        (metrics.descent * scale).round() + offset.unwrap_or(0.0).ceil()
    } else if position.is_from_font() {
        metrics.underline_offset * scale + offset.unwrap_or(0.0)
    } else {
        offset.unwrap_or_else(|| (thickness / 2.0).ceil())
    }
}

/// The offset that moves a wavy line, which is placed on its own, as far as
/// the position moves a straight one.
pub(crate) fn wave_offset(
    decoration: &TextDecoration,
    metrics: &FontMetrics,
    style: &ComputedStyle,
) -> Length {
    let position = decoration.underline_position;
    if !position.is_under() && !position.is_from_font() {
        return decoration.underline_offset.clone();
    }
    let thickness = (decoration.font_size / 10.0).max(1.0);
    let mut plain = decoration.clone();
    plain.underline_position = div_style::TextUnderlinePosition::Auto;
    let moved = gap(decoration, metrics, style, thickness) - gap(&plain, metrics, style, thickness);
    Length::px(offset(decoration).unwrap_or(0.0) + moved.round())
}

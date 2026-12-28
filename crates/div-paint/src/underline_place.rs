//! How far under the baseline an underline stands (CSS Text Decoration 4,
//! sections 2.6 and 2.7). The rounding is fitted to pinned Chromium 147: the
//! group `underlines` of `tests/fidelity/fixtures/text-details-v1`.

use div_geometry::Length;
use div_style::{ComputedStyle, TextDecoration, TextUnderlinePosition};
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
    if decoration.underline_position != TextUnderlinePosition::Under {
        return offset.unwrap_or_else(|| (thickness / 2.0).ceil());
    }
    // The line follows the font of the element that has the decoration.
    let scale = if style.font_size > 0.0 {
        decoration.font_size / style.font_size
    } else {
        1.0
    };
    (metrics.descent * scale).round() + offset.unwrap_or(0.0).ceil()
}

/// The offset that moves a wavy line, which is placed on its own, as far as
/// `under` moves a straight one.
pub(crate) fn wave_offset(
    decoration: &TextDecoration,
    metrics: &FontMetrics,
    style: &ComputedStyle,
) -> Length {
    if decoration.underline_position != TextUnderlinePosition::Under {
        return decoration.underline_offset.clone();
    }
    let thickness = (decoration.font_size / 10.0).max(1.0);
    let mut plain = decoration.clone();
    plain.underline_position = TextUnderlinePosition::Auto;
    let moved = gap(decoration, metrics, style, thickness) - gap(&plain, metrics, style, thickness);
    Length::px(offset(decoration).unwrap_or(0.0) + moved.round())
}

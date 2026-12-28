//! How far under the baseline an underline stands, and on which side of
//! vertical text (CSS Text Decoration 4, sections 2.6 and 2.7). The distances
//! and the rounding are fitted to pinned Chromium 147: the groups `underlines`
//! and `vertical` of `tests/fidelity/fixtures/text-details-v1`.

use div_geometry::Length;
use div_style::{ComputedStyle, TextDecoration, TextDecorationLine, TextUnderlinePosition};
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

/// The top of the `line` of vertical text, which is painted turned clockwise,
/// and of its second one. `None` for a line that stands as in horizontal text.
///
/// An underline is a pixel outside the em square, which is in the middle of the
/// line's box: on the left, or with `right` on the right. An overline is on the
/// other side.
pub(crate) fn beside(
    decoration: &TextDecoration,
    line: TextDecorationLine,
    across: f32,
    thickness: f32,
) -> Option<(f32, f32)> {
    let is_right = decoration.underline_position == TextUnderlinePosition::Right;
    let (on_left, offset) = match line {
        TextDecorationLine::UNDERLINE => (!is_right, offset(decoration).unwrap_or(0.0)),
        TextDecorationLine::OVERLINE if is_right => (true, 0.0),
        _ => return None,
    };
    let from_middle = decoration.font_size / 2.0 + 1.0 + offset;
    // Half pixels go to the right, which is up here.
    let whole = |edge: f32| (edge - 0.5).ceil();
    Some(if on_left {
        let top = whole(across / 2.0 + from_middle);
        (top, top + thickness + 1.0)
    } else {
        let top = whole(across / 2.0 - from_middle) - thickness.floor();
        (top, top - thickness - 1.0)
    })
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

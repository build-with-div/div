//! Unitless line heights inherit as factors. A literal and a calculation
//! both reach single precision at the percentage, before the font is known.

use crate::LineHeight;

impl LineHeight {
    pub(crate) fn numeric_literal(input: &str) -> Option<Self> {
        if !crate::inline_style::is_css_number(input) {
            return None;
        }
        let value = input.parse::<f64>().ok()?;
        (value as f32)
            .is_finite()
            .then(|| Self::Number(factor(value + 0.0)))
    }

    /// Resolve a unitless factor against the current element's font size,
    /// before snapping the resulting length to layout units.
    ///
    /// Multiply by the percentage first. In the panel capture, 1 / .75
    /// gives exactly 16px at 12px but just under 20px at 15px.
    pub fn number_to_px(number: f32, font_size: f32) -> f32 {
        let percent = number * 100.0;
        let product = font_size * percent;
        if product.is_finite() {
            product / 100.0
        } else {
            // An intermediate may overflow even for a finite result.
            (font_size * number).min(f32::MAX)
        }
    }
}

pub(super) fn factor(value: f64) -> f32 {
    let percent = (value * 100.) as f32;
    if percent.is_finite() {
        percent / 100.
    } else {
        value.min(f64::from(f32::MAX)) as f32
    }
}

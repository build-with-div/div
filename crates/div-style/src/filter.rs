//! `filter` and `backdrop-filter`: the function list and its CSS text.

use crate::shorthand::parts;
use crate::value_parts::{angle_or_zero, function, number_or_percentage, pixels};
use crate::Color;

/// One function of a `<filter-value-list>` (Filter Effects 1, section 6).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FilterOperation {
    /// The standard deviation of the blur, in pixels.
    Blur(f32),
    /// 1 leaves the colours as they are.
    Brightness(f32),
    /// 1 leaves the colours as they are.
    Contrast(f32),
    /// From 0 to 1.
    Grayscale(f32),
    /// In degrees.
    HueRotate(f32),
    /// From 0 to 1.
    Invert(f32),
    /// From 0 to 1.
    Opacity(f32),
    /// 1 leaves the colours as they are.
    Saturate(f32),
    /// From 0 to 1.
    Sepia(f32),
    /// A shadow of the element's drawing.
    DropShadow {
        /// Pixels to the right.
        x: f32,
        /// Pixels down.
        y: f32,
        /// The standard deviation of the blur, in pixels.
        blur: f32,
        /// The shadow's colour.
        color: Color,
    },
}

impl FilterOperation {
    /// The operation with its lengths multiplied by `zoom`.
    pub(crate) fn zoomed(self, zoom: f64) -> Self {
        let px = |value: f32| (f64::from(value) * zoom) as f32;
        match self {
            Self::Blur(radius) => Self::Blur(px(radius)),
            Self::DropShadow { x, y, blur, color } => Self::DropShadow {
                x: px(x),
                y: px(y),
                blur: px(blur),
                color,
            },
            other => other,
        }
    }
}

/// `none | <filter-function>+`. A shadow without a colour is not read here
/// ([`crate::shadow_literal::with_colors`]).
pub(crate) fn literal(input: &str) -> Option<Vec<FilterOperation>> {
    if input.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let functions = parts(input);
    if functions.is_empty() {
        return None;
    }
    functions
        .iter()
        .map(|part| {
            let (name, body) = function(part.text)?;
            let body = body.trim();
            // Every amount but a shadow's may be left out, and none is
            // negative.
            let amount = |most: f32| match body {
                "" => Some(1.0),
                _ => number_or_percentage(body)
                    .filter(|amount| *amount >= 0.0)
                    .map(|amount| amount.min(most)),
            };
            Some(match name.as_str() {
                "blur" => FilterOperation::Blur(match body {
                    "" => 0.0,
                    _ => pixels(body).filter(|radius| *radius >= 0.0)?,
                }),
                "brightness" => FilterOperation::Brightness(amount(f32::MAX)?),
                "contrast" => FilterOperation::Contrast(amount(f32::MAX)?),
                "grayscale" => FilterOperation::Grayscale(amount(1.0)?),
                "hue-rotate" => FilterOperation::HueRotate(match body {
                    "" => 0.0,
                    _ => angle_or_zero(body)?,
                }),
                "invert" => FilterOperation::Invert(amount(1.0)?),
                "opacity" => FilterOperation::Opacity(amount(1.0)?),
                "saturate" => FilterOperation::Saturate(amount(f32::MAX)?),
                "sepia" => FilterOperation::Sepia(amount(1.0)?),
                "drop-shadow" => {
                    let (lengths, color) = crate::shadow_literal::shadow(&parts(body))?;
                    let (x, y, blur) = match *lengths.as_slice() {
                        [x, y] => (x, y, 0.0),
                        [x, y, blur] if blur >= 0.0 => (x, y, blur),
                        _ => return None,
                    };
                    FilterOperation::DropShadow { x, y, blur, color }
                }
                _ => return None,
            })
        })
        .collect()
}

//! Authored text limits and the compatibility display values they depend on.

use crate::shorthand::{Longhands, Part, Shorthand};
use crate::{LineClamp, RendererStyleValue, StyleProperty, StyleValue};

pub(crate) fn display(shorthand: Shorthand, parts: &[Part<'_>]) -> Result<Longhands, String> {
    let mut text = String::new();
    for part in parts {
        let name = part.decoded();
        if !part.is_ident() || !name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
            return Err(format!("expected `{}` keywords", shorthand.css_name()));
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&name);
    }
    text.make_ascii_lowercase();
    let (value, legacy) = match text.as_str() {
        "-webkit-box" => (StyleValue::Display(crate::Display::FlowRoot), true),
        "-webkit-inline-box" => (StyleValue::Display(crate::Display::InlineBlock), true),
        _ => (crate::parse_value(StyleProperty::Display, &text)?, false),
    };
    Ok(vec![
        (StyleProperty::Display, value),
        (
            StyleProperty::WebkitBoxDisplay,
            StyleValue::Renderer(RendererStyleValue::WebkitBoxDisplay(legacy)),
        ),
    ])
}

/// CSS Overflow 4, legacy line clamping: `none` or a positive integer.
pub(crate) fn webkit_line_clamp(_: Shorthand, parts: &[Part<'_>]) -> Result<Longhands, String> {
    let invalid = || "`-webkit-line-clamp` expects `none` or a positive integer".to_owned();
    let [part] = parts else { return Err(invalid()) };
    let value = if part.is("none") {
        LineClamp::None
    } else {
        let count = part
            .text
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .or_else(|| {
                let math = crate::math::MathFunction::parse(part.text)?;
                let n = math.number(&crate::math::MathResolver {
                    font_size: 0.0,
                    root_font_size: 0.0,
                    viewport: (0.0, 0.0),
                    ch: 0.0,
                    ex: 0.0,
                    lh: 0.0,
                })?;
                if math.depends_on_font_metrics() || n.is_nan() {
                    return None;
                }
                // CSS Values 4: round toward positive infinity on ties, then clamp.
                Some((n + 0.5).floor().clamp(1.0, u32::MAX as f64) as u32)
            })
            .ok_or_else(invalid)?;
        LineClamp::LegacyLines(count)
    };
    Ok(vec![(StyleProperty::LineClamp, value.into())])
}

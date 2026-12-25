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

fn declarations(clamp: LineClamp, marker: crate::BlockEllipsis) -> Longhands {
    vec![
        (StyleProperty::LineClamp, clamp.into()),
        (StyleProperty::BlockEllipsis, marker.into()),
    ]
}

/// CSS Overflow 4, legacy line clamping: `none` or a positive integer.
pub(crate) fn webkit_line_clamp(_: Shorthand, parts: &[Part<'_>]) -> Result<Longhands, String> {
    let invalid = || "`-webkit-line-clamp` expects `none` or a positive integer".to_owned();
    let [part] = parts else { return Err(invalid()) };
    let value = if part.is("none") {
        LineClamp::None
    } else {
        LineClamp::LegacyLines(positive_count(part).ok_or_else(invalid)?)
    };
    Ok(declarations(value, crate::BlockEllipsis::Auto))
}

/// CSS Overflow 4: a limit and an optional block-ellipsis marker. Preserve
/// Div's existing height-based `auto` behaviour when there is no count.
pub(crate) fn line_clamp(_: Shorthand, parts: &[Part<'_>]) -> Result<Longhands, String> {
    use crate::BlockEllipsis::{Auto, NoEllipsis, String};

    if matches!(parts, [part] if part.is("none")) {
        return Ok(declarations(LineClamp::None, Auto));
    }
    let (parts, legacy) = match parts.split_last() {
        Some((part, rest)) if part.is("-webkit-legacy") && !rest.is_empty() => (rest, true),
        _ => (parts, false),
    };
    let invalid = || "`line-clamp` expects `none` or a line limit and/or block ellipsis".to_owned();
    let mut limit = None;
    let mut marker = None;
    for part in parts {
        if let Some(lines) = positive_count(part) {
            if limit.replace(lines).is_some() {
                return Err(invalid());
            }
        } else {
            let value = if part.is("auto") {
                Auto
            } else if part.is("no-ellipsis") {
                NoEllipsis
            } else if part.is_string() {
                let text = part.decoded();
                if text.is_empty() {
                    NoEllipsis
                } else {
                    String(text)
                }
            } else {
                return Err(invalid());
            };
            if marker.replace(value).is_some() {
                return Err(invalid());
            }
        }
    }
    let clamp = match (limit, legacy) {
        (Some(lines), true) => LineClamp::LegacyLines(lines),
        (Some(lines), false) => LineClamp::Lines(lines),
        (None, false) if marker.is_some() => LineClamp::Auto,
        _ => return Err(invalid()),
    };
    Ok(declarations(clamp, marker.unwrap_or(Auto)))
}

fn positive_count(part: &Part<'_>) -> Option<u32> {
    if let Ok(integer) = part.text.parse::<u32>() {
        return (integer > 0).then_some(integer);
    }
    use crate::math::{MathFunction, MathNode, MathResolver, MathUnit};
    fn uses_context(node: &MathNode) -> bool {
        match node {
            MathNode::Operation(op) => op.operands.iter().any(uses_context),
            MathNode::Literal { unit, .. } => matches!(
                unit,
                MathUnit::Percent
                    | MathUnit::Em
                    | MathUnit::Rem
                    | MathUnit::Ex
                    | MathUnit::Ch
                    | MathUnit::Lh
                    | MathUnit::Vw
                    | MathUnit::Vh
                    | MathUnit::Vmin
                    | MathUnit::Vmax
            ),
        }
    }
    let math = MathFunction::parse(part.text)?;
    if uses_context(&math.root) {
        return None;
    }
    let n = math.number(&MathResolver {
        font_size: 0.0,
        root_font_size: 0.0,
        viewport: (0.0, 0.0),
        ch: 0.0,
        ex: 0.0,
        lh: 0.0,
    })?;
    // CSS Values 4: round toward positive infinity on ties, then clamp.
    (!n.is_nan()).then(|| (n + 0.5).floor().clamp(1.0, u32::MAX as f64) as u32)
}

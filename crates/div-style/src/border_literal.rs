//! Literals of the line longhands and their shorthands: `border` and its
//! parts, `border-radius`, `outline` and `column-rule`.

use crate::literals_box::{non_negative_length, side_values};
use crate::shorthand::{any_order, initial, Longhands, Part, Shorthand};
use crate::{LengthValue, StyleProperty, StyleValue};

/// Whether the property is a `<line-width>`: `<length [0,∞]>`, `thin`,
/// `medium` or `thick`.
pub(crate) fn is_line_width(property: StyleProperty) -> bool {
    line_width_index(property).is_some()
}

/// The property's place in `ComputedStyleFields::line_width_fractions`.
pub(crate) fn line_width_index(property: StyleProperty) -> Option<usize> {
    use StyleProperty as P;
    Some(match property {
        P::BorderTopWidth => 0,
        P::BorderRightWidth => 1,
        P::BorderBottomWidth => 2,
        P::BorderLeftWidth => 3,
        P::OutlineWidth => 4,
        P::ColumnRuleWidth => 5,
        _ => return None,
    })
}

/// What `line_width_fractions` keeps of a width: nothing when it is whole.
pub(crate) fn line_width_fraction(width: f32) -> Option<f32> {
    (width.fract() != 0.0).then_some(width)
}

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    if is_line_width(property) {
        // Chrome rejects a bare number, but Div's user-agent sheet for
        // `<dialog>` and the borders of `div-components` still have one, so
        // the longhands alone keep taking it. No shorthand does (see
        // `is_bare_width`).
        let bare = || input.parse().ok().filter(|width: &i32| *width >= 0);
        return Some(
            line_width(input)
                .map(StyleValue::Length)
                .or_else(|| bare().map(StyleValue::Integer)),
        );
    }
    // `outline-style` has every `<line-style>` but `hidden`.
    (property == StyleProperty::OutlineStyle && input == "hidden").then_some(None)
}

/// Whether `input` is a line width only a longhand takes: a number without a
/// unit.
pub(crate) fn is_bare_width(property: StyleProperty, input: &str) -> bool {
    is_line_width(property) && line_width(input).is_none() && input.parse::<i32>().is_ok()
}

/// CSS Borders 4 fixes the keywords at 1, 3 and 5 pixels.
fn line_width(input: &str) -> Option<LengthValue> {
    match input {
        "thin" => Some(LengthValue::px(1.0)),
        "medium" => Some(LengthValue::px(3.0)),
        "thick" => Some(LengthValue::px(5.0)),
        _ => non_negative_length(input),
    }
}

/// The computed value of a line width: a width between zero and one pixel is
/// one pixel, and any other is rounded down (CSS Values 4, "snap a length as
/// a border width"). As in Chrome, none is wider than layout can measure.
pub(crate) fn snap_line_width(width: f32) -> i32 {
    const WIDEST: i32 = i32::MAX / 64;
    if width > 0.0 && width < 1.0 {
        1
    } else {
        (width as i32).min(WIDEST)
    }
}

/// `<line-width> || <line-style> || <color>`, for one line.
pub(crate) fn line(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    any_order(shorthand, shorthand.longhands(), parts)
}

/// The same for the two sides of `border-block` or `border-inline`.
pub(crate) fn two_lines(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let (start, end) = shorthand.longhands().split_at(3);
    let mut declarations = any_order(shorthand, start, parts)?;
    declarations.extend(any_order(shorthand, end, parts)?);
    Ok(declarations)
}

/// The same for all four sides. `border` also resets `border-image`, and, in
/// Chrome only and unlike the four sides, takes one `,` after each part.
pub(crate) fn border(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let mut values = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        if !part.is(",") || index == 0 || parts[index - 1].is(",") {
            values.push(*part);
        }
    }
    let parts = &values[..];
    let mut declarations = Longhands::new();
    for side in [
        Shorthand::BorderTop,
        Shorthand::BorderRight,
        Shorthand::BorderBottom,
        Shorthand::BorderLeft,
    ] {
        declarations.extend(any_order(shorthand, side.longhands(), parts)?);
    }
    declarations.push(initial(StyleProperty::BorderImage));
    Ok(declarations)
}

/// `<length-percentage [0,∞]>{1,4} [ / <length-percentage [0,∞]>{1,4} ]?`:
/// the horizontal radii of the corners, then the vertical ones, which default
/// to the horizontal ones.
pub(crate) fn radius(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let (horizontal, vertical) = match parts.iter().position(|part| part.is("/")) {
        None => (parts, parts),
        Some(slash) => (&parts[..slash], &parts[slash + 1..]),
    };
    if horizontal.is_empty() || vertical.is_empty() {
        return Err("`/` in `border-radius` needs a radius on both sides".into());
    }
    let (x, y) = shorthand.longhands().split_at(4);
    let mut declarations = side_values(shorthand, x, horizontal)?;
    declarations.extend(side_values(shorthand, y, vertical)?);
    Ok(declarations)
}

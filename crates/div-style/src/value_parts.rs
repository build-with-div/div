//! Readers shared by the literals of compound values: function arguments,
//! angles, pixel lengths and positions.
//!
//! Relative lengths and math functions are already resolved when a value is
//! read for an element ([`crate::contextual`]); a value that still has one
//! fails here and becomes contextual.

use div_geometry::{Length, LengthType};

use crate::shorthand::{parts, Part};
use crate::{BackgroundPosition, LengthValue};

/// A function's lowercase name and the text between its parentheses.
pub(crate) fn function(text: &str) -> Option<(String, &str)> {
    let (name, rest) = text.trim().split_once('(')?;
    if name.is_empty() || name.contains(|c: char| c.is_ascii_whitespace() || c == ',') {
        return None;
    }
    // An open function ends with the value.
    let body = rest.strip_suffix(')').unwrap_or(rest);
    Some((name.to_ascii_lowercase(), body))
}

/// The groups of parts between top-level commas. None may be empty.
pub(crate) fn comma_list<'p, 'a>(parts: &'p [Part<'a>]) -> Option<Vec<&'p [Part<'a>]>> {
    let groups: Vec<_> = parts.split(|part| part.is(",")).collect();
    groups.iter().all(|group| !group.is_empty()).then_some(groups)
}

/// `parse` applied to each item of a comma-separated value.
pub(crate) fn each<T>(input: &str, parse: impl Fn(&[Part]) -> Option<T>) -> Option<Vec<T>> {
    let parts = parts(input);
    comma_list(&parts)?.into_iter().map(parse).collect()
}

/// `(keyword, value)` pairs looked up without case.
pub(crate) fn keyword<T: Clone>(text: &str, values: &[(&str, T)]) -> Option<T> {
    values
        .iter()
        .find(|(name, _)| text.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
}

/// A `<length>` in pixels.
pub(crate) fn pixels(text: &str) -> Option<f32> {
    match crate::property::length(&text.to_ascii_lowercase())? {
        LengthValue::Computed(value) if value.is_fixed() => Some(value.value()),
        _ => None,
    }
}

/// A `<length-percentage>` without relative units.
pub(crate) fn length_percentage(text: &str) -> Option<Length> {
    match crate::property::length(&text.to_ascii_lowercase())? {
        LengthValue::Computed(value)
            if matches!(
                value.length_type(),
                LengthType::Fixed | LengthType::Percent | LengthType::Calculated
            ) =>
        {
            Some(value)
        }
        _ => None,
    }
}

/// A `<length-percentage [0,∞]>`.
pub(crate) fn non_negative(text: &str) -> Option<Length> {
    length_percentage(text).and_then(|value| {
        if value.is_calculated() {
            Some(value.with_non_negative_calc())
        } else {
            (value.value() >= 0.0).then_some(value)
        }
    })
}

/// A number, or a percentage as a hundredth.
pub(crate) fn number_or_percentage(text: &str) -> Option<f32> {
    match text.strip_suffix('%') {
        Some(percent) => crate::literals_box::number(percent).map(|percent| percent / 100.0),
        None => crate::literals_box::number(text),
    }
}

/// An `<angle>` in degrees.
pub(crate) fn angle(text: &str) -> Option<f32> {
    let text = text.to_ascii_lowercase();
    // `grad` also ends in `rad`.
    [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / std::f64::consts::PI), ("turn", 360.0)]
        .into_iter()
        .find_map(|(unit, degrees)| {
            let number = text.strip_suffix(unit)?;
            crate::inline_style::is_css_number(number)
                .then(|| number.parse::<f64>().ok())
                .flatten()
                .map(|value| (value * degrees) as f32)
        })
}

/// An `<angle>`, or a unitless zero.
pub(crate) fn angle_or_zero(text: &str) -> Option<f32> {
    angle(text).or_else(|| (crate::literals_box::number(text) == Some(0.0)).then_some(0.0))
}

fn from_length(length: Length) -> BackgroundPosition {
    if length.is_percent() {
        BackgroundPosition::Percent(length.value())
    } else {
        BackgroundPosition::Length(length)
    }
}

/// `offset` from the right or bottom edge, as an offset from the other one.
fn from_end(offset: Length) -> Option<BackgroundPosition> {
    Some(match offset.length_type() {
        LengthType::Percent => BackgroundPosition::Percent(100.0 - offset.value()),
        LengthType::Fixed => {
            BackgroundPosition::Length(Length::calc_percent_px(100.0, 0.0 - offset.value()))
        }
        LengthType::Calculated if offset.tree().is_none() => {
            BackgroundPosition::Length(Length::calc_percent_px(
                100.0 - offset.value(),
                0.0 - offset.calc_offset(),
            ))
        }
        _ => return None,
    })
}

/// One axis: a keyword, a length-percentage, or an edge with an offset.
/// `start` and `end` name the axis's edges.
pub(crate) fn axis_position(parts: &[Part], start: &str, end: &str) -> Option<BackgroundPosition> {
    match parts {
        [part] if part.is(start) => Some(BackgroundPosition::Percent(0.0)),
        [part] if part.is("center") => Some(BackgroundPosition::Percent(50.0)),
        [part] if part.is(end) => Some(BackgroundPosition::Percent(100.0)),
        [part] => length_percentage(part.text).map(from_length),
        [edge, offset] if edge.is(start) => length_percentage(offset.text).map(from_length),
        [edge, offset] if edge.is(end) => from_end(length_percentage(offset.text)?),
        _ => None,
    }
}

/// `<position>`, and with `three` also the three values `<bg-position>` takes.
pub(crate) fn position(
    parts: &[Part],
    three: bool,
) -> Option<(BackgroundPosition, BackgroundPosition)> {
    let horizontal = |part: &Part| part.is("left") || part.is("right");
    let vertical = |part: &Part| part.is("top") || part.is("bottom");
    let keyword = |part: &Part| horizontal(part) || vertical(part) || part.is("center");
    let x = |parts: &[Part]| axis_position(parts, "left", "right");
    let y = |parts: &[Part]| axis_position(parts, "top", "bottom");
    let center = BackgroundPosition::center();
    match parts {
        [part] if vertical(part) => Some((center, y(&parts[..1])?)),
        [part] => Some((x(std::slice::from_ref(part))?, center)),
        [first, second] => {
            // Two keywords may come in either order.
            if keyword(first) && keyword(second) && (vertical(first) || horizontal(second)) {
                return Some((x(&parts[1..])?, y(&parts[..1])?));
            }
            Some((x(&parts[..1])?, y(&parts[1..])?))
        }
        [_, _, _] | [_, _, _, _] if three || parts.len() == 4 => {
            // Each axis is an edge with an optional offset, or `center`.
            let first = 1 + usize::from(!keyword(&parts[1]));
            let (one, two) = parts.split_at(first);
            let edge = |axis: &[Part]| {
                keyword(&axis[0]) && !(axis[0].is("center") && axis.len() > 1) && axis.len() < 3
            };
            if !edge(one) || !edge(two) {
                return None;
            }
            if vertical(&one[0]) || horizontal(&two[0]) {
                Some((x(two)?, y(one)?))
            } else {
                Some((x(one)?, y(two)?))
            }
        }
        _ => None,
    }
}

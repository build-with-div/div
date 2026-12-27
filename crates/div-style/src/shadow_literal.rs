//! `box-shadow`, and the shadows of `filter`.

use crate::shorthand::{parts, Part};
use crate::value_parts::{each, function, pixels};
use crate::{BoxShadow, Color, StyleProperty};

/// `none | <shadow>#`. A shadow without a colour is not read here: its colour
/// is the element's ([`with_colors`]).
pub(crate) fn box_shadow(input: &str) -> Option<Vec<BoxShadow>> {
    if input.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    each(input, |layer| {
        let inset = layer.iter().filter(|part| part.is("inset")).count();
        let rest: Vec<Part> = layer
            .iter()
            .copied()
            .filter(|part| !part.is("inset"))
            .collect();
        // `inset` stands at either end.
        if inset > 1 || inset == 1 && !layer[0].is("inset") && !layer[layer.len() - 1].is("inset") {
            return None;
        }
        let (lengths, color) = shadow(&rest)?;
        let (offset_x, offset_y, blur_radius, spread_radius) = match *lengths.as_slice() {
            [x, y] => (x, y, 0.0, 0.0),
            [x, y, blur] => (x, y, blur, 0.0),
            [x, y, blur, spread] => (x, y, blur, spread),
            _ => return None,
        };
        (blur_radius >= 0.0).then_some(BoxShadow {
            offset_x,
            offset_y,
            blur_radius,
            spread_radius,
            color,
            inset: inset == 1,
        })
    })
}

/// Two or more lengths next to each other, with the colour before or after.
pub(crate) fn shadow(parts: &[Part]) -> Option<(Vec<f32>, Color)> {
    let (color, lengths) = match parts {
        [first, rest @ ..] if is_color(first) => (first, rest),
        [rest @ .., last] if is_color(last) => (last, rest),
        _ => return None,
    };
    let lengths = lengths
        .iter()
        .map(|part| pixels(part.text))
        .collect::<Option<Vec<_>>>()?;
    Some((lengths, crate::property::color(color.text)?))
}

/// Whether a part of a shadow is its colour, and no length or `inset`.
fn is_color(part: &Part) -> bool {
    if part.is("inset") || part.is("none") || part.is(",") {
        return false;
    }
    match function(part.text) {
        Some((name, _)) => !crate::css_math::is_math_function(&name),
        None => part.is_ident() || part.text.starts_with('#'),
    }
}

/// `text` with `currentcolor` in each shadow that has no colour, if it is a
/// property with shadows and one is without.
pub(crate) fn with_colors(property: StyleProperty, text: &str) -> Option<String> {
    let mut added = false;
    let mut complete = |layer: &[Part]| {
        let mut text: Vec<&str> = layer.iter().map(|part| part.text).collect();
        if !layer.is_empty() && !layer.iter().any(|part| is_color(part) || part.is("none")) {
            added = true;
            let at = usize::from(layer[0].is("inset"));
            text.insert(at, "currentcolor");
        }
        text.join(" ")
    };
    let all = parts(text);
    let text = match property {
        StyleProperty::BoxShadow | StyleProperty::TextShadow => all
            .split(|part| part.is(","))
            .map(&mut complete)
            .collect::<Vec<_>>()
            .join(", "),
        StyleProperty::Filter | StyleProperty::BackdropFilter => all
            .iter()
            .map(|part| match function(part.text) {
                Some((name, body)) if name == "drop-shadow" => {
                    format!("drop-shadow({})", complete(&parts(body)))
                }
                _ => part.text.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    added.then_some(text)
}

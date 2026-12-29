//! Literals of the box longhands and their shorthands: `margin`, `padding`,
//! `inset`, `gap`, `overflow`, `flex`, `flex-flow` and `place-*`.

use div_geometry::{Length, LengthType};

use crate::property::{
    content_alignment_literal, item_alignment_literal, length, overflow_literal,
};
use crate::shorthand::{any_order, component, unexpected, Longhands, Part, Shorthand};
use crate::{
    parse_value, ContentAlignment, ContentPosition, ItemPosition, LengthValue, Overflow,
    RendererStyleValue, StyleProperty, StyleValue,
};

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    use StyleProperty as P;
    Some(match property {
        P::MarginTop
        | P::MarginRight
        | P::MarginBottom
        | P::MarginLeft
        | P::Top
        | P::Right
        | P::Bottom
        | P::Left => length_percentage_or_auto(input).map(StyleValue::Length),
        P::PaddingTop | P::PaddingRight | P::PaddingBottom | P::PaddingLeft => {
            non_negative(input).map(StyleValue::Length)
        }
        P::RowGap | P::ColumnGap => gap(property, input),
        P::OverflowX | P::OverflowY => overflow(input).map(StyleValue::Overflow),
        P::FlexGrow | P::FlexShrink => number(input)
            .filter(|number| *number >= 0.0)
            .map(StyleValue::Number),
        P::FlexBasis => flex_basis(input).map(StyleValue::Length),
        // For the items inside, `anchor-center` is `center`: only a box's own
        // `align-self` and `justify-self` put it at its anchor's.
        P::AlignItems | P::JustifyItems if crate::anchor_functions::is_anchor_center(input) => {
            let center = input
                .to_ascii_lowercase()
                .replace("anchor-center", "center");
            item_alignment_literal(&center).map(StyleValue::ItemAlignment)
        }
        // The C API parses and encodes every position for these two;
        // `is_css` holds what a style sheet can't say.
        P::AlignItems => item_alignment_literal(input).map(StyleValue::ItemAlignment),
        P::JustifyContent => content_alignment_literal(input).map(StyleValue::ContentAlignment),
        P::AlignSelf | P::JustifyItems | P::JustifySelf => item_alignment_literal(input)
            .map(StyleValue::ItemAlignment)
            .filter(|value| is_css(property, value)),
        P::AlignContent => content_alignment_literal(input)
            .filter(|value| {
                !matches!(
                    value.position,
                    ContentPosition::Left | ContentPosition::Right | ContentPosition::LastBaseline
                )
            })
            .map(StyleValue::ContentAlignment),
        _ => return None,
    })
}

/// A `<number>`.
pub(crate) fn number(input: &str) -> Option<f32> {
    crate::inline_style::is_css_number(input)
        .then(|| input.parse().ok())
        .flatten()
        .filter(|number: &f32| number.is_finite())
        // `-0` is `0`.
        .map(|number| number + 0.0)
}

/// A `<length>` in one of the absolute units but `px`, in pixels (CSS Values
/// 4, 6.2).
pub(crate) fn absolute_length(input: &str) -> Option<LengthValue> {
    [
        ("in", 96.0, 1.0),
        ("cm", 96.0, 2.54),
        ("mm", 96.0, 25.4),
        ("q", 96.0, 101.6),
        ("pt", 96.0, 72.0),
        ("pc", 96.0, 6.0),
    ]
    .into_iter()
    .find_map(|(unit, pixels, per)| {
        let number = input.strip_suffix(unit)?;
        let number: f64 = crate::inline_style::is_css_number(number)
            .then(|| number.parse().ok())
            .flatten()?;
        let pixels = (number * pixels / per) as f32;
        // `-0pt` is `0px`.
        pixels.is_finite().then_some(LengthValue::px(pixels + 0.0))
    })
}

/// A `<length-percentage>`. `length` also reads `auto` and `none`.
pub(crate) fn length_percentage(input: &str) -> Option<LengthValue> {
    length(input).filter(|value| match value {
        LengthValue::Computed(value) => {
            matches!(
                value.length_type(),
                LengthType::Fixed | LengthType::Percent | LengthType::Calculated
            )
        }
        _ => true,
    })
}

fn length_percentage_or_auto(input: &str) -> Option<LengthValue> {
    if input == "auto" {
        return Some(LengthValue::auto());
    }
    length_percentage(input)
}

/// A `<length-percentage [0,∞]>`.
pub(crate) fn non_negative(input: &str) -> Option<LengthValue> {
    match length_percentage(input)? {
        LengthValue::Computed(value) => {
            crate::value_parts::in_non_negative_range(input, value).map(LengthValue::Computed)
        }
        value => {
            let pixels = value.resolve((100.0, 100.0), 16.0, 16.0).value();
            (pixels >= 0.0).then_some(value)
        }
    }
}

/// A `<length [0,∞]>`.
pub(crate) fn non_negative_length(input: &str) -> Option<LengthValue> {
    non_negative(input)
        .filter(|value| !matches!(value, LengthValue::Computed(value) if !value.is_fixed()))
}

fn gap(property: StyleProperty, input: &str) -> Option<StyleValue> {
    if input == "normal" {
        return Some(StyleValue::Renderer(if property == StyleProperty::RowGap {
            RendererStyleValue::RowGap(None)
        } else {
            RendererStyleValue::ColumnGap(None)
        }));
    }
    non_negative(input).map(StyleValue::Length)
}

/// `overlay` is a legacy name of `auto`.
fn overflow(input: &str) -> Option<Overflow> {
    match input {
        "overlay" => Some(Overflow::Auto),
        _ => overflow_literal(input),
    }
}

fn flex_basis(input: &str) -> Option<LengthValue> {
    let keyword = match input {
        "auto" => return Some(LengthValue::auto()),
        "content" => Length::content(),
        "min-content" => Length::min_content(),
        "max-content" => Length::max_content(),
        "fit-content" => Length::fit_content(),
        _ => return non_negative(input),
    };
    Some(LengthValue::Computed(keyword))
}

/// `align-items` and `align-self` have no `left`, `right` or `legacy`, the
/// `*-items` have no `auto`, and `justify-self` has no `legacy`.
/// `justify-content` has no baseline. Other values are left to `literal`.
pub(crate) fn is_css(property: StyleProperty, value: &StyleValue) -> bool {
    use StyleProperty as P;
    let position = match value {
        StyleValue::ItemAlignment(value) => value.position,
        StyleValue::ContentAlignment(value) => {
            return property != P::JustifyContent
                || !matches!(
                    value.position,
                    ContentPosition::Baseline | ContentPosition::LastBaseline
                );
        }
        _ => return true,
    };
    match position {
        ItemPosition::Auto => matches!(property, P::AlignSelf | P::JustifySelf),
        ItemPosition::Left | ItemPosition::Right => {
            matches!(property, P::JustifyItems | P::JustifySelf)
        }
        ItemPosition::Legacy => property == P::JustifyItems,
        _ => true,
    }
}

/// One to four values for the top, right, bottom and left side, as in
/// `margin`: a missing side copies the opposite one.
pub(crate) fn sides(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    side_values(shorthand, shorthand.longhands(), parts)
}

/// The same for four of a shorthand's longhands.
pub(crate) fn side_values(
    shorthand: Shorthand,
    longhands: &[StyleProperty],
    parts: &[Part],
) -> Result<Longhands, String> {
    if let Some(extra) = parts.get(4) {
        return Err(extra_part(shorthand, extra, 4));
    }
    let sources = match parts.len() {
        1 => [0, 0, 0, 0],
        2 => [0, 1, 0, 1],
        3 => [0, 1, 2, 1],
        _ => [0, 1, 2, 3],
    };
    longhands
        .iter()
        .zip(sources)
        .map(|(property, source)| component(shorthand, *property, &parts[source]))
        .collect()
}

/// One or two values, as in `gap`: the second one defaults to the first.
pub(crate) fn pair(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    if let Some(extra) = parts.get(2) {
        return Err(extra_part(shorthand, extra, 2));
    }
    let [first, second] = [shorthand.longhands()[0], shorthand.longhands()[1]];
    Ok(vec![
        component(shorthand, first, &parts[0])?,
        component(shorthand, second, parts.get(1).unwrap_or(&parts[0]))?,
    ])
}

/// `part` follows the last value the shorthand takes.
pub(crate) fn extra_part(shorthand: Shorthand, part: &Part, most: usize) -> String {
    format!(
        "`{}` in `{}` is one value too many (at most {most})",
        part.text,
        shorthand.css_name()
    )
}

/// `none | [ <flex-grow> <flex-shrink>? || <flex-basis> ]`. Left out, the
/// factors are 1 and the basis is `0%`, not their initial values.
pub(crate) fn flex(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let factors = |grow, shrink, basis| {
        vec![
            (P::FlexGrow, StyleValue::Number(grow)),
            (P::FlexShrink, StyleValue::Number(shrink)),
            (P::FlexBasis, StyleValue::Length(basis)),
        ]
    };
    if let [part] = parts {
        if part.is("none") {
            return Ok(factors(0.0, 0.0, LengthValue::auto()));
        }
    }
    let mut declarations = factors(1.0, 1.0, LengthValue::percent(0.0));
    let mut basis = false;
    let mut factors_read = false;
    let mut index = 0;
    while let Some(part) = parts.get(index) {
        // A unitless zero is a factor while one fits, and a basis after two.
        if !factors_read {
            if let Ok(value) = parse_value(P::FlexGrow, part.text) {
                declarations[0].1 = value;
                index += 1;
                if let Some(value) = parts
                    .get(index)
                    .and_then(|part| parse_value(P::FlexShrink, part.text).ok())
                {
                    declarations[1].1 = value;
                    index += 1;
                }
                factors_read = true;
                continue;
            }
        }
        match parse_value(P::FlexBasis, part.text) {
            Ok(value) if !basis => {
                declarations[2].1 = value;
                basis = true;
                index += 1;
            }
            _ => return Err(unexpected(shorthand, part, shorthand.longhands())),
        }
    }
    Ok(declarations)
}

/// `<flex-direction> || <flex-wrap>`.
pub(crate) fn flex_flow(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    any_order(shorthand, shorthand.longhands(), parts)
}

/// `<align-*> <justify-*>?`: one value must be valid for both axes, except
/// that a baseline `align-content` goes with `justify-content: start`. An
/// alignment can be two or three words, so every split is tried.
pub(crate) fn place(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let [align, justify] = [shorthand.longhands()[0], shorthand.longhands()[1]];
    let value = |property, parts: &[Part]| {
        let words: Vec<_> = parts.iter().map(|part| part.text).collect();
        parse_value(property, &words.join(" ")).ok()
    };
    if let Some(first) = value(align, parts) {
        let second = if baseline(&first) && justify == StyleProperty::JustifyContent {
            Some(StyleValue::ContentAlignment(ContentAlignment::new(
                ContentPosition::Start,
            )))
        } else {
            value(justify, parts)
        };
        return match second {
            Some(second) => Ok(vec![(align, first), (justify, second)]),
            None => Err(unexpected(shorthand, &parts[0], &[justify])),
        };
    }
    for split in 1..parts.len() {
        let (first, second) = parts.split_at(split);
        if let (Some(first), Some(second)) = (value(align, first), value(justify, second)) {
            return Ok(vec![(align, first), (justify, second)]);
        }
    }
    let longest = (1..parts.len())
        .rev()
        .find(|split| value(align, &parts[..*split]).is_some());
    Err(match longest {
        Some(split) => unexpected(shorthand, &parts[split], &[justify]),
        None => unexpected(shorthand, &parts[0], &[align]),
    })
}

fn baseline(value: &StyleValue) -> bool {
    matches!(
        value,
        StyleValue::ContentAlignment(value) if value.position == ContentPosition::Baseline
    )
}

//! The colour functions of CSS Color 4 and 5 that need a colour space other
//! than sRGB, OKLab or OKLCH: `hsl()`, `hwb()`, `lab()`, `lch()`, `color()`,
//! `rgb()` with any components, relative colours (`rgb(from red r g b)`),
//! `contrast-color()`, and `color-mix()` in every space.
//!
//! A colour is kept in its own space while colours are mixed and becomes
//! sRGB, unclamped, at the end. The matrices are the ones CSS Color 4 gives in
//! section 18, with the inverses computed here; a white is adapted as
//! [`color_function`] does it.

use std::sync::LazyLock;

use crate::color_function;
use crate::shorthand::{parts, Part};
use crate::value_parts::{angle, comma_list, function, keyword};
use crate::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    Srgb,
    SrgbLinear,
    DisplayP3,
    A98Rgb,
    ProphotoRgb,
    Rec2020,
    XyzD50,
    XyzD65,
    Hsl,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
}

/// The spaces of `color()`.
const PREDEFINED: [(&str, Space); 9] = [
    ("srgb", Space::Srgb),
    ("srgb-linear", Space::SrgbLinear),
    ("display-p3", Space::DisplayP3),
    ("a98-rgb", Space::A98Rgb),
    ("prophoto-rgb", Space::ProphotoRgb),
    ("rec2020", Space::Rec2020),
    ("xyz", Space::XyzD65),
    ("xyz-d50", Space::XyzD50),
    ("xyz-d65", Space::XyzD65),
];

/// A colour: three components of its space, and whether each, and alpha, is
/// `none`. Hues are degrees; percentages of `hsl()` and `hwb()` are hundredths.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spaced {
    space: Space,
    values: [f64; 3],
    alpha: f64,
    missing: [bool; 4],
}

type Triple = [f64; 3];
type Matrix = [Triple; 3];

impl Space {
    /// The index of the hue.
    fn hue(self) -> Option<usize> {
        match self {
            Self::Hsl | Self::Hwb => Some(0),
            Self::Lch | Self::Oklch => Some(2),
            _ => None,
        }
    }

    /// The names a relative colour gives the components.
    fn component_names(self) -> [&'static str; 3] {
        match self {
            Self::Hsl => ["h", "s", "l"],
            Self::Hwb => ["h", "w", "b"],
            Self::Lab | Self::Oklab => ["l", "a", "b"],
            Self::Lch | Self::Oklch => ["l", "c", "h"],
            Self::XyzD50 | Self::XyzD65 => ["x", "y", "z"],
            _ => ["r", "g", "b"],
        }
    }

    /// What 100% of each component is.
    fn full(self) -> Triple {
        match self {
            Self::Lab => [100.0, 125.0, 125.0],
            Self::Lch => [100.0, 150.0, 360.0],
            Self::Oklab => [1.0, 0.4, 0.4],
            Self::Oklch => [1.0, 0.4, 360.0],
            Self::Hsl | Self::Hwb => [360.0, 1.0, 1.0],
            _ => [1.0; 3],
        }
    }
}

/// Any `<color>` that holds no keyword bound to an element.
pub(crate) fn color(input: &str) -> Option<Color> {
    parse(input.trim()).map(|color| srgb(&color))
}

/// The colour in sRGB, unclamped.
fn srgb(color: &Spaced) -> Color {
    let [r, g, b] = convert(present(color), color.space, Space::Srgb);
    Color::from_rgba_f32(r as f32, g as f32, b as f32, color.alpha as f32)
}

/// A parsed CSS `<color>` that keeps the colour space it was given in, for
/// callers that serialize or interpolate it as CSS Color 4 does: a legacy
/// sRGB colour (hex, named, `rgb()`, `hsl()` or `hwb()` without `from`)
/// differs there from the same colour written any other way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpacedColor {
    srgb: Color,
    /// `None` for a legacy sRGB colour.
    spaced: Option<Spaced>,
    /// A legacy `hsl()` or `hwb()` colour in sRGB before its channels are
    /// rounded to bytes.
    unrounded: Option<Color>,
}

impl SpacedColor {
    /// A legacy sRGB colour.
    pub const fn legacy(color: Color) -> Self {
        Self {
            srgb: color,
            spaced: None,
            unrounded: None,
        }
    }

    /// The colour in sRGB, as painted: unclamped float channels and alpha.
    pub fn color(&self) -> Color {
        self.srgb
    }

    /// The colour a canvas gradient stop starts from: a legacy `hsl()` or
    /// `hwb()` colour keeps its unrounded channels there (pinned Chromium's
    /// `gradient-conic-more` canvases `hsl-oklab` and `srgb-oklab` are
    /// identical), any other colour is [`Self::color`].
    pub fn gradient_stop_color(&self) -> Color {
        self.unrounded.unwrap_or(self.srgb)
    }

    /// Whether this is a legacy sRGB colour. CSS Color 4 section 12.1 lets
    /// only these interpolate in sRGB by default; any other colour makes a
    /// default interpolation use OKLab.
    pub fn is_legacy(&self) -> bool {
        self.spaced.is_none()
    }

    /// CSS Color 4 section 15 serialization of a colour that is not legacy:
    /// `color(srgb 0.5 0 0.5)`, `oklch(0.6 0.1 30 / 0.5)`, with `none` kept.
    /// `None` for a legacy colour, which serializes from [`Self::color`].
    pub fn to_css(&self) -> Option<String> {
        self.spaced.map(|color| serialize(&color))
    }
}

/// Parses a CSS `<color>` as [`crate::parse_css_color`] does, keeping its
/// space. `currentcolor`, alone or inside `color-mix()` or a relative colour,
/// resolves to `current_color`; without one it is not a colour. With one, a
/// system colour is the one of a light colour scheme, as it is in a canvas
/// whatever its element's scheme (`tests/fidelity/fixtures/named-colors-v1`).
pub fn parse_css_color_in_space(input: &str, current_color: Option<Color>) -> Option<SpacedColor> {
    let input = input.trim();
    let parsed = parse_in(input, current_color);
    // The sRGB colour of the color property's own parser wherever it has one,
    // so a colour paints the same whichever entry point parsed it.
    let srgb = crate::property::color(input).or_else(|| parsed.map(|(color, _)| srgb(&color)))?;
    Some(SpacedColor {
        srgb,
        spaced: parsed.filter(|(_, legacy)| !legacy).map(|(color, _)| color),
        unrounded: parse_in_with(input, current_color, false)
            .filter(|(color, legacy)| *legacy && matches!(color.space, Space::Hsl | Space::Hwb))
            .map(|(color, _)| Color {
                a: srgb.a,
                ..self::srgb(&color)
            }),
    })
}

/// CSS Color 4 section 15.3 to 15.5: the function of the colour's space, its
/// components (`none` when missing) and ` / alpha` unless alpha is 1. Numbers
/// have six significant digits, as Chromium 147 prints a computed colour.
fn serialize(color: &Spaced) -> String {
    // `hsl()` and `hwb()` colours that are not legacy are sRGB ones.
    let color = match color.space {
        Space::Hsl | Space::Hwb => into(*color, Space::Srgb),
        _ => *color,
    };
    let function = match color.space {
        Space::Lab => "lab(",
        Space::Lch => "lch(",
        Space::Oklab => "oklab(",
        Space::Oklch => "oklch(",
        Space::Srgb | Space::Hsl | Space::Hwb => "color(srgb ",
        Space::SrgbLinear => "color(srgb-linear ",
        Space::DisplayP3 => "color(display-p3 ",
        Space::A98Rgb => "color(a98-rgb ",
        Space::ProphotoRgb => "color(prophoto-rgb ",
        Space::Rec2020 => "color(rec2020 ",
        Space::XyzD50 => "color(xyz-d50 ",
        Space::XyzD65 => "color(xyz-d65 ",
    };
    let component = |index: usize, value: f64| {
        if color.missing[index] {
            "none".to_string()
        } else {
            css_number(value)
        }
    };
    let mut out = String::from(function);
    for (index, value) in color.values.into_iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push_str(&component(index, value));
    }
    if color.missing[3] || color.alpha != 1.0 {
        out.push_str(" / ");
        out.push_str(&component(3, color.alpha));
    }
    out.push(')');
    out
}

/// A number with at most six significant digits, trailing zeros removed and
/// no negative zero. Channels are single-precision floats, as Chromium stores
/// them. From a million on and below a millionth it has an exponent and all its
/// digits: `1.00000e+6`, `1.00000e-7`
/// (`tests/fidelity/fixtures/color-values-v1`).
fn css_number(value: f64) -> String {
    let value = (value as f32).clamp(f32::MIN, f32::MAX);
    if value == 0.0 || value.is_nan() {
        return "0".to_string();
    }
    let scientific = format!("{value:.5e}");
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-6..6).contains(&exponent) {
        return format!("{digits}e{exponent:+}");
    }
    let decimals = usize::try_from(5 - exponent).unwrap_or(0);
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// The components, with zero for `none`.
fn present(color: &Spaced) -> Triple {
    let mut values = color.values;
    for (value, missing) in values.iter_mut().zip(color.missing) {
        if missing {
            *value = 0.0;
        }
    }
    values
}

fn parse(input: &str) -> Option<Spaced> {
    parse_in(input, None).map(|(color, _)| color)
}

/// A colour, and whether it is a legacy sRGB one (hex, named, `rgb()`,
/// `hsl()` or `hwb()` without `from`), which CSS Color 4 section 15.2
/// serializes as `rgb()` and section 12.1 lets gradients interpolate in sRGB.
/// `currentcolor` resolves to `current`, and is not a colour without it; nor
/// is a system colour.
fn parse_in(input: &str, current: Option<Color>) -> Option<(Spaced, bool)> {
    parse_in_with(input, current, true)
}

/// A colour inside another one, where the channels of an `rgb()`, `hsl()` or
/// `hwb()` colour are not rounded to bytes, nor the alpha of the last two, and
/// `none` stays missing (`tests/fidelity/fixtures/color-values-v1`).
fn nested(input: &str, current: Option<Color>) -> Option<Spaced> {
    parse_in_with(input, current, false).map(|(color, _)| color)
}

/// [`parse_in`], except that with `round_legacy` false an `hsl()` or `hwb()`
/// colour stays in its own space, and no channel is rounded to a byte.
fn parse_in_with(
    input: &str,
    current: Option<Color>,
    round_legacy: bool,
) -> Option<(Spaced, bool)> {
    if input.eq_ignore_ascii_case("currentcolor") {
        return current.map(|color| (legacy(color), true));
    }
    if let Some(color) = Some(input)
        .filter(|input| round_legacy || !color_function::has_rounded_channels(input))
        .and_then(crate::property::legacy_srgb_color)
        .or_else(|| current.and_then(|_| crate::system_colors::system_color(input, false)))
    {
        return Some((legacy(color), true));
    }
    let (name, body) = function(input)?;
    let arguments = parts(body);
    if name == "color-mix" {
        return single_precision_mix(body)
            .or_else(|| mix(&arguments, current))
            .map(|color| (color, false));
    }
    if name == "contrast-color" {
        let [color] = arguments.as_slice() else {
            return None;
        };
        return Some((contrasting(nested(color.text, current)?), true));
    }
    let origin = if arguments.first()?.is("from") {
        Some(nested(arguments.get(1)?.text, current)?)
    } else {
        None
    };
    of_function(&name, &arguments, origin, round_legacy)
}

/// A legacy sRGB colour.
fn legacy(color: Color) -> Spaced {
    Spaced {
        space: Space::Srgb,
        values: [color.r, color.g, color.b].map(f64::from),
        alpha: f64::from(color.a),
        missing: [false; 4],
    }
}

/// `contrast-color()` of this colour.
fn contrasting(color: Spaced) -> Spaced {
    // The one with more contrast (WCAG 2.1), white when both have the same.
    let luminance = convert(present(&color), color.space, Space::XyzD65)[1];
    let white = 1.05 / (luminance + 0.05) >= (luminance + 0.05) / 0.05;
    legacy(if white { Color::WHITE } else { Color::BLACK })
}

/// The function of a colour space with these arguments, relative to `origin`
/// after `from`. Like [`contrasting`] and [`mix_of`], this isn't a part of
/// [`parse_in_with`] because that function's stack frame counts for every nested
/// colour.
fn of_function(
    name: &str,
    arguments: &[Part],
    origin: Option<Spaced>,
    round_legacy: bool,
) -> Option<(Spaced, bool)> {
    let relative = origin.is_some();
    let mut rest = &arguments[if relative { 2 } else { 0 }..];
    let space = match name {
        "rgb" | "rgba" => Space::Srgb,
        "hsl" | "hsla" => Space::Hsl,
        "hwb" => Space::Hwb,
        "lab" => Space::Lab,
        "lch" => Space::Lch,
        "oklab" => Space::Oklab,
        "oklch" => Space::Oklch,
        "color" => {
            let space = keyword(rest.first()?.text, &PREDEFINED)?;
            rest = &rest[1..];
            space
        }
        _ => return None,
    };
    // A missing component of the origin is zero, not missing in the result
    // (`tests/fidelity/fixtures/color-values-v1`).
    let origin = origin.map(|origin| {
        let origin = Spaced {
            values: present(&origin),
            missing: [false; 4],
            ..origin
        };
        into(origin, space)
    });
    // `rgb()` counts to 255 and `hsl()` and `hwb()` in hundredths of a percent.
    let eight_bit = matches!(name, "rgb" | "rgba");
    let scale: Triple = match space {
        _ if eight_bit => [255.0; 3],
        Space::Hsl | Space::Hwb => [1.0, 100.0, 100.0],
        _ => [1.0; 3],
    };
    let commas = rest.iter().any(|part| part.is(","));
    let (channels, alpha) = if commas {
        // The legacy syntax: no `none`, and only for the oldest functions.
        if relative || !matches!(name, "rgb" | "rgba" | "hsl" | "hsla") {
            return None;
        }
        let groups = comma_list(rest)?;
        let mut single = groups
            .iter()
            .map(|group| match group {
                [part] if !part.is("none") => Some(*part),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let alpha = (single.len() == 4).then(|| single.pop()).flatten();
        let percent = |part: &Part| part.text.ends_with('%');
        if space == Space::Hsl && !single.iter().skip(1).all(percent)
            || eight_bit && single.iter().any(percent) && !single.iter().all(percent)
        {
            return None;
        }
        (single, alpha)
    } else {
        let slash = rest.iter().position(|part| part.is("/"));
        let alpha = match slash {
            Some(slash) => match &rest[slash + 1..] {
                [alpha] => Some(*alpha),
                _ => return None,
            },
            None => None,
        };
        (rest[..slash.unwrap_or(rest.len())].to_vec(), alpha)
    };
    let [first, second, third] = channels.as_slice() else {
        return None;
    };
    let names = origin.map(|origin| {
        let values = present(&origin);
        let mut names: Vec<(&str, f64, bool)> = space
            .component_names()
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name, values[index] * scale[index], origin.missing[index]))
            .collect();
        names.push(("alpha", origin.alpha, origin.missing[3]));
        names
    });
    let names = names.as_deref().unwrap_or(&[]);
    let mut values = [0.0; 3];
    let mut missing = [false; 4];
    for (index, part) in [first, second, third].into_iter().enumerate() {
        let hue = space.hue() == Some(index);
        match component(part.text, names, hue)? {
            Component::None => missing[index] = true,
            Component::Percent(percent) if !hue => {
                values[index] = percent / 100.0 * space.full()[index];
            }
            Component::Percent(_) => return None,
            Component::Number(number) => values[index] = number / scale[index],
        }
    }
    let alpha = match alpha {
        None => origin.map_or(1.0, |origin| origin.alpha),
        Some(part) => match component(part.text, names, false)? {
            Component::None => {
                missing[3] = true;
                0.0
            }
            Component::Percent(percent) => percent / 100.0,
            Component::Number(number) => number,
        },
    }
    .clamp(0.0, 1.0);
    // The components' ranges (CSS Color 4, sections 5 to 9).
    match space {
        Space::Lab | Space::Lch => values[0] = values[0].clamp(0.0, 100.0),
        Space::Oklab | Space::Oklch => values[0] = values[0].clamp(0.0, 1.0),
        // These only without `from` (`tests/fidelity/fixtures/color-values-v1`).
        Space::Hsl if !relative => values[1] = values[1].max(0.0),
        Space::Hwb if !relative => {
            values[1] = values[1].max(0.0);
            values[2] = values[2].max(0.0);
        }
        _ => {}
    }
    if matches!(space, Space::Lch | Space::Oklch) {
        values[1] = values[1].max(0.0);
    }
    if let Some(hue) = space.hue() {
        // In single precision the largest is 360, also in the computed value.
        values[hue] = f64::from(values[hue].rem_euclid(360.0) as f32);
    }
    let color = Spaced {
        space,
        values,
        alpha,
        missing,
    };
    if relative || !(eight_bit || matches!(space, Space::Hsl | Space::Hwb)) {
        // A relative colour of the old functions is an sRGB one.
        let color = if round_legacy && matches!(space, Space::Hsl | Space::Hwb) {
            into(color, Space::Srgb)
        } else {
            color
        };
        return Some((color, false));
    }
    if !round_legacy && !eight_bit {
        return Some((color, true));
    }
    let alpha = (alpha * 255.0).round() / 255.0;
    if !round_legacy {
        let values = values.map(|value| value.clamp(0.0, 1.0));
        let color = Spaced {
            values,
            alpha,
            ..color
        };
        return Some((color, true));
    }
    // A colour of the old functions has 8-bit channels.
    let [r, g, b] = convert(present(&color), space, Space::Srgb)
        .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
    let color = Color::from_rgba8(r, g, b, 255);
    Some((
        Spaced {
            alpha,
            ..legacy(color)
        },
        true,
    ))
}

enum Component {
    None,
    Number(f64),
    Percent(f64),
}

/// A `color-mix()` that [`color_function`] resolves, step by step in single
/// precision as Chromium does.
fn single_precision_mix(body: &str) -> Option<Spaced> {
    let (space, values, alpha, missing) = color_function::color_mix(body)?;
    let space = match space {
        "oklab" => Space::Oklab,
        "oklch" => Space::Oklch,
        _ => Space::Srgb,
    };
    Some(Spaced {
        space,
        values: values.map(f64::from),
        alpha: f64::from(alpha),
        missing,
    })
}

/// A number; one too large for single precision is the largest there is.
fn number(text: &str) -> Option<f32> {
    let clamp = |value: f64| value.clamp(f32::MIN.into(), f32::MAX.into()) as f32;
    crate::literals_box::number(text).or_else(|| crate::hsl_color::css_number(text).map(clamp))
}

/// `none`, a number, a percentage or an angle; a component's name and a
/// calculation with names in a relative colour.
fn component(text: &str, names: &[(&str, f64, bool)], hue: bool) -> Option<Component> {
    if text.eq_ignore_ascii_case("none") {
        return Some(Component::None);
    }
    if let Some((_, value, missing)) = names
        .iter()
        .find(|(name, ..)| text.eq_ignore_ascii_case(name))
    {
        return Some(if *missing {
            Component::None
        } else {
            Component::Number(*value)
        });
    }
    if function(text).is_some() {
        let text = with_names(text, names);
        let values = crate::css_tokens::component_values(&text);
        let [crate::css_tokens::ComponentValue::Function(name, arguments)] = values.as_slice()
        else {
            return None;
        };
        if !crate::css_math::is_math_function(name) {
            return None;
        }
        let value = crate::css_math::evaluate(name, arguments)?.to_css(false);
        return component(&value, &[], hue);
    }
    if let Some(percent) = text.strip_suffix('%') {
        return number(percent).map(|percent| Component::Percent(f64::from(percent)));
    }
    if hue {
        // In double precision until it is brought into one turn.
        if let Some(degrees) = crate::hsl_color::css_number(text) {
            return Some(Component::Number(degrees));
        }
        if let Some(degrees) = angle(text) {
            return Some(Component::Number(f64::from(degrees)));
        }
    }
    number(text).map(|number| Component::Number(f64::from(number)))
}

/// `text` with the components' values in place of their names.
fn with_names(text: &str, names: &[(&str, f64, bool)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (token, span) in crate::css_tokens::tokenize_spans(text) {
        let crate::css_tokens::Token::Ident(ident) = token else {
            continue;
        };
        if let Some((_, value, _)) = names
            .iter()
            .find(|(name, ..)| ident.eq_ignore_ascii_case(name))
        {
            out.push_str(&text[copied..span.start]);
            out.push_str(&format!("{value}"));
            copied = span.end;
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HuePath {
    Shorter,
    Longer,
    Increasing,
    Decreasing,
}

/// `color-mix( [ in <space> <hue-method>? , ]? <color> && <percentage>? ,
/// <color> && <percentage>? )`
fn mix(arguments: &[Part], current: Option<Color>) -> Option<Spaced> {
    let groups = comma_list(arguments)?;
    let (method, first, second) = match groups.as_slice() {
        [method, first, second] => (Some(*method), *first, *second),
        // OKLab is the default (CSS Color 5, section 3).
        [first, second] => (None, *first, *second),
        _ => return None,
    };
    let (space, path) = match method {
        None => (Space::Oklab, HuePath::Shorter),
        Some([keyword_in, space, rest @ ..]) if keyword_in.is("in") => {
            let space = keyword(
                space.text,
                &[
                    ("hsl", Space::Hsl),
                    ("hwb", Space::Hwb),
                    ("lab", Space::Lab),
                    ("lch", Space::Lch),
                    ("oklab", Space::Oklab),
                    ("oklch", Space::Oklch),
                ],
            )
            .or_else(|| keyword(space.text, &PREDEFINED))?;
            let path = match rest {
                [] => HuePath::Shorter,
                [path, hue] if hue.is("hue") && space.hue().is_some() => keyword(
                    path.text,
                    &[
                        ("shorter", HuePath::Shorter),
                        ("longer", HuePath::Longer),
                        ("increasing", HuePath::Increasing),
                        ("decreasing", HuePath::Decreasing),
                    ],
                )?,
                _ => return None,
            };
            (space, path)
        }
        Some(_) => return None,
    };
    let first = operand(first, current)?;
    let second = operand(second, current)?;
    mix_of(first, second, space, path)
}

/// The mix of two colours with their percentages.
fn mix_of(
    (first, one): (Spaced, Option<f64>),
    (second, two): (Spaced, Option<f64>),
    space: Space,
    path: HuePath,
) -> Option<Spaced> {
    // Missing percentages complete the other (CSS Color 5, section 3.2).
    let (one, two) = match (one, two) {
        (None, None) => (0.5, 0.5),
        (Some(one), None) => (one, 1.0 - one),
        (None, Some(two)) => (1.0 - two, two),
        (Some(one), Some(two)) => (one, two),
    };
    let sum = one + two;
    if sum <= 0.0 {
        return None;
    }
    let mut mixed = interpolate(
        without_powerless_hue(first, space),
        without_powerless_hue(second, space),
        two / sum,
        path,
    );
    mixed.alpha *= sum.min(1.0);
    // Mixing in the old functions' spaces gives an sRGB colour.
    Some(if matches!(space, Space::Hsl | Space::Hwb) {
        into(mixed, Space::Srgb)
    } else {
        mixed
    })
}

fn operand(parts: &[Part], current: Option<Color>) -> Option<(Spaced, Option<f64>)> {
    let percentage = |part: &Part| match component(part.text, &[], false)? {
        Component::Percent(value) => (0.0..=100.0).contains(&value).then_some(value / 100.0),
        _ => None,
    };
    match parts {
        [color] => Some((nested(color.text, current)?, None)),
        [first, second] => match percentage(first) {
            Some(share) => Some((nested(second.text, current)?, Some(share))),
            None => Some((nested(first.text, current)?, Some(percentage(second)?))),
        },
        _ => None,
    }
}

/// Section 12 of CSS Color 4: fill in missing components, fix the hues,
/// multiply by alpha, interpolate.
fn interpolate(mut from: Spaced, mut to: Spaced, progress: f64, path: HuePath) -> Spaced {
    let mut missing = [false; 4];
    for index in 0..4 {
        match (from.missing[index], to.missing[index]) {
            (true, true) => missing[index] = true,
            (true, false) if index == 3 => from.alpha = to.alpha,
            (false, true) if index == 3 => to.alpha = from.alpha,
            (true, false) => from.values[index] = to.values[index],
            (false, true) => to.values[index] = from.values[index],
            _ => {}
        }
    }
    let hue = from.space.hue();
    if let Some(hue) = hue {
        let (start, end) = (&mut from.values[hue], &mut to.values[hue]);
        let difference = *end - *start;
        match path {
            HuePath::Shorter if difference > 180.0 => *start += 360.0,
            HuePath::Shorter if difference < -180.0 => *end += 360.0,
            HuePath::Longer if (0.0..180.0).contains(&difference) && difference > 0.0 => {
                *start += 360.0;
            }
            HuePath::Longer if difference > -180.0 && difference <= 0.0 => *end += 360.0,
            HuePath::Increasing if difference < 0.0 => *end += 360.0,
            HuePath::Decreasing if difference > 0.0 => *start += 360.0,
            _ => {}
        }
    }
    let alpha = if missing[3] {
        1.0
    } else {
        from.alpha + (to.alpha - from.alpha) * progress
    };
    let values = std::array::from_fn(|index| {
        if hue == Some(index) {
            let value = from.values[index] + (to.values[index] - from.values[index]) * progress;
            return turn(value);
        }
        let (start_alpha, end_alpha) = if missing[3] {
            (1.0, 1.0)
        } else {
            (from.alpha, to.alpha)
        };
        let start = from.values[index] * start_alpha;
        let end = to.values[index] * end_alpha;
        let value = start + (end - start) * progress;
        if alpha == 0.0 {
            value
        } else {
            value / alpha
        }
    });
    Spaced {
        space: from.space,
        values,
        alpha: if missing[3] { 0.0 } else { alpha },
        missing,
    }
}

/// [`into`] for mixing, where a hue that a converted colour hardly has counts
/// as missing. In a relative colour Chromium 147 keeps it. In `lch()` and
/// `oklch()` its limit lies between the chromas 0.0199 and 0.0201; only a grey
/// has no hue in `hsl()` and `hwb()` (`tests/fidelity/fixtures/color-values-v1`).
fn without_powerless_hue(color: Spaced, space: Space) -> Spaced {
    let mut converted = into(color, space);
    let values = converted.values;
    let powerless = color.space != space
        && match space {
            Space::Hsl => values[1] == 0.0,
            Space::Hwb => values[1] + values[2] >= 1.0 - 1e-9,
            Space::Lch | Space::Oklch => values[1] <= 0.02,
            _ => false,
        };
    if let (true, Some(hue)) = (powerless, space.hue()) {
        converted.missing[hue] = true;
    }
    converted
}

/// A hue in [0, 360), in single precision too.
fn turn(hue: f64) -> f64 {
    let hue = hue.rem_euclid(360.0);
    if hue as f32 >= 360.0 {
        0.0
    } else {
        hue
    }
}

/// The colour in another space, with the components that mean the same kept
/// missing.
fn into(color: Spaced, space: Space) -> Spaced {
    if color.space == space {
        return color;
    }
    let values = convert(present(&color), color.space, space);
    let mut missing = [false, false, false, color.missing[3]];
    // Analogous components (CSS Color 4, section 12.2).
    let kind = |space: Space| match space {
        Space::Hsl => ["hue", "colorfulness", "lightness"],
        Space::Hwb => ["hue", "", ""],
        Space::Lab | Space::Oklab => ["lightness", "a", "b"],
        Space::Lch | Space::Oklch => ["lightness", "colorfulness", "hue"],
        Space::XyzD50 | Space::XyzD65 => ["red", "green", "blue"],
        _ => ["red", "green", "blue"],
    };
    let (from, mut to) = (kind(color.space), kind(space));
    if space == Space::Hwb && color.space != Space::Hsl {
        // Chromium 147 carries a missing hue to `hwb()` from `hsl()` only
        // (`tests/fidelity/fixtures/color-values-v1`).
        to = [""; 3];
    }
    for (index, name) in from.iter().enumerate() {
        if color.missing[index] && !name.is_empty() {
            for (target, other) in to.iter().enumerate() {
                missing[target] |= name == other;
            }
        }
    }
    Spaced {
        space,
        values,
        alpha: color.alpha,
        missing,
    }
}

fn convert(values: Triple, from: Space, to: Space) -> Triple {
    if from == to {
        return values;
    }
    // The spaces on sRGB meet there, without a rounding trip through XYZ.
    let on_srgb = |space| {
        matches!(
            space,
            Space::Srgb | Space::SrgbLinear | Space::Hsl | Space::Hwb
        )
    };
    if on_srgb(from) && on_srgb(to) {
        return from_srgb(to_srgb(values, from), to);
    }
    match (from, to) {
        (Space::Lab, Space::Lch) | (Space::Oklab, Space::Oklch) => return polar(values),
        (Space::Lch, Space::Lab) | (Space::Oklch, Space::Oklab) => return rectangular(values),
        _ => {}
    }
    from_d50(to_d50(values, from), to)
}

/// Chromium 147 has 2.2 for `a98-rgb`, where CSS Color 4 has
/// 563/256 (`tests/fidelity/fixtures/color-values-v1`).
const A98_GAMMA: f64 = 2.2;

/// XYZ with a D50 white, where the spaces meet: Chromium converts through it,
/// with the constants of [`color_function`] for sRGB and OKLab.
fn to_d50(values: Triple, from: Space) -> Triple {
    let matrices = &*MATRICES;
    let adapted = |xyz| apply(&matrices.d50.0, xyz);
    match from {
        Space::Srgb | Space::SrgbLinear | Space::Hsl | Space::Hwb => {
            single(color_function::srgb_to_xyz_d50, to_srgb(values, from))
        }
        Space::DisplayP3 => adapted(apply(&matrices.p3.0, values.map(linear_from_srgb))),
        Space::A98Rgb => apply(&matrices.a98.0, values.map(|v| power(v, A98_GAMMA))),
        Space::ProphotoRgb => apply(
            &matrices.prophoto.0,
            values.map(|v| power(v, PROPHOTO_GAMMA)),
        ),
        Space::Rec2020 => adapted(apply(&matrices.rec2020.0, values.map(linear_from_rec2020))),
        Space::XyzD65 => adapted(values),
        Space::XyzD50 => values,
        Space::Lab => xyz_from_lab(values),
        Space::Lch => xyz_from_lab(rectangular(values)),
        Space::Oklab => single(color_function::oklab_to_xyz_d50, values),
        Space::Oklch => single(color_function::oklab_to_xyz_d50, rectangular(values)),
    }
}

fn from_d50(xyz: Triple, to: Space) -> Triple {
    let matrices = &*MATRICES;
    let d65 = || apply(&matrices.d50.1, xyz);
    match to {
        Space::Srgb | Space::SrgbLinear | Space::Hsl | Space::Hwb => {
            from_srgb(single(color_function::xyz_d50_to_srgb, xyz), to)
        }
        Space::DisplayP3 => apply(&matrices.p3.1, d65()).map(srgb_from_linear),
        Space::A98Rgb => apply(&matrices.a98.1, xyz).map(|v| power(v, 1.0 / A98_GAMMA)),
        Space::ProphotoRgb => {
            apply(&matrices.prophoto.1, xyz).map(|v| power(v, 1.0 / PROPHOTO_GAMMA))
        }
        Space::Rec2020 => apply(&matrices.rec2020.1, d65()).map(rec2020_from_linear),
        Space::XyzD65 => d65(),
        Space::XyzD50 => xyz,
        Space::Lab => lab_from_xyz(xyz),
        Space::Lch => polar(lab_from_xyz(xyz)),
        Space::Oklab => single(color_function::xyz_d50_to_oklab, xyz),
        Space::Oklch => polar(single(color_function::xyz_d50_to_oklab, xyz)),
    }
}

fn single(convert: fn([f32; 3]) -> [f32; 3], values: Triple) -> Triple {
    convert(values.map(|value| value as f32)).map(f64::from)
}

fn to_srgb(values: Triple, from: Space) -> Triple {
    match from {
        Space::SrgbLinear => values.map(srgb_from_linear),
        Space::Hsl => srgb_from_hsl(values),
        Space::Hwb => {
            let [hue, white, black] = values;
            if white + black >= 1.0 {
                return [white / (white + black); 3];
            }
            srgb_from_hsl([hue, 1.0, 0.5]).map(|channel| channel * (1.0 - white - black) + white)
        }
        _ => values,
    }
}

fn from_srgb(rgb: Triple, to: Space) -> Triple {
    match to {
        Space::SrgbLinear => rgb.map(linear_from_srgb),
        Space::Hsl => hsl_from_srgb(rgb),
        Space::Hwb => {
            let low = rgb.into_iter().fold(f64::INFINITY, f64::min);
            let high = rgb.into_iter().fold(f64::NEG_INFINITY, f64::max);
            // Without the half turn of an `hsl()` hue far outside the gamut
            // (`tests/fidelity/fixtures/color-values-v1`).
            let [hue, ..] = hue_and_range(rgb);
            [hue, low, 1.0 - high]
        }
        _ => rgb,
    }
}

fn srgb_from_hsl([hue, saturation, lightness]: Triple) -> Triple {
    [0.0, 8.0, 4.0].map(|n: f64| {
        let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
        let a = saturation * lightness.min(1.0 - lightness);
        lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

/// The hue in degrees, and the largest less the smallest channel.
fn hue_and_range([red, green, blue]: Triple) -> [f64; 2] {
    let high = red.max(green).max(blue);
    let range = high - red.min(green).min(blue);
    if range == 0.0 {
        return [0.0, 0.0];
    }
    let sextant = if high == red {
        (green - blue) / range + if green < blue { 6.0 } else { 0.0 }
    } else if high == green {
        (blue - red) / range + 2.0
    } else {
        (red - green) / range + 4.0
    };
    [60.0 * sextant, range]
}

fn hsl_from_srgb([red, green, blue]: Triple) -> Triple {
    let high = red.max(green).max(blue);
    let low = red.min(green).min(blue);
    let lightness = (low + high) / 2.0;
    let range = high - low;
    if range == 0.0 {
        return [0.0, 0.0, lightness];
    }
    let mut saturation = if lightness == 0.0 || lightness == 1.0 {
        0.0
    } else {
        (high - lightness) / lightness.min(1.0 - lightness)
    };
    let [mut hue, _] = hue_and_range([red, green, blue]);
    // A colour far outside the gamut has a negative saturation.
    if saturation < 0.0 {
        hue += 180.0;
        saturation = -saturation;
    }
    [hue.rem_euclid(360.0), saturation, lightness]
}

/// The power of the magnitude, with the sign kept.
fn power(value: f64, exponent: f64) -> f64 {
    value.abs().powf(exponent).copysign(value)
}

fn linear_from_srgb(value: f64) -> f64 {
    if value.abs() <= 0.04045 {
        value / 12.92
    } else {
        ((value.abs() + 0.055) / 1.055).powf(2.4).copysign(value)
    }
}

fn srgb_from_linear(value: f64) -> f64 {
    if value.abs() > 0.003_130_8 {
        (1.055 * value.abs().powf(1.0 / 2.4) - 0.055).copysign(value)
    } else {
        12.92 * value
    }
}

/// Chromium 147 has no straight part near zero, where CSS Color 4
/// has one below 1/512 (`tests/fidelity/fixtures/color-values-v1`).
const PROPHOTO_GAMMA: f64 = 1.8;

const REC2020: (f64, f64) = (1.099_296_826_809_44, 0.018_053_968_510_807);

fn linear_from_rec2020(value: f64) -> f64 {
    let (alpha, beta) = REC2020;
    if value.abs() < beta * 4.5 {
        value / 4.5
    } else {
        ((value.abs() + alpha - 1.0) / alpha)
            .powf(1.0 / 0.45)
            .copysign(value)
    }
}

fn rec2020_from_linear(value: f64) -> f64 {
    let (alpha, beta) = REC2020;
    if value.abs() > beta {
        (alpha * value.abs().powf(0.45) - (alpha - 1.0)).copysign(value)
    } else {
        4.5 * value
    }
}

/// The D50 white of `lab()`: with these four digits every mixed colour of
/// `everyday-css-v1` comes out as Chromium's.
const D50: Triple = [0.9642, 1.0, 0.8251];
const LAB_EPSILON: f64 = 216.0 / 24389.0;
const LAB_KAPPA: f64 = 24389.0 / 27.0;

fn lab_from_xyz(xyz: Triple) -> Triple {
    let [x, y, z] = std::array::from_fn(|index| {
        let value = xyz[index] / D50[index];
        if value > LAB_EPSILON {
            value.cbrt()
        } else {
            (LAB_KAPPA * value + 16.0) / 116.0
        }
    });
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn xyz_from_lab([lightness, a, b]: Triple) -> Triple {
    let y = (lightness + 16.0) / 116.0;
    let x = a / 500.0 + y;
    let z = y - b / 200.0;
    let cube = |value: f64| {
        if value.powi(3) > LAB_EPSILON {
            value.powi(3)
        } else {
            (116.0 * value - 16.0) / LAB_KAPPA
        }
    };
    let y = if lightness > LAB_KAPPA * LAB_EPSILON {
        y.powi(3)
    } else {
        lightness / LAB_KAPPA
    };
    [cube(x) * D50[0], y * D50[1], cube(z) * D50[2]]
}

fn polar([lightness, a, b]: Triple) -> Triple {
    [
        lightness,
        a.hypot(b),
        b.atan2(a).to_degrees().rem_euclid(360.0),
    ]
}

fn rectangular([lightness, chroma, hue]: Triple) -> Triple {
    let (sin, cos) = hue.to_radians().sin_cos();
    [lightness, chroma * cos, chroma * sin]
}

/// Each matrix and its inverse.
struct Matrices {
    p3: (Matrix, Matrix),
    /// To XYZ with a D50 white, like the next one.
    a98: (Matrix, Matrix),
    prophoto: (Matrix, Matrix),
    rec2020: (Matrix, Matrix),
    /// From a D65 white to a D50 one.
    d50: (Matrix, Matrix),
}

static MATRICES: LazyLock<Matrices> = LazyLock::new(|| {
    let both = |matrix: Matrix| (matrix, inverse(&matrix));
    Matrices {
        p3: both([
            [
                608311.0 / 1250200.0,
                189793.0 / 714400.0,
                198249.0 / 1000160.0,
            ],
            [
                35783.0 / 156275.0,
                247089.0 / 357200.0,
                198249.0 / 2500400.0,
            ],
            [0.0, 32229.0 / 714400.0, 5220557.0 / 5000800.0],
        ]),
        // The three primaries as Chromium 147 converts them, all of them whole
        // parts of 65536 (`tests/fidelity/fixtures/color-values-v1`).
        a98: both(
            [
                [39960.0, 13453.0, 9777.0],
                [20389.0, 41004.0, 4143.0],
                [1276.0, 3989.0, 48796.0],
            ]
            .map(|row| row.map(|part| part / 65536.0)),
        ),
        prophoto: both([
            [
                0.797_766_644_900_642_3,
                0.135_181_297_400_533_08,
                0.031_347_734_128_392_2,
            ],
            [
                0.288_074_828_819_401_3,
                0.711_835_234_241_873,
                0.000_089_936_938_725_64,
            ],
            [0.0, 0.0, 0.825_104_602_510_460_2],
        ]),
        rec2020: both([
            [
                63426534.0 / 99577255.0,
                20160776.0 / 139408157.0,
                47086771.0 / 278816314.0,
            ],
            [
                26158966.0 / 99577255.0,
                472592308.0 / 697040785.0,
                8267143.0 / 139408157.0,
            ],
            [0.0, 19567812.0 / 697040785.0, 295819943.0 / 278816314.0],
        ]),
        d50: both(color_function::adapt_to_xyz_d50(0.3127, 0.3290).map(|row| row.map(f64::from))),
    }
});

fn apply(matrix: &Matrix, vector: Triple) -> Triple {
    matrix.map(|row| row[0] * vector[0] + row[1] * vector[1] + row[2] * vector[2])
}

/// The inverse by the adjugate; none of the matrices here is singular.
fn inverse(m: &Matrix) -> Matrix {
    let minor = |row: usize, column: usize| {
        let (r1, r2) = ((row + 1) % 3, (row + 2) % 3);
        let (c1, c2) = ((column + 1) % 3, (column + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let determinant: f64 = (0..3).map(|column| m[0][column] * minor(0, column)).sum();
    std::array::from_fn(|row| std::array::from_fn(|column| minor(column, row) / determinant))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chromium's computed value of each colour (`everyday-css-v1`), to the
    /// six digits its text has.
    #[test]
    fn colors_are_the_ones_chromium_computes() {
        for (text, space, expected) in [
            (
                "color-mix(in lab, red, blue)",
                Space::Lab,
                [41.9277, 74.5607, -21.0676],
            ),
            (
                "color-mix(in lch, red, blue)",
                Space::Lch,
                [41.9277, 119.034, 351.112],
            ),
            (
                "color-mix(in xyz, red, blue)",
                Space::XyzD65,
                [0.296439, 0.142411, 0.484861],
            ),
            (
                "color-mix(red, blue)",
                Space::Oklab,
                [0.539974, 0.0962086, -0.0928316],
            ),
            (
                "oklch(from red l c h / 0.5)",
                Space::Oklch,
                [0.627966, 0.257704, 29.2346],
            ),
            ("color-mix(in hsl, red, blue)", Space::Srgb, [1.0, 0.0, 1.0]),
            (
                "hsl(from red h s calc(l * 0.5))",
                Space::Srgb,
                [0.5, 0.0, 0.0],
            ),
        ] {
            let color = parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(color.space, space, "{text}");
            for (value, expected) in color.values.into_iter().zip(expected) {
                assert!(
                    (value - expected).abs() <= 1e-5 * expected.abs().max(1.0),
                    "{text}: {:?}",
                    color.values
                );
            }
        }
    }

    #[test]
    fn every_space_comes_back_to_the_same_color() {
        let color = [0.2, 0.5, 0.9];
        for space in [
            Space::SrgbLinear,
            Space::DisplayP3,
            Space::A98Rgb,
            Space::ProphotoRgb,
            Space::Rec2020,
            Space::XyzD50,
            Space::XyzD65,
            Space::Hsl,
            Space::Hwb,
            Space::Lab,
            Space::Lch,
            Space::Oklab,
            Space::Oklch,
        ] {
            let back = convert(convert(color, Space::Srgb, space), space, Space::Srgb);
            for (value, expected) in back.into_iter().zip(color) {
                assert!((value - expected).abs() < 1e-5, "{space:?}: {back:?}");
            }
        }
    }

    #[test]
    fn old_functions_have_eight_bit_channels() {
        for (text, expected) in [
            ("hsl(0.5turn 50% 50%)", (64, 191, 191)),
            ("hsl(120 50 50)", (64, 191, 64)),
            ("hwb(120 10% 20%)", (26, 204, 26)),
            ("hwb(0 60% 60%)", (128, 128, 128)),
            ("rgb(50% 20 30)", (128, 20, 30)),
            ("rgb(1e2 20 30)", (100, 20, 30)),
            ("contrast-color(red)", (0, 0, 0)),
        ] {
            let (r, g, b) = expected;
            assert_eq!(color(text), Some(Color::from_rgba8(r, g, b, 255)), "{text}");
        }
        for text in ["hsl(120, 50, 50)", "rgb(1 2)", "hsl(none, 50%, 50%)", "foo"] {
            assert_eq!(color(text), None, "{text}");
        }
    }

    /// The serializations that WPT
    /// `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.colormix.html`,
    /// `2d.fillStyle.colormix.currentcolor.html`,
    /// `2d.fillStyle.relativecolor.html` and
    /// `2d.fillStyle.relativecolor.currentcolor.html` expect, and the legacy
    /// colours that stay legacy. The `xyz` and `oklch` cases are our own.
    #[test]
    fn colours_keep_their_space() {
        let magenta = Some(Color::from_rgba8(255, 0, 255, 255));
        for (text, current, expected) in [
            (
                "color-mix(in srgb, red, blue)",
                None,
                "color(srgb 0.5 0 0.5)",
            ),
            (
                "color-mix(in srgb, red, color(srgb 1 0 0))",
                None,
                "color(srgb 1 0 0)",
            ),
            (
                "color-mix(in srgb, black, currentcolor)",
                magenta,
                "color(srgb 0.5 0 0.5)",
            ),
            ("rgb(from red g r b)", None, "color(srgb 0 1 0)"),
            (
                "color(from color(srgb 0.25 0.5 0.75 / 0.5) srgb r g b / alpha)",
                None,
                "color(srgb 0.25 0.5 0.75 / 0.5)",
            ),
            ("rgb(from currentcolor g r b)", magenta, "color(srgb 0 1 1)"),
            ("color(xyz 0.25 none 1)", None, "color(xyz-d65 0.25 none 1)"),
            ("oklch(0.5 0.1 30 / 25%)", None, "oklch(0.5 0.1 30 / 0.25)"),
        ] {
            let color = parse_css_color_in_space(text, current).unwrap_or_else(|| panic!("{text}"));
            assert!(!color.is_legacy(), "{text}");
            assert_eq!(color.to_css().as_deref(), Some(expected), "{text}");
        }
        let mixed = parse_css_color_in_space("color-mix(in srgb, black, currentcolor)", magenta)
            .expect("a colour");
        assert_eq!(mixed.color(), Color::from_rgba_f32(0.5, 0.0, 0.5, 1.0));
        for text in [
            "#f00",
            "red",
            "rgb(0 255 0 / 0.5)",
            "hsl(120 100% 50%)",
            "hwb(0 0% 0%)",
        ] {
            let color = parse_css_color_in_space(text, None).unwrap_or_else(|| panic!("{text}"));
            assert!(color.is_legacy(), "{text}");
            assert_eq!(color.to_css(), None, "{text}");
            assert_eq!(Some(color.color()), crate::parse_css_color(text), "{text}");
        }
        assert_eq!(
            parse_css_color_in_space("currentcolor", magenta).map(|color| color.color()),
            magenta
        );
        for text in ["currentcolor", "color-mix(in srgb, black, currentcolor)"] {
            assert_eq!(parse_css_color_in_space(text, None), None, "{text}");
        }
    }

    #[test]
    fn numbers_have_six_significant_digits() {
        for (value, expected) in [
            (0.5, "0.5"),
            (41.927_74, "41.9277"),
            (119.034_2, "119.034"),
            (-0.0, "0"),
            (0.1, "0.1"),
            (999_999.4, "999999"),
            (999_999.5, "1.00000e+6"),
            (-1_234_567.0, "-1.23457e+6"),
            (9.999_996e-7, "0.000001"),
            (1.234_567e-6, "0.00000123457"),
            (1e-7, "1.00000e-7"),
            (1e39, "3.40282e+38"),
        ] {
            assert_eq!(css_number(value), expected, "{value}");
        }
    }
}

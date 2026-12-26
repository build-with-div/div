//! `hsl()` / `hsla()` colours and the CSS `<number>` token grammar that the
//! fixed `rgb()` / `rgba()` path shares.
//!
//! Written from CSS Color 4, section 7 "HSL Colors" (legacy and modern
//! syntax, hue angles, clamping of negative saturation and of alpha) and
//! CSS Syntax 3 (number tokens, and functions closed by the end of input).
//! Relative colours and `calc()` are not handled here.

use crate::Color;

/// The body of `name(...)` when `name` is one of `names` (ASCII
/// case-insensitive). A missing final `)` is accepted: the CSS tokenizer
/// closes a function that is still open at the end of the input. Nested
/// parentheses are not part of the grammars that use this helper.
pub(crate) fn function_body<'a>(input: &'a str, names: &[&str]) -> Option<&'a str> {
    let (name, body) = input.split_once('(')?;
    if !names.iter().any(|known| name.eq_ignore_ascii_case(known)) {
        return None;
    }
    match body.strip_suffix(')') {
        Some(body) => Some(body),
        None => (!body.contains(')')).then_some(body),
    }
}

/// A CSS `<number>` token: an optional sign, digits with an optional
/// fraction (or a fraction alone) and an optional exponent. A value too
/// large for a double becomes the largest finite double of that sign, as
/// CSS Values 4 asks for values outside the supported range.
pub(crate) fn css_number(input: &str) -> Option<f64> {
    let bytes = input.as_bytes();
    let mut index = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |index: &mut usize| {
        let start = *index;
        while bytes.get(*index).is_some_and(u8::is_ascii_digit) {
            *index += 1;
        }
        *index - start
    };
    let whole = digits(&mut index);
    let mut fraction = 0;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        fraction = digits(&mut index);
        if fraction == 0 {
            return None;
        }
    }
    if whole == 0 && fraction == 0 {
        return None;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(bytes.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        if digits(&mut index) == 0 {
            return None;
        }
    }
    if index != bytes.len() {
        return None;
    }
    let value = input.parse::<f64>().ok()?;
    Some(if value.is_infinite() {
        f64::MAX.copysign(value)
    } else {
        value
    })
}

/// A `<percentage>` token's number, or `None`.
fn percentage(token: &str) -> Option<f64> {
    css_number(token.strip_suffix('%')?)
}

/// `<hue>`: a number (degrees) or an angle, as degrees in [0, 360).
fn hue(token: &str) -> Option<f64> {
    let lower = token.to_ascii_lowercase();
    let degrees = if let Some(number) = lower.strip_suffix("deg") {
        css_number(number)?
    } else if let Some(number) = lower.strip_suffix("grad") {
        css_number(number)? * 360.0 / 400.0
    } else if let Some(number) = lower.strip_suffix("rad") {
        css_number(number)?.to_degrees()
    } else if let Some(number) = lower.strip_suffix("turn") {
        css_number(number)? * 360.0
    } else {
        css_number(&lower)?
    };
    let wrapped = degrees.rem_euclid(360.0);
    wrapped.is_finite().then_some(wrapped)
}

/// `<alpha-value>`: a number or a percentage, clamped to [0, 1].
fn alpha(token: &str) -> Option<f64> {
    let value = match percentage(token) {
        Some(percent) => percent / 100.0,
        None => css_number(token)?,
    };
    Some(value.clamp(0.0, 1.0))
}

/// Parses `hsl()` / `hsla()` (both names take both syntaxes) into the sRGB
/// colour it denotes. Returns `None` for any other input.
///
/// Legacy syntax: `hsl(<hue>, <percentage>, <percentage>[, <alpha-value>])`.
/// Modern syntax: `hsl(<hue>|none <percentage>|<number>|none
/// <percentage>|<number>|none [/ <alpha-value>|none])`; `none` resolves to 0.
pub(crate) fn hsl_color(input: &str) -> Option<Color> {
    let body = function_body(input.trim(), &["hsl", "hsla"])?;
    let (h, s, l, a) = if body.contains(',') {
        legacy_components(body)?
    } else {
        modern_components(body)?
    };
    let [r, g, b] = hsl_to_srgb(h, s.max(0.0) / 100.0, l / 100.0);
    // An sRGB colour of these names has 8 bits a channel
    // (`everyday-css-v1`: `hsl(120, 100%, 25%)` computes to 128/255).
    let byte = |value: f64| ((value.clamp(0.0, 1.0) * 255.0).round() / 255.0) as f32;
    Some(Color::from_rgba_f32(byte(r), byte(g), byte(b), byte(a)))
}

/// Hue in degrees, saturation and lightness in percent, and alpha.
type HslComponents = (f64, f64, f64, f64);

fn legacy_components(body: &str) -> Option<HslComponents> {
    let values: Vec<&str> = body.split(',').map(str::trim).collect();
    let alpha_value = match values.as_slice() {
        [_, _, _] => 1.0,
        [_, _, _, a] => alpha(a)?,
        _ => return None,
    };
    Some((
        hue(values[0])?,
        percentage(values[1])?,
        percentage(values[2])?,
        alpha_value,
    ))
}

fn modern_components(body: &str) -> Option<HslComponents> {
    let (channels, alpha_part) = match body.split_once('/') {
        Some((channels, alpha_part)) => (channels, Some(alpha_part)),
        None => (body, None),
    };
    let channels: Vec<&str> = channels.split_ascii_whitespace().collect();
    let [h, s, l] = channels.as_slice() else {
        return None;
    };
    let is_none = |token: &str| token.eq_ignore_ascii_case("none");
    let number_or_percentage = |token: &str| {
        if is_none(token) {
            Some(0.0)
        } else {
            percentage(token).or_else(|| css_number(token))
        }
    };
    let h = if is_none(h) { 0.0 } else { hue(h)? };
    let s = number_or_percentage(s)?;
    let l = number_or_percentage(l)?;
    let a = match alpha_part {
        None => 1.0,
        Some(part) => {
            let tokens: Vec<&str> = part.split_ascii_whitespace().collect();
            match tokens.as_slice() {
                [token] if is_none(token) => 0.0,
                [token] => alpha(token)?,
                _ => return None,
            }
        }
    };
    Some((h, s, l, a))
}

/// The HSL to sRGB conversion of CSS Color 4: hue in degrees, saturation
/// and lightness as fractions. Each channel is the lightness moved by up to
/// `saturation * min(lightness, 1 - lightness)` along a piecewise-linear
/// function of the hue, offset by 0, 240 and 120 degrees for red, green and
/// blue.
fn hsl_to_srgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let amount = saturation * lightness.min(1.0 - lightness);
    let channel = |offset: f64| {
        let k = (offset + hue / 30.0).rem_euclid(12.0);
        lightness - amount * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [channel(0.0), channel(8.0), channel(4.0)]
}

#[cfg(test)]
mod tests {
    use super::{css_number, hsl_color};
    use crate::{parse_css_color, Color, StyleProperty};

    /// The 8-bit RGBA a canvas `fillRect` over a transparent canvas stores
    /// for a straight-alpha colour (round to nearest).
    fn rgba8(color: Color) -> [u8; 4] {
        [color.r, color.g, color.b, color.a].map(|v| (v * 255.0).round() as u8)
    }

    fn big(digits: usize) -> String {
        format!("1{}", "0".repeat(digits))
    }

    /// Strings and expected pixels from WPT
    /// `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.<name>.html`
    /// (web-platform-tests as pinned at Chromium 09d377d9), for these names:
    /// `css-color-4-hsl-1` to `-9`, `hsl-1` to `-6`,
    /// `hsl-clamp-negative-saturation`, `hsla-clamp-negative-saturation`,
    /// `hsla-1`, `hsla-2`, `hsla-clamp-alpha-1` and `hsla-clamp-alpha-2`.
    #[test]
    fn hsl_canvas_parse_cases_resolve_to_the_expected_pixels() {
        let green = [0, 255, 0, 255];
        let green_51 = [0, 255, 0, 51];
        for (input, expected) in [
            ("hsl(120 100.0% 50.0%)", green),
            ("hsl(120 100.0% 50.0% / 0.2)", green_51),
            ("hsl(120.0, 100.0%, 50.0%, 0.2)", green_51),
            ("hsl(120.0, 100.0%, 50.0%, 20%)", green_51),
            ("hsl(120deg, 100.0%, 50.0%, 0.2)", green_51),
            ("hsl(120deg, 100.0%, 50.0%)", green),
            ("hsl(133.33333333grad, 100.0%, 50.0%)", green),
            ("hsl(2.0943951024rad, 100.0%, 50.0%)", green),
            ("hsl(0.3333333333turn, 100.0%, 50.0%)", green),
            ("hsl(120, 100%, 50%)", green),
            ("hsl( -240 , 100% , 50% )", green),
            ("hsl(360120, 100%, 50%)", green),
            ("hsl(-360240, 100%, 50%)", green),
            ("hsl(120.0, 100.0%, 50.0%)", green),
            ("hsl(+120, +100%, +50%)", green),
            ("hsl(120, -200%, 49.9%)", [127, 127, 127, 255]),
            ("hsla(120, -200%, 49.9%, 1)", [127, 127, 127, 255]),
            ("hsla(120, 100%, 50%, 0.499)", [0, 255, 0, 127]),
            ("hsla( 120.0 , 100.0% , 50.0% , 1 )", green),
            ("hsla(120, 100%, 50%, 2)", green),
            ("hsla(120, 100%, 0%, -2)", [0, 0, 0, 0]),
        ] {
            let color = parse_css_color(input).unwrap_or_else(|| panic!("{input} rejected"));
            assert_eq!(rgba8(color), expected, "{input}");
        }
    }

    /// `rgb()` / `rgba()` cases that need the full number grammar, clamping of
    /// huge values and the end-of-input close, from the same folder's
    /// `2d.fillStyle.parse.<name>.html` pages: `rgb-eof`, `rgba-eof`,
    /// `rgba-solid-3`, `rgba-solid-4`, `rgba-num-1` and `rgb-clamp-3` to `-5`.
    /// The unclosed `hsl(` case is our own.
    #[test]
    fn hsl_suite_rgb_number_grammar_eof_and_huge_values() {
        let huge = big(310);
        let huge_rgb = format!("rgb(-{huge}, {huge}, -{huge})");
        let float_rgb = format!("rgb(-{0}, {0}, -{0})", big(39));
        for input in [
            "rgb(0, 255, 0",
            "rgba(0, 255, 0, 1",
            "rgba(  0  ,  255  ,  0  , +1  )",
            "rgba( -0  ,  255  , +0  ,  1  )",
            "rgb(-2147483649, 4294967298, -18446744073709551619)",
            float_rgb.as_str(),
            huge_rgb.as_str(),
        ] {
            let color = parse_css_color(input).unwrap_or_else(|| panic!("{input} rejected"));
            assert_eq!(rgba8(color), [0, 255, 0, 255], "{input}");
        }
        assert_eq!(
            parse_css_color("rgba(  0  ,  255  ,  0  ,  .499  )").map(rgba8),
            Some([0, 255, 0, 127])
        );
        assert_eq!(
            parse_css_color("hsl(120, 100%, 50%").map(rgba8),
            Some([0, 255, 0, 255])
        );
    }

    /// WPT `css/css-color/parsing/color-computed-hsl.html` and
    /// `color-valid-hsl.html` values: rounding, hue wrap, modern numbers for
    /// saturation and lightness, `none`, and negative saturation.
    #[test]
    fn hsl_css_color_4_computed_values() {
        for (input, expected) in [
            ("hsl(120 30% 50%)", [89, 166, 89, 255]),
            ("hsl(120 30 50)", [89, 166, 89, 255]),
            ("hsl(120 30% 50 / 0.5)", [89, 166, 89, 128]),
            ("hsl(none none none)", [0, 0, 0, 255]),
            ("hsl(none none none / none)", [0, 0, 0, 0]),
            ("hsl(120 none 50%)", [128, 128, 128, 255]),
            ("hsl(120 100% 50% / none)", [0, 255, 0, 0]),
            ("hsl(none 100% 50%)", [255, 0, 0, 255]),
            ("HSL(0, 0%, 0%)", [0, 0, 0, 255]),
            ("hsL(0, 100%, 50%)", [255, 0, 0, 255]),
            ("hsl(60, 100%, 37.5%)", [191, 191, 0, 255]),
            ("hsl(780, 100%, 37.5%)", [191, 191, 0, 255]),
            ("hsl(-300, 100%, 37.5%)", [191, 191, 0, 255]),
            ("hsl(300, 50%, 50%)", [191, 64, 191, 255]),
            ("hsl(30deg, 100%, 100%)", [255, 255, 255, 255]),
            ("hsl(0, 0%, 0%, 0%)", [0, 0, 0, 0]),
            ("hsLA(-300, 100%, 37.5%, 12)", [191, 191, 0, 255]),
            ("hsl(0, 0%, 12.5%)", [32, 32, 32, 255]),
            ("hsl(0, 0%, 62.5%)", [159, 159, 159, 255]),
            ("hsl(0, 12.5%, 12.5%)", [36, 28, 28, 255]),
            ("hsl(0, 12.5%, 50%)", [143, 112, 112, 255]),
            ("hsl(0 -50% 40%)", [102, 102, 102, 255]),
            ("hsl(30 -50 60)", [153, 153, 153, 255]),
            ("HSL(90DEG 50% 50%)", [128, 191, 64, 255]),
        ] {
            let color = parse_css_color(input).unwrap_or_else(|| panic!("{input} rejected"));
            assert_eq!(rgba8(color), expected, "{input}");
        }
    }

    /// WPT `css/css-color/parsing/color-invalid-hsl.html`, plus unit and
    /// syntax-mixing rejections.
    #[test]
    fn hsl_rejects_invalid_forms() {
        for input in [
            "hsl(none, none, none)",
            "hsla(none, none, none, none)",
            "hsl(none, 100%, 50%)",
            "hsla(120, 100%, 50%, none)",
            "hsl(10, 50%, 0)",
            "hsl(50%, 50%, 0%)",
            "hsl(0, 0% 0%)",
            "hsl(0 0%, 0%)",
            "hsl(0, 0%, light)",
            "hsl()",
            "hsl(0)",
            "hsl(0, 0%)",
            "hsl(0 0%)",
            "hsla(0, 0%, 0%, 1, 0%)",
            "hsl(0 0% 0% 1)",
            "hsl(0, 50, 30%)",
            "hsl(0, 50%, 30)",
            "hsl(120, 100%, 50% / 0.5)",
            "hsl(120 100% 50% / 0.5 / 1)",
            "hsl(120 100% 50% /)",
            "hsl(120 100px 50%)",
            "hsl(120, 100deg, 50%)",
            "hsl(120px, 100%, 50%)",
            "hsl(120 deg, 100%, 50%)",
            "hsl(1.e2, 100%, 50%)",
            "hsl(NaN, 100%, 50%)",
            "hsl (120, 100%, 50%)",
            "hsl(120, 100%, 50%))",
            "hsl(120, 100%, 50%) x",
            "hsv(120, 100%, 50%)",
        ] {
            assert_eq!(hsl_color(input), None, "{input}");
            assert_eq!(parse_css_color(input), None, "{input}");
        }
    }

    #[test]
    fn hsl_number_token_grammar() {
        assert_eq!(css_number("+1"), Some(1.0));
        assert_eq!(css_number(".5"), Some(0.5));
        assert_eq!(css_number("1E2"), Some(100.0));
        assert_eq!(css_number("-1e-1"), Some(-0.1));
        assert_eq!(css_number(&format!("-{}", big(310))), Some(-f64::MAX));
        for bad in ["", "+", ".", "1.", "1e", "1e+", "inf", "NaN", "0x1", "1 "] {
            assert_eq!(css_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn hsl_applies_to_the_color_property() {
        assert_eq!(
            crate::parse_literal(StyleProperty::Color, "hsl(120 100% 50%)").unwrap(),
            Color::from_rgba8(0, 255, 0, 255).into()
        );
        assert!(crate::parse_literal(StyleProperty::Color, "hsl(120, 100, 50)").is_err());
    }
}

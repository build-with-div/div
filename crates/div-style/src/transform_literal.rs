//! Bounded native value-literal adapter for the existing owned 2D API.
//!
//! Supported functions are translate/translateX/translateY, scale/scaleX/scaleY,
//! rotate and matrix, in authored order. Arguments use commas; translate keeps
//! native px/percent/font/viewport units; scale accepts numbers or percentages;
//! rotate accepts deg/rad/grad/turn (and unitless zero). Function names/units are
//! ASCII case-insensitive. Math, comments, escapes, skew and 3D textual forms
//! are not accepted. Every existing typed TransformList operation remains usable.
//! This helper is not a CSS stylesheet parser or a browser runtime.

use crate::{LengthValue, Transform2D, TransformList, TransformOperation};

// Keep the same bounded operation count as the existing C owned constructor.
const MAX_OPERATIONS: usize = 4096;

fn css_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}
fn trim(value: &str) -> &str {
    value.trim_matches(css_space)
}

// CSS number tokens, rather than Rust's broader float spellings. The native
// payload is f32; reject non-finite conversions before retaining an operation.
fn numeric(value: &str) -> Option<f64> {
    let bytes = value.as_bytes();
    let mut i = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut digits = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
        // A decimal point requires following digits in a CSS number token.
        if i == start {
            return None;
        }
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    if i != bytes.len() {
        return None;
    }
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}
fn finite_f32(value: f64) -> Option<f32> {
    let value = value as f32;
    value.is_finite().then_some(value)
}
fn number(value: &str) -> Option<f32> {
    finite_f32(numeric(value)?)
}
fn suffix<'a>(value: &'a str, unit: &str) -> Option<&'a str> {
    let split = value.len().checked_sub(unit.len())?;
    let (number, end) = (value.get(..split)?, value.get(split..)?);
    end.eq_ignore_ascii_case(unit).then_some(number)
}
fn scale(value: &str) -> Option<f32> {
    if let Some(percent) = suffix(value, "%") {
        finite_f32(numeric(percent)? / 100.0)
    } else {
        number(value)
    }
}
fn length(value: &str) -> Option<LengthValue> {
    if let Some(zero) = numeric(value).filter(|value| *value == 0.0) {
        return Some(LengthValue::px(finite_f32(zero)?));
    }
    for (unit, make) in [
        ("px", LengthValue::px as fn(f32) -> LengthValue),
        ("%", LengthValue::percent),
        ("em", LengthValue::Em),
        ("rem", LengthValue::Rem),
        ("vw", LengthValue::ViewportWidth),
        ("vh", LengthValue::ViewportHeight),
        ("vmin", LengthValue::ViewportMin),
        ("vmax", LengthValue::ViewportMax),
        ("ch", LengthValue::Ch),
        ("ex", LengthValue::Ex),
        ("lh", LengthValue::Lh),
    ] {
        if let Some(value) = suffix(value, unit).and_then(number) {
            return Some(make(value));
        }
    }
    crate::literals_box::absolute_length(&value.to_ascii_lowercase())
        .or_else(|| crate::css_math::length_percentage(value).map(LengthValue::Computed))
}
/// Degrees that single precision has room for, in double precision.
fn angle(value: &str) -> Option<f64> {
    if let Some(zero) = numeric(value).filter(|value| *value == 0.0) {
        return Some(zero);
    }
    for (unit, degrees) in [
        ("deg", 1.0),
        ("rad", 180.0 / std::f64::consts::PI),
        ("grad", 0.9),
        ("turn", 360.0),
    ] {
        if let Some(value) = suffix(value, unit).and_then(numeric) {
            let degrees = value * degrees;
            return finite_f32(degrees).map(|_| degrees);
        }
    }
    None
}
fn operation(name: &str, args: &[&str]) -> Option<TransformOperation> {
    let zero = LengthValue::px(0.0);
    if name.eq_ignore_ascii_case("translate") {
        match args {
            [x] => Some(TransformOperation::Translate(length(x)?, zero)),
            [x, y] => Some(TransformOperation::Translate(length(x)?, length(y)?)),
            _ => None,
        }
    } else if name.eq_ignore_ascii_case("translateX") && args.len() == 1 {
        Some(TransformOperation::Translate(length(args[0])?, zero))
    } else if name.eq_ignore_ascii_case("translateY") && args.len() == 1 {
        Some(TransformOperation::Translate(zero, length(args[0])?))
    } else if name.eq_ignore_ascii_case("scale") {
        match args {
            [x] => {
                let x = scale(x)?;
                Some(TransformOperation::Scale(x, x))
            }
            [x, y] => Some(TransformOperation::Scale(scale(x)?, scale(y)?)),
            _ => None,
        }
    } else if name.eq_ignore_ascii_case("scaleX") && args.len() == 1 {
        Some(TransformOperation::Scale(scale(args[0])?, 1.0))
    } else if name.eq_ignore_ascii_case("scaleY") && args.len() == 1 {
        Some(TransformOperation::Scale(1.0, scale(args[0])?))
    } else if name.eq_ignore_ascii_case("rotate") && args.len() == 1 {
        let degrees = angle(args[0])?;
        Some(if fits_single(&[degrees]) {
            TransformOperation::Rotate(degrees as f32)
        } else {
            turn([0.0, 0.0, 1.0], degrees, false)
        })
    } else if name.eq_ignore_ascii_case("matrix") && args.len() == 6 {
        let mut values = [0.0; 6];
        for (slot, value) in values.iter_mut().zip(args) {
            *slot = double(value)?;
        }
        Some(affine(values))
    } else {
        spatial_operation(name, args)
    }
}

/// A number that single precision has room for, in double precision.
fn double(value: &str) -> Option<f64> {
    number(value)?;
    numeric(value)
}

/// Chromium 147 keeps the components of `matrix()`, `matrix3d()` and `skew()`
/// and the angles of rotations in double precision, and the factors of
/// `scale()` in single (`tests/fidelity/fixtures/transform-origin-v1`).
fn resolved(value: [f64; 16], is_3d: bool) -> TransformOperation {
    TransformOperation::Resolved(Box::new(crate::ResolvedTransformOperation::Matrix {
        value: crate::TransformMatrix(value),
        is_3d,
    }))
}

fn turn(axis: [f32; 3], degrees: f64, is_3d: bool) -> TransformOperation {
    TransformOperation::Resolved(Box::new(crate::ResolvedTransformOperation::Rotate {
        axis,
        degrees,
        is_3d,
    }))
}

fn fits_single(values: &[f64]) -> bool {
    values
        .iter()
        .all(|value| f64::from(*value as f32) == *value)
}

/// `matrix(a, b, c, d, e, f)`.
fn affine([a, b, c, d, e, f]: [f64; 6]) -> TransformOperation {
    if fits_single(&[a, b, c, d, e, f]) {
        let [a, b, c, d, e, f] = [a, b, c, d, e, f].map(|value| value as f32);
        return TransformOperation::Matrix(Transform2D { a, b, c, d, e, f });
    }
    let (zero, one) = (0.0, 1.0);
    resolved(
        [
            a, b, zero, zero, c, d, zero, zero, zero, zero, one, zero, e, f, zero, one,
        ],
        false,
    )
}

/// `skew()` and the three-dimensional functions (CSS Transforms 1, 13.1 and
/// CSS Transforms 2, 12.1).
fn spatial_operation(name: &str, args: &[&str]) -> Option<TransformOperation> {
    let zero = LengthValue::px(0.0);
    let plain = |value: &str| {
        length(value)
            .filter(|value| !matches!(value, LengthValue::Computed(value) if !value.is_fixed()))
    };
    let turn = |x: f32, y: f32, z: f32, value: &str| {
        let degrees = angle(value)?;
        Some(if fits_single(&[degrees]) {
            let degrees = degrees as f32;
            TransformOperation::Rotate3d { x, y, z, degrees }
        } else {
            turn([x, y, z], degrees, true)
        })
    };
    let skew = |x: f64, y: f64| {
        let tangent = |degrees: f64| degrees.to_radians().tan();
        affine([1.0, tangent(y), tangent(x), 1.0, 0.0, 0.0])
    };
    match (name.to_ascii_lowercase().as_str(), args) {
        ("skew", [x]) | ("skewx", [x]) => Some(skew(angle(x)?, 0.0)),
        ("skew", [x, y]) => Some(skew(angle(x)?, angle(y)?)),
        ("skewy", [y]) => Some(skew(0.0, angle(y)?)),
        ("translatez", [z]) => Some(TransformOperation::Translate3d(zero, zero, plain(z)?)),
        ("translate3d", [x, y, z]) => Some(TransformOperation::Translate3d(
            length(x)?,
            length(y)?,
            plain(z)?,
        )),
        ("scalez", [z]) => Some(TransformOperation::Scale3d(1.0, 1.0, scale(z)?)),
        ("scale3d", [x, y, z]) => {
            Some(TransformOperation::Scale3d(scale(x)?, scale(y)?, scale(z)?))
        }
        ("rotatex", [value]) => turn(1.0, 0.0, 0.0, value),
        ("rotatey", [value]) => turn(0.0, 1.0, 0.0, value),
        ("rotatez", [value]) => turn(0.0, 0.0, 1.0, value),
        ("rotate3d", [x, y, z, value]) => turn(number(x)?, number(y)?, number(z)?, value),
        ("perspective", [distance]) if distance.eq_ignore_ascii_case("none") => {
            Some(TransformOperation::Scale(1.0, 1.0))
        }
        ("perspective", [distance]) => {
            let distance = plain(distance)?;
            (distance.resolve((100.0, 100.0), 16.0, 16.0).value() >= 0.0)
                .then_some(TransformOperation::Perspective(distance))
        }
        ("matrix3d", values) if values.len() == 16 => {
            let mut matrix = [0.0; 16];
            for (slot, value) in matrix.iter_mut().zip(values) {
                *slot = double(value)?;
            }
            if !fits_single(&matrix) {
                return Some(resolved(matrix, true));
            }
            let matrix = matrix.map(|value| value as f32);
            Some(TransformOperation::Matrix3d(crate::Transform3D(matrix)))
        }
        _ => None,
    }
}

/// `matrix3d()` has the most.
const MAX_ARGUMENTS: usize = 16;

pub(crate) fn parse(input: &str) -> Option<TransformList> {
    let mut remaining = trim(input);
    if remaining.eq_ignore_ascii_case("none") {
        return Some(TransformList::default());
    }
    let mut operations = Vec::new();
    while !remaining.is_empty() {
        if operations.len() == MAX_OPERATIONS {
            return None;
        }
        let open = remaining.find('(')?;
        let name = &remaining[..open];
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let tail = &remaining[open + 1..];
        // An argument may be a calculation with parentheses of its own.
        let mut depth = 0;
        let mut close = None;
        let mut start = 0;
        let mut args = Vec::new();
        for (index, byte) in tail.bytes().enumerate() {
            match byte {
                b'(' => depth += 1,
                b')' if depth > 0 => depth -= 1,
                b')' | b',' if depth == 0 => {
                    let value = trim(&tail[start..index]);
                    if value.is_empty() || args.len() == MAX_ARGUMENTS {
                        return None;
                    }
                    args.push(value);
                    start = index + 1;
                    if byte == b')' {
                        close = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close?;
        let operation = operation(name, &args)?;
        operations.try_reserve(1).ok()?;
        operations.push(operation);
        remaining = trim(&tail[close + 1..]);
    }
    (!operations.is_empty()).then_some(TransformList(operations))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_literal, StyleProperty, StyleValue};
    #[test]
    fn native_function_literals_keep_owned_operations_units_and_order() {
        let input = " Translate(20PX,7px)scale(2,3) translateX(50%) translateY(1em) scaleX(-2) scaleY(125%) rotate(.25turn) matrix(1,0,0,1,4,5) ";
        let want = TransformList(vec![
            TransformOperation::Translate(LengthValue::px(20.0), LengthValue::px(7.0)),
            TransformOperation::Scale(2.0, 3.0),
            TransformOperation::Translate(LengthValue::percent(50.0), LengthValue::px(0.0)),
            TransformOperation::Translate(LengthValue::px(0.0), LengthValue::Em(1.0)),
            TransformOperation::Scale(-2.0, 1.0),
            TransformOperation::Scale(1.0, 1.25),
            TransformOperation::Rotate(90.0),
            TransformOperation::Matrix(Transform2D {
                e: 4.0,
                f: 5.0,
                ..Transform2D::IDENTITY
            }),
        ]);
        assert_eq!(
            parse_literal(StyleProperty::Transform, input).unwrap(),
            StyleValue::Transform(want)
        );
        for (input, want) in [
            ("scale(2)", TransformOperation::Scale(2.0, 2.0)),
            (
                "translate(-0)",
                TransformOperation::Translate(LengthValue::px(-0.0), LengthValue::px(0.0)),
            ),
            ("rotate(0)", TransformOperation::Rotate(0.0)),
            ("rotate(100grad)", TransformOperation::Rotate(90.0)),
        ] {
            assert_eq!(parse(input), Some(TransformList(vec![want])));
        }
        assert_eq!(parse("NoNe"), Some(TransformList::default()));
    }
    #[test]
    fn spatial_functions_and_calculations() {
        let one = |input| match parse(input).as_ref().map(|list| list.0.as_slice()) {
            Some([operation]) => operation.clone(),
            other => panic!("{input}: {other:?}"),
        };
        assert_eq!(
            one("translate(calc(50% + 2px))"),
            TransformOperation::Translate(
                LengthValue::Computed(div_geometry::Length::calc_percent_px(50.0, 2.0)),
                LengthValue::px(0.0)
            )
        );
        assert_eq!(
            one("rotateZ(1deg)"),
            TransformOperation::Rotate3d {
                x: 0.0,
                y: 0.0,
                z: 1.0,
                degrees: 1.0
            }
        );
        // The matrix of `skew()` (CSS Transforms 1, section 12).
        let matrix = |input| {
            let list = parse(input).unwrap();
            let matrix = crate::transform_list_matrix(&list, (0.0, 0.0));
            matrix.0
        };
        let expected = crate::TransformMatrix::from_affine(Transform2D {
            c: 1.0,
            ..Transform2D::IDENTITY
        });
        assert_eq!(
            matrix("skew(45deg, 0deg)").map(|value| value as f32),
            expected.0.map(|value| value as f32)
        );
        // Components that single precision can't hold stay in double.
        assert_eq!(matrix("matrix(1.1, 0, 0, 1, 0.3, 0)")[0], 1.1);
        assert_eq!(matrix("matrix(1.1, 0, 0, 1, 0.3, 0)")[12], 0.3);
        assert_eq!(
            one("matrix(1.5, 0, 0, 1, 2, 0)"),
            TransformOperation::Matrix(Transform2D {
                a: 1.5,
                e: 2.0,
                ..Transform2D::IDENTITY
            })
        );
        assert_eq!(
            one("translate3d(1px, 50%, 3px)"),
            TransformOperation::Translate3d(
                LengthValue::px(1.0),
                LengthValue::percent(50.0),
                LengthValue::px(3.0)
            )
        );
        for input in ["translateZ(50%)", "perspective(-1px)", "matrix3d(1,2)"] {
            assert_eq!(parse(input), None, "{input}");
        }
    }

    #[test]
    fn malformed_or_unrepresented_text_never_retains_a_partial_transform_list() {
        for input in [
            "",
            "none scale(2)",
            "scale()",
            "scale(2 3)",
            "scale(2,)",
            "scale(2,3,4)",
            "scale(NaN)",
            "scale(1e100)",
            "scale(2.)",
            "translate(1 px,2px)",
            "translate(1,0)",
            "translate(auto)",
            "translate(none)",
            "rotate(10)",
            "rotate(1e38turn)",
            "matrix(1,0,0,1,0)",
            "scale(2); color:red",
            "scale(2) garbage",
            "scale(2) translate(1px",
            "scale(2)unknown(1)",
            "translate (1px)",
            "matrix3d(1)",
            "scale(2)\u{00a0}scale(3)",
        ] {
            assert!(
                parse_literal(StyleProperty::Transform, input).is_err(),
                "{input}"
            );
        }
        assert!(parse(&"scale(1)".repeat(MAX_OPERATIONS)).is_some());
        assert!(parse(&"scale(1)".repeat(MAX_OPERATIONS + 1)).is_none());
    }
}

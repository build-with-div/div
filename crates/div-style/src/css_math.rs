//! CSS math functions once their units are known (CSS Values 4, section 10).
//!
//! `calc()`, `min()`, `max()`, `clamp()`, the stepped, trigonometric,
//! exponential and sign functions, over numbers, lengths, percentages,
//! angles, times and resolutions. [`crate::contextual`] gives every relative
//! length its pixels first, so a result is a number of one unit, or a
//! percentage with pixels.
//!
//! `math.rs` holds the typed `calc()` that `line-height` and the sizing
//! properties keep in a style; this file serves every other place.

use crate::css_tokens::{ComponentValue, Token};
use div_geometry::CalcTree;

/// CSS Values 4 lets an implementation clamp to a range. Chromium 147
/// computes `calc(infinity * 1px)` as `3.35544e+07px` (everyday-css-v1).
const MAX_LENGTH: f64 = 33_554_428.0;

/// Nested deeper than any style sheet needs, and shallow enough to recurse.
const MAX_DEPTH: usize = 64;

/// The type of a calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Number,
    /// A length alone.
    Length,
    /// A percentage alone.
    Percent,
    /// A length and a percentage added or compared. It stays one when the
    /// percentage is zero: `calc(0% + 40px)` as a height is `auto` where a
    /// percentage has no basis.
    LengthPercent,
    /// In degrees.
    Angle,
    /// In seconds.
    Time,
    /// In dots per pixel.
    Resolution,
}

/// The value of a calculation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Value {
    pub unit: Unit,
    pub tree: Tree,
}

/// `CalcTree` in double precision, before it is known whether a tree is
/// needed at all.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tree {
    /// A value of the unit, and a percentage beside a length.
    Linear {
        value: f64,
        percent: f64,
    },
    Min(Vec<Tree>),
    Max(Vec<Tree>),
    Sum(Vec<Tree>),
    Scale(f64, Box<Tree>),
}

impl Tree {
    fn linear(&self) -> Option<(f64, f64)> {
        match self {
            Self::Linear { value, percent } => Some((*value, *percent)),
            _ => None,
        }
    }

    fn scaled(self, factor: f64) -> Self {
        // A term that is not there stays away from `infinity`.
        let times = |term: f64| if term == 0.0 { term } else { term * factor };
        match self {
            Self::Linear { value, percent } if percent != 0.0 => Self::Linear {
                value: times(value),
                percent: times(percent),
            },
            Self::Linear { value, .. } => Self::Linear {
                value: value * factor,
                percent: 0.0,
            },
            Self::Scale(inner, tree) => Self::Scale(inner * factor, tree),
            tree => Self::Scale(factor, Box::new(tree)),
        }
    }

    fn plus(self, other: Self) -> Self {
        match (self, other) {
            (
                Self::Linear { value, percent },
                Self::Linear {
                    value: other,
                    percent: other_percent,
                },
            ) => Self::Linear {
                value: value + other,
                percent: percent + other_percent,
            },
            // The plain term of a sum stands first, whichever way it was
            // written.
            (Self::Sum(mut terms), other @ Self::Linear { .. })
                if matches!(terms.first(), Some(Self::Linear { .. })) =>
            {
                let nothing = Self::Linear {
                    value: 0.0,
                    percent: 0.0,
                };
                terms[0] = std::mem::replace(&mut terms[0], nothing).plus(other);
                Self::Sum(terms)
            }
            (Self::Sum(mut terms), other) => {
                let first = matches!(other, Self::Linear { .. });
                terms.insert(if first { 0 } else { terms.len() }, other);
                Self::Sum(terms)
            }
            (one, other @ (Self::Linear { .. } | Self::Sum(_)))
                if !matches!(one, Self::Linear { .. }) =>
            {
                other.plus(one)
            }
            (one, other) => Self::Sum(vec![one, other]),
        }
    }

    fn calc_tree(&self) -> CalcTree {
        let all = |operands: &[Self]| operands.iter().map(Self::calc_tree).collect();
        match self {
            Self::Linear { value, percent } => CalcTree::Linear {
                percent: *percent as f32,
                px: finite(*value) as f32,
            },
            Self::Min(operands) => CalcTree::Min(all(operands)),
            Self::Max(operands) => CalcTree::Max(all(operands)),
            Self::Sum(operands) => CalcTree::Sum(all(operands)),
            Self::Scale(factor, tree) => {
                CalcTree::Scale(*factor as f32, Box::new(tree.calc_tree()))
            }
        }
    }
}

/// NaN is zero, and an infinity the largest length (CSS Values 4, 10.12).
fn finite(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(-MAX_LENGTH, MAX_LENGTH)
    }
}

impl Value {
    fn number(value: f64) -> Self {
        Self::of(Unit::Number, value)
    }

    fn of(unit: Unit, value: f64) -> Self {
        Self {
            unit,
            tree: match unit {
                Unit::Percent => Tree::Linear {
                    value: 0.0,
                    percent: value,
                },
                _ => Tree::Linear {
                    value,
                    percent: 0.0,
                },
            },
        }
    }

    /// The single number the value is, if no percentage stands beside it.
    fn plain(&self) -> Option<f64> {
        let (value, percent) = self.tree.linear()?;
        match self.unit {
            Unit::Percent => Some(percent),
            Unit::LengthPercent if percent != 0.0 => None,
            _ => Some(value),
        }
    }

    /// The nearest integer of a number; a tie goes up.
    pub fn integer(&self) -> Option<i64> {
        let value = (self.unit == Unit::Number).then(|| self.plain())??;
        // NaN becomes zero; the range is that of the integers Div holds.
        let limits = (f64::from(i32::MIN), f64::from(i32::MAX));
        Some((value + 0.5).floor().clamp(limits.0, limits.1) as i64)
    }

    /// The value as CSS text, which the property's grammar then reads.
    /// `floor` clamps a negative length, percentage or number to zero.
    pub fn to_css(&self, floor: bool) -> String {
        let clamp = |value: f64| {
            let value = finite(value);
            let value = if floor { value.max(0.0) } else { value };
            // No exponent and no `-0`.
            (value as f32) + 0.0
        };
        let Some((value, percent)) = self.tree.linear() else {
            return tree_css(&self.tree.calc_tree());
        };
        match self.unit {
            Unit::Number => number_css(if floor { value.max(0.0) } else { value }),
            Unit::Percent => format!("{}%", clamp(percent)),
            Unit::Length => format!("{}px", clamp(value)),
            Unit::LengthPercent => tree_css(&self.tree.calc_tree()),
            Unit::Angle => format!("{}deg", value as f32),
            Unit::Time => format!("{}s", value as f32),
            Unit::Resolution => format!("{}dppx", clamp(value)),
        }
    }
}

/// A number as CSS text, without an exponent or `-0`. Only a length has a
/// largest value of its own ([`MAX_LENGTH`]).
fn number_css(value: f64) -> String {
    let value = if value.is_nan() { 0.0 } else { value };
    // Every digit of an integer, which `f32` does not hold past 2^24.
    if value.fract() == 0.0 && value.abs() <= f64::from(u32::MAX) {
        return format!("{}", value as i64);
    }
    let limit = f64::from(f32::MAX);
    format!("{}", value.clamp(-limit, limit) as f32 + 0.0)
}

/// A calculation in the form [`length_percentage`] reads back.
fn tree_css(tree: &CalcTree) -> String {
    let list = |operands: &[CalcTree]| {
        let operands: Vec<_> = operands.iter().map(tree_css).collect();
        operands.join(", ")
    };
    match tree {
        CalcTree::Linear { percent, px } => format!("calc({percent}% + {px}px)"),
        CalcTree::Min(operands) => format!("min({})", list(operands)),
        CalcTree::Max(operands) => format!("max({})", list(operands)),
        CalcTree::Sum(operands) => {
            let operands: Vec<_> = operands.iter().map(tree_css).collect();
            format!("calc({})", operands.join(" + "))
        }
        CalcTree::Scale(factor, operand) => format!("calc({factor} * {})", tree_css(operand)),
    }
}

/// A length-percentage of a math function whose lengths are all absolute.
pub(crate) fn length_percentage(input: &str) -> Option<div_geometry::Length> {
    use div_geometry::Length;
    let values = crate::css_tokens::component_values(input);
    let [ComponentValue::Function(name, arguments)] = values.as_slice() else {
        return None;
    };
    let value = function(name, arguments, 0)?;
    match value.unit {
        Unit::Length | Unit::Percent | Unit::LengthPercent => Some(match value.tree.linear() {
            Some((px, _)) if value.unit == Unit::Length => Length::px(finite(px) as f32),
            Some((_, percent)) if value.unit == Unit::Percent => {
                Length::percent(finite(percent) as f32)
            }
            Some((px, percent)) => {
                Length::calc_percent_px(finite(percent) as f32, finite(px) as f32)
            }
            None => Length::calc_tree(value.tree.calc_tree()),
        }),
        _ => None,
    }
}

/// Whether `name` is a math function.
pub(crate) fn is_math_function(name: &str) -> bool {
    [
        "calc",
        "-webkit-calc",
        "min",
        "max",
        "clamp",
        "round",
        "mod",
        "rem",
        "sin",
        "cos",
        "tan",
        "asin",
        "acos",
        "atan",
        "atan2",
        "pow",
        "sqrt",
        "hypot",
        "log",
        "exp",
        "abs",
        "sign",
    ]
    .iter()
    .any(|known| name.eq_ignore_ascii_case(known))
}

/// Evaluate a math function whose dimensions are all absolute.
pub(crate) fn evaluate(name: &str, arguments: &[ComponentValue]) -> Option<Value> {
    function(name, arguments, 0)
}

fn function(name: &str, arguments: &[ComponentValue], depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    let name = name.to_ascii_lowercase();
    if matches!(name.as_str(), "calc" | "-webkit-calc") {
        return sum(arguments, depth + 1);
    }
    let mut parts: Vec<&[ComponentValue]> = arguments
        .split(|value| *value == ComponentValue::Token(Token::Comma))
        .collect();
    // `round()` may start with its strategy.
    let mut strategy = "nearest".to_owned();
    if name == "round" {
        if let Some(word) = parts.first().and_then(|part| only_ident(part)) {
            strategy = word;
            parts.remove(0);
        }
    }
    if name == "clamp" {
        return clamp(&parts, depth);
    }
    let values: Vec<Value> = parts
        .iter()
        .map(|part| sum(part, depth + 1))
        .collect::<Option<_>>()?;
    match (name.as_str(), values.as_slice()) {
        ("min", [_, ..]) => extreme(values, true),
        ("max", [_, ..]) => extreme(values, false),
        ("round", [value]) if value.unit == Unit::Number => {
            step(value, &Value::number(1.0), |value, step| {
                round(&strategy, value, step)
            })
        }
        ("round", [value, interval]) => {
            step(value, interval, |value, step| round(&strategy, value, step))
        }
        ("mod", [value, interval]) => step(value, interval, |value, step| {
            if step.is_infinite() {
                if value.is_sign_negative() == step.is_sign_negative() {
                    value
                } else {
                    f64::NAN
                }
            } else {
                value - step * (value / step).floor()
            }
        }),
        ("rem", [value, interval]) => step(value, interval, |value, step| value % step),
        ("sin", [angle]) => Some(Value::number(radians(angle)?.sin())),
        ("cos", [angle]) => Some(Value::number(radians(angle)?.cos())),
        ("tan", [angle]) => Some(Value::number(radians(angle)?.tan())),
        ("asin", [value]) => degrees(number(value)?.asin()),
        ("acos", [value]) => degrees(number(value)?.acos()),
        ("atan", [value]) => degrees(number(value)?.atan()),
        ("atan2", [y, x]) if y.unit == x.unit => degrees(y.plain()?.atan2(x.plain()?)),
        ("pow", [base, exponent]) => Some(Value::number(number(base)?.powf(number(exponent)?))),
        ("sqrt", [value]) => Some(Value::number(number(value)?.sqrt())),
        ("exp", [value]) => Some(Value::number(number(value)?.exp())),
        ("log", [value]) => Some(Value::number(number(value)?.ln())),
        ("log", [value, base]) => Some(Value::number(number(value)?.log(number(base)?))),
        ("hypot", [first, ..]) => {
            let mut unit = first.unit;
            let mut total = 0.0;
            for value in &values {
                unit = common_plain(unit, value.unit)?;
                total += value.plain()?.powi(2);
            }
            Some(Value::of(unit, total.sqrt()))
        }
        ("abs", [value]) => Some(Value::of(value.unit, value.plain()?.abs())),
        ("sign", [value]) => {
            let value = value.plain()?;
            Some(Value::number(if value == 0.0 || value.is_nan() {
                value
            } else {
                value.signum()
            }))
        }
        _ => None,
    }
}

fn only_ident(part: &[ComponentValue]) -> Option<String> {
    let mut words = part.iter().filter(|value| !value.is_whitespace());
    let word = words.next()?.ident()?.to_ascii_lowercase();
    (words.next().is_none() && matches!(word.as_str(), "nearest" | "up" | "down" | "to-zero"))
        .then_some(word)
}

fn round(strategy: &str, value: f64, step: f64) -> f64 {
    if step == 0.0 {
        return f64::NAN;
    }
    if step.is_infinite() {
        return match strategy {
            "up" if value > 0.0 => f64::INFINITY,
            "down" if value < 0.0 => f64::NEG_INFINITY,
            _ => 0.0,
        };
    }
    let step = step.abs();
    let quotient = value / step;
    step * match strategy {
        "up" => quotient.ceil(),
        "down" => quotient.floor(),
        "to-zero" => quotient.trunc(),
        // A tie goes up (CSS Values 4, 10.3).
        _ => (quotient + 0.5).floor(),
    }
}

fn step(value: &Value, interval: &Value, apply: impl Fn(f64, f64) -> f64) -> Option<Value> {
    Some(Value::of(
        common_plain(value.unit, interval.unit)?,
        apply(value.plain()?, interval.plain()?),
    ))
}

fn radians(value: &Value) -> Option<f64> {
    match value.unit {
        Unit::Number => value.plain(),
        Unit::Angle => value.plain().map(f64::to_radians),
        _ => None,
    }
}

fn number(value: &Value) -> Option<f64> {
    (value.unit == Unit::Number).then(|| value.plain())?
}

fn degrees(radians: f64) -> Option<Value> {
    Some(Value::of(Unit::Angle, radians.to_degrees()))
}

/// `clamp(min, value, max)` is `max(min, min(value, max))`; `none` leaves a
/// side open.
fn clamp(parts: &[&[ComponentValue]], depth: usize) -> Option<Value> {
    let [low, value, high] = parts else {
        return None;
    };
    let is_none = |part: &[ComponentValue]| {
        let mut words = part.iter().filter(|value| !value.is_whitespace());
        words
            .next()
            .and_then(ComponentValue::ident)
            .is_some_and(|word| word.eq_ignore_ascii_case("none"))
            && words.next().is_none()
    };
    let mut result = sum(value, depth + 1)?;
    if !is_none(high) {
        result = extreme(vec![result, sum(high, depth + 1)?], true)?;
    }
    if !is_none(low) {
        result = extreme(vec![sum(low, depth + 1)?, result], false)?;
    }
    Some(result)
}

/// The common unit of values that are added or compared.
fn common(one: Unit, other: Unit) -> Option<Unit> {
    let is_length = |unit| matches!(unit, Unit::Length | Unit::Percent | Unit::LengthPercent);
    if one == other {
        Some(one)
    } else {
        (is_length(one) && is_length(other)).then_some(Unit::LengthPercent)
    }
}

/// The common unit of operands whose plain numbers are combined: pixels and
/// a percentage alone have none.
fn common_plain(one: Unit, other: Unit) -> Option<Unit> {
    common(one, other).filter(|_| one == other || (one != Unit::Percent && other != Unit::Percent))
}

fn extreme(values: Vec<Value>, smallest: bool) -> Option<Value> {
    let unit = values
        .iter()
        .skip(1)
        .try_fold(values[0].unit, |unit, value| common(unit, value.unit))?;
    let plain: Option<Vec<f64>> = values
        .iter()
        .map(|value| (value.unit == unit).then(|| value.plain())?)
        .collect();
    if let Some(plain) = plain {
        let pick = |one: f64, other: f64| {
            if one.is_nan() || other.is_nan() {
                f64::NAN
            } else if smallest {
                one.min(other)
            } else {
                one.max(other)
            }
        };
        let result = plain.into_iter().reduce(pick)?;
        return Some(Value::of(unit, result));
    }
    let mut trees = values.into_iter().map(|value| value.tree);
    if trees.len() == 1 {
        return trees.next().map(|tree| Value { unit, tree });
    }
    let trees = trees.collect();
    Some(Value {
        unit,
        tree: if smallest {
            Tree::Min(trees)
        } else {
            Tree::Max(trees)
        },
    })
}

/// `<calc-sum>`: products with `+` or `-` between them, each with whitespace
/// on both sides.
fn sum(values: &[ComponentValue], depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    let values = trim(values);
    let mut total: Option<Value> = None;
    let mut sign = 1.0;
    let mut start = 0;
    let mut index = 0;
    while index <= values.len() {
        let operator = match values.get(index) {
            Some(ComponentValue::Token(Token::Delim(operator @ ('+' | '-')))) => Some(*operator),
            None => None,
            _ => {
                index += 1;
                continue;
            }
        };
        if operator.is_some()
            && !(index > 0
                && values[index - 1].is_whitespace()
                && values.get(index + 1)?.is_whitespace())
        {
            return None;
        }
        let term = product(trim(&values[start..index]), depth)?;
        let term = Value {
            unit: term.unit,
            tree: if sign < 0.0 {
                term.tree.scaled(-1.0)
            } else {
                term.tree
            },
        };
        total = Some(match total {
            None => term,
            Some(total) => Value {
                unit: common(total.unit, term.unit)?,
                tree: total.tree.plus(term.tree),
            },
        });
        sign = if operator == Some('-') { -1.0 } else { 1.0 };
        index += 1;
        start = index;
    }
    total
}

/// `<calc-product>`: values with `*` or `/` between them.
fn product(values: &[ComponentValue], depth: usize) -> Option<Value> {
    let mut result: Option<Value> = None;
    let mut divide = false;
    let mut expect_operand = true;
    for value in values.iter().filter(|value| !value.is_whitespace()) {
        if expect_operand {
            let operand = operand(value, depth)?;
            result = Some(match result {
                None => operand,
                Some(result) if divide => ratio(result, operand)?,
                Some(result) => match (result.unit, operand.unit) {
                    (_, Unit::Number) => Value {
                        unit: result.unit,
                        tree: result.tree.scaled(operand.plain()?),
                    },
                    (Unit::Number, _) => Value {
                        unit: operand.unit,
                        tree: operand.tree.scaled(result.plain()?),
                    },
                    _ => return None,
                },
            });
        } else {
            divide = match value {
                ComponentValue::Token(Token::Delim('*')) => false,
                ComponentValue::Token(Token::Delim('/')) => true,
                _ => return None,
            };
        }
        expect_operand = !expect_operand;
    }
    if expect_operand {
        return None;
    }
    result
}

fn ratio(value: Value, by: Value) -> Option<Value> {
    if by.unit == Unit::Number {
        let by = by.plain()?;
        return Some(Value {
            unit: value.unit,
            tree: match value.tree {
                Tree::Linear {
                    value: pixels,
                    percent,
                } => Tree::Linear {
                    // `0 / 0` in the part that is absent is no NaN.
                    value: if pixels == 0.0 && value.unit == Unit::Percent {
                        0.0
                    } else {
                        pixels / by
                    },
                    percent: if percent == 0.0 { 0.0 } else { percent / by },
                },
                tree => tree.scaled(1.0 / by),
            },
        });
    }
    // Dividing by the same unit gives a number.
    (value.unit == by.unit).then_some(())?;
    Some(Value::number(value.plain()? / by.plain()?))
}

fn operand(value: &ComponentValue, depth: usize) -> Option<Value> {
    match value {
        ComponentValue::Token(Token::Number { value, .. }) => Some(Value::number(*value)),
        ComponentValue::Token(Token::Percentage(value)) => Some(Value::of(Unit::Percent, *value)),
        ComponentValue::Token(Token::Dimension { value, unit, .. }) => dimension(*value, unit),
        ComponentValue::Token(Token::Ident(name)) => {
            Some(Value::number(match name.to_ascii_lowercase().as_str() {
                "pi" => std::f64::consts::PI,
                "e" => std::f64::consts::E,
                "infinity" => f64::INFINITY,
                "-infinity" => f64::NEG_INFINITY,
                "nan" => f64::NAN,
                _ => return None,
            }))
        }
        ComponentValue::Block('(', inner) => sum(inner, depth + 1),
        ComponentValue::Function(name, arguments) => function(name, arguments, depth + 1),
        _ => None,
    }
}

fn dimension(value: f64, unit: &str) -> Option<Value> {
    if let Some(pixels) = absolute_pixels(unit) {
        return Some(Value::of(Unit::Length, value * pixels));
    }
    Some(match unit.to_ascii_lowercase().as_str() {
        "deg" => Value::of(Unit::Angle, value),
        "grad" => Value::of(Unit::Angle, value * 0.9),
        "rad" => Value::of(Unit::Angle, value.to_degrees()),
        "turn" => Value::of(Unit::Angle, value * 360.0),
        "s" => Value::of(Unit::Time, value),
        "ms" => Value::of(Unit::Time, value / 1000.0),
        "dppx" | "x" => Value::of(Unit::Resolution, value),
        "dpi" => Value::of(Unit::Resolution, value / 96.0),
        "dpcm" => Value::of(Unit::Resolution, value * 2.54 / 96.0),
        _ => return None,
    })
}

/// The pixels of one absolute length unit (CSS Values 4, 6.2).
pub(crate) fn absolute_pixels(unit: &str) -> Option<f64> {
    Some(match unit.to_ascii_lowercase().as_str() {
        "px" => 1.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        _ => return None,
    })
}

fn trim(mut values: &[ComponentValue]) -> &[ComponentValue] {
    while let [first, rest @ ..] = values {
        if !first.is_whitespace() {
            break;
        }
        values = rest;
    }
    while let [rest @ .., last] = values {
        if !last.is_whitespace() {
            break;
        }
        values = rest;
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::Length;

    fn css(input: &str) -> Option<String> {
        let values = crate::css_tokens::component_values(input);
        let [ComponentValue::Function(name, arguments)] = values.as_slice() else {
            return None;
        };
        evaluate(name, arguments).map(|value| value.to_css(false))
    }

    #[test]
    fn functions_follow_css_values_4() {
        for (input, expected) in [
            ("calc(2 * (3px + 1px))", "8px"),
            ("calc(1px + 2 * 3px - 4px / 2)", "5px"),
            ("min(10px, 1in)", "10px"),
            ("clamp(5px, 40px, 30px)", "30px"),
            ("clamp(none, 40px, 30px)", "30px"),
            ("round(12px, 5px)", "10px"),
            ("round(up, 12px, 5px)", "15px"),
            ("mod(-7, 5)", "3"),
            ("rem(-7, 5)", "-2"),
            ("abs(-4px)", "4px"),
            ("sign(-4px)", "-1"),
            ("calc(4px / 2px)", "2"),
            ("calc(45deg + 0.25turn)", "135deg"),
            ("calc(infinity * 1px)", "33554428px"),
            ("calc(0 / 0)", "0"),
            ("min(10%, 5%)", "5%"),
            ("hypot(3px, 4px)", "5px"),
            ("pow(2, 3)", "8"),
        ] {
            assert_eq!(css(input).as_deref(), Some(expected), "{input}");
        }
        for input in [
            "calc(1px+2px)",
            "calc(1px * 2px)",
            "calc(1 + 2px)",
            "calc()",
            "calc(1px 2px)",
            "clamp(1px, 2px)",
            "calc(1foo)",
            "calc(2 / 1px)",
        ] {
            assert_eq!(css(input), None, "{input}");
        }
    }

    // CSS Values 4, section 10.12: only the range of the property limits a
    // number. Chromium 147's largest length is no limit of it.
    #[test]
    fn a_number_is_not_limited_as_a_length_is() {
        for (input, wanted) in [
            ("calc(99999999 + 1)", "100000000"),
            ("calc(16777216 + 1)", "16777217"),
            ("calc(-99999999 - 1)", "-100000000"),
            ("calc(0.5 + 0.25)", "0.75"),
            ("calc(-1 * 0)", "0"),
            ("calc(99999999px + 1px)", "33554428px"),
        ] {
            assert_eq!(css(input).as_deref(), Some(wanted), "{input}");
        }
        let infinity: f32 = css("calc(infinity)").unwrap().parse().unwrap();
        assert_eq!(infinity, f32::MAX);
    }

    #[test]
    fn a_percentage_keeps_its_calculation() {
        let length = |input| length_percentage(input).unwrap();
        assert_eq!(
            length("calc(50% - 10px)"),
            Length::calc_percent_px(50.0, -10.0)
        );
        assert_eq!(length("calc(100% / 3)"), Length::percent(100.0 / 3.0));
        // A percentage of zero still makes it a percentage (calc-sizing-v1).
        for input in ["calc(0% + 40px)", "calc(40px + 0%)", "calc(40px - 0% * 2)"] {
            assert_eq!(length(input), Length::calc_percent_px(0.0, 40.0), "{input}");
        }
        let least = length("calc(min(100%, 500px) - 32px)");
        assert_eq!(least.calculated(400.0), 368.0);
        assert_eq!(least.calculated(4000.0), 468.0);
        let clamp = length(&css("clamp(10%, 320px, 90%)").unwrap());
        assert_eq!(clamp.calculated(100.0), 90.0);
        assert_eq!(clamp.calculated(1000.0), 320.0);
        assert_eq!(clamp.calculated(10000.0), 1000.0);
    }
}

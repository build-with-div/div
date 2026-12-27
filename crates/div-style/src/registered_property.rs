//! Registered custom properties: `@property` (CSS Properties and Values API
//! Level 1).
//!
//! A [`PropertyRegistration`] holds the syntax, the inheritance flag and the
//! initial value. [`PropertySyntax::compute`] turns a value's text into its
//! computed value, or says that it does not match the syntax.

use crate::css_tokens::{component_values, ComponentValue, Token};
use crate::math::MathResolver;
use crate::StyleProperty;

/// One registration, as `@property --name { ... }` makes it.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyRegistration {
    pub name: String,
    pub syntax: PropertySyntax,
    pub inherits: bool,
    /// The computed initial value. Only a universal syntax may have none.
    pub initial: Option<String>,
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertySyntax {
    /// `*`
    Universal,
    /// The alternatives between `|`.
    Any(Vec<SyntaxComponent>),
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxComponent {
    pub kind: SyntaxType,
    pub repeat: SyntaxRepeat,
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxRepeat {
    Once,
    /// `+`: a space-separated list.
    Spaces,
    /// `#`: a comma-separated list.
    Commas,
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxType {
    Length,
    Number,
    Percentage,
    LengthPercentage,
    Color,
    Image,
    Url,
    Integer,
    Angle,
    Time,
    Resolution,
    TransformFunction,
    TransformList,
    CustomIdent,
    Text,
    /// A keyword of the syntax itself.
    Word(String),
}

impl PropertySyntax {
    /// Parse a syntax string, such as `<length> | auto`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == "*" {
            return Some(Self::Universal);
        }
        text.split('|')
            .map(|part| SyntaxComponent::parse(part.trim()))
            .collect::<Option<Vec<_>>>()
            .map(Self::Any)
    }

    /// The computed value of `text`, or `None` when it does not match.
    pub fn compute(&self, text: &str, lengths: &MathResolver) -> Option<String> {
        match self {
            Self::Universal => Some(text.trim().to_owned()),
            Self::Any(components) => {
                let values = component_values(text.trim());
                components
                    .iter()
                    .find_map(|component| component.compute(&values, lengths))
            }
        }
    }
}

impl SyntaxComponent {
    fn parse(text: &str) -> Option<Self> {
        let (text, repeat) = match text.as_bytes().last()? {
            b'+' => (&text[..text.len() - 1], SyntaxRepeat::Spaces),
            b'#' => (&text[..text.len() - 1], SyntaxRepeat::Commas),
            _ => (text, SyntaxRepeat::Once),
        };
        let kind = match text {
            "<length>" => SyntaxType::Length,
            "<number>" => SyntaxType::Number,
            "<percentage>" => SyntaxType::Percentage,
            "<length-percentage>" => SyntaxType::LengthPercentage,
            "<color>" => SyntaxType::Color,
            "<image>" => SyntaxType::Image,
            "<url>" => SyntaxType::Url,
            "<integer>" => SyntaxType::Integer,
            "<angle>" => SyntaxType::Angle,
            "<time>" => SyntaxType::Time,
            "<resolution>" => SyntaxType::Resolution,
            "<transform-function>" => SyntaxType::TransformFunction,
            // `<transform-list>` is a list already, so it takes no `+`.
            "<transform-list>" if repeat == SyntaxRepeat::Once => SyntaxType::TransformList,
            "<custom-ident>" => SyntaxType::CustomIdent,
            "<string>" => SyntaxType::Text,
            word => match component_values(word).as_slice() {
                [ComponentValue::Token(Token::Ident(name))] if is_custom_ident(name) => {
                    SyntaxType::Word(name.clone())
                }
                _ => return None,
            },
        };
        Some(Self { kind, repeat })
    }

    fn compute(&self, values: &[ComponentValue], lengths: &MathResolver) -> Option<String> {
        let values = trimmed(values);
        let list = |parts: Vec<&[ComponentValue]>, separator: &str| {
            parts
                .into_iter()
                .map(|part| self.kind.compute(trimmed(part), lengths))
                .collect::<Option<Vec<_>>>()
                .map(|parts| parts.join(separator))
        };
        match self.repeat {
            SyntaxRepeat::Once => self.kind.compute(values, lengths),
            SyntaxRepeat::Spaces => list(
                values
                    .split(ComponentValue::is_whitespace)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>(),
                " ",
            )
            .filter(|text| !text.is_empty()),
            SyntaxRepeat::Commas => list(
                values
                    .split(|value| *value == ComponentValue::Token(Token::Comma))
                    .collect(),
                ", ",
            ),
        }
    }
}

fn trimmed(mut values: &[ComponentValue]) -> &[ComponentValue] {
    while values.first().is_some_and(ComponentValue::is_whitespace) {
        values = &values[1..];
    }
    while values.last().is_some_and(ComponentValue::is_whitespace) {
        values = &values[..values.len() - 1];
    }
    values
}

fn is_custom_ident(name: &str) -> bool {
    crate::CssWideKeyword::from_css(name).is_none() && !name.eq_ignore_ascii_case("default")
}

impl SyntaxType {
    fn compute(&self, values: &[ComponentValue], lengths: &MathResolver) -> Option<String> {
        let text = crate::media_query::serialize(values);
        let whole = |property| {
            crate::parse_value(property, &text)
                .is_ok()
                .then(|| text.clone())
        };
        if *self == Self::TransformList {
            return whole(StyleProperty::Transform).filter(|text| text != "none");
        }
        let [value] = values else {
            return None;
        };
        let token = match value {
            ComponentValue::Token(token) => Some(token),
            _ => None,
        };
        let math = || match value {
            ComponentValue::Function(..) => crate::math::MathFunction::parse(&text),
            _ => None,
        };
        let number = || match token {
            Some(Token::Number { value, .. }) => Some(*value),
            _ => math()?.number(lengths),
        };
        // Units with one canonical unit: the factor to it.
        let unit = |units: &[(&str, f64)], canonical: &str| match token {
            Some(Token::Dimension { value, unit, .. }) => units
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(unit))
                .map(|(_, factor)| format!("{}{canonical}", css_number(value * factor))),
            _ => None,
        };
        let length = || {
            crate::container_query::resolve_length(&text, lengths)
                .map(|value| format!("{}px", css_number(value)))
        };
        let percentage = || match token {
            Some(Token::Percentage(value)) => Some(format!("{}%", css_number(*value))),
            _ => math()?
                .length_for(StyleProperty::X, lengths)
                .filter(|length| length.is_percent())
                .map(|length| format!("{}%", css_number(f64::from(length.value())))),
        };
        match self {
            Self::Length => length(),
            Self::Percentage => percentage(),
            Self::LengthPercentage => length().or_else(percentage).or_else(|| {
                let length = math()?.length_for(StyleProperty::X, lengths)?;
                let offset = f64::from(length.calc_offset());
                Some(format!(
                    "calc({}% {} {}px)",
                    css_number(f64::from(length.value())),
                    if offset < 0.0 { '-' } else { '+' },
                    css_number(offset.abs())
                ))
            }),
            Self::Number => number().map(css_number),
            Self::Integer => match token {
                Some(Token::Number {
                    value,
                    integer: true,
                }) => Some(css_number(*value)),
                Some(_) => None,
                // `calc()` rounds to the nearest integer, halves up.
                None => math()?
                    .number(lengths)
                    .map(|value| css_number((value + 0.5).floor())),
            },
            Self::Angle => unit(
                &[
                    ("deg", 1.0),
                    ("grad", 0.9),
                    ("rad", 180.0 / std::f64::consts::PI),
                    ("turn", 360.0),
                ],
                "deg",
            ),
            Self::Time => unit(&[("s", 1.0), ("ms", 0.001)], "s"),
            Self::Resolution => unit(
                &[
                    ("dppx", 1.0),
                    ("x", 1.0),
                    ("dpi", 1.0 / 96.0),
                    ("dpcm", 2.54 / 96.0),
                ],
                "dppx",
            ),
            Self::Color => whole(StyleProperty::BackgroundColor),
            Self::Image => whole(StyleProperty::BackgroundImages).filter(|text| text != "none"),
            Self::Url => match value {
                ComponentValue::Token(Token::Url(_)) => Some(text.clone()),
                ComponentValue::Function(name, _) if name.eq_ignore_ascii_case("url") => {
                    Some(text.clone())
                }
                _ => None,
            },
            Self::TransformFunction => match value {
                ComponentValue::Function(..) => whole(StyleProperty::Transform),
                _ => None,
            },
            Self::CustomIdent => value
                .ident()
                .filter(|name| is_custom_ident(name))
                .map(str::to_owned),
            Self::Text => matches!(token, Some(Token::String(_))).then(|| text.clone()),
            Self::Word(word) => value.ident().filter(|name| name == word).map(str::to_owned),
            Self::TransformList => None,
        }
    }
}

fn css_number(value: f64) -> String {
    crate::media_query::css_number(value)
}

impl PropertyRegistration {
    /// Check an `@property` rule's descriptors, given as name and value.
    /// `Err` says why CSS drops the rule.
    pub fn new(name: &str, descriptors: &[(String, String)]) -> Result<Self, String> {
        let name = name.trim();
        if crate::CustomPropertyName::new(name).is_err() || name == "--" {
            return Err(format!(
                "`@property {name}`: expected a custom property name, such as `--size`"
            ));
        }
        let descriptor = |wanted: &str| {
            descriptors
                .iter()
                .rev()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.trim())
        };
        let syntax =
            descriptor("syntax").ok_or_else(|| format!("`@property {name}` needs a `syntax`"))?;
        let syntax_text = match component_values(syntax).as_slice() {
            [ComponentValue::Token(Token::String(text))] => text.clone(),
            _ => {
                return Err(format!(
                    "`@property {name}`: `syntax` is a string, such as \"<length>\""
                ))
            }
        };
        let syntax = PropertySyntax::parse(&syntax_text)
            .ok_or_else(|| format!("`@property {name}`: unknown syntax \"{syntax_text}\""))?;
        let inherits = match descriptor("inherits") {
            Some(value) if value.eq_ignore_ascii_case("true") => true,
            Some(value) if value.eq_ignore_ascii_case("false") => false,
            _ => {
                return Err(format!(
                    "`@property {name}` needs `inherits: true` or `inherits: false`"
                ))
            }
        };
        let initial = match descriptor("initial-value") {
            None if syntax == PropertySyntax::Universal => None,
            None => {
                return Err(format!(
                    "`@property {name}` needs an `initial-value` that matches its syntax"
                ))
            }
            Some(text) => Some(independent_value(&syntax, text).ok_or_else(|| {
                format!(
                    "`@property {name}`: the initial value `{text}` does not match \
                     \"{syntax_text}\", or depends on a font or another property"
                )
            })?),
        };
        Ok(Self {
            name: name.to_owned(),
            syntax,
            inherits,
            initial,
        })
    }
}

/// An initial value must be the same everywhere: computed against two
/// different fonts, viewports and roots, it must not change.
fn independent_value(syntax: &PropertySyntax, text: &str) -> Option<String> {
    let value = crate::UnparsedValue::parse(text).ok()?;
    if value.has_references() || value.wide_keyword().is_some() {
        return None;
    }
    let probe = |scale: f32| MathResolver {
        font_size: 16.0 * scale,
        root_font_size: 16.0 * scale,
        viewport: (800.0 * scale, 600.0 * scale),
        ch: 8.0 * scale,
        ex: 8.0 * scale,
        lh: 20.0 * scale,
    };
    let first = syntax.compute(text, &probe(1.0))?;
    (Some(&first) == syntax.compute(text, &probe(2.0)).as_ref()).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver() -> MathResolver {
        MathResolver {
            font_size: 20.0,
            root_font_size: 16.0,
            viewport: (800.0, 600.0),
            ch: 10.0,
            ex: 10.0,
            lh: 24.0,
        }
    }

    // css-properties-values-api-1, sections 2.2 and 5.
    #[test]
    fn values_compute_by_their_syntax() {
        for (syntax, text, wanted) in [
            ("<length>", "2em", Some("40px")),
            ("<length>", "calc(1rem + 4px)", Some("20px")),
            ("<length>", "10%", None),
            ("<length> | <percentage>", "10%", Some("10%")),
            (
                "<length-percentage>",
                "calc(10% + 1em)",
                Some("calc(10% + 20px)"),
            ),
            ("<number>", "0.5", Some("0.5")),
            ("<integer>", "1.5", None),
            ("<angle>", "0.5turn", Some("180deg")),
            ("<time>", "200ms", Some("0.2s")),
            ("<color>", "red", Some("red")),
            ("<color>", "12px", None),
            ("<length>+", "1px  2em", Some("1px 40px")),
            ("<length>#", "1px , 2px", Some("1px, 2px")),
            ("small | large", "large", Some("large")),
            ("small | large", "medium", None),
            ("<custom-ident>", "inherit", None),
            ("*", " a b ", Some("a b")),
        ] {
            let parsed = PropertySyntax::parse(syntax).unwrap();
            assert_eq!(
                parsed.compute(text, &resolver()).as_deref(),
                wanted,
                "{syntax}: {text}"
            );
        }
        for syntax in ["", "<nothing>", "<transform-list>+", "<length", "a b"] {
            assert_eq!(PropertySyntax::parse(syntax), None, "{syntax}");
        }
    }

    #[test]
    fn a_registration_needs_its_descriptors() {
        let of = |list: &[(&str, &str)]| {
            let list: Vec<_> = list
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect();
            PropertyRegistration::new("--size", &list)
        };
        let length = ("syntax", "\"<length>\"");
        let inherits = ("inherits", "false");
        assert_eq!(
            of(&[length, inherits, ("initial-value", "1in")])
                .unwrap()
                .initial
                .as_deref(),
            Some("96px")
        );
        assert!(of(&[length, inherits]).is_err());
        assert!(of(&[length, ("initial-value", "1px")]).is_err());
        assert!(of(&[length, inherits, ("initial-value", "1em")]).is_err());
        assert!(of(&[length, inherits, ("initial-value", "red")]).is_err());
        assert!(of(&[("syntax", "\"*\""), inherits])
            .unwrap()
            .initial
            .is_none());
    }
}

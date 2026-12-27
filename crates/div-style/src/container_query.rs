//! `@container` conditions (CSS Conditional Rules Level 5, section 6).
//!
//! [`parse_container_condition`] reads `<container-name>? <container-query>?`
//! into a [`ContainerQuery`]; [`ContainerQuery::matches`] evaluates it with
//! the three-valued logic of Media Queries 4 against the container the
//! caller chose. The engine picks that container: the nearest ancestor with
//! the query's name that has every axis the query reads
//! ([`ContainerQuery::axes`]).

use crate::css_tokens::{component_values, ComponentValue, Token};
use crate::math::{MathFunction, MathResolver};
use crate::{CssWideKeyword, StyleProperty, WritingMode};
#[doc(hidden)]
pub use crate::{TokenEdge, UnparsedSegment, UnparsedValue};

/// One `@container` rule's condition.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerQuery {
    /// The container's name, when the rule gives one.
    pub name: Option<String>,
    pub condition: Option<ContainerCondition>,
}

/// A container condition, or one parenthesized part of it.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerCondition {
    Size(SizeFeature),
    /// `style(--name)`: the custom property has a value of its own.
    StyleSet(String),
    /// `style(--name: value)`.
    StyleIs(String, UnparsedValue),
    Not(Box<ContainerCondition>),
    And(Vec<ContainerCondition>),
    Or(Vec<ContainerCondition>),
    /// Syntax CSS reads as `<general-enclosed>`: neither true nor false.
    Unknown(String),
}

/// A size feature and what it is compared with.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq)]
pub struct SizeFeature {
    pub feature: SizeFeatureName,
    /// Every comparison must hold; none is the boolean form.
    pub tests: Vec<(SizeComparison, SizeValue)>,
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeFeatureName {
    Width,
    Height,
    InlineSize,
    BlockSize,
    AspectRatio,
    Orientation,
}

/// `feature <op> value`.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeComparison {
    Equal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq)]
pub enum SizeValue {
    /// The text of a length: a dimension, `0` or `calc()`. Font-relative
    /// units read the container's own fonts.
    Length(String),
    Ratio(f64, f64),
    Portrait,
    Landscape,
}

/// The size axes a query reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueriedAxes {
    pub width: bool,
    pub height: bool,
    pub inline: bool,
    pub block: bool,
}

impl QueriedAxes {
    /// Whether the query reads any size, so that only a size container
    /// answers it.
    pub fn any(self) -> bool {
        self.width || self.height || self.inline || self.block
    }

    /// Whether the query reads the block axis of a container with this
    /// writing mode, which only `container-type: size` answers.
    pub fn needs_block_axis(self, mode: WritingMode) -> bool {
        let horizontal = mode.is_horizontal();
        self.block || (self.width && !horizontal) || (self.height && horizontal)
    }
}

/// What a query reads from the chosen container.
pub struct ContainerFacts<'a> {
    /// The content box, physical, in CSS pixels. `None` before the first
    /// layout or without a principal box.
    pub size: Option<(f64, f64)>,
    pub writing_mode: WritingMode,
    pub lengths: MathResolver,
    /// The computed value of a custom property.
    pub custom: &'a dyn Fn(&str) -> Option<String>,
    /// The initial value of a registered custom property.
    pub initial: &'a dyn Fn(&str) -> Option<String>,
}

impl ContainerQuery {
    /// The size axes the condition reads.
    pub fn axes(&self) -> QueriedAxes {
        let mut axes = QueriedAxes::default();
        if let Some(condition) = &self.condition {
            condition.add_axes(&mut axes);
        }
        axes
    }

    /// Whether the condition reads a custom property with `style()`.
    pub fn reads_style(&self) -> bool {
        self.condition
            .as_ref()
            .is_some_and(ContainerCondition::reads_style)
    }

    /// Whether the condition holds for the container. Unknown does not.
    pub fn matches(&self, container: &ContainerFacts) -> bool {
        self.condition
            .as_ref()
            .is_none_or(|condition| condition.evaluate(container) == Some(true))
    }
}

impl ContainerCondition {
    fn add_axes(&self, axes: &mut QueriedAxes) {
        match self {
            Self::Size(size) => match size.feature {
                SizeFeatureName::Width => axes.width = true,
                SizeFeatureName::Height => axes.height = true,
                SizeFeatureName::InlineSize => axes.inline = true,
                SizeFeatureName::BlockSize => axes.block = true,
                SizeFeatureName::AspectRatio | SizeFeatureName::Orientation => {
                    axes.inline = true;
                    axes.block = true;
                }
            },
            Self::Not(inner) => inner.add_axes(axes),
            Self::And(terms) | Self::Or(terms) => {
                terms.iter().for_each(|term| term.add_axes(axes));
            }
            Self::StyleSet(_) | Self::StyleIs(..) | Self::Unknown(_) => {}
        }
    }

    fn reads_style(&self) -> bool {
        match self {
            Self::StyleSet(_) | Self::StyleIs(..) => true,
            Self::Not(inner) => inner.reads_style(),
            Self::And(terms) | Self::Or(terms) => terms.iter().any(Self::reads_style),
            Self::Size(_) | Self::Unknown(_) => false,
        }
    }

    /// `None` is Kleene's unknown.
    fn evaluate(&self, container: &ContainerFacts) -> Option<bool> {
        match self {
            Self::Size(size) => size.evaluate(container),
            Self::StyleSet(name) => {
                let value = (container.custom)(name);
                Some(value.is_some() && value != (container.initial)(name))
            }
            Self::StyleIs(name, wanted) => {
                let actual = (container.custom)(name);
                let initial = (container.initial)(name);
                match wanted.wide_keyword() {
                    Some(CssWideKeyword::Initial) => Some(actual == initial),
                    // The other keywords read the container's own parent.
                    Some(_) => None,
                    None => {
                        let wanted = wanted.substitute(&mut |name| {
                            (container.custom)(name).map(|text| crate::CustomValue::new(&text))
                        });
                        Some(match (wanted, actual) {
                            (Some(wanted), Some(actual)) => same_value(wanted.as_str(), &actual),
                            (None, None) => true,
                            _ => false,
                        })
                    }
                }
            }
            Self::Not(inner) => inner.evaluate(container).map(|value| !value),
            Self::And(terms) => {
                let mut result = Some(true);
                for term in terms {
                    match term.evaluate(container) {
                        Some(false) => return Some(false),
                        None => result = None,
                        Some(true) => {}
                    }
                }
                result
            }
            Self::Or(terms) => {
                let mut result = Some(false);
                for term in terms {
                    match term.evaluate(container) {
                        Some(true) => return Some(true),
                        None => result = None,
                        Some(false) => {}
                    }
                }
                result
            }
            Self::Unknown(_) => None,
        }
    }
}

/// Custom property values compare token by token, so that white space and
/// comments between tokens don't matter.
fn same_value(wanted: &str, actual: &str) -> bool {
    let tokens = |text: &str| -> Vec<Token> {
        let mut out: Vec<Token> = Vec::new();
        for token in crate::css_tokens::tokenize(text.trim()) {
            if token == Token::Whitespace && out.last() == Some(&Token::Whitespace) {
                continue;
            }
            out.push(token);
        }
        out
    };
    tokens(wanted) == tokens(actual)
}

impl SizeFeature {
    fn evaluate(&self, container: &ContainerFacts) -> Option<bool> {
        let (width, height) = container.size?;
        let horizontal = container.writing_mode.is_horizontal();
        let length = match self.feature {
            SizeFeatureName::Width => width,
            SizeFeatureName::Height => height,
            SizeFeatureName::InlineSize if horizontal => width,
            SizeFeatureName::InlineSize => height,
            SizeFeatureName::BlockSize if horizontal => height,
            SizeFeatureName::BlockSize => width,
            SizeFeatureName::AspectRatio => {
                if self.tests.is_empty() {
                    return Some(width > 0.0 && height > 0.0);
                }
                return self.all(|value| match value {
                    // width / height against a / b, without a division by 0.
                    SizeValue::Ratio(a, b) => Some((width * b, height * a)),
                    _ => None,
                });
            }
            SizeFeatureName::Orientation => {
                let portrait = height >= width;
                return match self.tests.first() {
                    None => Some(true),
                    Some((_, SizeValue::Portrait)) => Some(portrait),
                    Some((_, SizeValue::Landscape)) => Some(!portrait),
                    Some(_) => None,
                };
            }
        };
        if self.tests.is_empty() {
            return Some(length > 0.0);
        }
        self.all(|value| match value {
            SizeValue::Length(text) => {
                resolve_length(text, &container.lengths).map(|wanted| (length, wanted))
            }
            _ => None,
        })
    }

    fn all(&self, mut sides: impl FnMut(&SizeValue) -> Option<(f64, f64)>) -> Option<bool> {
        let mut result = true;
        for (comparison, value) in &self.tests {
            let (actual, wanted) = sides(value)?;
            // Sizes are layout units of 1/64 px, so compare at half of one.
            let equal = (actual - wanted).abs() < 1.0 / 128.0;
            result &= match comparison {
                SizeComparison::Equal => equal,
                SizeComparison::Less => !equal && actual < wanted,
                SizeComparison::LessOrEqual => equal || actual < wanted,
                SizeComparison::Greater => !equal && actual > wanted,
                SizeComparison::GreaterOrEqual => equal || actual > wanted,
            };
        }
        Some(result)
    }
}

/// A length's text in CSS pixels, or `None` when it is not a length.
pub fn resolve_length(text: &str, resolver: &MathResolver) -> Option<f64> {
    let text = text.trim();
    let text = if text.contains('(') {
        text.to_owned()
    } else if text.parse::<f64>().is_ok_and(|value| value == 0.0) {
        return Some(0.0);
    } else {
        format!("calc({text})")
    };
    // `x` is a signed length property, so negative results are kept.
    let length = MathFunction::parse(&text)?.length_for(StyleProperty::X, resolver)?;
    length.is_fixed().then(|| f64::from(length.value()))
}

/// Words that `<container-name>` excludes.
const NOT_NAMES: [&str; 10] = [
    "none",
    "and",
    "or",
    "not",
    "default",
    "inherit",
    "initial",
    "unset",
    "revert",
    "revert-layer",
];

/// Whether `name` can be a container's name.
pub fn is_container_name(name: &str) -> bool {
    !NOT_NAMES.iter().any(|word| word.eq_ignore_ascii_case(name))
}

/// Parse an `@container` prelude. `Err` is a condition CSS drops the rule
/// for. The second value lists what Div cannot evaluate: syntax CSS reads
/// as unknown, so that the rule never applies.
pub fn parse_container_condition(text: &str) -> Result<(ContainerQuery, Vec<String>), String> {
    let values = component_values(text);
    let mut parser = Parser {
        values: &values,
        at: 0,
        problems: Vec::new(),
    };
    parser.space();
    let name = match parser.peek().and_then(ComponentValue::ident) {
        Some(name) if is_container_name(name) => {
            let name = name.to_owned();
            parser.at += 1;
            parser.space();
            Some(name)
        }
        _ => None,
    };
    let condition = if parser.at == values.len() {
        None
    } else {
        Some(
            parser
                .condition(Group::Container)
                .filter(|_| parser.at == values.len())
                .ok_or_else(|| format!("`{}` is not a container condition", text.trim()))?,
        )
    };
    if name.is_none() && condition.is_none() {
        return Err("`@container` needs a name or a condition".into());
    }
    Ok((ContainerQuery { name, condition }, parser.problems))
}

/// What a parenthesized leaf may hold.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    /// `(width > 400px)`, `style(...)`.
    Container,
    /// Inside `style()`: `--name: value`.
    Style,
}

struct Parser<'a> {
    values: &'a [ComponentValue],
    at: usize,
    problems: Vec<String>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&ComponentValue> {
        self.values.get(self.at)
    }

    fn space(&mut self) {
        while self.peek().is_some_and(ComponentValue::is_whitespace) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let found = self
            .peek()
            .and_then(ComponentValue::ident)
            .is_some_and(|name| name.eq_ignore_ascii_case(word));
        if found {
            self.at += 1;
            self.space();
        }
        found
    }

    fn condition(&mut self, group: Group) -> Option<ContainerCondition> {
        self.space();
        if self.word("not") {
            return Some(ContainerCondition::Not(Box::new(self.term(group)?)));
        }
        let first = self.term(group)?;
        for (word, build) in [
            ("and", ContainerCondition::And as fn(Vec<_>) -> _),
            ("or", ContainerCondition::Or),
        ] {
            if self.word(word) {
                let mut terms = vec![first, self.term(group)?];
                while self.word(word) {
                    terms.push(self.term(group)?);
                }
                return Some(build(terms));
            }
        }
        Some(first)
    }

    /// One parenthesized part, or a function.
    fn term(&mut self, group: Group) -> Option<ContainerCondition> {
        let value = self.values.get(self.at)?;
        let (parsed, problems) = match value {
            ComponentValue::Block('(', inner) => Self::nested(inner, group),
            ComponentValue::Function(name, inner)
                if group == Group::Container && name.eq_ignore_ascii_case("style") =>
            {
                // `style(--name: value)`, or a condition of such parts.
                match style_feature(inner) {
                    Some(feature) => (Some(feature), Vec::new()),
                    None => Self::nested(inner, Group::Style),
                }
            }
            ComponentValue::Function(..) => (None, Vec::new()),
            _ => return None,
        };
        self.at += 1;
        self.space();
        self.problems.extend(problems);
        Some(parsed.unwrap_or_else(|| {
            let text = crate::media_query::serialize(std::slice::from_ref(value));
            self.problems
                .push(format!("`{text}` is not a container feature Div evaluates"));
            ContainerCondition::Unknown(text)
        }))
    }

    fn nested(inner: &[ComponentValue], group: Group) -> (Option<ContainerCondition>, Vec<String>) {
        let leaf = match group {
            Group::Container => size_feature(inner),
            Group::Style => style_feature(inner),
        };
        if leaf.is_some() {
            return (leaf, Vec::new());
        }
        let mut parser = Parser {
            values: inner,
            at: 0,
            problems: Vec::new(),
        };
        let condition = parser.condition(group).filter(|_| parser.at == inner.len());
        (condition, parser.problems)
    }
}

fn trimmed(mut values: &[ComponentValue]) -> &[ComponentValue] {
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

fn is_delim(value: &ComponentValue, delim: char) -> bool {
    matches!(value, ComponentValue::Token(Token::Delim(found)) if *found == delim)
}

/// `--name` or `--name: value`.
fn style_feature(values: &[ComponentValue]) -> Option<ContainerCondition> {
    let values = trimmed(values);
    let (first, rest) = values.split_first()?;
    let name = first.ident().filter(|name| name.starts_with("--"))?;
    let rest = trimmed(rest);
    match rest.split_first() {
        None => Some(ContainerCondition::StyleSet(name.to_owned())),
        Some((ComponentValue::Token(Token::Colon), value)) => {
            let text = crate::media_query::serialize(trimmed(value));
            Some(ContainerCondition::StyleIs(
                name.to_owned(),
                UnparsedValue::parse(&text).ok()?,
            ))
        }
        Some(_) => None,
    }
}

fn size_feature_name(value: &ComponentValue) -> Option<SizeFeatureName> {
    Some(match value.ident()?.to_ascii_lowercase().as_str() {
        "width" => SizeFeatureName::Width,
        "height" => SizeFeatureName::Height,
        "inline-size" => SizeFeatureName::InlineSize,
        "block-size" => SizeFeatureName::BlockSize,
        "aspect-ratio" => SizeFeatureName::AspectRatio,
        "orientation" => SizeFeatureName::Orientation,
        _ => return None,
    })
}

/// `width`, `min-width: 400px`, `400px <= width < 800px` and so on.
fn size_feature(values: &[ComponentValue]) -> Option<ContainerCondition> {
    let values = trimmed(values);
    let feature = |feature, tests| Some(ContainerCondition::Size(SizeFeature { feature, tests }));
    if let [only] = values {
        return feature(size_feature_name(only)?, Vec::new());
    }
    if let Some(colon) = values
        .iter()
        .position(|value| *value == ComponentValue::Token(Token::Colon))
    {
        let [name] = trimmed(&values[..colon]) else {
            return None;
        };
        let written = name.ident()?.to_ascii_lowercase();
        let (base, comparison) = if let Some(base) = written.strip_prefix("min-") {
            (base, SizeComparison::GreaterOrEqual)
        } else if let Some(base) = written.strip_prefix("max-") {
            (base, SizeComparison::LessOrEqual)
        } else {
            (written.as_str(), SizeComparison::Equal)
        };
        let name = size_feature_name(&ComponentValue::Token(Token::Ident(base.to_owned())))?;
        if name == SizeFeatureName::Orientation && comparison != SizeComparison::Equal {
            return None;
        }
        let value = size_value(name, trimmed(&values[colon + 1..]))?;
        return feature(name, vec![(comparison, value)]);
    }
    let (first, first_length) = comparison_at(values, 0)?;
    let rest = &values[first.0 + first_length..];
    let left = trimmed(&values[..first.0]);
    // `width > 400px`
    if let [name] = left {
        if let Some(name) = size_feature_name(name) {
            if name == SizeFeatureName::Orientation || comparison_at(rest, 0).is_some() {
                return None;
            }
            return feature(name, vec![(first.1, size_value(name, trimmed(rest))?)]);
        }
    }
    // `400px < width`, `400px < width < 800px`
    let second = comparison_at(rest, 0);
    let [name] = trimmed(second.map_or(rest, |((at, _), _)| &rest[..at])) else {
        return None;
    };
    let name = size_feature_name(name).filter(|name| *name != SizeFeatureName::Orientation)?;
    let mut tests = vec![(reversed(first.1), size_value(name, left)?)];
    if let Some(((at, comparison), length)) = second {
        let less = |comparison| {
            matches!(
                comparison,
                SizeComparison::Less | SizeComparison::LessOrEqual
            )
        };
        if first.1 == SizeComparison::Equal
            || comparison == SizeComparison::Equal
            || less(first.1) != less(comparison)
        {
            return None;
        }
        tests.push((comparison, size_value(name, trimmed(&rest[at + length..]))?));
    }
    feature(name, tests)
}

fn reversed(comparison: SizeComparison) -> SizeComparison {
    match comparison {
        SizeComparison::Equal => SizeComparison::Equal,
        SizeComparison::Less => SizeComparison::Greater,
        SizeComparison::LessOrEqual => SizeComparison::GreaterOrEqual,
        SizeComparison::Greater => SizeComparison::Less,
        SizeComparison::GreaterOrEqual => SizeComparison::LessOrEqual,
    }
}

/// The first `<`, `<=`, `>`, `>=` or `=` from `from` on: its position, what
/// it means and how many tokens it takes.
#[allow(clippy::type_complexity)]
fn comparison_at(
    values: &[ComponentValue],
    from: usize,
) -> Option<((usize, SizeComparison), usize)> {
    let at = from
        + values[from..].iter().position(|value| {
            is_delim(value, '<') || is_delim(value, '>') || is_delim(value, '=')
        })?;
    let with_equal = values.get(at + 1).is_some_and(|value| is_delim(value, '='));
    Some(
        match (is_delim(&values[at], '<'), is_delim(&values[at], '>')) {
            (true, _) if with_equal => ((at, SizeComparison::LessOrEqual), 2),
            (true, _) => ((at, SizeComparison::Less), 1),
            (_, true) if with_equal => ((at, SizeComparison::GreaterOrEqual), 2),
            (_, true) => ((at, SizeComparison::Greater), 1),
            _ => ((at, SizeComparison::Equal), 1),
        },
    )
}

fn size_value(feature: SizeFeatureName, values: &[ComponentValue]) -> Option<SizeValue> {
    let number = |value: &ComponentValue| match value {
        ComponentValue::Token(Token::Number { value, .. }) if *value >= 0.0 => Some(*value),
        _ => None,
    };
    match feature {
        SizeFeatureName::Orientation => match values {
            [only] if only.ident()?.eq_ignore_ascii_case("portrait") => Some(SizeValue::Portrait),
            [only] if only.ident()?.eq_ignore_ascii_case("landscape") => Some(SizeValue::Landscape),
            _ => None,
        },
        SizeFeatureName::AspectRatio => {
            let slash = values.iter().position(|value| is_delim(value, '/'));
            let one = |values: &[ComponentValue]| match trimmed(values) {
                [only] => number(only),
                _ => None,
            };
            Some(match slash {
                Some(slash) => SizeValue::Ratio(one(&values[..slash])?, one(&values[slash + 1..])?),
                None => SizeValue::Ratio(one(values)?, 1.0),
            })
        }
        _ => {
            let [only] = values else {
                return None;
            };
            let text = crate::media_query::serialize(values);
            let probe = MathResolver {
                font_size: 16.0,
                root_font_size: 16.0,
                viewport: (100.0, 100.0),
                ch: 8.0,
                ex: 8.0,
                lh: 19.2,
            };
            match only {
                ComponentValue::Token(Token::Dimension { .. } | Token::Number { .. })
                | ComponentValue::Function(..) => {
                    resolve_length(&text, &probe).map(|_| SizeValue::Length(text))
                }
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(
        size: (f64, f64),
        custom: &'a dyn Fn(&str) -> Option<String>,
        initial: &'a dyn Fn(&str) -> Option<String>,
    ) -> ContainerFacts<'a> {
        ContainerFacts {
            size: Some(size),
            writing_mode: WritingMode::HorizontalTb,
            lengths: MathResolver {
                font_size: 20.0,
                root_font_size: 16.0,
                viewport: (800.0, 600.0),
                ch: 10.0,
                ex: 10.0,
                lh: 24.0,
            },
            custom,
            initial,
        }
    }

    fn holds(text: &str, size: (f64, f64)) -> bool {
        let (query, problems) = parse_container_condition(text).unwrap();
        assert!(problems.is_empty(), "{text}: {problems:?}");
        let custom = |name: &str| (name == "--theme").then(|| "dark  blue".to_owned());
        query.matches(&facts(size, &custom, &|_| None))
    }

    // css-conditional-5, sections 6.1 to 6.4.
    #[test]
    fn size_features_compare_the_content_box() {
        assert!(holds("(min-width: 400px)", (400.0, 100.0)));
        assert!(!holds("(min-width: 400px)", (399.0, 100.0)));
        assert!(holds("(width >= 20em)", (400.0, 100.0)));
        assert!(!holds("(width > 20em)", (400.0, 100.0)));
        assert!(holds("(200px < inline-size <= 25rem)", (400.0, 100.0)));
        assert!(holds("(width) and (not (height > 200px))", (400.0, 100.0)));
        assert!(holds("(orientation: landscape)", (400.0, 100.0)));
        assert!(holds("(aspect-ratio = 4/1)", (400.0, 100.0)));
        assert!(holds("(width < calc(10px + 50vw))", (400.0, 100.0)));
        assert!(!holds("(width: 1px) or (height: 1px)", (400.0, 100.0)));
    }

    #[test]
    fn style_features_compare_custom_properties_by_token() {
        assert!(holds("style(--theme: dark blue)", (1.0, 1.0)));
        assert!(!holds("style(--theme: light)", (1.0, 1.0)));
        assert!(holds("style(--theme)", (1.0, 1.0)));
        assert!(holds("style(not (--other))", (1.0, 1.0)));
        assert!(holds(
            "style((--theme) and (--theme: dark blue))",
            (1.0, 1.0)
        ));
    }

    #[test]
    fn names_and_axes_are_kept_apart_from_the_condition() {
        let (query, _) = parse_container_condition("sidebar (height > 1px)").unwrap();
        assert_eq!(query.name.as_deref(), Some("sidebar"));
        assert!(query.axes().needs_block_axis(WritingMode::HorizontalTb));
        let (query, _) = parse_container_condition("sidebar").unwrap();
        assert!(query.condition.is_none());
        let (query, _) = parse_container_condition("not (width > 1px)").unwrap();
        assert!(query.name.is_none());
        for invalid in [
            "",
            "(width > 1px) (height > 1px)",
            "width > 1px",
            "a b (width)",
        ] {
            assert!(parse_container_condition(invalid).is_err(), "{invalid}");
        }
        let (_, problems) = parse_container_condition("(shape: round)").unwrap();
        assert_eq!(problems.len(), 1);
    }
}

//! CSS shorthands: one declaration that sets several longhands.
//!
//! `style!`, `stylesheet!`, `view!`'s static `style:` attributes and the
//! `style` attribute all pass through [`expand`] after `!important` and the
//! declaration's name are read. It turns
//! a shorthand into declarations of its longhands, so the cascade, `var()` and
//! the runtime only ever see longhands:
//!
//! - a CSS-wide keyword goes to every longhand;
//! - a value with `var()` stays pending on every longhand, with a note of its
//!   shorthand, and is expanded after substitution
//!   ([`crate::expand_substituted`]);
//! - any other value is parsed with the shorthand's grammar. A longhand the
//!   value does not mention is reset to its initial value, and one invalid
//!   part makes the whole declaration invalid.
//!
//! Each grammar is in the topic file of its longhands: `literals_box`,
//! `border_literal`, `background_literal`, `font_keywords` and
//! `literals_misc`. This file owns what they share.

use crate::css_tokens::{tokenize, tokenize_spans, Token};
use crate::custom_property::matching_close;
use crate::declaration_block::collapse_whitespace;
use crate::{
    background_literal, border_literal, css_animations, font_keywords, literals_box, literals_misc, parse_value,
    ComputedStyle, CssWideKeyword, StyleProperty, StyleValue, UnparsedValue,
};

/// Longhand declarations, in the order they apply.
pub type Longhands = Vec<(StyleProperty, StyleValue)>;

macro_rules! shorthands {
    ($($variant:ident $name:literal $expand:path => [$($longhand:ident),+ $(,)?];)+) => {
        /// A CSS shorthand Div expands into longhand declarations.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(
            feature = "constructor-tokens",
            derive(crate::constructor_tokens::ConstructorTokens)
        )]
        pub enum Shorthand {
            $($variant),+
        }

        impl Shorthand {
            /// Every shorthand Div expands.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The shorthand's CSS name.
            pub fn css_name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }

            /// The properties the shorthand sets. CSS longhands Div has no
            /// property for are not among them.
            pub fn longhands(self) -> &'static [StyleProperty] {
                match self {
                    $(Self::$variant => &[$(StyleProperty::$longhand),+]),+
                }
            }

            fn parse(self, parts: &[Part]) -> Result<Longhands, String> {
                match self {
                    $(Self::$variant => $expand(self, parts)),+
                }
            }
        }
    };
}

shorthands! {
    Margin "margin" literals_box::sides =>
        [MarginTop, MarginRight, MarginBottom, MarginLeft];
    Padding "padding" literals_box::sides =>
        [PaddingTop, PaddingRight, PaddingBottom, PaddingLeft];
    Inset "inset" literals_box::sides => [Top, Right, Bottom, Left];
    Gap "gap" literals_box::pair => [RowGap, ColumnGap];
    Overflow "overflow" literals_box::pair => [OverflowX, OverflowY];
    Flex "flex" literals_box::flex => [FlexGrow, FlexShrink, FlexBasis];
    FlexFlow "flex-flow" literals_box::flex_flow => [FlexDirection, FlexWrap];
    PlaceContent "place-content" literals_box::place => [AlignContent, JustifyContent];
    PlaceItems "place-items" literals_box::place => [AlignItems, JustifyItems];
    PlaceSelf "place-self" literals_box::place => [AlignSelf, JustifySelf];
    Border "border" border_literal::border => [
        BorderTopWidth, BorderRightWidth, BorderBottomWidth, BorderLeftWidth,
        BorderTopStyle, BorderRightStyle, BorderBottomStyle, BorderLeftStyle,
        BorderTopColor, BorderRightColor, BorderBottomColor, BorderLeftColor,
        BorderImage,
    ];
    BorderTop "border-top" border_literal::line =>
        [BorderTopWidth, BorderTopStyle, BorderTopColor];
    BorderRight "border-right" border_literal::line =>
        [BorderRightWidth, BorderRightStyle, BorderRightColor];
    BorderBottom "border-bottom" border_literal::line =>
        [BorderBottomWidth, BorderBottomStyle, BorderBottomColor];
    BorderLeft "border-left" border_literal::line =>
        [BorderLeftWidth, BorderLeftStyle, BorderLeftColor];
    BorderWidth "border-width" literals_box::sides =>
        [BorderTopWidth, BorderRightWidth, BorderBottomWidth, BorderLeftWidth];
    BorderStyle "border-style" literals_box::sides =>
        [BorderTopStyle, BorderRightStyle, BorderBottomStyle, BorderLeftStyle];
    BorderColor "border-color" literals_box::sides =>
        [BorderTopColor, BorderRightColor, BorderBottomColor, BorderLeftColor];
    BorderRadius "border-radius" border_literal::radius => [
        BorderTopLeftRadiusX, BorderTopRightRadiusX,
        BorderBottomRightRadiusX, BorderBottomLeftRadiusX,
        BorderTopLeftRadiusY, BorderTopRightRadiusY,
        BorderBottomRightRadiusY, BorderBottomLeftRadiusY,
    ];
    Outline "outline" border_literal::line => [OutlineWidth, OutlineStyle, OutlineColor];
    ColumnRule "column-rule" border_literal::line =>
        [ColumnRuleWidth, ColumnRuleStyle, ColumnRuleColor];
    Background "background" background_literal::background => [
        BackgroundLayers, BackgroundLinearGradient, BackgroundAttachment, BackgroundClip,
        BackgroundColor,
    ];
    Font "font" font_keywords::font => [
        FontStyle, FontVariantCaps, FontWeight, FontStretch, FontSize, LineHeight, FontFamily,
        FontVariantLigatures, FontVariantNumeric, FontVariantEastAsian, FontVariantAlternates,
        FontVariantPosition, FontVariantEmoji, FontOpticalSizing, FontSizeAdjust, FontKerning,
        FontFeatureSettings, FontVariationSettings, FontLanguageOverride,
    ];
    Transition "transition" css_animations::transition => [
        TransitionProperty, TransitionDuration, TransitionTimingFunction, TransitionDelay,
        TransitionBehavior,
    ];
    Animation "animation" css_animations::animation => [
        AnimationName, AnimationDuration, AnimationTimingFunction, AnimationDelay,
        AnimationIterationCount, AnimationDirection, AnimationFillMode, AnimationPlayState,
        AnimationComposition,
    ];
    ListStyle "list-style" literals_misc::list_style => [ListStylePosition, ListStyleType];
    GridArea "grid-area" literals_misc::grid_area => [GridRow, GridColumn];
    Columns "columns" literals_misc::columns =>
        [ColumnWidth, ColumnCount, ColumnHeight, ColumnWrap];
    TextDecoration "text-decoration" literals_misc::text_decoration => [
        TextDecorationLine, TextDecorationThickness, TextDecorationStyle, TextDecorationColor,
    ];
    Marker "marker" crate::svg_style::reference_shorthand => [MarkerStart, MarkerMid, MarkerEnd];
    Mask "mask" crate::svg_style::reference_shorthand => [MaskImage];
}

impl Shorthand {
    /// The shorthand with this lowercase CSS name.
    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|shorthand| shorthand.css_name() == name)
    }

    /// The longhand declarations of a value without CSS-wide keywords or
    /// `var()`.
    pub fn expand(self, text: &str) -> Result<Vec<(StyleProperty, StyleValue)>, String> {
        let parts = parts(text);
        if parts.is_empty() {
            return Err(format!("`{}` has no value", self.css_name()));
        }
        self.parse(&parts)
    }
}

/// The property a declaration's lowercase name sets when it is no shorthand.
#[doc(hidden)]
pub fn longhand(name: &str) -> Option<StyleProperty> {
    match name {
        // Div's schema names this longhand after its shorthand.
        "list-style-type" => Some(StyleProperty::ListStyleType),
        _ => StyleProperty::from_css_name(name),
    }
}

/// The longhand declarations `name: value` stands for: the property itself,
/// or a shorthand's longhands. `raw` keeps the source's whitespace, which a
/// value with `var()` serializes. `None` when Div has no such property.
#[doc(hidden)]
pub fn expand(name: &str, raw: &str) -> Option<Result<Longhands, String>> {
    let name = name.to_ascii_lowercase();
    if let Some(shorthand) = Shorthand::from_css_name(&name) {
        return Some(expand_shorthand(shorthand, raw));
    }
    longhand(&name).map(|property| {
        let value = match deferred(raw)? {
            Some(value) => value,
            None => parse_value(property, &collapse_whitespace(raw))?,
        };
        Ok(vec![(property, value)])
    })
}

fn expand_shorthand(shorthand: Shorthand, raw: &str) -> Result<Longhands, String> {
    let value = match deferred(raw)? {
        None => return shorthand.expand(&collapse_whitespace(raw)),
        Some(StyleValue::Unparsed(value)) => StyleValue::Unparsed(value.in_shorthand(shorthand)),
        Some(value) => value,
    };
    Ok(shorthand
        .longhands()
        .iter()
        .map(|&property| (property, value.clone()))
        .collect())
}

/// A value that is only typed when the element's style is computed: a
/// CSS-wide keyword, or text with `var()`.
fn deferred(raw: &str) -> Result<Option<StyleValue>, String> {
    if let Some(keyword) = CssWideKeyword::from_css(raw.trim()) {
        return Ok(Some(StyleValue::Wide(keyword)));
    }
    if raw.to_ascii_lowercase().contains("var(") {
        let value = UnparsedValue::parse(raw).map_err(|error| error.0)?;
        if value.has_references() {
            return Ok(Some(StyleValue::Unparsed(value)));
        }
    }
    Ok(None)
}

/// One component value of a shorthand: a token, or a whole function or
/// block. Whitespace only separates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Part<'a> {
    pub text: &'a str,
    kind: PartKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PartKind {
    Ident,
    Text,
    Other,
}

impl<'a> Part<'a> {
    pub fn is_ident(&self) -> bool {
        self.kind == PartKind::Ident
    }

    pub fn is_string(&self) -> bool {
        self.kind == PartKind::Text
    }

    /// Whether the part is this keyword, or this `/` or `,`.
    pub fn is(&self, text: &str) -> bool {
        self.text.eq_ignore_ascii_case(text)
    }

    /// The name an identifier or string stands for, without quotes and
    /// escapes.
    pub fn decoded(&self) -> String {
        match tokenize(self.text).into_iter().next() {
            Some(Token::Ident(name) | Token::String(name)) => name,
            _ => self.text.to_owned(),
        }
    }
}

pub(crate) fn parts(value: &str) -> Vec<Part<'_>> {
    let tokens = tokenize_spans(value);
    let mut parts = Vec::new();
    let mut index = 0;
    while let Some((token, range)) = tokens.get(index) {
        let (kind, last) = match token {
            Token::Whitespace => {
                index += 1;
                continue;
            }
            Token::Ident(_) => (PartKind::Ident, index),
            Token::String(_) => (PartKind::Text, index),
            Token::Function(_) | Token::OpenParen | Token::OpenBracket | Token::OpenBrace => (
                PartKind::Other,
                matching_close(&tokens, index).min(tokens.len() - 1),
            ),
            _ => (PartKind::Other, index),
        };
        parts.push(Part {
            text: &value[range.start..tokens[last].1.end],
            kind,
        });
        index = last + 1;
    }
    parts
}

/// The property's initial value, which a shorthand resets it to.
pub(crate) fn initial(property: StyleProperty) -> (StyleProperty, StyleValue) {
    (
        property,
        crate::value_from_computed(&ComputedStyle::initial(), property),
    )
}

/// `text` as a value of `property` inside a shorthand.
fn part_value(property: StyleProperty, text: &str) -> Option<StyleValue> {
    if border_literal::is_bare_width(property, text) {
        return None;
    }
    parse_value(property, text).ok()
}

/// `part` as a value of `property`, or an error that names both.
pub(crate) fn component(
    shorthand: Shorthand,
    property: StyleProperty,
    part: &Part,
) -> Result<(StyleProperty, StyleValue), String> {
    part_value(property, part.text)
        .map(|value| (property, value))
        .ok_or_else(|| unexpected(shorthand, part, &[property]))
}

/// Parts in any order, each a value of one of `properties`, as `||` in a CSS
/// grammar. A property takes one part at most, and one without a part is reset
/// to its initial value.
pub(crate) fn any_order(
    shorthand: Shorthand,
    properties: &[StyleProperty],
    parts: &[Part],
) -> Result<Longhands, String> {
    let mut values: Vec<Option<StyleValue>> = vec![None; properties.len()];
    for part in parts {
        let slot = properties
            .iter()
            .zip(&values)
            .position(|(property, value)| {
                value.is_none() && part_value(*property, part.text).is_some()
            });
        let Some(slot) = slot else {
            let taken = properties
                .iter()
                .find(|property| part_value(**property, part.text).is_some());
            return Err(match taken {
                Some(property) => repeated(shorthand, part, *property),
                None => unexpected(shorthand, part, properties),
            });
        };
        values[slot] = part_value(properties[slot], part.text);
    }
    Ok(properties
        .iter()
        .zip(values)
        .map(|(property, value)| match value {
            Some(value) => (*property, value),
            None => initial(*property),
        })
        .collect())
}

/// `part` fits none of `longhands`.
pub(crate) fn unexpected(shorthand: Shorthand, part: &Part, longhands: &[StyleProperty]) -> String {
    let names: Vec<_> = longhands
        .iter()
        .map(|property| format!("`{}`", longhand_name(*property)))
        .collect();
    let names = match names.as_slice() {
        [name] => name.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
        [] => format!("a longhand of `{}`", shorthand.css_name()),
    };
    format!(
        "`{}` in `{}` is not a value for {names}",
        part.text,
        shorthand.css_name()
    )
}

/// `part` is a second value for `longhand`.
pub(crate) fn repeated(shorthand: Shorthand, part: &Part, longhand: StyleProperty) -> String {
    format!(
        "`{}` in `{}` is a second value for `{}`",
        part.text,
        shorthand.css_name(),
        longhand_name(longhand)
    )
}

fn longhand_name(property: StyleProperty) -> &'static str {
    match property {
        StyleProperty::ListStyleType => "list-style-type",
        StyleProperty::BorderTopLeftRadiusX | StyleProperty::BorderTopLeftRadiusY => {
            "border-top-left-radius"
        }
        StyleProperty::BorderTopRightRadiusX | StyleProperty::BorderTopRightRadiusY => {
            "border-top-right-radius"
        }
        StyleProperty::BorderBottomRightRadiusX | StyleProperty::BorderBottomRightRadiusY => {
            "border-bottom-right-radius"
        }
        StyleProperty::BorderBottomLeftRadiusX | StyleProperty::BorderBottomLeftRadiusY => {
            "border-bottom-left-radius"
        }
        _ => property.metadata().css_name,
    }
}

#[cfg(test)]
#[path = "shorthand_tests.rs"]
mod tests;

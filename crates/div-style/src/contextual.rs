//! Values that need their element: relative lengths, math functions,
//! `currentcolor` and the colours of a colour scheme, anywhere in a value.
//!
//! Most of Div's typed values hold pixels. A value such as
//! `0 0 0 0.25rem color-mix(in oklab, currentcolor 50%, transparent)` for
//! `box-shadow` is therefore checked when it is parsed and kept as text. When
//! the element's style is computed, its lengths are written in pixels and its
//! colours as absolute colours, and the property's grammar reads the result.
//!
//! [`parse`] is the fallback of [`crate::parse_value`]: a value the grammar
//! reads by itself never comes here.

use std::cell::Cell;
use std::sync::Arc;

use crate::anchor_functions;
use crate::css_math::{evaluate, is_math_function};
use crate::css_tokens::{component_values, tokenize_spans, ComponentValue, Token};
use crate::custom_property::matching_close;
use crate::platform_colors::UsedColors;
use crate::system_colors::{system_color, used_system_color};
use crate::{Color, FontRelativeLengthMetrics, Longhands, Shorthand, StyleProperty, StyleValue};

const FONT_METRICS: u8 = 1;
const FONT_WEIGHT: u8 = 1 << 6;
/// The value names an image.
const IMAGES: u8 = 1 << 5;
const COLORS: u8 = 2;
const LENGTHS: u8 = 4;
const ROOT_METRICS: u8 = 8;
/// The value uses a container query length.
const CONTAINER: u8 = 1 << 4;
/// The value uses `anchor()` or `anchor-size()`, or is `anchor-center`.
const ANCHORS: u8 = 1 << 7;

/// A checked value whose lengths or colours depend on the element.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContextualValue {
    text: Arc<str>,
    needs: u8,
    /// The shorthand the text is a value of, when it is read whole.
    shorthand: Option<Shorthand>,
}

/// What an element's relative lengths resolve against.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct LengthContext {
    pub font_size: f32,
    pub root_font_size: f32,
    pub viewport: (f32, f32),
    pub metrics: FontRelativeLengthMetrics,
}

impl LengthContext {
    /// Without a selected font, the metric units take the fallbacks of
    /// [`crate::LengthValue::resolve`].
    pub fn without_font(font_size: f32, root_font_size: f32, viewport: (f32, f32)) -> Self {
        Self {
            font_size,
            root_font_size,
            viewport,
            metrics: FontRelativeLengthMetrics {
                ch: font_size * 0.5,
                ex: font_size * 0.5,
                lh: font_size * 1.2,
            },
        }
    }

    fn pixels(&self, unit: &str) -> Option<f64> {
        let (width, height) = self.viewport;
        let viewport = match unit.strip_prefix(['s', 'l', 'd']) {
            Some(rest) if rest.starts_with('v') => rest,
            _ => unit,
        };
        Some(f64::from(match viewport {
            "em" | "ic" => self.font_size,
            "rem" | "ric" => self.root_font_size,
            "ch" => self.metrics.ch,
            "ex" => self.metrics.ex,
            "lh" => self.metrics.lh,
            "rch" | "rex" => self.root_font_size * 0.5,
            "rlh" => self.root_font_size * 1.2,
            // Div's viewport has no browser controls that come and go, so the
            // small, large and dynamic viewports are one.
            "vw" | "vi" => width / 100.0,
            "vh" | "vb" => height / 100.0,
            "vmin" => width.min(height) / 100.0,
            "vmax" => width.max(height) / 100.0,
            // `bind_container` has written these for an element. What is left
            // is without a container, where the small viewport counts.
            "cqw" | "cqi" => width / 100.0,
            "cqh" | "cqb" => height / 100.0,
            "cqmin" => width.min(height) / 100.0,
            "cqmax" => width.max(height) / 100.0,
            _ => return None,
        }))
    }
}

thread_local! {
    /// Whether a value is being read for an element. Only then may a length
    /// be a calculation tree, which has no constructor for `style!`.
    static RESOLVING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn resolving() -> bool {
    RESOLVING.get()
}

/// `text` as a value of `property` that depends on its element, if it has
/// such a part and is valid.
pub(crate) fn parse(property: StyleProperty, text: &str) -> Option<StyleValue> {
    if resolving() {
        return None;
    }
    // A percentage is of the font size (CSS Text 4, section 8).
    let relative;
    let mut text = text;
    if matches!(
        property,
        StyleProperty::LetterSpacing | StyleProperty::WordSpacing
    ) {
        if let Some(percent) = text.strip_suffix('%').and_then(crate::literals_box::number) {
            relative = format!("{}em", percent / 100.0);
            text = &relative;
        }
    }
    let completed = crate::shadow_literal::with_colors(property, text);
    let text = completed.as_deref().unwrap_or(text);
    let (mut needs, math) = needs(text);
    if !matches!(
        property,
        StyleProperty::BackgroundImages | StyleProperty::BorderImage | StyleProperty::MaskImages
    ) {
        needs &= !IMAGES;
    }
    if needs == 0 && !math {
        return None;
    }
    if needs & ANCHORS != 0 {
        // Any length in place of a function has to give a value, and so has
        // every fallback.
        for found in [Some(1.0), None] {
            let probe = anchor_functions::substitute(property, text, &|_, _| found).ok()?;
            let Some(probe) = probe else { continue };
            let is_value = |text: &str| {
                let value = ContextualValue {
                    text: Arc::from(text),
                    needs: needs & !ANCHORS,
                    shorthand: None,
                };
                let sample = LengthContext::without_font(16.0, 16.0, (800.0, 600.0));
                value.resolve(property, &sample).is_some()
            };
            if !is_value(&probe) {
                return None;
            }
        }
        return Some(StyleValue::Contextual(ContextualValue {
            text: Arc::from(text),
            needs,
            shorthand: None,
        }));
    }
    let value = ContextualValue {
        text: Arc::from(text),
        needs,
        shorthand: None,
    };
    let sample = LengthContext::without_font(16.0, 16.0, (800.0, 600.0));
    let probe = value
        .bind_colors(Color::BLACK, false, UsedColors::default())
        .resolve(property, &sample)?;
    // A calculation of absolute values is the same for every element.
    let has_tree = ["min(", "max(", "clamp("]
        .iter()
        .any(|name| text.to_ascii_lowercase().contains(name));
    if needs == 0 && !(has_tree && text.contains('%')) {
        return Some(probe);
    }
    Some(StyleValue::Contextual(value))
}

/// `text` as a value of a shorthand that is read whole: each longhand takes
/// its part for the element.
pub(crate) fn parse_shorthand(shorthand: Shorthand, text: &str) -> Option<Longhands> {
    if resolving() {
        return None;
    }
    let (mut needs, math) = needs(text);
    if !matches!(
        shorthand,
        Shorthand::Background
            | Shorthand::BackgroundImage
            | Shorthand::Mask
            | Shorthand::MaskImage
            | Shorthand::BorderImage
    ) {
        needs &= !IMAGES;
    }
    // The shorthands of insets and margins give each part to a longhand, and
    // no other takes a value from an anchor.
    if (needs == 0 && !math) || needs & ANCHORS != 0 {
        return None;
    }
    let value = ContextualValue {
        text: Arc::from(text),
        needs,
        shorthand: Some(shorthand),
    };
    let sample = LengthContext::without_font(16.0, 16.0, (800.0, 600.0));
    let probe = value.bind_colors(Color::BLACK, false, UsedColors::default());
    shorthand
        .longhands()
        .iter()
        .map(|&longhand| {
            probe.resolve(longhand, &sample)?;
            Some((longhand, StyleValue::Contextual(value.clone())))
        })
        .collect()
}

/// What the value depends on, and whether it has a math function.
fn needs(text: &str) -> (u8, bool) {
    let mut needs = if crate::image_url::names_image(text) {
        IMAGES
    } else if anchor_functions::is_anchor_center(text) {
        ANCHORS
    } else {
        0
    };
    let mut math = false;
    for (token, _) in tokenize_spans(text) {
        match token {
            Token::Dimension { unit, .. } => {
                needs |= match unit.to_ascii_lowercase().as_str() {
                    "ch" | "ex" | "lh" => FONT_METRICS | LENGTHS,
                    "rch" | "rex" | "rlh" => ROOT_METRICS | LENGTHS,
                    "cqw" | "cqh" | "cqi" | "cqb" | "cqmin" | "cqmax" => CONTAINER | LENGTHS,
                    unit if LengthContext::without_font(1.0, 1.0, (1.0, 1.0))
                        .pixels(unit)
                        .is_some() =>
                    {
                        LENGTHS
                    }
                    _ => 0,
                };
            }
            Token::Function(name) if is_math_function(&name) => math = true,
            Token::Function(name) if anchor_functions::is_anchor_function(&name) => {
                needs |= ANCHORS;
            }
            Token::Function(name) if name.eq_ignore_ascii_case("light-dark") => needs |= COLORS,
            Token::Ident(name)
                if name.eq_ignore_ascii_case("currentcolor")
                    || system_color(&name, false).is_some() =>
            {
                needs |= COLORS;
            }
            Token::Ident(name)
                if name.eq_ignore_ascii_case("bolder") || name.eq_ignore_ascii_case("lighter") =>
            {
                needs |= FONT_WEIGHT;
            }
            _ => {}
        }
    }
    (needs, math)
}

impl ContextualValue {
    /// A value `style!` or `stylesheet!` has checked.
    #[doc(hidden)]
    pub fn from_checked(text: &str) -> Self {
        Self {
            text: Arc::from(text),
            needs: needs(text).0,
            shorthand: None,
        }
    }

    /// The same text as a value of `shorthand`, held by one of its longhands.
    #[doc(hidden)]
    pub fn in_shorthand(mut self, shorthand: Shorthand) -> Self {
        self.shorthand = Some(shorthand);
        self
    }

    /// The value's text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the value uses `ch`, `ex` or `lh`.
    #[doc(hidden)]
    pub fn depends_on_font_metrics(&self) -> bool {
        self.needs & FONT_METRICS != 0
    }

    /// Whether the value uses `rch`, `rex` or `rlh`.
    #[doc(hidden)]
    pub fn depends_on_root_metrics(&self) -> bool {
        self.needs & ROOT_METRICS != 0
    }

    /// Whether the value uses `currentcolor`, `light-dark()` or a system
    /// colour.
    #[doc(hidden)]
    pub fn depends_on_colors(&self) -> bool {
        self.needs & COLORS != 0
    }

    /// Whether the value's colour is a system colour itself, not one made
    /// from it in a function, except for the one `light-dark()` chooses.
    /// `current` says whether `currentcolor` counts.
    pub(crate) fn names_system_color(&self, current: bool, dark: bool) -> bool {
        names_system_color(&self.text, current, dark)
    }

    /// The value with the element's colours written into it.
    #[doc(hidden)]
    pub fn bind_colors(&self, current: Color, dark: bool, used: UsedColors<'_>) -> Self {
        if !self.depends_on_colors() {
            return self.clone();
        }
        let mut out = String::with_capacity(self.text.len());
        write_colors(&self.text, current, dark, used, &mut out);
        Self {
            text: Arc::from(out),
            needs: self.needs & !COLORS,
            shorthand: self.shorthand,
        }
    }

    /// Whether the value uses `bolder` or `lighter`.
    #[doc(hidden)]
    pub fn depends_on_font_weight(&self) -> bool {
        self.needs & FONT_WEIGHT != 0
    }

    /// The value with the weight that `bolder` and `lighter` are for a parent
    /// of `weight` (CSS Fonts 4, section 2.2.1).
    #[doc(hidden)]
    pub fn bind_font_weight(&self, weight: f32) -> Self {
        if !self.depends_on_font_weight() {
            return self.clone();
        }
        let mut out = String::with_capacity(self.text.len());
        let mut copied = 0;
        for (token, span) in tokenize_spans(&self.text) {
            let bound = match token {
                Token::Ident(name) if name.eq_ignore_ascii_case("bolder") => match weight {
                    ..350.0 => 400.0,
                    ..550.0 => 700.0,
                    ..900.0 => 900.0,
                    _ => weight,
                },
                Token::Ident(name) if name.eq_ignore_ascii_case("lighter") => match weight {
                    ..100.0 => weight,
                    ..550.0 => 100.0,
                    ..750.0 => 400.0,
                    _ => 700.0,
                },
                _ => continue,
            };
            out.push_str(&self.text[copied..span.start]);
            out.push_str(&format!("{bound}"));
            copied = span.end;
        }
        out.push_str(&self.text[copied..]);
        Self {
            text: Arc::from(out),
            needs: self.needs & !FONT_WEIGHT,
            shorthand: self.shorthand,
        }
    }

    /// The value with the root element's `rch`, `rex` and `rlh` in pixels.
    #[doc(hidden)]
    pub fn bind_root_metrics(&self, root: FontRelativeLengthMetrics) -> Self {
        let pixels = |unit: &str| {
            Some(f64::from(match unit {
                "rch" => root.ch,
                "rex" => root.ex,
                "rlh" => root.lh,
                _ => return None,
            }))
        };
        Self {
            text: Arc::from(write_lengths(&self.text, &pixels)),
            needs: self.needs & !ROOT_METRICS,
            shorthand: self.shorthand,
        }
    }

    /// Whether the value uses a container query length.
    #[doc(hidden)]
    pub fn depends_on_container(&self) -> bool {
        self.needs & CONTAINER != 0
    }

    /// The value with its container query lengths in pixels. `size` is that of
    /// the nearest container in each axis, and `cqi` is a width unless
    /// `vertical` (CSS Conditional Rules 5, section 7).
    #[doc(hidden)]
    pub fn bind_container(&self, (width, height): (f32, f32), vertical: bool) -> Self {
        let (width, height) = (f64::from(width), f64::from(height));
        let pixels = |unit: &str| {
            Some(match unit {
                "cqw" => width / 100.0,
                "cqh" => height / 100.0,
                "cqi" => (if vertical { height } else { width }) / 100.0,
                "cqb" => (if vertical { width } else { height }) / 100.0,
                "cqmin" => width.min(height) / 100.0,
                "cqmax" => width.max(height) / 100.0,
                _ => return None,
            })
        };
        Self {
            text: Arc::from(write_lengths(&self.text, &pixels)),
            needs: self.needs & !CONTAINER,
            shorthand: self.shorthand,
        }
    }

    /// Whether the value uses `anchor()` or `anchor-size()`, or is
    /// `anchor-center`.
    #[doc(hidden)]
    pub fn depends_on_anchors(&self) -> bool {
        self.needs & ANCHORS != 0
    }

    /// The value's text with its relative lengths in pixels. Its anchor
    /// functions stay.
    #[doc(hidden)]
    pub fn with_pixel_lengths(&self, context: &LengthContext) -> Arc<str> {
        Arc::from(write_lengths(&self.text, &|unit| context.pixels(unit)))
    }

    /// The typed value of `property` for `text`, whose lengths are in pixels,
    /// with what `find` gives for each anchor function; `None` when it is
    /// invalid at computed-value time.
    #[doc(hidden)]
    pub fn resolve_anchored(
        property: StyleProperty,
        text: &str,
        find: &dyn Fn(Option<&str>, crate::anchor_functions::AnchorQuery) -> Option<f64>,
    ) -> Option<StyleValue> {
        let text = anchor_functions::substitute(property, text, find).ok()??;
        Self {
            text: Arc::from(text),
            needs: 0,
            shorthand: None,
        }
        .resolve(
            property,
            &LengthContext::without_font(16.0, 16.0, (0.0, 0.0)),
        )
    }

    /// The typed value for an element. Colours still in the text count as
    /// black on a light scheme.
    #[doc(hidden)]
    pub fn resolve(&self, property: StyleProperty, context: &LengthContext) -> Option<StyleValue> {
        if self.depends_on_anchors() {
            // Without an anchor the fallbacks count, and a value without one
            // is invalid at computed-value time.
            let text = self.with_pixel_lengths(context);
            return Some(
                Self::resolve_anchored(property, &text, &|_, _| None).unwrap_or_else(|| {
                    crate::value_from_computed(&crate::ComputedStyle::initial(), property)
                }),
            );
        }
        let bound;
        let text = if self.depends_on_colors() {
            bound = self.bind_colors(Color::BLACK, false, UsedColors::default());
            &bound.text
        } else {
            &self.text
        };
        if self.depends_on_font_weight() {
            return self.bind_font_weight(400.0).resolve(property, context);
        }
        let lengths = write_lengths(text, &|unit| context.pixels(unit));
        let previous = RESOLVING.replace(true);
        // A calculation outside the property's range takes the nearest value
        // in it: zero for a length that may not be negative, a whole number
        // for an integer (CSS Values 4, 10.12).
        let value = [Range::Any, Range::Integer, Range::NotNegative]
            .into_iter()
            .find_map(|range| {
                let text = write_math(&lengths, range)?;
                if let Some(shorthand) = self.shorthand {
                    return shorthand
                        .expand(&text)
                        .ok()?
                        .into_iter()
                        .find(|(longhand, _)| *longhand == property)
                        .map(|(_, value)| value);
                }
                crate::property::parse_literal(property, &text)
                    .or_else(|_| {
                        crate::property::parse_literal(
                            property,
                            &crate::inline_style::lowercase_outside_strings(&text),
                        )
                    })
                    .ok()
            });
        RESOLVING.set(previous);
        value.filter(|value| !matches!(value, StyleValue::Contextual(_)))
    }
}

/// An absolute colour that parses to exactly this one.
fn color_css(color: Color) -> String {
    let bytes = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round());
    let [r, g, b] = bytes;
    if bytes.iter().all(|byte| (0.0..=255.0).contains(byte))
        && Color::from_rgba8(r as u8, g as u8, b as u8, 255) == (Color { a: 1.0, ..color })
    {
        let alpha = (color.a * 255.0).round();
        if color.a == 1.0 {
            return format!("rgb({r}, {g}, {b})");
        }
        if alpha / 255.0 == color.a {
            return format!("rgba({r}, {g}, {b}, {})", color.a);
        }
    }
    format!(
        "color(srgb {} {} {} / {})",
        color.r, color.g, color.b, color.a
    )
}

fn names_system_color(text: &str, current: bool, dark: bool) -> bool {
    let tokens = tokenize_spans(text);
    let mut depth = 0;
    let mut index = 0;
    while let Some((token, _)) = tokens.get(index) {
        match token {
            Token::Function(name) if depth == 0 && name.eq_ignore_ascii_case("light-dark") => {
                if let Some((chosen, close)) = light_dark(text, &tokens, index, dark) {
                    if names_system_color(chosen, current, dark) {
                        return true;
                    }
                    index = close;
                }
            }
            Token::Function(_) | Token::OpenParen => depth += 1,
            Token::CloseParen => depth -= 1,
            Token::Ident(name) if depth == 0 => {
                if current && name.eq_ignore_ascii_case("currentcolor")
                    || system_color(name, false).is_some()
                {
                    return true;
                }
            }
            _ => {}
        }
        index += 1;
    }
    false
}

/// The side that the `light-dark()` at `index` chooses, and the index of its
/// closing bracket.
fn light_dark<'a>(
    text: &'a str,
    tokens: &[(Token, std::ops::Range<usize>)],
    index: usize,
    dark: bool,
) -> Option<(&'a str, usize)> {
    let close = matching_close(tokens, index);
    let end = tokens
        .get(close)
        .map_or(text.len(), |(_, close)| close.start);
    let mut depth = 0;
    let (_, comma) = tokens[index + 1..close.min(tokens.len())]
        .iter()
        .find(|(token, _)| {
            match token {
                Token::Function(_) | Token::OpenParen => depth += 1,
                Token::CloseParen => depth -= 1,
                _ => {}
            }
            depth == 0 && *token == Token::Comma
        })?;
    let chosen = if dark {
        &text[comma.end..end]
    } else {
        &text[tokens[index].1.end..comma.start]
    };
    Some((chosen.trim(), close))
}

fn write_colors(text: &str, current: Color, dark: bool, used: UsedColors<'_>, out: &mut String) {
    let tokens = tokenize_spans(text);
    let mut copied = 0;
    let mut index = 0;
    while let Some((token, range)) = tokens.get(index) {
        match token {
            Token::Ident(name) => {
                let color = if name.eq_ignore_ascii_case("currentcolor") {
                    Some(current)
                } else {
                    used_system_color(name, dark, used)
                };
                if let Some(color) = color {
                    out.push_str(&text[copied..range.start]);
                    out.push_str(&color_css(color));
                    copied = range.end;
                }
            }
            Token::Function(name) if name.eq_ignore_ascii_case("light-dark") => {
                if let Some((chosen, close)) = light_dark(text, &tokens, index, dark) {
                    out.push_str(&text[copied..range.start]);
                    write_colors(chosen, current, dark, used, out);
                    copied = tokens.get(close).map_or(text.len(), |(_, close)| close.end);
                    index = close;
                }
            }
            _ => {}
        }
        index += 1;
    }
    out.push_str(&text[copied..]);
}

fn write_lengths(text: &str, pixels: &dyn Fn(&str) -> Option<f64>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (token, range) in tokenize_spans(text) {
        if let Token::Dimension { value, unit, .. } = token {
            if let Some(pixels) = pixels(&unit.to_ascii_lowercase()) {
                out.push_str(&text[copied..range.start]);
                // Outside a calculation the product is a single `float`.
                out.push_str(&format!("{}px", value * pixels + 0.0));
                copied = range.end;
            }
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Range {
    Any,
    NotNegative,
    Integer,
}

/// `text` with every math function replaced by its result.
fn write_math(text: &str, range: Range) -> Option<String> {
    let tokens = tokenize_spans(text);
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while let Some((token, span)) = tokens.get(index) {
        if matches!(token, Token::Function(name) if is_math_function(name)) {
            let close = matching_close(&tokens, index);
            let end = tokens.get(close).map_or(text.len(), |(_, close)| close.end);
            let values = component_values(&text[span.start..end]);
            let [ComponentValue::Function(name, arguments)] = values.as_slice() else {
                return None;
            };
            let Some(value) = evaluate(name, arguments) else {
                // A channel of a relative colour; the grammar reads it.
                index = close + 1;
                continue;
            };
            out.push_str(&text[copied..span.start]);
            match (range, value.integer()) {
                (Range::Integer, Some(integer)) => out.push_str(&integer.to_string()),
                _ => out.push_str(&value.to_css(range == Range::NotNegative)),
            }
            copied = end;
            index = close;
        }
        index += 1;
    }
    out.push_str(&text[copied..]);
    Some(out)
}

#[cfg(feature = "constructor-tokens")]
impl crate::constructor_tokens::ConstructorTokens for ContextualValue {
    fn constructor_tokens(
        &self,
        root: &crate::constructor_tokens::TokenStream,
    ) -> Result<crate::constructor_tokens::TokenStream, crate::constructor_tokens::Unsupported>
    {
        let text = proc_macro2::Literal::string(&self.text);
        let path = crate::constructor_tokens::path(root, &["ContextualValue", "from_checked"]);
        Ok(match self.shorthand {
            Some(shorthand) => {
                let shorthand = shorthand.constructor_tokens(root)?;
                quote::quote!(#path(#text).in_shorthand(#shorthand))
            }
            None => quote::quote!(#path(#text)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_written_into_the_text() {
        let bind = |text, dark| {
            ContextualValue::from_checked(text)
                .bind_colors(
                    Color::from_rgba8(10, 20, 30, 255),
                    dark,
                    UsedColors::default(),
                )
                .text
                .to_string()
        };
        assert_eq!(
            bind("0 0 currentColor, 0 0 light-dark(red, rgb(0 0 1))", true),
            "0 0 rgb(10, 20, 30), 0 0 rgb(0 0 1)"
        );
        assert_eq!(bind("light-dark(Canvas, red)", false), "rgb(255, 255, 255)");
        assert_eq!(bind("Canvas", true), "rgb(18, 18, 18)");
    }

    #[test]
    fn color_text_is_exact() {
        for color in [
            Color::from_rgba8(1, 2, 3, 128),
            Color::from_rgba_f32(0.123_456_79, 1.25, -0.1, 0.3),
        ] {
            assert_eq!(crate::parse_css_color(&color_css(color)), Some(color));
        }
    }
}

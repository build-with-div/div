//! The SVG properties: paint, stroke, geometry, gradient stops, markers and
//! references.
//!
//! Grammar from SVG 2 (sections 7.8, 8, 9, 11.10, 13, 14) and CSS Masking 1.
//! Lengths are kept in user units: the outer `svg`'s transform carries the
//! zoom, so no value here is zoomed.

use crate::shorthand::{component, Longhands, Part, Shorthand};
use crate::{
    LengthValue, RendererStyleValue, StyleColor, StyleProperty, StyleValue, TypographyValue,
};

macro_rules! svg_keywords {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[cfg_attr(feature = "constructor-tokens", derive(crate::constructor_tokens::ConstructorTokens))]
        pub enum $name { $($(#[$variant_doc])* #[doc = concat!("`", $text, "`.")] $variant,)+ }

        impl $name {
            /// The CSS keyword.
            pub fn css_text(self) -> &'static str {
                match self { $(Self::$variant => $text,)+ }
            }

            fn parse(text: &str) -> Option<Self> {
                $(if text.eq_ignore_ascii_case($text) { return Some(Self::$variant); })+
                None
            }
        }
    };
}

svg_keywords! {
    /// `fill-rule` and `clip-rule`.
    SvgFillRule { NonZero = "nonzero", EvenOdd = "evenodd" }
}
svg_keywords! {
    /// `stroke-linecap`.
    SvgLineCap { Butt = "butt", Round = "round", Square = "square" }
}
svg_keywords! {
    /// `stroke-linejoin`.
    SvgLineJoin { Miter = "miter", Round = "round", Bevel = "bevel" }
}
svg_keywords! {
    /// `vector-effect`.
    SvgVectorEffect { None = "none", NonScalingStroke = "non-scaling-stroke" }
}
svg_keywords! {
    /// `shape-rendering`.
    SvgShapeRendering {
        Auto = "auto",
        OptimizeSpeed = "optimizespeed",
        CrispEdges = "crispedges",
        GeometricPrecision = "geometricprecision",
    }
}
svg_keywords! {
    /// `text-anchor`.
    SvgTextAnchor { Start = "start", Middle = "middle", End = "end" }
}
svg_keywords! {
    /// `dominant-baseline`.
    SvgDominantBaseline {
        Auto = "auto",
        UseScript = "use-script",
        NoChange = "no-change",
        ResetSize = "reset-size",
        Ideographic = "ideographic",
        Alphabetic = "alphabetic",
        Hanging = "hanging",
        Mathematical = "mathematical",
        Central = "central",
        Middle = "middle",
        TextAfterEdge = "text-after-edge",
        TextBeforeEdge = "text-before-edge",
    }
}
svg_keywords! {
    /// `mask-type`.
    SvgMaskType { Luminance = "luminance", Alpha = "alpha" }
}
svg_keywords! {
    /// One of the layers `paint-order` orders.
    SvgPaintLayer { Fill = "fill", Stroke = "stroke", Markers = "markers" }
}

/// `paint-order`: the layers in the order they are painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct SvgPaintOrder(pub SvgPaintLayer, pub SvgPaintLayer, pub SvgPaintLayer);

impl SvgPaintOrder {
    /// The shortest text with this meaning: the layers left out are painted
    /// after the others, in the order of `normal`.
    pub fn css_text(self) -> String {
        if self == Self::NORMAL {
            return "normal".to_owned();
        }
        let Self(first, second, third) = self;
        let normal = [Self::NORMAL.0, Self::NORMAL.1, Self::NORMAL.2];
        let rest: Vec<_> = normal.into_iter().filter(|layer| *layer != first).collect();
        if rest == [second, third] {
            first.css_text().to_owned()
        } else {
            format!("{} {}", first.css_text(), second.css_text())
        }
    }

    /// `normal`: fill, stroke, markers.
    pub const NORMAL: Self = Self(
        SvgPaintLayer::Fill,
        SvgPaintLayer::Stroke,
        SvgPaintLayer::Markers,
    );

    /// `normal`, or some of the layers in the order they are painted; the
    /// layers left out follow in the normal order.
    fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("normal") {
            return Some(Self::NORMAL);
        }
        let mut layers = Vec::with_capacity(3);
        for word in text.split_ascii_whitespace() {
            let layer = SvgPaintLayer::parse(word)?;
            if layers.contains(&layer) {
                return None;
            }
            layers.push(layer);
        }
        if layers.is_empty() {
            return None;
        }
        for layer in [
            SvgPaintLayer::Fill,
            SvgPaintLayer::Stroke,
            SvgPaintLayer::Markers,
        ] {
            if !layers.contains(&layer) {
                layers.push(layer);
            }
        }
        Some(Self(layers[0], layers[1], layers[2]))
    }
}

/// `fill` or `stroke`: SVG 2's `<paint>`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum SvgPaintValue {
    /// `none`.
    None,
    /// A color, or `currentcolor`.
    Color(StyleColor),
    /// `context-fill`: the fill of the shape whose marker this is in.
    ContextFill,
    /// `context-stroke`: the stroke of the shape whose marker this is in.
    ContextStroke,
    /// `url()`, a gradient or a pattern.
    Server(Box<SvgPaintServer>),
}

impl SvgPaintValue {
    /// The initial `fill`.
    pub const BLACK: Self = Self::Color(StyleColor::Resolved(crate::Color::BLACK));

    fn parse(text: &str) -> Option<Self> {
        if let Some((href, rest)) = url(text) {
            let fallback = match rest {
                "" => None,
                "none" => Some(Self::None),
                color => Some(Self::Color(style_color(color)?)),
            };
            return Some(Self::Server(Box::new(SvgPaintServer { href, fallback })));
        }
        Some(match text {
            _ if text.eq_ignore_ascii_case("none") => Self::None,
            _ if text.eq_ignore_ascii_case("context-fill") => Self::ContextFill,
            _ if text.eq_ignore_ascii_case("context-stroke") => Self::ContextStroke,
            _ => Self::Color(style_color(text)?),
        })
    }
}

impl From<crate::Color> for SvgPaintValue {
    fn from(color: crate::Color) -> Self {
        Self::Color(StyleColor::Resolved(color))
    }
}

/// The `url()` form of [`SvgPaintValue`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct SvgPaintServer {
    /// What `url()` names, such as `#gradient`.
    pub href: String,
    /// `none` or a color, used when the reference names no paint server.
    pub fallback: Option<SvgPaintValue>,
}

/// `clip-path`, `mask-image` and the `marker` properties: `none` or `url()`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum SvgReference {
    /// `none`.
    None,
    /// What `url()` names, such as `#clip`.
    Url(String),
    /// A basic shape of `clip-path`, for boxes.
    Shape(crate::ClipShape),
}

impl SvgReference {
    /// The `id` of a reference into the same document.
    pub fn fragment(&self) -> Option<&str> {
        match self {
            Self::None | Self::Shape(_) => None,
            Self::Url(href) => href.strip_prefix('#'),
        }
    }

    /// The basic shape of a `clip-path`.
    pub fn shape(&self) -> Option<&crate::ClipShape> {
        match self {
            Self::Shape(shape) => Some(shape),
            Self::None | Self::Url(_) => None,
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("none") {
            return Some(Self::None);
        }
        url(text)
            .filter(|(_, rest)| rest.is_empty())
            .map(|(href, _)| Self::Url(href))
    }
}

/// `stroke-dasharray`: the dashes and gaps, empty for `none`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct SvgDashArray(pub Vec<LengthValue>);

impl SvgDashArray {
    /// Lengths and percentages separated by commas or spaces.
    fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("none") {
            return Some(Self(Vec::new()));
        }
        let mut dashes = Vec::new();
        for part in text.split(',') {
            let mut words = part.split_ascii_whitespace().peekable();
            words.peek()?;
            for word in words {
                dashes.push(length(word, true).filter(|dash| !is_negative(*dash))?);
            }
        }
        Some(Self(dashes))
    }

    /// Each dash through `resolve`.
    #[doc(hidden)]
    pub fn map(&self, resolve: impl Fn(LengthValue) -> LengthValue) -> Self {
        Self(self.0.iter().map(|dash| resolve(*dash)).collect())
    }
}

fn style_color(text: &str) -> Option<StyleColor> {
    if text.eq_ignore_ascii_case("currentcolor") {
        return Some(StyleColor::CurrentColor);
    }
    crate::parse_css_color(text)
        .or_else(|| crate::parse_css_color(&text.to_ascii_lowercase()))
        .map(StyleColor::Resolved)
}

/// Splits `url(...)`, quoted or not, from what follows it.
fn url(text: &str) -> Option<(String, &str)> {
    let head = text.get(..4)?;
    if !head.eq_ignore_ascii_case("url(") {
        return None;
    }
    let body = text[4..].trim_start();
    let (href, rest) = match body.chars().next()? {
        quote @ ('"' | '\'') => {
            let (href, rest) = body[1..].split_once(quote)?;
            (href, rest.trim_start().strip_prefix(')')?)
        }
        _ => {
            let (href, rest) = body.split_once(')')?;
            let href = href.trim_end();
            if href.contains([' ', '\t', '\n', '"', '\'', '(']) {
                return None;
            }
            (href, rest)
        }
    };
    if href.contains('\\') {
        return None;
    }
    Some((href.to_owned(), rest.trim()))
}

/// A length or percentage. `number` accepts a number without a unit, which
/// is in user units.
fn length(text: &str, number: bool) -> Option<LengthValue> {
    let end = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_ascii_digit())
        .map(|(at, _)| at + 1)?;
    let (value, unit) = text.split_at(end);
    if !crate::inline_style::is_css_number(value) {
        return None;
    }
    let value: f64 = value.parse().ok()?;
    let px = |per_unit: f64| LengthValue::px((value * per_unit) as f32);
    let single = value as f32;
    if !single.is_finite() {
        return None;
    }
    Some(match unit.to_ascii_lowercase().as_str() {
        "" if number || value == 0.0 => px(1.0),
        "px" => px(1.0),
        "%" => LengthValue::percent(single),
        "em" => LengthValue::Em(single),
        "rem" => LengthValue::Rem(single),
        "ex" => LengthValue::Ex(single),
        "ch" => LengthValue::Ch(single),
        "lh" => LengthValue::Lh(single),
        "vw" => LengthValue::ViewportWidth(single),
        "vh" => LengthValue::ViewportHeight(single),
        "vmin" => LengthValue::ViewportMin(single),
        "vmax" => LengthValue::ViewportMax(single),
        // CSS Values 4: 1in is 96px.
        "in" => px(96.0),
        "cm" => px(96.0 / 2.54),
        "mm" => px(96.0 / 25.4),
        "q" => px(96.0 / 101.6),
        "pt" => px(96.0 / 72.0),
        "pc" => px(16.0),
        _ => return None,
    })
}

fn is_negative(value: LengthValue) -> bool {
    match value {
        LengthValue::Computed(length) => length.value() < 0.0,
        LengthValue::Em(value)
        | LengthValue::Rem(value)
        | LengthValue::Ex(value)
        | LengthValue::Ch(value)
        | LengthValue::Lh(value)
        | LengthValue::ViewportWidth(value)
        | LengthValue::ViewportHeight(value)
        | LengthValue::ViewportMin(value)
        | LengthValue::ViewportMax(value) => value < 0.0,
    }
}

/// An `<alpha-value>`: a number or a percentage, clamped to 0 to 1.
fn alpha(text: &str) -> Option<f32> {
    let (number, scale) = match text.strip_suffix('%') {
        Some(number) => (number, 100.0),
        None => (text, 1.0),
    };
    if !crate::inline_style::is_css_number(number) {
        return None;
    }
    let value = number.parse::<f64>().ok()? / scale;
    Some(value.clamp(0.0, 1.0) as f32)
}

impl StyleProperty {
    /// The SVG properties whose value is a length or percentage.
    #[doc(hidden)]
    pub fn is_svg_length(self) -> bool {
        matches!(
            self,
            Self::StrokeWidth
                | Self::StrokeDashoffset
                | Self::X
                | Self::Y
                | Self::Cx
                | Self::Cy
                | Self::R
                | Self::Rx
                | Self::Ry
        )
    }

    /// Whether an SVG length may be below zero.
    pub(crate) fn is_signed_svg_length(self) -> bool {
        matches!(
            self,
            Self::StrokeDashoffset | Self::X | Self::Y | Self::Cx | Self::Cy
        )
    }
}

impl crate::ComputedStyle {
    /// Whether the element has a `clip-path`, a reference or the typed inset,
    /// or a `clip` that applies.
    pub fn has_clip_path(&self) -> bool {
        self.clip_path_inset.is_some()
            || self.clip_path != SvgReference::None
            || self.clip_rect().is_some()
    }

    /// Whether the element has a `mask`: a reference or typed layers.
    pub fn has_mask(&self) -> bool {
        !self.mask_layers.is_empty() || self.mask_image != SvgReference::None
    }

    /// `clip-path` and `mask-image` have two fields each, one for references
    /// and one for the typed values, and a line width has its fraction. A
    /// declaration of one replaces the other.
    pub(crate) fn reset_other_sources(&mut self, property: StyleProperty) {
        match property {
            StyleProperty::ClipPath => self.fields.clip_path_inset = None,
            StyleProperty::ClipPathInset => self.fields.clip_path = SvgReference::None,
            StyleProperty::MaskImage => self.fields.mask_layers.clear(),
            StyleProperty::MaskLayers => self.fields.mask_image = SvgReference::None,
            _ => {
                if let Some(index) = crate::border_literal::line_width_index(property) {
                    self.fields.line_width_fractions[index] = None;
                }
            }
        }
    }
}

/// The value of an SVG property's text. `None` when the property is not one
/// of them, `Some(None)` when the value is invalid.
/// Every length may lack its unit, in a style sheet too.
pub(crate) fn parse(property: StyleProperty, text: &str) -> Option<Option<StyleValue>> {
    use RendererStyleValue as V;
    use StyleProperty as P;
    let text = text.trim();
    let value = match property {
        P::Fill => SvgPaintValue::parse(text).map(V::Fill),
        P::Stroke => SvgPaintValue::parse(text).map(V::Stroke),
        P::FillOpacity => alpha(text).map(V::FillOpacity),
        P::StrokeOpacity => alpha(text).map(V::StrokeOpacity),
        P::StopOpacity => alpha(text).map(V::StopOpacity),
        P::FillRule => SvgFillRule::parse(text).map(V::FillRule),
        P::ClipRule => SvgFillRule::parse(text).map(V::ClipRule),
        P::StrokeLinecap => SvgLineCap::parse(text).map(V::StrokeLinecap),
        P::StrokeLinejoin => SvgLineJoin::parse(text).map(V::StrokeLinejoin),
        P::StrokeMiterlimit => Some(text)
            .filter(|text| crate::inline_style::is_css_number(text))
            .and_then(|text| text.parse::<f64>().ok())
            .filter(|limit| *limit >= 0.0)
            .map(|limit| V::StrokeMiterlimit(limit as f32)),
        P::StrokeDasharray => SvgDashArray::parse(text).map(V::StrokeDasharray),
        P::PaintOrder => SvgPaintOrder::parse(text).map(V::PaintOrder),
        P::VectorEffect => SvgVectorEffect::parse(text).map(V::VectorEffect),
        P::ShapeRendering => SvgShapeRendering::parse(text).map(V::ShapeRendering),
        P::TextAnchor => SvgTextAnchor::parse(text).map(V::TextAnchor),
        P::DominantBaseline => SvgDominantBaseline::parse(text).map(V::DominantBaseline),
        P::ClipPath => SvgReference::parse(text).map(V::ClipPath),
        P::MaskImage => SvgReference::parse(text).map(V::MaskImage),
        P::MaskType => SvgMaskType::parse(text).map(V::MaskType),
        P::MarkerStart => SvgReference::parse(text).map(V::MarkerStart),
        P::MarkerMid => SvgReference::parse(text).map(V::MarkerMid),
        P::MarkerEnd => SvgReference::parse(text).map(V::MarkerEnd),
        _ if property.is_svg_length() => {
            if matches!(property, P::Rx | P::Ry) && text.eq_ignore_ascii_case("auto") {
                return Some(Some(StyleValue::Length(LengthValue::auto())));
            }
            if let Some(function) = crate::math::MathFunction::parse(text) {
                return Some(
                    Some(function)
                        .filter(crate::math::MathFunction::is_valid_for_sizing)
                        .map(StyleValue::Math),
                );
            }
            return Some(
                length(text, true)
                    .filter(|value| property.is_signed_svg_length() || !is_negative(*value))
                    .map(StyleValue::Length),
            );
        }
        _ => return None,
    };
    Some(value.map(StyleValue::Renderer))
}

/// Parse an SVG presentation attribute's value: the property's CSS grammar,
/// where a length may lack its unit (SVG 2, section 6.6). `var()` and the
/// CSS-wide keywords work as in a declaration.
#[doc(hidden)]
pub fn parse_presentation_attribute(
    property: StyleProperty,
    text: &str,
) -> Result<StyleValue, String> {
    if let Some(Some(value)) = parse(property, text) {
        return Ok(value);
    }
    if matches!(
        property,
        StyleProperty::Width | StyleProperty::Height | StyleProperty::FontSize
    ) {
        if let Some(value) = length(text.trim(), true).filter(|value| !is_negative(*value)) {
            return Ok(StyleValue::Length(value));
        }
    }
    match crate::expand_declaration(property.metadata().css_name, text) {
        Some(Ok(longhands)) => longhands
            .into_iter()
            .find(|(longhand, _)| *longhand == property)
            .map(|(_, value)| value)
            .ok_or_else(|| format!("no value for `{}`", property.metadata().css_name)),
        Some(Err(error)) => Err(error),
        None => Err(format!(
            "unknown property `{}`",
            property.metadata().css_name
        )),
    }
}

/// In the mask of the properties an SVG element declares itself, the bit of
/// `transform-origin`. An `svg` has a different default inside another one.
#[doc(hidden)]
pub const SVG_TRANSFORM_ORIGIN_DECLARED: u32 = 1 << 31;

/// The inherited properties SVG paint reads. An element shown through `use`
/// inherits them from the `use`, not from its own parent, so paint needs to
/// know which of them the element declares itself: bit `i` of its mask is
/// property `i` here.
#[doc(hidden)]
pub const SVG_INHERITED_PROPERTIES: [StyleProperty; 19] = [
    StyleProperty::Color,
    StyleProperty::Fill,
    StyleProperty::Stroke,
    StyleProperty::FillOpacity,
    StyleProperty::StrokeOpacity,
    StyleProperty::FillRule,
    StyleProperty::ClipRule,
    StyleProperty::StrokeWidth,
    StyleProperty::StrokeLinecap,
    StyleProperty::StrokeLinejoin,
    StyleProperty::StrokeMiterlimit,
    StyleProperty::StrokeDasharray,
    StyleProperty::StrokeDashoffset,
    StyleProperty::PaintOrder,
    StyleProperty::ShapeRendering,
    StyleProperty::MarkerStart,
    StyleProperty::MarkerMid,
    StyleProperty::MarkerEnd,
    StyleProperty::Visibility,
];

/// `marker`, whose one value goes to every longhand (SVG 2, 11.6.4), and
/// `mask`, of which a single `none` or `url()` layer is supported.
pub(crate) fn reference_shorthand(
    shorthand: Shorthand,
    parts: &[Part],
) -> Result<Longhands, String> {
    if let Some(extra) = parts.get(1) {
        return Err(crate::literals_box::extra_part(shorthand, extra, 1));
    }
    shorthand
        .longhands()
        .iter()
        .map(|property| component(shorthand, *property, &parts[0]))
        .collect()
}

/// The paint a color sample of an animation stands for, on an element whose
/// `color` is `current`.
pub(crate) fn color_paint(value: &StyleValue, current: crate::Color) -> Option<SvgPaintValue> {
    let color = match value {
        StyleValue::Color(color) => (*color).into(),
        StyleValue::Typography(TypographyValue::StyleColor(color)) => *color,
        StyleValue::ColorExpression(expression) if expression.is_finite() => {
            StyleColor::Resolved(expression.resolve(current))
        }
        _ => return None,
    };
    Some(SvgPaintValue::Color(color))
}

impl SvgDashArray {
    /// Two dash lists combined value by value, each repeated to their least
    /// common length ("repeatable list", Web Animations 1, section 5.2.2).
    /// `None` when they do not combine: one of them is `none`, or a pair of
    /// lengths does not.
    pub(crate) fn interpolate(
        &self,
        to: &Self,
        blend: impl Fn(LengthValue, LengthValue) -> Option<LengthValue>,
    ) -> Option<Self> {
        fn divisor(a: usize, b: usize) -> usize {
            if b == 0 {
                a
            } else {
                divisor(b, a % b)
            }
        }
        if self.0.is_empty() || to.0.is_empty() {
            return None;
        }
        let count = self.0.len() / divisor(self.0.len(), to.0.len()) * to.0.len();
        let pairs = self.0.iter().cycle().zip(to.0.iter().cycle()).take(count);
        pairs
            .map(|(a, b)| blend(*a, *b))
            .collect::<Option<_>>()
            .map(Self)
    }
}

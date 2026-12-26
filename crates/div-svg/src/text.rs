//! SVG text: `<text>` and `<tspan>` layout, the SVG text DOM queries, and
//! glyph painting.
//!
//! Written from these specifications:
//!
//! - SVG 2, chapter 11 "Text": §11.2 (`x`, `y`, `dx`, `dy`, `rotate`), §11.5
//!   (the layout algorithm), §11.9 (rendering order), §11.10 (`text-anchor`,
//!   white space) and §11.13.1 (the DOM queries);
//! - CSS Inline Layout 3, §4.1, §4.2 and appendix A.2 (baselines);
//! - CSS Text 3, §4.1 (white space), §7.1 and §7.2 (spacing) and §7.3
//!   (shaping across element boundaries);
//! - CSS Fonts 4, §8.1 (optical sizing).
//!
//! Where they leave a choice, or Chromium 147 does something else, the rule
//! comes from the recorded captures in `tests/fidelity/fixtures/svg-text-v1`,
//! and the comment names the case it was measured in. The main ones:
//!
//! - Text is shaped at its size on screen: the font size times the root mean
//!   square of the two scales of the text's device transform
//!   (`xf/scale-nonuniform`, `xf/skew`). Layout works in those scaled pixels
//!   and results are multiplied by the reciprocal.
//! - A fragment (a stretch of characters placed together) and the character
//!   cells in it are snapped outward to 1/64 scaled px (`run/*`).
//! - Shaping, and so kerning and ligatures, continues over elements, `dx`,
//!   `dy` and `rotate`, and stops at an absolute position
//!   (`tspan/kern-split`, `list/dx`, `list/x`).
//!
//! "Chrome 147, recording ..." marks a rule that differs from the
//! specification. Recordings that are not in those fixtures are named after
//! the test here that has their values, or are among the known gaps.
//!
//! Not supported: `textPath`, `textLength`, `inline-size`, vertical writing
//! modes, and right-to-left or bidirectional text (all text is laid out left
//! to right).

use std::ops::Range;
use std::sync::Arc;

use div_geometry::RasterConfiguration;
use div_style::{FontFamilyList, FontStyleEnum, FontVariation, FontWeight, LigatureState};
use div_text::font::font_cache_size;
use div_text::shaping::TextRasterPolicy;
use div_text::{
    Font, FontCollection, FontDescription, ShapeResult, ShapeResultRun, TextDirection, TextShaper,
};
use skia_safe::{Canvas, TextBlob};

use crate::geometry::StrokeStyle;
use crate::length::{Axis, Length, LengthContext, Unit};
use crate::number::Scanner;
use crate::paint::{prepare_paint, setup_stroke, to_sk_matrix, PaintLayer, SvgPaintStyle};
use crate::transform::Matrix;
use crate::{Point, Rect};

// ─── Attributes and properties ──────────────────────────────────────────

/// Parses a list of comma or white-space separated items, each read by
/// `item`. An invalid item makes the whole list invalid, which gives no values
/// (SVG 2 §11.5, "Resolve character positioning").
///
/// An empty item, as in `20,,50` or `20,`, only ends the list and keeps the
/// values before it: Chrome 147, recordings `invalid/double-comma`,
/// `invalid/trailing-comma` and `invalid/rotate-comma`, where SVG 2 §11.2.1's
/// grammar has no empty items.
fn parse_list<T>(text: &str, item: impl Fn(&mut Scanner<'_>) -> Option<T>) -> Vec<T> {
    let mut scanner = Scanner::new(text);
    let mut values = Vec::new();
    scanner.skip_ws();
    while !scanner.at_end() && scanner.peek() != Some(b',') {
        let Some(value) = item(&mut scanner) else {
            return Vec::new();
        };
        values.push(value);
        scanner.skip_comma_ws();
    }
    values
}

/// The length of the number that `text` starts with:
/// `[+-]? ([0-9]+ "."? [0-9]* | "." [0-9]+) ([eE] [+-]? [0-9]+)?`, as
/// [`Scanner::number`] reads it.
fn number_length(text: &[u8]) -> Option<usize> {
    let sign = |at: usize| usize::from(matches!(text.get(at), Some(b'+' | b'-')));
    let digits = |at: usize| text[at..].iter().take_while(|b| b.is_ascii_digit()).count();
    let start = sign(0);
    let mut count = digits(start);
    let mut end = start + count;
    if text.get(end) == Some(&b'.') {
        let fraction = digits(end + 1);
        if count + fraction > 0 {
            end += 1 + fraction;
            count += fraction;
        }
    }
    if count == 0 {
        return None;
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + sign(end + 1);
        if digits(exponent) > 0 {
            end = exponent + digits(exponent);
        }
    }
    Some(end)
}

/// Reads a number of `text` at the scanner. The text attributes and
/// properties round it correctly (`chart/y-axis`'s `0.355em`), unlike
/// [`Scanner::number`], which rounds after each digit and can overflow on the
/// way to a number that is in range.
///
/// A number that rounds to no finite `f32` is invalid. That is this file's own
/// rule: Chrome 147, recording `invalid/range`, keeps the list `20 1e39` and
/// limits its second value.
fn css_number(text: &str, scanner: &mut Scanner<'_>) -> Option<f32> {
    let text = &text[scanner.pos..];
    let number = &text[..number_length(text.as_bytes())?];
    let value: f32 = number.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    scanner.pos += number.len();
    Some(value)
}

/// Reads a length or percentage of `text` at the scanner. The unit is all of
/// the letters, digits and hyphens after the number (CSS Syntax 3, "Consume a
/// numeric token"), in any case (CSS Values 4), so `10px20px` is one item with
/// an unknown unit.
fn css_length(text: &str, scanner: &mut Scanner<'_>) -> Option<Length> {
    let value = css_number(text, scanner)?;
    let start = scanner.pos;
    if !scanner.eat("%") && scanner.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
        while scanner
            .peek()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            scanner.pos += 1;
        }
    }
    // After an exponent, no unit can be read as part of the number.
    let unit = text[start..scanner.pos].to_ascii_lowercase();
    let unit = Length::parse(&format!("1e0{unit}"))?.unit;
    Some(Length { value, unit })
}

/// Parses an `x`, `y`, `dx` or `dy` attribute:
/// `[ [ <length-percentage> | <number> ]+ ]#` (SVG 2 §11.2.1). An invalid
/// list gives no values.
pub fn parse_length_list(text: &str) -> Vec<Length> {
    parse_list(text, |scanner| css_length(text, scanner))
}

/// Parses a `rotate` attribute: `[ <number>+ ]#` (SVG 2 §11.2.1). An invalid
/// list gives no values.
pub fn parse_number_list(text: &str) -> Vec<f32> {
    parse_list(text, |scanner| css_number(text, scanner))
}

/// The entry of `keywords` that `text` names, ignoring ASCII case and
/// surrounding white space as CSS does.
fn parse_keyword<T: Copy>(text: &str, keywords: &[(&str, T)]) -> Option<T> {
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
    keywords
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(text))
        .map(|&(_, value)| value)
}

/// `text-anchor` (SVG 2 §11.10.1.1): what of an anchored chunk lies at its
/// text position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAnchor {
    /// The start of the chunk, which is its left edge.
    #[default]
    Start,
    /// The middle of the chunk.
    Middle,
    /// The end of the chunk, which is its right edge.
    End,
}

impl TextAnchor {
    /// Parses the property. `None` for an invalid value.
    pub fn parse(text: &str) -> Option<Self> {
        parse_keyword(
            text,
            &[
                ("start", Self::Start),
                ("middle", Self::Middle),
                ("end", Self::End),
            ],
        )
    }
}

/// A baseline that `dominant-baseline` or `alignment-baseline` names
/// (CSS Inline 3 §4.1 and §4.2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Baseline {
    /// The initial values: `dominant-baseline: auto`, which is alphabetic in
    /// horizontal text, and `alignment-baseline: baseline`, which keeps the
    /// dominant baseline.
    #[default]
    Auto,
    /// The baseline that glyphs are drawn on.
    Alphabetic,
    /// Halfway between the alphabetic baseline and the x-height.
    Middle,
    /// Halfway between the ascent and the descent.
    Central,
    /// The ascent: `text-before-edge`.
    TextTop,
    /// The descent: `text-after-edge`.
    TextBottom,
    /// The descent.
    Ideographic,
    /// Four fifths of the ascent: Chrome 147, recordings `dominant/hanging`
    /// and `dominant/hanging-inter`, where CSS Inline 3 appendix A.2 suggests
    /// 0.6em.
    Hanging,
    /// Half of the ascent: Chrome 147, recordings `dominant/mathematical` and
    /// `dominant/mathematical-inter`, where CSS Inline 3 appendix A.2 suggests
    /// the middle of the minus sign.
    Mathematical,
}

impl Baseline {
    /// Parses `dominant-baseline` (CSS Inline 3 §4.1). `None` for an invalid
    /// value, which includes the SVG 1.1 values SVG 2 §11.10.2.5 removed.
    ///
    /// `text-top` and `text-bottom` are valid only by their SVG names: Chrome
    /// 147, recordings `dominant/text-top` and `dominant/text-bottom`, where
    /// CSS Inline 3 §4.1 has both names.
    pub fn parse(text: &str) -> Option<Self> {
        parse_keyword(
            text,
            &[
                ("auto", Self::Auto),
                ("alphabetic", Self::Alphabetic),
                ("middle", Self::Middle),
                ("central", Self::Central),
                ("text-before-edge", Self::TextTop),
                ("text-after-edge", Self::TextBottom),
                ("ideographic", Self::Ideographic),
                ("hanging", Self::Hanging),
                ("mathematical", Self::Mathematical),
            ],
        )
    }

    /// Parses `alignment-baseline`, which has `baseline` as its initial value
    /// where `dominant-baseline` has `auto` (CSS Inline 3 §4.2.2). `None` for
    /// an invalid value.
    ///
    /// `hanging`, `before-edge` and `after-edge` are valid too, and `text-top`
    /// is not: Chrome 147, recordings `alignment/*`. CSS Inline 3 §4.2.2 has
    /// `text-top` but no `hanging`, and SVG 2 §11.10.2.6 removed the other two.
    pub fn parse_alignment(text: &str) -> Option<Self> {
        parse_keyword(
            text,
            &[
                ("baseline", Self::Auto),
                ("before-edge", Self::TextTop),
                ("after-edge", Self::TextBottom),
            ],
        )
        .or_else(|| Self::parse(text).filter(|&baseline| baseline != Self::Auto))
    }

    /// How far the alphabetic baseline lies below this one, in the units of
    /// `metrics`: how far glyphs move down when this baseline is put at the
    /// text position.
    ///
    /// The fonts' own baseline tables are not read.
    fn depth_of_alphabetic(self, metrics: &VerticalMetrics) -> f32 {
        match self {
            Self::Auto | Self::Alphabetic => 0.0,
            Self::Middle => metrics.x_height / 2.0,
            Self::Central => (metrics.ascent - metrics.descent) / 2.0,
            Self::TextTop => metrics.ascent,
            Self::TextBottom | Self::Ideographic => -metrics.descent,
            Self::Hanging => metrics.ascent * 0.8,
            Self::Mathematical => metrics.ascent / 2.0,
        }
    }
}

/// `baseline-shift` (CSS Inline 3 §4.2.3). The line-relative values `top`,
/// `center` and `bottom` are not supported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BaselineShift {
    /// The legacy keyword `baseline`: no shift.
    #[default]
    Baseline,
    /// Lowered to the position of subscripts.
    Sub,
    /// Raised to the position of superscripts.
    Super,
    /// A length or percentage. Positive values raise the text.
    Length(Length),
}

impl BaselineShift {
    /// Parses the property. `None` for an invalid or unsupported value.
    pub fn parse(text: &str) -> Option<Self> {
        parse_keyword(
            text,
            &[
                ("baseline", Self::Baseline),
                ("sub", Self::Sub),
                ("super", Self::Super),
            ],
        )
        .or_else(|| {
            let mut scanner = Scanner::new(text);
            scanner.skip_ws();
            let length = css_length(text, &mut scanner)?;
            scanner.skip_ws();
            scanner.at_end().then_some(Self::Length(length))
        })
    }
}

/// How white space is handled: the values of `white-space` (CSS Text 3 §3) as
/// far as SVG text tells them apart. Its lines never wrap here, and Chrome 147
/// breaks none at line feeds either, where SVG 2 §11.6.1 does so for `pre` and
/// `pre-line` (recordings `pre/lf`, `ws/lf-lf-pre`, `ws/lf-lf-pre-line`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhiteSpace {
    /// `normal`, `nowrap` and `pre-line`: white space collapses. For
    /// `pre-line`, that includes line feeds.
    #[default]
    Collapse,
    /// `pre`, `pre-wrap` and `break-spaces`: every white space character is
    /// shown. Line breaks and tabs are shown as spaces, which SVG 2 §11.10.3.2
    /// asks only of `xml:space="preserve"`.
    Preserve,
}

impl WhiteSpace {
    /// Parses the property. `None` for an invalid value.
    ///
    /// `xml:space="preserve"` stands for `pre`, unless `white-space` is set
    /// (SVG 2 §11.10.3.2 and §11.10.3.3, recording `ws/xml-space`). That is
    /// for the caller to apply.
    pub fn parse(text: &str) -> Option<Self> {
        parse_keyword(
            text,
            &[
                ("normal", Self::Collapse),
                ("nowrap", Self::Collapse),
                ("pre-line", Self::Collapse),
                ("pre", Self::Preserve),
                ("pre-wrap", Self::Preserve),
                ("break-spaces", Self::Preserve),
            ],
        )
    }
}

/// The computed font properties (CSS Fonts 4 §2) and spacing (CSS Text 3 §7)
/// of a text element.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFont {
    /// `font-family`.
    pub family: FontFamilyList,
    /// `font-size` in user units.
    pub size: f32,
    /// `font-weight`.
    pub weight: f32,
    /// `font-style`.
    pub style: FontStyleEnum,
    /// `letter-spacing` in user units.
    pub letter_spacing: f32,
    /// `word-spacing` in user units.
    pub word_spacing: f32,
    /// How glyphs are rasterized, which also decides how they are measured.
    pub raster_configuration: RasterConfiguration,
}

impl TextFont {
    /// The font at `scale` times its size, with its spacing scaled alike.
    ///
    /// The size is cut to the precision the font cache keeps, so that kerning
    /// is scaled like the glyphs (`xf/scale-nonuniform` at 2x).
    ///
    /// Letter-spaced text has no optional ligatures (CSS Text 3 §7.2).
    ///
    /// The optical size stays the unscaled font size: CSS Fonts 4 §8.1 asks
    /// for a value close to the used `font-size`, and a larger device scale
    /// does not change it in Chromium (`run/inter-16-400` at 2x). Fonts with
    /// no `opsz` axis ignore the setting.
    pub fn description(&self, scale: f32) -> FontDescription {
        let size = font_cache_size(self.size * scale, 1.0);
        let mut description = FontDescription::with_family_and_size(self.family.clone(), size);
        description.weight = FontWeight(self.weight);
        description.style = self.style;
        description.letter_spacing = self.letter_spacing * scale;
        description.word_spacing = self.word_spacing * scale;
        description.raster_configuration = self.raster_configuration;
        if self.letter_spacing != 0.0 {
            description.variant_ligatures.common = LigatureState::Disabled;
        }
        description.variation_settings.push(FontVariation {
            tag: *b"opsz",
            value: self.size,
        });
        description
    }
}

/// The computed text properties of a `<text>` or `<tspan>` (SVG 2 §11.10).
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// The font and the spacing.
    pub font: TextFont,
    /// `text-anchor`.
    pub text_anchor: TextAnchor,
    /// `dominant-baseline`.
    pub dominant_baseline: Baseline,
    /// `alignment-baseline`, where [`Baseline::Auto`] is `baseline`.
    pub alignment_baseline: Baseline,
    /// `baseline-shift`.
    pub baseline_shift: BaselineShift,
    /// `white-space`.
    pub white_space: WhiteSpace,
}

/// A `<text>` or `<tspan>` element: its style, its positioning attributes
/// (SVG 2 §11.2.1) and its content.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    /// The computed properties.
    pub style: TextStyle,
    /// The `x` attribute: absolute positions. Empty if it is missing.
    pub x: Vec<Length>,
    /// The `y` attribute: absolute positions. Empty if it is missing.
    pub y: Vec<Length>,
    /// The `dx` attribute: shifts to the right. Empty if it is missing.
    pub dx: Vec<Length>,
    /// The `dy` attribute: shifts down. Empty if it is missing.
    pub dy: Vec<Length>,
    /// The `rotate` attribute, in degrees. Empty if it is missing.
    pub rotate: Vec<f32>,
    /// What the element's lengths resolve against.
    pub lengths: LengthContext,
    /// The content, in document order.
    pub children: Vec<TextChild>,
}

/// A child of a [`TextSpan`] (SVG 2 §11.2).
#[derive(Clone, Debug, PartialEq)]
pub enum TextChild {
    /// A `<tspan>`.
    Span(TextSpan),
    /// A text node's character data.
    Text(String),
}

// ─── Layout results ─────────────────────────────────────────────────────

/// A laid-out `<text>`.
pub struct TextLayout {
    /// The fragments in document order.
    pub fragments: Vec<TextFragment>,
    /// The fragment of each addressable character. As the SVG DOM's
    /// character indices do (SVG 2 §11.13.1), these count UTF-16 code units.
    pub character_fragments: Vec<usize>,
    /// Scaled pixels per user unit.
    scale: f32,
}

/// Characters of one element that are placed together. Its geometry is in
/// scaled pixels.
pub struct TextFragment {
    /// The element: its index among the `<text>` and its `<tspan>`s in
    /// document order.
    pub span: usize,
    /// The rotation about the fragment's origin, in degrees.
    pub angle: f32,
    /// Whether the fragment starts an anchored chunk (SVG 2 §11.5).
    starts_chunk: bool,
    /// The text position the fragment starts at.
    origin: Point,
    /// The width of the fragment's box. Never negative, unlike the advance to
    /// the next fragment.
    inline_size: f32,
    vertical: VerticalPlacement,
    /// The index of the fragment's first code unit.
    first_unit: usize,
    /// Each code unit's cell: its left and right edges from the origin.
    cells: Vec<(f32, f32)>,
    glyphs: FragmentGlyphs,
}

/// The glyphs that a fragment paints.
struct FragmentGlyphs {
    /// The fragment's part of its shaped run, with only what a blob is built
    /// from: the glyph runs and the number of characters. Building a blob
    /// reads all of it, so a fragment must not refer to the whole run.
    shape: ShapeResult,
    /// Where each glyph is painted, from the fragment's origin.
    placements: Vec<(f32, f32)>,
}

/// Where a fragment's cells lie, measured down from its origin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct VerticalPlacement {
    /// The top of the cells.
    top: f32,
    height: f32,
    /// How far the alphabetic baseline lies below the top.
    ascent: f32,
}

impl TextFragment {
    /// Where the first glyph is painted. The fragment's box is snapped down to
    /// 1/64 px, unlike the position the DOM reports
    /// (`anchor/middle-fraction` at 2x).
    fn paint_origin(&self) -> Point {
        let top = floor_to_unit(self.origin.y + self.vertical.top);
        Point::new(floor_to_unit(self.origin.x), top + self.vertical.ascent)
    }

    /// The rotation about the origin, or `None` for upright text.
    fn rotation(&self) -> Option<Matrix> {
        if self.angle == 0.0 {
            return None;
        }
        let (x, y) = (f64::from(self.origin.x), f64::from(self.origin.y));
        Some(
            Matrix::translate(x, y)
                .then_apply(&Matrix::rotate(f64::from(self.angle)))
                .then_apply(&Matrix::translate(-x, -y)),
        )
    }

    fn rotated(&self, point: Point) -> Point {
        match self.rotation() {
            Some(rotation) => rotation.map(point),
            None => point,
        }
    }
}

impl TextLayout {
    /// The fragment and the cell of an addressable character.
    ///
    /// # Panics
    ///
    /// If `index` is not below the number of addressable characters, for
    /// which the DOM methods throw an `IndexSizeError`.
    fn cell(&self, index: usize) -> (&TextFragment, (f32, f32)) {
        let fragment = &self.fragments[self.character_fragments[index]];
        (fragment, fragment.cells[index - fragment.first_unit])
    }

    /// User units per scaled pixel. Chromium multiplies by it: dividing by
    /// the scale rounds differently (`xf/scale-1.25`).
    fn user_units(&self) -> f32 {
        1.0 / self.scale
    }

    fn to_user(&self, point: Point) -> Point {
        let unit = self.user_units();
        Point::new(point.x * unit, point.y * unit)
    }
}

/// `getComputedTextLength()`: the sum of the advances, without the `dx`
/// adjustments (SVG 2 §11.13.1). It is divided by the scale, while positions
/// are multiplied by the reciprocal (test
/// `the_length_is_divided_by_the_scale_in_chromium_147`).
pub fn computed_text_length(layout: &TextLayout) -> f32 {
    let length: f32 = layout.fragments.iter().map(|f| f.inline_size).sum();
    length / layout.scale
}

/// `getStartPositionOfChar()` (SVG 2 §11.13.1) for the addressable character
/// `index`. A character inside a ligature has its own share of the glyph
/// (`run/ligature`).
///
/// # Panics
///
/// If `index` is not below the number of addressable characters.
pub fn start_position(layout: &TextLayout, index: usize) -> Point {
    let (fragment, (left, _)) = layout.cell(index);
    let origin = fragment.origin;
    layout.to_user(fragment.rotated(Point::new(origin.x + left, origin.y)))
}

/// `getEndPositionOfChar()` (SVG 2 §11.13.1) for the addressable character
/// `index`.
///
/// # Panics
///
/// If `index` is not below the number of addressable characters.
pub fn end_position(layout: &TextLayout, index: usize) -> Point {
    let (fragment, (left, right)) = layout.cell(index);
    let origin = fragment.origin;
    let end = (origin.x + left) + (right - left);
    layout.to_user(fragment.rotated(Point::new(end, origin.y)))
}

/// `getExtentOfChar()` (SVG 2 §11.13.1) for the addressable character
/// `index`: the bounding box of its cell, rotated with its fragment.
///
/// # Panics
///
/// If `index` is not below the number of addressable characters.
pub fn extent(layout: &TextLayout, index: usize) -> Rect {
    let (fragment, (left, right)) = layout.cell(index);
    let cell = Rect::new(
        fragment.origin.x + left,
        fragment.origin.y + fragment.vertical.top,
        right - left,
        fragment.vertical.height,
    );
    let bounds = match fragment.rotation() {
        None => cell,
        Some(rotation) => {
            let (x_end, y_end) = (cell.x + cell.width, cell.y + cell.height);
            let corners = [
                (cell.x, cell.y),
                (x_end, cell.y),
                (x_end, y_end),
                (cell.x, y_end),
            ]
            .map(|(x, y)| rotation.map(Point::new(x, y)));
            let (x0, x1) = min_max(corners.map(|p| p.x));
            let (y0, y1) = min_max(corners.map(|p| p.y));
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        }
    };
    let unit = layout.user_units();
    Rect::new(
        bounds.x * unit,
        bounds.y * unit,
        bounds.width * unit,
        bounds.height * unit,
    )
}

/// `getRotationOfChar()` (SVG 2 §11.13.1) for the addressable character
/// `index`, in degrees.
///
/// # Panics
///
/// If `index` is not below the number of addressable characters.
pub fn rotation(layout: &TextLayout, index: usize) -> f32 {
    layout.cell(index).0.angle
}

fn min_max(values: impl IntoIterator<Item = f32>) -> (f32, f32) {
    values
        .into_iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), v| {
            (min.min(v), max.max(v))
        })
}

// ─── Snapping ───────────────────────────────────────────────────────────

/// Layout positions are multiples of 1/64 px.
const LAYOUT_UNITS: f32 = 64.0;

fn floor_to_unit(value: f32) -> f32 {
    (value * LAYOUT_UNITS).floor() / LAYOUT_UNITS
}

fn ceil_to_unit(value: f32) -> f32 {
    (value * LAYOUT_UNITS).ceil() / LAYOUT_UNITS
}

/// The nearest multiple of 1/64 px, halves away from zero
/// (`baseline/middle-inter` at 2x).
fn round_to_unit(value: f32) -> f32 {
    (value * LAYOUT_UNITS).round() / LAYOUT_UNITS
}

/// The multiple of 1/64 px towards zero (`baseline/shift-20pct`).
fn truncate_to_unit(value: f32) -> f32 {
    (value * LAYOUT_UNITS).trunc() / LAYOUT_UNITS
}

/// The cell between two edges, snapped outward to 1/64 px. It runs from left
/// to right even if the advance is negative (test
/// `negative_letter_spacing_matches_chromium_147`), and stays empty if there
/// is none (test `zero_width_characters_match_chromium_147`).
fn cell_between(from: f32, to: f32) -> (f32, f32) {
    let left = floor_to_unit(from.min(to));
    if from == to {
        (left, left)
    } else {
        (left, ceil_to_unit(from.max(to)))
    }
}

// ─── Characters ─────────────────────────────────────────────────────────

/// An element of the text tree, in document order.
struct SpanNode<'a> {
    span: &'a TextSpan,
    parent: Option<usize>,
    /// The characters of the element and its descendants.
    characters: Range<usize>,
}

/// A character that is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Character {
    ch: char,
    span: usize,
    /// Which stretch of character data between two tags it belongs to.
    node: usize,
    /// Whether it is a space that later collapsible spaces collapse into.
    collapsible: bool,
    /// Whether it is shaped apart from the character before it, because a
    /// preserved form feed stood between them.
    after_form_feed: bool,
}

/// The elements and the characters of a text tree.
#[derive(Default)]
struct TextContent<'a> {
    spans: Vec<SpanNode<'a>>,
    characters: Vec<Character>,
    nodes: usize,
    /// The last character that white space collapses with.
    last: Option<usize>,
    /// Whether a preserved form feed follows the last character.
    form_feed: bool,
}

impl<'a> TextContent<'a> {
    fn new(text: &'a TextSpan) -> Self {
        let mut content = Self::default();
        content.collect(text, None);
        content.trim_end();
        content.find_characters();
        content
    }

    fn collect(&mut self, span: &'a TextSpan, parent: Option<usize>) {
        let index = self.spans.len();
        self.spans.push(SpanNode {
            span,
            parent,
            characters: 0..0,
        });
        for child in &span.children {
            self.nodes += 1;
            match child {
                TextChild::Span(child) => self.collect(child, Some(index)),
                TextChild::Text(text) => {
                    for ch in text.chars() {
                        self.push(ch, index, span.style.white_space);
                    }
                }
            }
        }
    }

    /// Sets each element's range of characters. Collapsing can still remove
    /// characters of a closed element, so this comes last.
    fn find_characters(&mut self) {
        for (i, character) in self.characters.iter().enumerate() {
            let range = &mut self.spans[character.span].characters;
            *range = cover(range, &(i..i + 1));
        }
        // An element comes before its descendants.
        for index in (0..self.spans.len()).rev() {
            if let Some(parent) = self.spans[index].parent {
                self.spans[parent].characters = cover(
                    &self.spans[parent].characters,
                    &self.spans[index].characters,
                );
            }
        }
    }

    /// Adds a character by the white-space processing rules (CSS Text 3
    /// §4.1.1 and §4.1.2), which ignore bidi controls. A collapsible line
    /// break becomes a space, one of the two results §4.1.3 allows
    /// (`ws/newlines`).
    ///
    /// Three rules are Chrome 147's:
    ///
    /// - A preserved line feed, carriage return or tab becomes a space
    ///   (recordings `pre/lf`, `ws/cr-pre`, `pre/tab`), where SVG 2 §11.6.1
    ///   breaks the line and CSS Text 3 §4.1.2 goes to a tab stop. So does
    ///   U+2028 (recording `ws/line-separator`).
    /// - Under `pre`, U+000C is neither shown nor addressed, and stops kerning
    ///   (recording `pre/ff`). CSS Text 3 §4.1 has it as a character like any
    ///   other, which it is under `normal`.
    /// - Soft hyphens and bidi controls are addressable characters without
    ///   width (recordings `list/soft-hyphen`, `list/lrm`, `list/bidi-embed`),
    ///   where SVG 2 §11.5 leaves them out.
    fn push(&mut self, ch: char, span: usize, white_space: WhiteSpace) {
        let preserved = white_space == WhiteSpace::Preserve;
        if ch == '\u{c}' && preserved {
            self.form_feed = true;
            return;
        }
        let space = matches!(ch, ' ' | '\t' | '\n' | '\r') || (ch == '\u{2028}' && preserved);
        let collapsible = space && !preserved;
        let keeps_space = self.last.is_some_and(|i| !self.characters[i].collapsible);
        if collapsible && !keeps_space {
            return;
        }
        if !is_bidi_control(ch) {
            self.last = Some(self.characters.len());
        }
        self.characters.push(Character {
            ch: if space { ' ' } else { ch },
            span,
            node: self.nodes,
            collapsible,
            after_form_feed: std::mem::take(&mut self.form_feed),
        });
    }

    /// Removes the collapsible space at the end of the text.
    fn trim_end(&mut self) {
        if let Some(last) = self.last.filter(|&i| self.characters[i].collapsible) {
            self.characters.remove(last);
        }
    }
}

/// The smallest range that covers both.
fn cover(a: &Range<usize>, b: &Range<usize>) -> Range<usize> {
    if a.is_empty() {
        b.clone()
    } else if b.is_empty() {
        a.clone()
    } else {
        a.start.min(b.start)..a.end.max(b.end)
    }
}

/// Whether a character has the property Bidi_Control (UAX #9).
fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// Whether a character is an invisible formatting character without width.
/// Letter spacing ignores these (CSS Text 3 §7.2).
///
/// These are the characters of Unicode 15's category Cf except the ones that
/// are drawn: the Arabic, Syriac and Kaithi signs U+0600 to U+0605, U+06DD,
/// U+070F, U+0890, U+0891, U+08E2, U+110BD and U+110CD.
fn is_format_character(ch: char) -> bool {
    is_bidi_control(ch)
        || matches!(
            ch,
            '\u{ad}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200d}'
                | '\u{2060}'..='\u{2064}'
                | '\u{206a}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0001}'
                | '\u{e0020}'..='\u{e007f}'
        )
}

/// Whether a character is a word separator (CSS Text 3 §7.1).
fn is_word_separator(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\u{a0}' | '\u{1361}' | '\u{10100}' | '\u{10101}' | '\u{1039f}' | '\u{1091f}'
    )
}

/// Whether a character is in one of Unicode's blocks of combining marks and
/// variation selectors, and so belongs to the letter before it. Marks that
/// only one script uses are in that script's block, and are not known here.
fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{300}'..='\u{36f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fe20}'..='\u{fe2f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// Whether a character that is not the first of its cluster has a share of the
/// cluster's width. Combining marks, joiners and other formatting characters,
/// and emoji modifiers (U+1F3FB to U+1F3FF) only change the letter before them.
fn shares_width(ch: char) -> bool {
    !is_combining_mark(ch) && !is_format_character(ch) && !matches!(ch, '\u{1f3fb}'..='\u{1f3ff}')
}

/// The positioning attributes' values for one character. Lengths are in
/// scaled pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Adjustment {
    x: Option<f32>,
    y: Option<f32>,
    dx: Option<f32>,
    dy: Option<f32>,
    rotate: Option<f32>,
}

impl Adjustment {
    /// Whether the character starts an anchored chunk (SVG 2 §11.5).
    fn is_absolute(&self) -> bool {
        self.x.is_some() || self.y.is_some()
    }
}

/// Resolves the positioning attributes for each character (SVG 2 §11.5,
/// "Resolve character positioning"). A list counts the characters of the
/// element and its descendants, a descendant's values win, and the last
/// `rotate` value repeats.
fn resolve_adjustments(content: &TextContent<'_>, scale: f32) -> Vec<Adjustment> {
    let mut adjustments = vec![Adjustment::default(); content.characters.len()];
    // For each element, the innermost one around it that has a `rotate` list.
    let mut rotating: Vec<Option<usize>> = Vec::with_capacity(content.spans.len());
    for (index, node) in content.spans.iter().enumerate() {
        let span = node.span;
        let characters = &mut adjustments[node.characters.clone()];
        let mut set = |list: &[Length], axis, field: fn(&mut Adjustment) -> &mut Option<f32>| {
            for (adjustment, length) in characters.iter_mut().zip(list) {
                *field(adjustment) = Some(length.resolve(axis, &span.lengths) * scale);
            }
        };
        set(&span.x, Axis::Horizontal, |a| &mut a.x);
        set(&span.y, Axis::Vertical, |a| &mut a.y);
        set(&span.dx, Axis::Horizontal, |a| &mut a.dx);
        set(&span.dy, Axis::Vertical, |a| &mut a.dy);
        rotating.push(if span.rotate.is_empty() {
            node.parent.and_then(|parent| rotating[parent])
        } else {
            Some(index)
        });
    }
    for (i, character) in content.characters.iter().enumerate() {
        if let Some(index) = rotating[character.span] {
            let node = &content.spans[index];
            let angles = &node.span.rotate;
            let angle = angles.get(i - node.characters.start).or(angles.last());
            adjustments[i].rotate = angle.copied();
        }
    }
    adjustments
}

// ─── Fonts and baselines ────────────────────────────────────────────────

/// The metrics that place text vertically, in scaled pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct VerticalMetrics {
    /// The ascent and descent, rounded to whole pixels at the scaled size
    /// (`xf/scale-1.25`).
    ascent: f32,
    descent: f32,
    x_height: f32,
}

/// Letter and word spacing in the shaper's units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spacing {
    letter: i32,
    word: i32,
}

/// An element's font at the scaled size, and where it puts text.
struct SpanLayout {
    /// The font without its spacing.
    font: Font,
    spacing: Spacing,
    /// How far `baseline-shift` moves the element's text position down.
    shift: f32,
    /// How far `alignment-baseline` moves it down.
    alignment: f32,
    placement: VerticalPlacement,
}

/// `baseline-shift` in scaled pixels, positive upwards.
///
/// Two rules are Chrome 147's, where CSS Inline 3 §4.2.3 has others:
///
/// - `sub` and `super` move by half the height of the element's own text box
///   (recordings `shift/sub-small`, `shift/super-small`,
///   `shift/nested-super`), not by an amount that suits the parent's font.
/// - A percentage is of the font size (`baseline/shift-20pct`), not of the line
///   height.
fn baseline_raise(span: &TextSpan, metrics: &VerticalMetrics, scale: f32) -> f32 {
    match span.style.baseline_shift {
        BaselineShift::Baseline => 0.0,
        BaselineShift::Sub => -(metrics.ascent + metrics.descent) / 2.0,
        BaselineShift::Super => (metrics.ascent + metrics.descent) / 2.0,
        BaselineShift::Length(length) => {
            let raise = match length.unit {
                Unit::Percent => span.style.font.size * length.value / 100.0,
                _ => length.resolve(Axis::Other, &span.lengths),
            };
            truncate_to_unit(raise * scale)
        }
    }
}

/// Where an element's glyphs and cells lie relative to its text position:
/// `dominant-baseline` names the baseline that is put there. The DOM's start
/// and end positions ignore it (`baseline/dominant-middle`).
fn vertical_placement(style: &TextStyle, metrics: &VerticalMetrics) -> VerticalPlacement {
    let depth = style.dominant_baseline.depth_of_alphabetic(metrics);
    let top = round_to_unit(depth - metrics.ascent);
    VerticalPlacement {
        top,
        height: round_to_unit(depth + metrics.descent) - top,
        ascent: metrics.ascent,
    }
}

/// How far `alignment-baseline` moves an element's text position down, so that
/// the baseline it names lies where the dominant one would (CSS Inline 3
/// §4.2.2 for SVG text). `None` for the initial value.
///
/// The DOM's start and end positions follow it (`baseline/alignment-middle`),
/// so it is not part of the element's [`VerticalPlacement`].
fn alignment_shift(style: &TextStyle, metrics: &VerticalMetrics) -> Option<f32> {
    if style.alignment_baseline == Baseline::Auto {
        return None;
    }
    let dominant = style.dominant_baseline.depth_of_alphabetic(metrics);
    let depth = style.alignment_baseline.depth_of_alphabetic(metrics);
    Some(round_to_unit(depth - dominant))
}

/// Lays out each element's font and baselines. Shifts add up over nested
/// elements (SVG 2 §11.1.3), but an alignment replaces the one around it (test
/// `alignment_baselines_match_chromium_147`).
fn span_layouts(
    spans: &[SpanNode<'_>],
    collection: &Arc<FontCollection>,
    scale: f32,
) -> Vec<SpanLayout> {
    let mut layouts: Vec<SpanLayout> = Vec::with_capacity(spans.len());
    for node in spans {
        let style = &node.span.style;
        let mut description = style.font.description(scale);
        let spacing = Spacing {
            letter: (description.letter_spacing * UNITS_PER_PX) as i32,
            word: (description.word_spacing * UNITS_PER_PX) as i32,
        };
        // `apply_spacing` adds the spacing instead of the shaper, which knows
        // neither combining marks nor no-break spaces.
        description.letter_spacing = 0.0;
        description.word_spacing = 0.0;
        let font = Font::new_in_collection(description, Arc::clone(collection));
        // The font gives text of size 0 a height of 1 px, Chromium gives it
        // none (test `text_of_size_zero_matches_chromium_147`).
        let metrics = font
            .font_metrics()
            .filter(|_| style.font.size > 0.0)
            .map_or_else(VerticalMetrics::default, |m| VerticalMetrics {
                ascent: m.int_ascent(),
                descent: m.int_descent(),
                x_height: m.x_height,
            });
        let parent = node.parent.map(|parent| &layouts[parent]);
        let alignment = alignment_shift(style, &metrics);
        layouts.push(SpanLayout {
            shift: parent.map_or(0.0, |p| p.shift) - baseline_raise(node.span, &metrics, scale),
            alignment: alignment.unwrap_or(parent.map_or(0.0, |p| p.alignment)),
            placement: vertical_placement(style, &metrics),
            font,
            spacing,
        });
    }
    layouts
}

// ─── Shaping ────────────────────────────────────────────────────────────

/// Characters shaped together.
struct ShapedRun {
    first: usize,
    shape: ShapeResult,
}

/// A character in its shaped run.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShapedCharacter {
    run: usize,
    /// Whether it is the first character of a typographic character
    /// (SVG 2 §11.5's "middle" flag is the opposite).
    first_of_cluster: bool,
    /// Its left and right edges from the run's start.
    start: f32,
    end: f32,
}

/// The shaper's advances are in 1/65536 px.
const UNITS_PER_PX: f32 = 65536.0;

fn units_to_px(units: i64) -> f32 {
    units as f32 / UNITS_PER_PX
}

/// Shapes the characters. Runs break where the font changes, at preserved
/// form feeds and at absolute positions (`list/x`, `list/y`), but not at other
/// element boundaries (CSS Text 3 §7.3, `tspan/kern-split`).
///
/// Three rules are Chrome 147's:
///
/// - Shaping continues over a shifted baseline (`baseline/shift-sub`), where
///   CSS Text 3 §7.3 breaks it.
/// - An absolute position breaks a ligature or parts a mark from its letter
///   (recordings `lig/x`, `mark/x`), where SVG 2 §11.5 ignores it.
/// - A tag does not break a ligature (recordings `lig/tspan`,
///   `lig/empty-tspan`), where SVG 2 §11.1.2 forbids it.
fn shape_characters(
    content: &TextContent<'_>,
    adjustments: &[Adjustment],
    layouts: &[SpanLayout],
) -> (Vec<ShapedRun>, Vec<ShapedCharacter>) {
    let characters = &content.characters;
    let font = |i: usize| &content.spans[characters[i].span].span.style.font;
    let breaks = (1..characters.len()).filter(|&i| {
        characters[i].after_form_feed || adjustments[i].is_absolute() || font(i) != font(i - 1)
    });

    let shaper = TextShaper::new();
    let mut runs = Vec::new();
    let mut shaped: Vec<ShapedCharacter> = Vec::with_capacity(characters.len());
    for range in split(0..characters.len(), breaks) {
        let first = range.start;
        let characters = &characters[range];
        let span = &layouts[characters[0].span];
        let text: String = characters.iter().map(|c| c.ch).collect();
        let mut shape = shaper.shape(&text, &span.font, TextDirection::Ltr);
        let clusters = cluster_starts(&shape, characters);
        if span.spacing != Spacing::default() {
            apply_spacing(&mut shape, characters, &clusters, span.spacing);
        }
        shaped.extend(shaped_characters(&shape, characters, &clusters, runs.len()));
        runs.push(ShapedRun { first, shape });
    }
    (runs, shaped)
}

/// Splits `range` before each of the ascending indices `breaks`.
fn split(range: Range<usize>, breaks: impl Iterator<Item = usize>) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let mut start = range.start;
    for end in breaks.chain([range.end]) {
        if start < end {
            parts.push(start..end);
        }
        start = end;
    }
    parts
}

/// For each character of a shaped run, the first character of its typographic
/// character: of the cluster it is shaped in, or of the letter that a
/// combining mark belongs to.
///
/// A font that resolves to no face shapes to an empty result. Its characters
/// stand alone, and have no width.
fn cluster_starts(shape: &ShapeResult, characters: &[Character]) -> Vec<usize> {
    let mut start = 0;
    let starts = characters.iter().enumerate().map(|(i, character)| {
        let data = shape.character_data.get(i);
        if data.map_or(true, |data| data.is_cluster_base) && !is_combining_mark(character.ch) {
            start = i;
        }
        start
    });
    starts.collect()
}

/// The character that a glyph of a run belongs to.
fn character_of(run: &ShapeResultRun, glyph: usize) -> usize {
    run.start_index + run.clusters.get(glyph).copied().unwrap_or(glyph)
}

/// Adds letter spacing to each typographic character that is not an invisible
/// formatting character, and word spacing to each word separator (CSS Text 3
/// §7.1 and §7.2, test `spacing_matches_chromium_147`).
///
/// All of it goes after the character, the last one included: Chrome 147,
/// recordings `spacing/*`. CSS Text 3 puts half on each side, and no letter
/// spacing at the ends of a line.
fn apply_spacing(
    shape: &mut ShapeResult,
    characters: &[Character],
    clusters: &[usize],
    spacing: Spacing,
) {
    let spacing_after = |character: usize| {
        let ch = characters[character].ch;
        let letter = if is_format_character(ch) {
            0
        } else {
            spacing.letter
        };
        let word = if is_word_separator(ch) {
            spacing.word
        } else {
            0
        };
        letter.saturating_add(word)
    };
    let mut x = 0;
    shape.width = 0.0;
    for run in &mut shape.runs {
        for glyph in 0..run.num_glyphs {
            let character = character_of(run, glyph);
            if glyph == 0 || character_of(run, glyph - 1) != character {
                shape.character_data[character].x_position = units_to_px(x);
            }
            let cluster = clusters[character];
            let mut units = run.advance_units[glyph];
            if glyph + 1 == run.num_glyphs || clusters[character_of(run, glyph + 1)] != cluster {
                units = units.saturating_add(spacing_after(cluster));
                run.advance_units[glyph] = units;
                run.advances[glyph] = units_to_px(i64::from(units));
            }
            x += i64::from(units);
        }
        shape.width += units_to_px(run.width_units());
    }
}

/// The characters of a shaped run. The letters of a ligature share its advance
/// evenly (`run/ligature`). A combining mark has the cell of its letter (test
/// `combining_marks_match_chromium_147`), and so has an emoji modifier. A
/// formatting character has an empty cell, inside a cluster too.
///
/// If a ligature continues in another element, the first element has all of
/// its advance: Chrome 147, recordings `lig/tspan` and `lig/empty-tspan`.
fn shaped_characters(
    shape: &ShapeResult,
    characters: &[Character],
    clusters: &[usize],
    run: usize,
) -> Vec<ShapedCharacter> {
    let count = characters.len();
    let mut shaped = Vec::with_capacity(count);
    let mut start = 0;
    while start < count {
        let end = (start + 1..count)
            .find(|&i| clusters[i] != start)
            .unwrap_or(count);
        let left = shape.x_position_for_offset(start);
        let width = shape.x_position_for_offset(end) - left;
        let in_first_element = |i: usize| characters[i].node == characters[start].node;
        let is_letter =
            |i: usize| i == start || (in_first_element(i) && shares_width(characters[i].ch));
        let letters = (start..end).filter(|&i| is_letter(i)).count();
        let edge = |letter: usize| left + width * (letter as f32 / letters as f32);
        // The number of letters up to the character.
        let mut letter = 0;
        for i in start..end {
            letter += usize::from(is_letter(i));
            let is_empty =
                i > start && (!in_first_element(i) || is_format_character(characters[i].ch));
            let first = if is_empty { letter } else { letter - 1 };
            shaped.push(ShapedCharacter {
                run,
                first_of_cluster: i == start,
                start: edge(first),
                end: edge(letter),
            });
        }
        start = end;
    }
    shaped
}

/// Divides a shaped run's glyphs among `parts`, which are consecutive ranges
/// of its characters.
fn split_glyphs(shape: &ShapeResult, parts: &[Range<usize>]) -> Vec<FragmentGlyphs> {
    let part_of: Vec<usize> = parts
        .iter()
        .enumerate()
        .flat_map(|(index, part)| part.clone().map(move |_| index))
        .collect();
    let mut split: Vec<FragmentGlyphs> = parts
        .iter()
        .map(|part| FragmentGlyphs {
            shape: ShapeResult {
                num_characters: part.len(),
                ..ShapeResult::empty(shape.direction)
            },
            placements: Vec::new(),
        })
        .collect();
    // Where the first glyph of each part starts.
    let mut origins = vec![None; parts.len()];
    let mut x = 0.0;
    for run in &shape.runs {
        // The part that the run's last glyph went to.
        let mut current = None;
        for glyph in 0..run.num_glyphs {
            let left = x;
            x += f64::from(run.advance_units[glyph]) / f64::from(UNITS_PER_PX);
            let character = character_of(run, glyph);
            let Some(&index) = part_of.get(character) else {
                continue;
            };
            let part = &parts[index];
            let FragmentGlyphs {
                shape: own,
                placements,
            } = &mut split[index];
            let first = run.start_index.max(part.start);
            if current != Some(index) {
                current = Some(index);
                let end = part.end.min(run.start_index + run.num_characters);
                own.runs.push(ShapeResultRun {
                    font_data: Arc::clone(&run.font_data),
                    glyphs: Vec::new(),
                    advances: Vec::new(),
                    advance_units: Vec::new(),
                    offsets: Vec::new(),
                    clusters: Vec::new(),
                    start_index: first - part.start,
                    num_characters: end - first,
                    num_glyphs: 0,
                    direction: run.direction,
                });
            }
            if let Some(piece) = own.runs.last_mut() {
                piece.glyphs.push(run.glyphs[glyph]);
                piece.advances.push(run.advances[glyph]);
                piece.advance_units.push(run.advance_units[glyph]);
                piece.offsets.push(run.offsets[glyph]);
                piece.clusters.push(character - first);
                piece.num_glyphs += 1;
            }
            let (offset_x, offset_y) = run.offsets[glyph];
            let origin =
                *origins[index].get_or_insert_with(|| shape.x_position_for_offset(character));
            placements.push(((left - f64::from(origin)) as f32 + offset_x, offset_y));
        }
    }
    split
}

// ─── Placement ──────────────────────────────────────────────────────────

/// Characters that are placed together, with the adjustments their first
/// character takes.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    characters: Range<usize>,
    adjustment: Adjustment,
    starts_chunk: bool,
}

/// `a + b`, where a missing value adds nothing.
fn add(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (a, b) => a.or(b),
    }
}

/// Groups the characters into fragments. One starts at every character with
/// a positioning value of its own (`list/dx`, `list/rotate`), at every tag,
/// empty elements included (`tspan/empty`), and at every shaped run.
///
/// The later characters of a cluster take no values: their `dx` and `dy` add
/// to the next cluster's, and they rotate with the first one (SVG 2 §11.5).
fn group_characters(
    characters: &[Character],
    shaped: &[ShapedCharacter],
    adjustments: &[Adjustment],
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let (mut carried_dx, mut carried_dy) = (None, None);
    for (i, adjustment) in adjustments.iter().enumerate() {
        let dx = add(carried_dx.take(), adjustment.dx);
        let dy = add(carried_dy.take(), adjustment.dy);
        let first_of_cluster = shaped[i].first_of_cluster;
        let adjustment = if first_of_cluster {
            Adjustment {
                dx,
                dy,
                ..*adjustment
            }
        } else {
            (carried_dx, carried_dy) = (dx, dy);
            Adjustment {
                rotate: groups.last().and_then(|group| group.adjustment.rotate),
                ..Adjustment::default()
            }
        };
        let continues = i > 0
            && characters[i].node == characters[i - 1].node
            && (!first_of_cluster
                || (adjustment == Adjustment::default() && shaped[i].run == shaped[i - 1].run));
        match groups.last_mut() {
            Some(group) if continues => group.characters.end = i + 1,
            _ => groups.push(Group {
                characters: i..i + 1,
                adjustment,
                starts_chunk: i == 0 || adjustment.is_absolute(),
            }),
        }
    }
    groups
}

/// The glyphs of each group.
fn group_glyphs(
    groups: &[Group],
    runs: &[ShapedRun],
    shaped: &[ShapedCharacter],
) -> Vec<FragmentGlyphs> {
    let run_of = |group: &Group| shaped[group.characters.start].run;
    let mut glyphs = Vec::with_capacity(groups.len());
    for groups in groups.chunk_by(|a, b| run_of(a) == run_of(b)) {
        let run = &runs[run_of(&groups[0])];
        let parts: Vec<Range<usize>> = groups
            .iter()
            .map(|group| group.characters.start - run.first..group.characters.end - run.first)
            .collect();
        glyphs.extend(split_glyphs(&run.shape, &parts));
    }
    glyphs
}

/// The running text position (SVG 2 §11.5, "Adjust positions"): the position
/// in the line, the sum of `dx` or `dy`, and the shift that the last absolute
/// value needs. Their order of addition is Chromium's (`list/dx-fraction`).
#[derive(Clone, Copy, Debug, Default)]
struct Pen {
    line: f32,
    moved: f32,
    shift: f32,
}

impl Pen {
    /// Applies a character's absolute and relative values, and returns its
    /// position.
    fn adjust(&mut self, absolute: Option<f32>, relative: Option<f32>) -> f32 {
        if let Some(absolute) = absolute {
            self.shift = absolute - (self.line + self.moved);
        }
        self.moved += relative.unwrap_or(0.0);
        self.line + self.moved + self.shift
    }
}

/// Shifts each chunk by its first character's `text-anchor` (SVG 2 §11.5,
/// "Apply anchoring"). The next chunk's position does not depend on it
/// (`anchor/middle-y-chunks`).
fn apply_anchoring(fragments: &mut [TextFragment], spans: &[SpanNode<'_>]) {
    for chunk in chunks_mut(fragments) {
        let first = &chunk[0];
        let anchor = spans[first.span].span.style.text_anchor;
        let (start, end) = min_max(
            chunk
                .iter()
                .flat_map(|f| [f.origin.x, f.origin.x + f.inline_size]),
        );
        let shift = match anchor {
            TextAnchor::Start => first.origin.x - start,
            TextAnchor::Middle => first.origin.x - (start + end) / 2.0,
            TextAnchor::End => first.origin.x - end,
        };
        for fragment in chunk {
            fragment.origin.x += shift;
        }
    }
}

/// The fragments of each anchored chunk.
fn chunks_mut(fragments: &mut [TextFragment]) -> impl Iterator<Item = &mut [TextFragment]> {
    fragments.chunk_by_mut(|_, next| !next.starts_chunk)
}

/// How much larger than its font size text is on screen: the root mean square
/// of the transform's scales. A transform that shows nothing leaves the text
/// at its own size, so that the DOM queries still have positions.
fn text_scale(to_device: &Matrix) -> f32 {
    let Matrix { a, b, c, d, .. } = *to_device;
    let scale = ((a * a + b * b + c * c + d * d) / 2.0).sqrt() as f32;
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Lays out a `<text>` element (SVG 2 §11.5). `to_device` maps its user space
/// to device pixels, of which only the scale and skew count.
pub fn layout(text: &TextSpan, collection: &Arc<FontCollection>, to_device: &Matrix) -> TextLayout {
    let scale = text_scale(to_device);
    let content = TextContent::new(text);
    let layouts = span_layouts(&content.spans, collection, scale);
    let adjustments = resolve_adjustments(&content, scale);
    let (runs, shaped) = shape_characters(&content, &adjustments, &layouts);
    let groups = group_characters(&content.characters, &shaped, &adjustments);
    let glyphs = group_glyphs(&groups, &runs, &shaped);

    let mut fragments = Vec::new();
    let mut character_fragments = Vec::new();
    let (mut pen_x, mut pen_y) = (Pen::default(), Pen::default());
    for (group, glyphs) in groups.into_iter().zip(glyphs) {
        let Range { start, end } = group.characters;
        let (first, last) = (&shaped[start], &shaped[end - 1]);
        let character = content.characters[start];
        let span = &layouts[character.span];
        let x = pen_x.adjust(group.adjustment.x, group.adjustment.dx);
        let y = pen_y.adjust(group.adjustment.y, group.adjustment.dy);

        // Letter spacing can make the advance negative. The next fragment
        // still follows it, but the box is empty then (test
        // `negative_letter_spacing_matches_chromium_147`).
        let advance = ceil_to_unit(last.end - first.start);
        let inline_size = advance.max(0.0);
        let first_unit = character_fragments.len();
        let mut cells = Vec::with_capacity(end - start);
        for (character, shaped) in content.characters[start..end]
            .iter()
            .zip(&shaped[start..end])
        {
            // A character on its own has the fragment's box for its cell.
            let cell = if end - start == 1 {
                (0.0, inline_size)
            } else {
                cell_between(shaped.start - first.start, shaped.end - first.start)
            };
            cells.extend(std::iter::repeat(cell).take(character.ch.len_utf16()));
        }
        character_fragments.resize(first_unit + cells.len(), fragments.len());

        fragments.push(TextFragment {
            span: character.span,
            angle: group.adjustment.rotate.unwrap_or(0.0),
            starts_chunk: group.starts_chunk,
            origin: Point::new(x, y + (span.shift + span.alignment)),
            inline_size,
            vertical: span.placement,
            first_unit,
            cells,
            glyphs,
        });
        pen_x.line += advance;
    }
    apply_anchoring(&mut fragments, &content.spans);
    TextLayout {
        fragments,
        character_fragments,
        scale,
    }
}

// ─── Painting ───────────────────────────────────────────────────────────

/// Paints a laid-out `<text>` on a canvas carrying its user space, which must
/// have the scale the layout was made for. `style` gives the paint of an
/// element, numbered as [`TextFragment::span`].
///
/// Each chunk is filled and then stroked as a whole, or in the order
/// `paint-order` gives (SVG 2 §11.9). `shape-rendering` and `fill-rule` do
/// not apply to text (`paint/crisp`, §11.9). Paint servers with
/// `objectBoundingBox` units use their fallback colour, because the box
/// needs the glyphs' ink bounds.
pub fn paint(canvas: &Canvas, layout: &TextLayout, style: &dyn Fn(usize) -> SvgPaintStyle) {
    for chunk in layout
        .fragments
        .chunk_by(|_, next: &TextFragment| !next.starts_chunk)
    {
        let styles: Vec<SvgPaintStyle> = chunk.iter().map(|f| style(f.span)).collect();
        for layer in 0..3 {
            for (fragment, style) in chunk.iter().zip(&styles) {
                paint_layer(canvas, layout, fragment, style, style.paint_order.0[layer]);
            }
        }
    }
}

/// Fills or strokes one fragment. Text has no markers.
fn paint_layer(
    canvas: &Canvas,
    layout: &TextLayout,
    fragment: &TextFragment,
    style: &SvgPaintStyle,
    layer: PaintLayer,
) {
    let rotation = fragment.rotation();
    // Paint servers stay in the text's user space, so they undo the
    // fragment's own scale and rotation.
    let to_scaled = Matrix::scale(f64::from(layout.scale), f64::from(layout.scale));
    let server_transform = match rotation.and_then(|r| r.inverse()) {
        Some(inverse) => inverse.then_apply(&to_scaled),
        None => to_scaled,
    };
    let flags = match layer {
        PaintLayer::Fill if style.has_fill() => prepare_paint(
            &style.fill,
            style.fill_opacity,
            None,
            Some(&server_transform),
        ),
        PaintLayer::Stroke if style.has_visible_stroke() => prepare_paint(
            &style.stroke,
            style.stroke_opacity,
            None,
            Some(&server_transform),
        )
        .map(|mut flags| {
            // A non-scaling stroke is as wide in device pixels as it is
            // specified, at a device scale of 2 too (`paint/non-scaling`).
            let scale = if style.non_scaling_stroke {
                1.0
            } else {
                layout.scale
            };
            let stroke = StrokeStyle {
                width: style.stroke_style.width * scale,
                ..style.stroke_style.clone()
            };
            setup_stroke(&stroke, scale, &mut flags);
            flags
        }),
        _ => None,
    };
    let Some(mut flags) = flags else {
        return;
    };
    flags.set_anti_alias(true);

    canvas.save();
    let unit = layout.user_units();
    canvas.scale((unit, unit));
    if let Some(rotation) = &rotation {
        canvas.concat(&to_sk_matrix(rotation));
    }
    if let Some(blob) = fragment.glyphs.blob(&canvas.local_to_device_as_3x3()) {
        let origin = fragment.paint_origin();
        canvas.draw_text_blob(&blob, (origin.x, origin.y), &flags);
    }
    canvas.restore();
}

impl FragmentGlyphs {
    /// The glyphs, measured from the fragment's origin, for a canvas whose
    /// matrix is `device`. `None` when there are none.
    fn blob(&self, device: &skia_safe::Matrix) -> Option<TextBlob> {
        self.shape.to_positioned_text_blob_under(
            0..self.shape.num_characters,
            &self.placements,
            TextRasterPolicy::Skia,
            1.0,
            None,
            Some(device),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    const LENGTHS: LengthContext = LengthContext {
        viewport_width: 200.0,
        viewport_height: 100.0,
        font_size: 10.0,
        root_font_size: 16.0,
        x_height: 5.0,
    };

    fn number(value: f32) -> Length {
        Length {
            value,
            unit: Unit::Number,
        }
    }

    fn numbers(values: &[f32]) -> Vec<Length> {
        values.iter().copied().map(number).collect()
    }

    fn style(white_space: WhiteSpace) -> TextStyle {
        TextStyle {
            font: TextFont {
                family: FontFamilyList::single("Test"),
                size: 10.0,
                weight: 400.0,
                style: FontStyleEnum::Normal,
                letter_spacing: 0.0,
                word_spacing: 0.0,
                raster_configuration: RasterConfiguration::default(),
            },
            text_anchor: TextAnchor::Start,
            dominant_baseline: Baseline::Auto,
            alignment_baseline: Baseline::Auto,
            baseline_shift: BaselineShift::Baseline,
            white_space,
        }
    }

    fn span(children: Vec<TextChild>) -> TextSpan {
        TextSpan {
            style: style(WhiteSpace::Collapse),
            x: Vec::new(),
            y: Vec::new(),
            dx: Vec::new(),
            dy: Vec::new(),
            rotate: Vec::new(),
            lengths: LENGTHS,
            children,
        }
    }

    fn text(content: &str) -> TextChild {
        TextChild::Text(content.to_owned())
    }

    fn characters(root: &TextSpan) -> String {
        TextContent::new(root)
            .characters
            .iter()
            .map(|c| c.ch)
            .collect()
    }

    /// Characters shaped as one run of 10 px cells. `first_of_cluster` has
    /// one letter per character, `b` for the first of a cluster.
    fn shaped(first_of_cluster: &str) -> Vec<ShapedCharacter> {
        first_of_cluster
            .chars()
            .enumerate()
            .map(|(i, c)| ShapedCharacter {
                run: 0,
                first_of_cluster: c == 'b',
                start: i as f32 * 10.0,
                end: (i + 1) as f32 * 10.0,
            })
            .collect()
    }

    fn groups(root: &TextSpan, first_of_cluster: &str) -> Vec<Group> {
        let content = TextContent::new(root);
        let adjustments = resolve_adjustments(&content, 1.0);
        group_characters(&content.characters, &shaped(first_of_cluster), &adjustments)
    }

    fn fragment(span: usize, x: f32, inline_size: f32, starts_chunk: bool) -> TextFragment {
        TextFragment {
            span,
            angle: 0.0,
            starts_chunk,
            origin: Point::new(x, 20.0),
            inline_size,
            vertical: VerticalPlacement {
                top: -8.0,
                height: 10.0,
                ascent: 8.0,
            },
            first_unit: 0,
            cells: vec![(0.0, inline_size)],
            glyphs: FragmentGlyphs {
                shape: ShapeResult::empty(TextDirection::Ltr),
                placements: Vec::new(),
            },
        }
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn length_lists_take_commas_spaces_and_units() {
        assert_eq!(
            parse_length_list(" 1, 2px 3em ,-.5% "),
            [
                number(1.0),
                Length {
                    value: 2.0,
                    unit: Unit::Px
                },
                Length {
                    value: 3.0,
                    unit: Unit::Em
                },
                Length {
                    value: -0.5,
                    unit: Unit::Percent
                },
            ]
        );
        assert_eq!(parse_length_list(""), []);
    }

    #[test]
    fn numbers_are_rounded_correctly() {
        assert_eq!(parse_length_list("0.355em")[0].value, 0.355);
        assert_eq!(parse_number_list("0.355"), [0.355]);
        assert_eq!(
            BaselineShift::parse(" 0.355px "),
            Some(BaselineShift::Length(Length {
                value: 0.355,
                unit: Unit::Px
            }))
        );
    }

    #[test]
    fn an_invalid_list_has_no_values() {
        for invalid in [",1", "1 2furlong", "1 auto 2", "1 é"] {
            assert_eq!(parse_length_list(invalid), [], "{invalid:?}");
        }
        for invalid in [",1", "1 2deg", "a"] {
            assert_eq!(parse_number_list(invalid), [0.0; 0], "{invalid:?}");
        }
        assert_eq!(parse_number_list("10,-20 3e1"), [10.0, -20.0, 30.0]);
    }

    #[test]
    fn an_empty_item_ends_a_list() {
        assert_eq!(parse_length_list("20 , , 50"), numbers(&[20.0]));
        assert_eq!(parse_length_list("20,50,"), numbers(&[20.0, 50.0]));
        assert_eq!(parse_number_list("10,"), [10.0]);
    }

    /// Whether a number is in range is a matter of its value, not of the steps
    /// to it. There is no recording of such a number.
    #[test]
    fn numbers_in_the_range_of_f32_are_valid() {
        assert_eq!(parse_length_list("20 0.1e39"), numbers(&[20.0, 1e38]));
        assert_eq!(parse_number_list("20 0.1e39"), [20.0, 1e38]);
        let digits = format!("1{}e-40", "0".repeat(60));
        assert_eq!(parse_number_list(&digits), [1e20]);
        assert_eq!(parse_number_list("0e99 1e-99"), [0.0, 0.0]);
        let largest = "340282350000000000000000000000000000000";
        assert_eq!(parse_number_list(largest), [f32::MAX]);
        let percent = Length {
            value: 1e38,
            unit: Unit::Percent,
        };
        let shift = BaselineShift::parse("0.1e39%");
        assert_eq!(shift, Some(BaselineShift::Length(percent)));
    }

    /// This file's own rule, not Chrome's. Chrome 147 keeps the list `20 1e39`:
    /// the characters of `<text x="20 1e39">ab</text>` start at 20 and
    /// 33554428 (recording `invalid/range`, a known gap). For the other lists
    /// here there is no recording.
    #[test]
    fn numbers_beyond_the_range_of_f32_are_invalid() {
        let beyond = "340282360000000000000000000000000000000";
        assert_eq!(parse_length_list("20 1e39"), []);
        assert_eq!(parse_length_list(&format!("1 -{beyond}px")), []);
        assert_eq!(parse_number_list(beyond), [0.0; 0]);
        assert_eq!(BaselineShift::parse(beyond), None);
    }

    /// The rules of CSS Syntax 3 and CSS Values 4. There is no recording.
    #[test]
    fn a_unit_ends_with_its_identifier() {
        for invalid in ["10px20px", "10px-5", "1e5e5", "10em%"] {
            assert_eq!(parse_length_list(invalid), [], "{invalid:?}");
            assert_eq!(BaselineShift::parse(invalid), None, "{invalid:?}");
        }
        let percent = |value| Length {
            value,
            unit: Unit::Percent,
        };
        assert_eq!(parse_length_list("10%20%"), [10.0, 20.0].map(percent));
        assert_eq!(parse_length_list("10-20.5.5"), numbers(&[10.0, -20.5, 0.5]));
    }

    #[test]
    fn units_ignore_case() {
        assert_eq!(parse_length_list("10PX 2Em"), parse_length_list("10px 2em"));
        assert_eq!(parse_length_list("10PX")[0].unit, Unit::Px);
    }

    /// What Chrome 147 makes of them is in
    /// `white_space_values_match_chromium_147`.
    #[test]
    fn white_space_has_two_behaviours_in_svg() {
        for value in ["normal", "nowrap", "pre-line"] {
            assert_eq!(WhiteSpace::parse(value), Some(WhiteSpace::Collapse));
        }
        for value in ["pre", "pre-wrap", "break-spaces", " PRE "] {
            assert_eq!(WhiteSpace::parse(value), Some(WhiteSpace::Preserve));
        }
        assert_eq!(WhiteSpace::parse("preserve"), None);
    }

    #[test]
    fn keywords_ignore_case_and_unknown_values_are_invalid() {
        assert_eq!(TextAnchor::parse(" Middle "), Some(TextAnchor::Middle));
        assert_eq!(TextAnchor::parse("center"), None);
        assert_eq!(BaselineShift::parse("super"), Some(BaselineShift::Super));
        assert_eq!(
            BaselineShift::parse("-20%"),
            Some(BaselineShift::Length(Length {
                value: -20.0,
                unit: Unit::Percent
            }))
        );
        assert_eq!(BaselineShift::parse("top"), None);
    }

    #[test]
    fn baseline_properties_have_different_initial_keywords() {
        assert_eq!(Baseline::parse("auto"), Some(Baseline::Auto));
        assert_eq!(Baseline::parse("baseline"), None);
        assert_eq!(Baseline::parse_alignment("baseline"), Some(Baseline::Auto));
        assert_eq!(Baseline::parse_alignment("auto"), None);
        for parse in [Baseline::parse, Baseline::parse_alignment] {
            assert_eq!(parse("text-before-edge"), Some(Baseline::TextTop));
            assert_eq!(parse("text-after-edge"), Some(Baseline::TextBottom));
            assert_eq!(parse("text-top"), None);
            assert_eq!(parse("no-change"), None);
        }
        assert_eq!(Baseline::parse("before-edge"), None);
    }

    #[test]
    fn white_space_collapses_across_elements_and_at_the_ends() {
        let inner = span(vec![text(" b\n\tc ")]);
        let root = span(vec![text("  a "), TextChild::Span(inner), text(" ")]);
        assert_eq!(characters(&root), "a b c");
    }

    #[test]
    fn preserved_white_space_stays() {
        let mut root = span(vec![text(" a\t b\r\n ")]);
        root.style.white_space = WhiteSpace::Preserve;
        assert_eq!(characters(&root), " a  b   ");
    }

    /// Chromium 147.0.7727.50 counts 3, 3 and 5 characters.
    #[test]
    fn format_controls_are_characters_in_chromium_147() {
        for content in ["a\u{ad}b", "a\u{200e}b", "a\u{202a}b\u{202c}c"] {
            assert_eq!(characters(&span(vec![text(content)])), content);
        }
    }

    #[test]
    fn white_space_collapses_around_bidi_controls() {
        let mut root = span(vec![text(" \u{200e} a \u{200e} b \u{200f}")]);
        assert_eq!(characters(&root), "\u{200e}a \u{200e}b\u{200f}");
        root.style.white_space = WhiteSpace::Preserve;
        assert_eq!(characters(&root), " \u{200e} a \u{200e} b \u{200f}");
    }

    #[test]
    fn inner_lists_win_and_the_last_rotation_repeats() {
        let mut inner = span(vec![text("bc")]);
        inner.x = numbers(&[50.0]);
        inner.rotate = vec![5.0];
        let mut root = span(vec![text("a"), TextChild::Span(inner), text("de")]);
        root.x = numbers(&[1.0, 2.0, 3.0]);
        root.y = vec![Length {
            value: 10.0,
            unit: Unit::Percent,
        }];
        root.rotate = vec![1.0, 2.0];
        let content = TextContent::new(&root);
        let adjustments = resolve_adjustments(&content, 2.0);
        let x: Vec<_> = adjustments.iter().map(|a| a.x).collect();
        assert_eq!(x, [Some(2.0), Some(100.0), Some(6.0), None, None]);
        assert_eq!(adjustments[0].y, Some(20.0));
        let rotate: Vec<_> = adjustments.iter().map(|a| a.rotate.unwrap()).collect();
        assert_eq!(rotate, [1.0, 5.0, 5.0, 2.0, 2.0]);
    }

    #[test]
    fn lists_count_the_characters_left_after_collapsing() {
        let mut inner = span(vec![text(" b")]);
        inner.x = numbers(&[5.0, 6.0]);
        let mut trimmed = span(vec![text(" ")]);
        trimmed.x = numbers(&[7.0]);
        let mut root = span(vec![
            text(" a "),
            TextChild::Span(inner),
            TextChild::Span(trimmed),
        ]);
        root.x = numbers(&[1.0, 2.0, 3.0, 4.0]);
        root.rotate = vec![8.0, 9.0];
        let content = TextContent::new(&root);
        let ranges: Vec<_> = content.spans.iter().map(|s| s.characters.clone()).collect();
        assert_eq!(ranges, [0..3, 2..3, 0..0]);
        let adjustments = resolve_adjustments(&content, 1.0);
        let x: Vec<_> = adjustments.iter().map(|a| a.x).collect();
        assert_eq!(x, [Some(1.0), Some(2.0), Some(5.0)]);
        let rotate: Vec<_> = adjustments.iter().map(|a| a.rotate).collect();
        assert_eq!(rotate, [Some(8.0), Some(9.0), Some(9.0)]);
    }

    /// Reading each character once takes 1.1 million steps, well under a
    /// second. If each element read the whole text, it would take 110 billion.
    #[test]
    fn many_elements_do_not_each_read_the_whole_text() {
        const LETTERS: usize = 1_000_000;
        const ELEMENTS: usize = 100_000;
        let mut children = vec![text(&"a".repeat(LETTERS))];
        children.extend((0..ELEMENTS).map(|i| {
            let mut element = span(vec![text("b")]);
            element.rotate = vec![i as f32];
            TextChild::Span(element)
        }));
        let root = span(children);
        let started = Instant::now();
        let content = TextContent::new(&root);
        let adjustments = resolve_adjustments(&content, 1.0);
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
        assert_eq!(adjustments.len(), LETTERS + ELEMENTS);
        assert_eq!(adjustments[LETTERS - 1].rotate, None);
        for i in [0, ELEMENTS - 1] {
            assert_eq!(adjustments[LETTERS + i].rotate, Some(i as f32));
        }
    }

    #[test]
    fn a_font_without_a_face_gives_characters_without_width_or_glyphs() {
        let root = span(vec![text("ab")]);
        let content = TextContent::new(&root);
        let adjustments = resolve_adjustments(&content, 1.0);
        let shape = ShapeResult::empty(TextDirection::Ltr);
        let clusters = cluster_starts(&shape, &content.characters);
        let shaped = shaped_characters(&shape, &content.characters, &clusters, 0);
        let edges: Vec<_> = shaped.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(edges, [(0.0, 0.0); 2]);
        let groups = group_characters(&content.characters, &shaped, &adjustments);
        assert_eq!(groups.len(), 1);
        let run = ShapedRun { first: 0, shape };
        let glyphs = group_glyphs(&groups, &[run], &shaped);
        assert!(glyphs[0].placements.is_empty());
    }

    /// A `<text>` of `content` in a font that needs no installed fonts.
    fn test_text(content: &str) -> TextSpan {
        let mut root = span(vec![text(content)]);
        root.style.font.family = FontFamilyList::single("DejaVu Sans");
        root
    }

    fn glyph_ids(layout: &TextLayout) -> Vec<u16> {
        let fragments = layout.fragments.iter();
        fragments
            .flat_map(|fragment| &fragment.glyphs.shape.runs)
            .flat_map(|run| run.glyphs.iter().copied())
            .collect()
    }

    /// Painting reads every glyph a fragment holds, so its cost is their sum:
    /// 10 000 glyphs here if each fragment held its whole run.
    #[test]
    fn a_fragment_holds_only_its_own_glyphs() {
        let collection = FontCollection::deterministic_test();
        let mut root = test_text(&"ab".repeat(50));
        let identity = Matrix::scale(1.0, 1.0);
        let whole = layout(&root, &collection, &identity);
        assert_eq!(whole.fragments.len(), 1);
        root.rotate = vec![30.0];
        let split = layout(&root, &collection, &identity);
        assert_eq!(split.fragments.len(), 100);
        assert_eq!(glyph_ids(&split).len(), 100);
        assert_eq!(glyph_ids(&split), glyph_ids(&whole));
        for fragment in &split.fragments {
            let placements = &fragment.glyphs.placements;
            assert_eq!(placements.len(), 1);
            assert_near(placements[0].0, 0.0);
        }
    }

    #[test]
    fn glyphs_are_split_across_the_runs_of_a_shape() {
        let collection = FontCollection::deterministic_test();
        let style = test_text("").style;
        let font = Font::new_in_collection(style.font.description(1.0), collection);
        let mut shape = TextShaper::new().shape("ab", &font, TextDirection::Ltr);
        let mut second = TextShaper::new().shape("cd", &font, TextDirection::Ltr);
        for mut data in second.character_data {
            data.x_position += shape.width;
            shape.character_data.push(data);
        }
        for run in &mut second.runs {
            run.start_index += 2;
        }
        shape.runs.append(&mut second.runs);
        shape.width += second.width;
        shape.num_characters = 4;

        let split = split_glyphs(&shape, &[0..1, 1..3, 3..4]);
        let runs = |i: usize| -> Vec<_> {
            let runs = split[i].shape.runs.iter();
            runs.map(|r| (r.start_index, r.num_characters, r.clusters.clone()))
                .collect()
        };
        assert_eq!(runs(0), [(0, 1, vec![0])]);
        assert_eq!(runs(1), [(0, 1, vec![0]), (1, 1, vec![0])]);
        assert_eq!(runs(2), [(0, 1, vec![0])]);
        let b_width = shape.runs[0].advances[1];
        assert_eq!(split[1].placements, [(0.0, 0.0), (b_width, 0.0)]);
    }

    #[test]
    fn a_form_feed_is_a_character_unless_white_space_is_preserved() {
        let mut root = span(vec![text("a \u{c} b")]);
        assert_eq!(characters(&root), "a \u{c} b");
        root.style.white_space = WhiteSpace::Preserve;
        let content = TextContent::new(&root);
        let kept: Vec<_> = content
            .characters
            .iter()
            .map(|c| (c.ch, c.after_form_feed))
            .collect();
        assert_eq!(
            kept,
            [('a', false), (' ', false), (' ', true), ('b', false)]
        );
    }

    /// `text` at `x` in Geist at 16 px, the font of the captures.
    #[cfg(target_os = "linux")]
    fn geist_text(content: &str, x: f32) -> TextSpan {
        let mut root = span(vec![text(content)]);
        root.style.font.family = FontFamilyList::single("Geist");
        root.style.font.size = 16.0;
        root.style.font.raster_configuration = RasterConfiguration::chromium_linux_lcd();
        root.x = vec![number(x)];
        root.y = vec![number(30.0)];
        root
    }

    /// A `<tspan>` of `text` with the same style.
    #[cfg(target_os = "linux")]
    fn tspan(text: &TextSpan, children: Vec<TextChild>) -> TextSpan {
        let mut inner = span(children);
        inner.style = text.style.clone();
        inner
    }

    /// Lays out `text` in the fonts of the captures.
    #[cfg(target_os = "linux")]
    fn lay_out(text: &TextSpan, to_device: &Matrix) -> TextLayout {
        let fonts = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fidelity/components/assets/fonts"
        );
        let collection = FontCollection::system();
        for (family, file) in [
            ("Geist", "geist/Geist-Variable.woff2"),
            ("Inter", "inter/InterVariable.woff2"),
        ] {
            let mut descriptor = div_text::FontFaceDescriptor::new(family);
            descriptor.weight = div_text::FontAxisRange::new(100.0, 900.0);
            let bytes = std::fs::read(format!("{fonts}/{file}")).unwrap();
            collection.register(Arc::from(bytes), descriptor).unwrap();
        }
        layout(text, &collection, to_device)
    }

    /// Compares what the DOM reports along the line: `starts`, `ends` and
    /// `widths` hold the x of `getStartPositionOfChar` and
    /// `getEndPositionOfChar` and the width of `getExtentOfChar`.
    #[cfg(target_os = "linux")]
    fn assert_horizontal(
        case: &str,
        layout: &TextLayout,
        length: f32,
        starts: &[f32],
        ends: &[f32],
        widths: &[f32],
    ) {
        let characters = 0..layout.character_fragments.len();
        let start: Vec<f32> = characters
            .clone()
            .map(|i| start_position(layout, i).x)
            .collect();
        assert_eq!(start, starts, "{case} start");
        let end: Vec<f32> = characters
            .clone()
            .map(|i| end_position(layout, i).x)
            .collect();
        assert_eq!(end, ends, "{case} end");
        let extents = characters.map(|i| extent(layout, i));
        let (left, width): (Vec<f32>, Vec<f32>) = extents.map(|r| (r.x, r.width)).unzip();
        assert_eq!(left, starts, "{case} extent x");
        assert_eq!(width, widths, "{case} extent width");
        assert_eq!(computed_text_length(layout), length, "{case} length");
    }

    /// Compares what the DOM reports across the line. Each row holds the y of
    /// a character's start and end, and the y and the height of its extent.
    #[cfg(target_os = "linux")]
    fn assert_vertical(case: &str, layout: &TextLayout, rows: &[(f32, f32, f32)]) {
        let characters = 0..layout.character_fragments.len();
        let actual: Vec<(f32, f32, f32)> = characters
            .map(|i| {
                let extent = extent(layout, i);
                assert_eq!(end_position(layout, i).y, start_position(layout, i).y);
                (start_position(layout, i).y, extent.y, extent.height)
            })
            .collect();
        assert_eq!(actual, rows, "{case}");
    }

    /// Compares text of 16 px on the line at 30 at device scale 1.
    #[cfg(target_os = "linux")]
    fn assert_measured(
        case: &str,
        text: &TextSpan,
        length: f32,
        starts: &[f32],
        ends: &[f32],
        widths: &[f32],
    ) {
        let layout = lay_out(text, &Matrix::scale(1.0, 1.0));
        assert_horizontal(case, &layout, length, starts, ends, widths);
        assert_vertical(case, &layout, &vec![(30.0, 14.0, 21.0); starts.len()]);
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn chunks_that_run_backwards_match_chromium_147() {
        let widths = [8.703125, 9.53125];
        for (anchor, starts, ends) in [
            (TextAnchor::Start, [141.296875, 100.0], [150.0, 109.53125]),
            (TextAnchor::Middle, [116.296875, 75.0], [125.0, 84.53125]),
            (TextAnchor::End, [91.296875, 50.0], [100.0, 59.53125]),
        ] {
            let mut back = geist_text("ab", 100.0);
            back.dx = numbers(&[0.0, -50.0]);
            back.style.text_anchor = anchor;
            let case = format!("dx -50, {anchor:?}");
            assert_measured(&case, &back, 18.234375, &starts, &ends, &widths);
        }
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. The
    /// fragments' boxes are empty, so there is nothing to anchor. With `dx`
    /// there are two, the second of them 10.296875 px to the left.
    #[cfg(target_os = "linux")]
    #[test]
    fn negative_letter_spacing_matches_chromium_147() {
        let mut tight = geist_text("ab", 100.0);
        tight.style.font.letter_spacing = -20.0;
        for anchor in [TextAnchor::Start, TextAnchor::Middle, TextAnchor::End] {
            tight.style.text_anchor = anchor;
            assert_measured(
                &format!("{anchor:?}"),
                &tight,
                0.0,
                &[88.6875, 78.203125],
                &[100.0, 88.703125],
                &[11.3125, 10.5],
            );
        }
        tight.style.text_anchor = TextAnchor::Start;
        tight.dx = numbers(&[0.0, 1.0]);
        let positions = [110.296875, 100.0];
        assert_measured("dx 0 1", &tight, 0.0, &positions, &positions, &[0.0, 0.0]);
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. U+000C
    /// is as wide as Geist's glyph for missing characters, 0.6em.
    #[cfg(target_os = "linux")]
    #[test]
    fn form_feeds_match_chromium_147() {
        assert_measured(
            "a, form feed, b",
            &geist_text("a\u{c}b", 10.0),
            27.9375,
            &[10.0, 18.8125, 28.40625],
            &[18.828125, 28.421875, 37.9375],
            &[8.828125, 9.609375, 9.53125],
        );
        assert_measured(
            "a, space, form feed, b",
            &geist_text("a \u{c}b", 10.0),
            31.9375,
            &[10.0, 18.8125, 22.8125, 32.40625],
            &[18.828125, 22.828125, 32.421875, 41.9375],
            &[8.828125, 4.015625, 9.609375, 9.53125],
        );
        assert_measured(
            "form feed, a, b",
            &geist_text("\u{c}ab", 10.0),
            27.8125,
            &[10.0, 19.59375, 28.28125],
            &[19.609375, 28.296875, 37.8125],
            &[9.609375, 8.703125, 9.53125],
        );
        assert_measured(
            "a, space, b",
            &geist_text("a b", 10.0),
            22.34375,
            &[10.0, 18.8125, 22.8125],
            &[18.828125, 22.828125, 32.34375],
            &[8.828125, 4.015625, 9.53125],
        );
        assert_measured(
            "ab",
            &geist_text("ab", 10.0),
            18.21875,
            &[10.0, 18.6875],
            &[18.703125, 28.21875],
            &[8.703125, 9.53125],
        );
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. Tabs,
    /// line feeds and U+2028 are spaces, a form feed vanishes, and other
    /// controls show Geist's glyph for missing characters.
    #[cfg(target_os = "linux")]
    #[test]
    fn preserved_controls_match_chromium_147() {
        for (control, length, starts, ends, widths) in [
            (
                "\t\n\u{2028}",
                22.34375,
                [10.0, 18.8125, 22.8125],
                [18.828125, 22.828125, 32.34375],
                [8.828125, 4.015625, 9.53125],
            ),
            (
                "\u{b}\u{1}",
                27.9375,
                [10.0, 18.8125, 28.40625],
                [18.828125, 28.421875, 37.9375],
                [8.828125, 9.609375, 9.53125],
            ),
        ] {
            for control in control.chars() {
                let mut preserved = geist_text(&format!("a{control}b"), 10.0);
                preserved.style.white_space = WhiteSpace::Preserve;
                let case = format!("{control:?}");
                assert_measured(&case, &preserved, length, &starts, &ends, &widths);
            }
        }

        let mut preserved = geist_text("a\u{c}b", 10.0);
        preserved.style.white_space = WhiteSpace::Preserve;
        let widths = [8.828125, 9.53125];
        let (starts, ends) = ([10.0, 18.828125], [18.828125, 28.359375]);
        assert_measured("form feed", &preserved, 18.359375, &starts, &ends, &widths);
        preserved.x = numbers(&[10.0, 50.0, 90.0]);
        let (starts, ends) = ([10.0, 50.0], [18.828125, 59.53125]);
        assert_measured(
            "form feed, x list",
            &preserved,
            18.359375,
            &starts,
            &ends,
            &widths,
        );
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. For
    /// `pre-wrap` and `break-spaces` the first text is a known gap (recordings
    /// `ws/pre-wrap`, `ws/break-spaces`).
    #[cfg(target_os = "linux")]
    #[test]
    fn white_space_values_match_chromium_147() {
        let styled = |content: &str, value: &str| {
            let mut root = geist_text(content, 10.0);
            root.style.white_space = WhiteSpace::parse(value).unwrap();
            root
        };
        for value in ["normal", "nowrap", "pre-line"] {
            assert_measured(
                value,
                &styled(" a\t\nb  c ", value),
                35.078125,
                &[10.0, 18.8125, 22.8125, 32.328125, 36.328125],
                &[18.828125, 22.828125, 32.34375, 36.34375, 45.078125],
                &[8.828125, 4.015625, 9.53125, 4.015625, 8.75],
            );
        }
        assert_measured(
            "pre",
            &styled(" a\t\nb  c ", "pre"),
            51.078125,
            &[
                10.0, 14.0, 22.8125, 26.8125, 30.8125, 40.328125, 44.328125, 48.328125, 57.0625,
            ],
            &[
                14.015625, 22.828125, 26.828125, 30.828125, 40.34375, 44.34375, 48.34375,
                57.078125, 61.078125,
            ],
            &[
                4.015625, 8.828125, 4.015625, 4.015625, 9.53125, 4.015625, 4.015625, 8.75, 4.015625,
            ],
        );

        // Of these, the numbers of characters and the lengths are recorded.
        for (value, content, characters, length) in [
            ("pre-line", "a\n\nb", 3, 22.34375),
            ("pre-wrap", "a\n\nb", 4, 26.34375),
            ("pre-wrap", "a\u{c}b", 2, 18.359375),
            ("break-spaces", "a\u{c}b", 2, 18.359375),
        ] {
            let layout = lay_out(&styled(content, value), &Matrix::scale(1.0, 1.0));
            assert_eq!(layout.character_fragments.len(), characters, "{value}");
            assert_eq!(computed_text_length(&layout), length, "{value}");
        }
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. A mark
    /// has the cell of its letter, unless an `x` of its own parts them.
    #[cfg(target_os = "linux")]
    #[test]
    fn combining_marks_match_chromium_147() {
        let marked = || geist_text("a\u{301}b", 10.0);
        let mut case = marked();
        case.x = numbers(&[10.0, 50.0, 90.0]);
        let ends = [18.828125, 50.0, 99.53125];
        let widths = [8.828125, 0.0, 9.53125];
        assert_measured("x", &case, 18.359375, &[10.0, 50.0, 90.0], &ends, &widths);
        case.x = numbers(&[10.0, 50.0]);
        let ends = [18.828125, 50.0, 59.53125];
        assert_measured(
            "x of the mark",
            &case,
            18.359375,
            &[10.0, 50.0, 50.0],
            &ends,
            &widths,
        );

        let widths = [8.703125, 8.703125, 9.53125];
        let mut case = marked();
        case.dx = numbers(&[0.0, 10.0]);
        let starts = [10.0, 10.0, 28.703125];
        let ends = [18.703125, 18.703125, 38.234375];
        assert_measured("dx", &case, 18.234375, &starts, &ends, &widths);

        let mut case = marked();
        case.dy = numbers(&[0.0, 10.0]);
        let starts = [10.0, 10.0, 18.703125];
        let ends = [18.703125, 18.703125, 28.234375];
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        assert_horizontal("dy", &layout, 18.234375, &starts, &ends, &widths);
        let rows = [(30.0, 14.0, 21.0), (30.0, 14.0, 21.0), (40.0, 24.0, 21.0)];
        assert_vertical("dy", &layout, &rows);

        let mut case = marked();
        case.rotate = vec![0.0, 20.0, 40.0];
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        assert_eq!([0, 1, 2].map(|i| rotation(&layout, i)), [0.0, 0.0, 40.0]);
        for (i, x) in starts.into_iter().enumerate() {
            assert_eq!(start_position(&layout, i), Point::new(x, 30.0));
        }
        for i in 0..2 {
            assert_eq!(end_position(&layout, i), Point::new(18.703125, 30.0));
            assert_eq!(extent(&layout, i), Rect::new(10.0, 14.0, 8.703125, 21.0));
        }

        let mut case = marked();
        case.style.font.letter_spacing = 5.0;
        assert_measured(
            "letter-spacing",
            &case,
            28.21875,
            &[10.0, 10.0, 23.6875],
            &[23.703125, 23.703125, 38.21875],
            &[13.703125, 13.703125, 14.53125],
        );
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1. An `x`
    /// inside a ligature breaks it. A tag does not, and the element of the
    /// first letter has all of its width.
    #[cfg(target_os = "linux")]
    #[test]
    fn ligatures_match_chromium_147() {
        let mut case = geist_text("fix", 10.0);
        case.x = numbers(&[10.0, 50.0, 90.0]);
        assert_measured(
            "x",
            &case,
            19.609375,
            &[10.0, 50.0, 90.0],
            &[16.328125, 53.90625, 99.375],
            &[6.328125, 3.90625, 9.375],
        );
        let widths = [6.328125, 3.109375, 9.375];
        case.x = numbers(&[10.0, 50.0]);
        let starts = [10.0, 50.0, 53.09375];
        let ends = [16.328125, 53.109375, 62.46875];
        assert_measured("x of i", &case, 18.796875, &starts, &ends, &widths);
        case.x = numbers(&[100.0, 150.0]);
        case.style.text_anchor = TextAnchor::Middle;
        let starts = [96.8359375, 143.765625, 146.859375];
        let ends = [103.1640625, 146.875, 156.234375];
        assert_measured("middle", &case, 18.796875, &starts, &ends, &widths);

        let root = geist_text("", 10.0);
        let letter = TextChild::Span(tspan(&root, vec![text("i")]));
        let empty = TextChild::Span(tspan(&root, Vec::new()));
        for (name, children) in [
            ("tspan", vec![text("f"), letter, text("x")]),
            ("empty tspan", vec![text("f"), empty, text("ix")]),
        ] {
            let mut case = root.clone();
            case.children = children;
            assert_measured(
                name,
                &case,
                18.171875,
                &[10.0, 18.796875, 18.796875],
                &[18.796875, 18.796875, 28.171875],
                &[8.796875, 0.0, 9.375],
            );
        }
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn spacing_matches_chromium_147() {
        let mut case = geist_text("a\u{200b}b", 10.0);
        case.style.font.letter_spacing = 5.0;
        assert_measured(
            "letter-spacing, U+200B",
            &case,
            28.21875,
            &[10.0, 23.6875, 23.6875],
            &[23.703125, 23.6875, 38.21875],
            &[13.703125, 0.0, 14.53125],
        );
        let mut case = geist_text("a\u{a0}b", 10.0);
        case.style.font.word_spacing = 10.0;
        assert_measured(
            "word-spacing, U+00A0",
            &case,
            32.34375,
            &[10.0, 18.8125, 32.8125],
            &[18.828125, 32.828125, 42.34375],
            &[8.828125, 14.015625, 9.53125],
        );
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1: the
    /// second character's cell is empty.
    #[cfg(target_os = "linux")]
    #[test]
    fn zero_width_characters_match_chromium_147() {
        for (content, x) in [("f\u{200c}i", 15.671875), ("a\u{200b}\nb", 18.8125)] {
            let layout = lay_out(&geist_text(content, 10.0), &Matrix::scale(1.0, 1.0));
            assert_eq!(start_position(&layout, 1), Point::new(x, 30.0));
            assert_eq!(end_position(&layout, 1), Point::new(x, 30.0));
            assert_eq!(extent(&layout, 1), Rect::new(x, 14.0, 0.0, 21.0));
        }
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_empty_item_ends_a_list_in_chromium_147() {
        let mut case = geist_text("ab", 0.0);
        case.x = parse_length_list("20,,50");
        let widths = [8.703125, 9.53125];
        let (starts, ends) = ([20.0, 28.6875], [28.703125, 38.21875]);
        assert_measured("20,,50", &case, 18.21875, &starts, &ends, &widths);
        case.x = parse_length_list("20,50,");
        let widths = [8.828125, 9.53125];
        let (starts, ends) = ([20.0, 50.0], [28.828125, 59.53125]);
        assert_measured("20,50,", &case, 18.359375, &starts, &ends, &widths);

        case.x = numbers(&[20.0]);
        case.rotate = parse_number_list("10,");
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        assert_eq!(computed_text_length(&layout), 18.234375);
        assert_eq!(start_position(&layout, 0), Point::new(20.0, 30.0));
        assert_eq!(start_position(&layout, 1), Point::new(28.703125, 30.0));
        assert_eq!(end_position(&layout, 0), Point::new(28.570906, 31.511282));
        assert_eq!(end_position(&layout, 1), Point::new(38.089573, 31.655085));
        let first = Rect::new(19.13176, 14.243076, 12.217516, 22.192245);
        assert_eq!(extent(&layout, 0), first);
        let second = extent(&layout, 1);
        assert_eq!((second.x, second.y), (27.834885, 14.243076));
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn dominant_baselines_match_chromium_147() {
        for (family, value, top, height) in [
            ("Geist", "hanging", 36.796875, 47.0),
            ("Geist", "mathematical", 26.0, 47.0),
            ("Geist", "text-top", 8.0, 47.0),
            ("Geist", "text-bottom", 8.0, 47.0),
            ("Inter", "hanging", 37.0, 44.0),
            ("Inter", "mathematical", 26.5, 44.0),
        ] {
            let mut case = geist_text("H", 10.0);
            case.y = numbers(&[44.0]);
            case.style.font.family = FontFamilyList::single(family);
            case.style.font.size = 36.0;
            case.style.dominant_baseline = Baseline::parse(value).unwrap_or_default();
            let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
            let name = format!("{family} {value}");
            assert_vertical(&name, &layout, &[(44.0, top, height)]);
        }
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn alignment_baselines_match_chromium_147() {
        let root = |dominant| {
            let mut root = geist_text("H", 10.0);
            root.y = numbers(&[44.0]);
            root.style.font.size = 36.0;
            root.style.dominant_baseline = Baseline::parse(dominant).unwrap();
            root
        };
        for (dominant, alignment, top, y, inner_top) in [
            ("auto", "hanging", 8.0, 72.796875, 36.796875),
            ("auto", "mathematical", 8.0, 62.0, 26.0),
            ("auto", "text-top", 8.0, 44.0, 8.0),
            ("auto", "before-edge", 8.0, 80.0, 44.0),
            ("auto", "after-edge", 8.0, 33.0, -3.0),
            ("hanging", "central", 36.796875, 27.703125, 20.5),
            ("middle", "alphabetic", 17.546875, 34.453125, 8.0),
        ] {
            let mut case = root(dominant);
            let mut inner = tspan(&case, vec![text("H")]);
            inner.style.alignment_baseline =
                Baseline::parse_alignment(alignment).unwrap_or_default();
            case.children.push(TextChild::Span(inner));
            let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
            let rows = [(44.0, top, 47.0), (y, inner_top, 47.0)];
            assert_vertical(&format!("{dominant} {alignment}"), &layout, &rows);
        }

        let mut case = root("auto");
        let mut inner = tspan(&case, vec![text("H")]);
        inner.style.alignment_baseline = Baseline::Middle;
        let innermost = TextChild::Span(inner.clone());
        inner.children.push(innermost);
        case.children.push(TextChild::Span(inner));
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        let aligned = (53.546875, 17.546875, 47.0);
        assert_vertical("nested", &layout, &[(44.0, 8.0, 47.0), aligned, aligned]);
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn sub_and_super_match_chromium_147() {
        let root = geist_text("H", 10.0);
        let shifted = |shift, size, content| {
            let mut inner = tspan(&root, vec![text(content)]);
            inner.style.baseline_shift = shift;
            inner.style.font.size = size;
            inner
        };
        let first = (30.0, 14.0, 21.0);
        for (shift, y, top) in [
            (BaselineShift::Sub, 36.5, 26.5),
            (BaselineShift::Super, 23.5, 13.5),
        ] {
            let mut case = root.clone();
            case.children
                .push(TextChild::Span(shifted(shift, 10.0, "2")));
            let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
            assert_vertical(&format!("{shift:?}"), &layout, &[first, (y, top, 13.0)]);
        }

        let mut outer = shifted(BaselineShift::Super, 16.0, "2");
        let inner = shifted(BaselineShift::Super, 10.0, "3");
        outer.children.push(TextChild::Span(inner));
        let mut case = root.clone();
        case.children.push(TextChild::Span(outer));
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        let rows = [first, (19.5, 3.5, 21.0), (13.0, 3.0, 13.0)];
        assert_vertical("nested", &layout, &rows);
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn text_of_size_zero_matches_chromium_147() {
        let mut case = geist_text("ab", 10.0);
        case.style.font.size = 0.0;
        let layout = lay_out(&case, &Matrix::scale(1.0, 1.0));
        let x = [10.0, 10.0];
        assert_horizontal("size 0", &layout, 0.0, &x, &x, &[0.0, 0.0]);
        assert_vertical("size 0", &layout, &[(30.0, 30.0, 0.0); 2]);
    }

    /// Measured in Chromium 147.0.7727.50 on Linux at device scale 1, under
    /// `scale(1 0)`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_length_is_divided_by_the_scale_in_chromium_147() {
        let layout = lay_out(&geist_text("ab", 10.0), &Matrix::scale(1.0, 0.0));
        assert_eq!(computed_text_length(&layout), 18.185904);
    }

    #[test]
    fn a_cell_runs_from_left_to_right() {
        let unit = 1.0 / 64.0;
        assert_eq!(cell_between(0.5 * unit, 1.5 * unit), (0.0, 2.0 * unit));
        assert_eq!(cell_between(0.0, -1.5 * unit), (-2.0 * unit, 0.0));
        assert_eq!(cell_between(1.5 * unit, 1.5 * unit), (unit, unit));
    }

    #[test]
    fn snapping_goes_to_64ths() {
        assert_eq!(floor_to_unit(-0.01), -1.0 / 64.0);
        assert_eq!(ceil_to_unit(0.01), 1.0 / 64.0);
        assert_eq!(round_to_unit(-0.5 / 64.0), -1.0 / 64.0);
        assert_eq!(round_to_unit(0.49 / 64.0), 0.0);
        assert_eq!(truncate_to_unit(-1.9 / 64.0), -1.0 / 64.0);
    }

    #[test]
    fn the_text_scale_is_the_root_mean_square_of_both_axes() {
        assert_eq!(text_scale(&Matrix::scale(2.0, 2.0)), 2.0);
        assert_eq!(text_scale(&Matrix::scale(1.0, 7.0)), 5.0);
        assert_near(text_scale(&Matrix::rotate(30.0)), 1.0);
        assert_eq!(text_scale(&Matrix::scale(0.0, 0.0)), 1.0);
        assert_eq!(text_scale(&Matrix::scale(f64::NAN, 1.0)), 1.0);
    }

    #[test]
    fn split_ignores_a_break_at_the_start() {
        assert_eq!(split(2..6, [2, 4].into_iter()), [2..4, 4..6]);
        assert_eq!(split(0..0, std::iter::empty()), []);
    }

    #[test]
    fn positioning_values_and_tags_start_fragments() {
        let mut root = span(vec![
            text("ab"),
            TextChild::Span(span(Vec::new())),
            text("cde"),
        ]);
        root.x = numbers(&[5.0]);
        root.dx = numbers(&[0.0]);
        let ranges: Vec<_> = groups(&root, "bbbbb")
            .into_iter()
            .map(|g| (g.characters, g.starts_chunk))
            .collect();
        assert_eq!(ranges, [(0..2, true), (2..5, false)]);
    }

    #[test]
    fn values_inside_a_cluster_carry_to_the_next_one() {
        let mut root = span(vec![text("abc")]);
        root.dx = numbers(&[1.0, 2.0, 4.0]);
        root.rotate = vec![0.0, 45.0, 0.0];
        let groups = groups(&root, "bmb");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].characters, 0..2);
        assert_eq!(groups[0].adjustment.rotate, Some(0.0));
        assert_eq!(groups[1].characters, 2..3);
        assert_eq!(groups[1].adjustment.dx, Some(6.0));
    }

    /// This file's own rule. There is no recording.
    #[test]
    fn joiners_and_modifiers_take_no_share_of_a_cluster() {
        let collection = FontCollection::deterministic_test();
        let style = test_text("").style;
        let font = Font::new_in_collection(style.font.description(1.0), collection);
        // The cells of `content` as one cluster, as parts of its width.
        let cells = |content: &str| -> Vec<(f32, f32)> {
            let root = span(vec![text(content)]);
            let content = TextContent::new(&root);
            let count = content.characters.len();
            let shape = TextShaper::new().shape(&"m".repeat(count), &font, TextDirection::Ltr);
            let clusters = vec![0; count];
            let shaped = shaped_characters(&shape, &content.characters, &clusters, 0);
            let part = |x: f32| x / shape.width;
            shaped
                .iter()
                .map(|c| (part(c.start), part(c.end)))
                .collect()
        };
        assert_eq!(cells("f\u{200d}i"), [(0.0, 0.5), (0.5, 0.5), (0.5, 1.0)]);
        assert_eq!(cells("\u{1f44d}\u{1f3fd}"), [(0.0, 1.0); 2]);
    }

    #[test]
    fn format_characters_are_the_invisible_ones() {
        let invisible = "\u{ad}\u{61c}\u{200b}\u{200d}\u{202e}\u{2069}\u{feff}\u{fff9}\u{e0020}";
        assert!(invisible.chars().all(is_format_character));
        assert!(!"a \u{301}\u{600}\u{6dd}\u{110bd}"
            .chars()
            .any(is_format_character));
    }

    #[test]
    fn a_tag_inside_a_cluster_starts_a_fragment_that_rotates_with_it() {
        let inner = span(vec![text("b")]);
        let mut root = span(vec![text("a"), TextChild::Span(inner), text("c")]);
        root.dx = numbers(&[0.0, 2.0, 4.0]);
        root.rotate = vec![45.0, 0.0];
        let groups = groups(&root, "bmb");
        let ranges: Vec<_> = groups.iter().map(|g| g.characters.clone()).collect();
        assert_eq!(ranges, [0..1, 1..2, 2..3]);
        let rotated = Adjustment {
            rotate: Some(45.0),
            ..Adjustment::default()
        };
        assert_eq!(groups[1].adjustment, rotated);
        assert_eq!(groups[2].adjustment.dx, Some(6.0));
    }

    #[test]
    fn an_absolute_position_keeps_its_place_and_relative_ones_add_up() {
        let mut pen = Pen::default();
        assert_eq!(pen.adjust(Some(10.0), Some(1.0)), 11.0);
        pen.line += 20.0;
        assert_eq!(pen.adjust(None, Some(2.0)), 33.0);
        pen.line += 20.0;
        assert_eq!(pen.adjust(Some(5.0), None), 5.0);
    }

    #[test]
    fn a_chunk_is_anchored_by_its_first_element() {
        let mut middle = span(Vec::new());
        middle.style.text_anchor = TextAnchor::Middle;
        let mut end = span(Vec::new());
        end.style.text_anchor = TextAnchor::End;
        let start = span(Vec::new());
        let nodes = [&middle, &end, &start].map(|span| SpanNode {
            span,
            parent: None,
            characters: 0..0,
        });
        let mut fragments = [
            fragment(0, 100.0, 10.0, true),
            fragment(1, 110.0, 30.0, false),
            fragment(1, 60.0, 20.0, true),
            // The leftmost edge goes to the position of the first character.
            fragment(2, 50.0, 10.0, true),
            fragment(2, 30.0, 10.0, false),
        ];
        apply_anchoring(&mut fragments, &nodes);
        let x = fragments.map(|f| f.origin.x);
        assert_eq!(x, [80.0, 90.0, 40.0, 70.0, 50.0]);
    }

    #[test]
    fn alignment_baseline_goes_where_the_dominant_one_would() {
        let metrics = VerticalMetrics {
            ascent: 9.0,
            descent: 3.0,
            x_height: 5.0,
        };
        let mut style = style(WhiteSpace::Collapse);
        style.dominant_baseline = Baseline::Central;
        let placement = VerticalPlacement {
            top: -6.0,
            height: 12.0,
            ascent: 9.0,
        };
        assert_eq!(vertical_placement(&style, &metrics), placement);
        assert_eq!(alignment_shift(&style, &metrics), None);
        style.alignment_baseline = Baseline::TextBottom;
        assert_eq!(vertical_placement(&style, &metrics), placement);
        assert_eq!(alignment_shift(&style, &metrics), Some(-6.0));
    }

    #[test]
    fn a_shift_raises_by_the_text_box_or_the_font_size() {
        let metrics = VerticalMetrics {
            ascent: 18.0,
            descent: 6.0,
            ..VerticalMetrics::default()
        };
        let mut span = span(Vec::new());
        let mut raise = |shift| {
            span.style.baseline_shift = shift;
            baseline_raise(&span, &metrics, 2.0)
        };
        assert_eq!(raise(BaselineShift::Baseline), 0.0);
        assert_eq!(raise(BaselineShift::Sub), -12.0);
        assert_eq!(raise(BaselineShift::Super), 12.0);
        assert_eq!(raise(BaselineShift::Length(number(3.0))), 6.0);
        let percent = Length {
            value: 50.0,
            unit: Unit::Percent,
        };
        assert_eq!(raise(BaselineShift::Length(percent)), 10.0);
    }

    #[test]
    fn glyphs_are_painted_from_a_snapped_box() {
        let mut fragment = fragment(0, 40.0 + 1.5 / 64.0, 12.0, true);
        fragment.origin.y = 20.0 - 0.5 / 64.0;
        assert_eq!(
            fragment.paint_origin(),
            Point::new(40.0 + 1.0 / 64.0, 20.0 - 1.0 / 64.0)
        );
    }

    #[test]
    fn queries_are_in_user_units_and_follow_the_rotation() {
        let mut layout = TextLayout {
            fragments: vec![fragment(0, 40.0, 12.0, true)],
            character_fragments: vec![0],
            scale: 2.0,
        };
        assert_eq!(computed_text_length(&layout), 6.0);
        assert_eq!(start_position(&layout, 0), Point::new(20.0, 10.0));
        assert_eq!(end_position(&layout, 0), Point::new(26.0, 10.0));
        assert_eq!(extent(&layout, 0), Rect::new(20.0, 6.0, 6.0, 5.0));

        layout.fragments[0].angle = 90.0;
        assert_eq!(rotation(&layout, 0), 90.0);
        assert_eq!(start_position(&layout, 0), Point::new(20.0, 10.0));
        let end = end_position(&layout, 0);
        assert_near(end.x, 20.0);
        assert_near(end.y, 16.0);
        let extent = extent(&layout, 0);
        assert_near(extent.x, 19.0);
        assert_near(extent.y, 10.0);
        assert_near(extent.width, 5.0);
        assert_near(extent.height, 6.0);
    }
}

//! The natural size of a native single-line text field and of a text area.
//!
//! Specifications:
//! - HTML, §15.5.6 "The input element as a text entry widget" and §15.5.17
//!   "The textarea element": the default preferred size, built from the
//!   `size`, `cols` and `rows` attributes and the primary font.
//! - HTML, §4.10.5.3.2 "The size attribute" and §4.10.11 "The textarea
//!   element" (`cols`, `rows`, character width and character height), with
//!   §2.3.4.2 "Non-negative integers" for every attribute value.
//! - CSS Writing Modes 4, §6.1 and §6.4: the character count runs along the
//!   inline axis and the lines stack along the block axis; the result is
//!   physical.
//! - CSS Overflow 3, §3.1 and §4.1, CSS Overflow 4, §3.1, and CSS Scrollbars
//!   1, §3: when room for a scrollbar is part of the size, and how thick it is.
//!
//! Recordings of Chrome 147 decide where they differ from a specification;
//! each such rule says so. The recordings used here are in
//! `tests/fidelity/fixtures/`: `text-control-natural-size-v1` (Linux and
//! Windows), `device-pixel-boxes-v1` (case `controls`), `ua-defaults-v1` and
//! `everyday-css-boxes-v1`.
//!
//! Known gap: on Windows, some faces are not matched by the rule in
//! `CharacterWidths::measured_by`: Cambria, Cambria Math (also as `math`),
//! Dotum, Gulim, MS PGothic, MS UI Gothic, PMingLiU, SimSun and Lucida
//! Console; for these the recorded widths at some sizes and scales fit no
//! single average width. Faces with no glyph for `x` are not matched either.
//!
//! A face may lack the tables the widths are read from, or hold them cut
//! short; such a face, and text without a face, are measured by the font
//! engine instead (`engine_zero_width`). No recording backs that rule.

use div_dom::FormControlRole;
use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, FontFamily, FontFamilyList, LineHeight, Overflow, ScrollbarWidth};
use div_text::{Font, FontMetrics, GlyphRasterizer};

/// The facts the caller has about one native text control.
pub(super) struct NaturalSizeInputs<'a> {
    pub(super) role: FormControlRole,
    pub(super) style: &'a ComputedStyle,
    pub(super) font: &'a Font,
    pub(super) size: Option<&'a str>,
    pub(super) cols: Option<&'a str>,
    pub(super) rows: Option<&'a str>,
    pub(super) scrollbar_look: div_dom::ScrollBarLook,
    pub(super) scrollbar_width: ScrollbarWidth,
    pub(super) zoom: f64,
    pub(super) field_content: Option<(LayoutUnit, LayoutUnit)>,
}

/// The control's natural width and height, physical: `(width, height)`.
///
/// The sizes are in the units of the used style's lengths. Under
/// `field-sizing: content` they are the measured text the caller passes in,
/// except that a single-line field is exactly one line high (see
/// [`content_line_height`]); otherwise they come from the attributes and the
/// primary font (HTML, §15.5.6 and §15.5.17).
pub(super) fn natural_size(inputs: &NaturalSizeInputs<'_>) -> (f32, f32) {
    natural_size_measured_by(inputs, GlyphRasterizer::platform())
}

/// [`natural_size`] with character widths measured as Chrome does where
/// glyphs come from `rasterizer` (see [`CharacterWidths::measured_by`]).
fn natural_size_measured_by(
    inputs: &NaturalSizeInputs<'_>,
    rasterizer: GlyphRasterizer,
) -> (f32, f32) {
    let (inline, block) = match inputs.field_content {
        // HTML, §15.5.6 and §15.5.17 leave the size to the text the control
        // shows. The everyday-css-boxes-v1 recording (cases `field-textarea`
        // and `field-rows`) shows that `size`, `cols`, `rows` and the
        // scrollbar then add nothing: the box is the text's own size.
        //
        // A single-line field holds exactly one line, whatever its text
        // (see `content_line_height`).
        Some((inline, block)) => match inputs.role {
            FormControlRole::TextArea => (inline.to_f32(), block.to_f32()),
            _ => (inline.to_f32(), content_line_height(inputs)),
        },
        None => match inputs.role {
            FormControlRole::TextArea => textarea_size(inputs, rasterizer),
            _ => text_field_size(inputs, rasterizer),
        },
    };
    physical(inputs.style, inline, block)
}

/// Maps an inline and a block size to `(width, height)`.
///
/// CSS Writing Modes 4, §6.1 and §6.4: in a horizontal writing mode the
/// inline size is the width; in a vertical or sideways one it is the height.
/// The device-pixel-boxes-v1 recording (`vertical`, `vertical_default`)
/// shows a vertical text area with the two sizes exchanged.
fn physical(style: &ComputedStyle, inline: f32, block: f32) -> (f32, f32) {
    if style.writing_mode.is_horizontal() {
        (inline, block)
    } else {
        (block, inline)
    }
}

/// The inline and block size of a single-line text field (HTML, §15.5.6).
///
/// A field has no room for a scrollbar at any `overflow` or
/// `scrollbar-width` (text-control-natural-size-v1, `input_overflow`).
fn text_field_size(inputs: &NaturalSizeInputs<'_>, rasterizer: GlyphRasterizer) -> (f32, f32) {
    let widths = CharacterWidths::measured_by(inputs.style, inputs.font, rasterizer);
    let size = field_size(inputs.size);
    let inline = whole_pixels_up(f64::from(widths.characters_to_pixels(size)));
    (inline, single_line_height(inputs))
}

/// The inline and block size of a text area (HTML, §15.5.17).
fn textarea_size(inputs: &NaturalSizeInputs<'_>, rasterizer: GlyphRasterizer) -> (f32, f32) {
    let style = inputs.style;
    let widths = CharacterWidths::measured_by(inputs.style, inputs.font, rasterizer);
    let cols = area_count(inputs.cols, DEFAULT_COLS);
    let rows = area_count(inputs.rows, DEFAULT_ROWS);
    let thickness =
        div_layout::scrollbar_thickness(inputs.scrollbar_look, inputs.scrollbar_width, inputs.zoom)
            .to_f32();
    let (inline_overflow, block_overflow) = if style.writing_mode.is_horizontal() {
        (style.overflow_x, style.overflow_y)
    } else {
        (style.overflow_y, style.overflow_x)
    };
    // HTML, §15.5.17: the effective width is the character width times the
    // average character width, plus the width of a scrollbar. That scrollbar
    // scrolls the block axis, so its thickness lies along the inline axis.
    // CSS Overflow 3, §3.1 shows one for `scroll` always and for `auto` when
    // needed; §4.1 adds reserved room to an intrinsic size. The
    // `textarea_overflow` sweep of text-control-natural-size-v1 (every
    // `scrollbar-width` with every pair of `overflow-x` and `overflow-y`)
    // shows the room for `auto` and `scroll` and none for `hidden` and
    // `clip`; `visible` arrives here as `auto`.
    let block_scrollbar = if shows_scrollbar(block_overflow) {
        thickness
    } else {
        0.0
    };
    let inline = whole_pixels_up(f64::from(widths.average_width_of(cols, block_scrollbar)));
    // HTML, §15.5.17 adds the height of a scrollbar to the effective height
    // as well. The recordings decide otherwise: the same sweep keeps that room
    // only for `scroll` in the inline axis, where CSS Overflow 3, §3.1 makes
    // the scrollbar always present, and a default text area is exactly
    // `rows` lines high (also device-pixel-boxes-v1 `textarea`, `cols_rows`).
    let inline_scrollbar = if inline_overflow == Overflow::Scroll {
        thickness
    } else {
        0.0
    };
    let line = f64::from(line_height(inputs.style, inputs.font));
    let block = line * rows as f64 + f64::from(inline_scrollbar);
    (inline, finite_size(block))
}

/// Whether an axis whose overflow is `overflow` has room for a scrollbar:
/// `scroll` and `auto` scroll the axis (CSS Overflow 3, §3.1; CSS Overflow 4,
/// §3.1); `hidden` and `clip` show none.
fn shows_scrollbar(overflow: Overflow) -> bool {
    matches!(overflow, Overflow::Scroll | Overflow::Auto)
}

/// The height of the single line of a text field.
///
/// HTML, §15.5.6 asks for a used `line-height` no smaller than the one
/// `line-height: normal` would give. The recordings decide otherwise: in the
/// `line_height` sweep of text-control-natural-size-v1, a used line height
/// larger than the font size is kept even where it is below the normal one
/// (on Windows, for example, `line-height: 20px` at 16px gives 20 in a face
/// with a much taller normal line), and one that is not larger than the font
/// size gives the normal line height (a line height of `1` gives the normal
/// line, also when that is shorter). Every recorded text field on Linux and
/// on Windows fits this; on the Linux recording's rows it agrees with the
/// specification's rule.
///
/// The used line height is held in layout units, so the font size it is
/// compared with is rounded to layout units too: otherwise a line height of
/// `1` at a font size that rounds up (16.666…px at a device scale of 1.25
/// holds a line of 16.671875px) would count as larger.
fn single_line_height(inputs: &NaturalSizeInputs<'_>) -> f32 {
    let used = line_height(inputs.style, inputs.font);
    let font_size = LayoutUnit::from_f32_round(inputs.style.font_size).to_f32();
    if used > font_size {
        return used;
    }
    let metrics = primary_metrics(inputs.font);
    div_text::used_line_height(&metrics, &LineHeight::Normal, inputs.style.font_size)
}

/// The block size of a single-line field under `field-sizing: content`: its
/// one line, as [`single_line_height`] gives it for a field sized by its
/// attributes, held in whole layout units (cut down, as layout holds a
/// measured block size).
///
/// No specification fixes it: HTML, §15.5.6 leaves the size to the text,
/// and a line box is never lower than its line height (CSS 2, §10.8.1, the
/// strut). Chrome's content height in the everyday-css-boxes-v1 recording
/// (`field-input`, and the field of `field-rows`, at `font: 0/20px`) is the
/// 20px line whatever the value, and in text-limits-v1 (`10px/10px Ahem`)
/// the 10px line; this rule gives both. No recording sets the line height
/// apart from the normal line here, so the single-line rule decides.
fn content_line_height(inputs: &NaturalSizeInputs<'_>) -> f32 {
    LayoutUnit::from_f32(single_line_height(inputs)).to_f32()
}

/// The used height of one line of the control's text (CSS Inline Layout 3,
/// through `div_text::used_line_height`).
fn line_height(style: &ComputedStyle, font: &Font) -> f32 {
    div_text::used_line_height(&primary_metrics(font), &style.line_height, style.font_size)
}

/// The primary font's metrics, or metrics that take no space when no face
/// resolved.
fn primary_metrics(font: &Font) -> FontMetrics {
    font.font_metrics().copied().unwrap_or(FontMetrics::zero())
}

/// Rounds a size up to a whole device pixel.
///
/// Every recorded natural width is a whole number of device pixels at each
/// device scale, and is the computed width rounded up
/// (text-control-natural-size-v1, all sweeps; device-pixel-boxes-v1
/// `controls`, Ahem at 28, 32 and 48 device pixels).
///
/// A negative letter spacing can make the computed width negative; a box
/// size is never below zero.
fn whole_pixels_up(size: f64) -> f32 {
    finite_size(size.ceil())
}

/// `size` as a box size: no lower than zero and no larger than the largest
/// finite `f32`, so a very large count gives a very large but finite box.
fn finite_size(size: f64) -> f32 {
    if size.is_nan() {
        return 0.0;
    }
    size.clamp(0.0, f64::from(f32::MAX)) as f32
}

/// The `size` a text field has without a usable attribute (HTML,
/// §4.10.5.3.2, and §15.5.6, which converts the number 20).
const DEFAULT_SIZE: u64 = 20;
/// A text area's character width without a usable `cols` (HTML, §4.10.11).
const DEFAULT_COLS: u64 = 20;
/// A text area's character height without a usable `rows` (HTML, §4.10.11).
const DEFAULT_ROWS: u64 = 2;
/// The largest `size` a text field takes.
///
/// HTML, §4.10.5.3.2 reflects `size` as an IDL attribute limited to positive
/// numbers, whose range ends here. The device-pixel-boxes-v1 recording
/// (`size=2147483648`) shows a larger value falling back to the default. No
/// recording shows such a limit for `cols` or `rows`.
const MAX_SIZE: u64 = 2_147_483_647;

/// The character count a text field's `size` gives (HTML, §4.10.5.3.2).
///
/// A value is used when the rules for parsing non-negative integers give a
/// number greater than zero and no larger than [`MAX_SIZE`]; zero, negative,
/// unparsable, absent and larger values give the default. The recording
/// confirms zero, `-3`, `word`, a leading `+` after whitespace and
/// `2147483648` (device-pixel-boxes-v1 `controls`).
fn field_size(value: Option<&str>) -> u64 {
    match value.map(parse_non_negative_integer) {
        Some(Ok(count)) if count > 0 && count <= MAX_SIZE => count,
        _ => DEFAULT_SIZE,
    }
}

/// The count a text area's `cols` or `rows` gives, or `default`.
///
/// HTML, §4.10.11: the character width and height are any number greater
/// than zero that the rules for parsing non-negative integers give, with no
/// upper limit; zero, negative, unparsable and absent values give the
/// default. A number too large to hold saturates (see
/// [`parse_non_negative_integer`]), and the size it leads to stays finite.
fn area_count(value: Option<&str>, default: u64) -> u64 {
    match value.map(parse_non_negative_integer) {
        Some(Ok(count)) if count > 0 => count,
        _ => default,
    }
}

/// Why an attribute value is not a non-negative integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParseError {
    /// Nothing but ASCII whitespace, or a sign with nothing after it.
    Empty,
    /// The first character after the whitespace and sign is not a digit.
    NotADigit,
    /// A minus sign before a number other than zero.
    Negative,
}

/// HTML, §2.3.4.2 "Non-negative integers", through §2.3.4.1 "Signed
/// integers": skip ASCII whitespace, take one optional `-` or `+`, then the
/// ASCII digits that follow; anything after them is ignored.
///
/// Numbers too large for a `u64` saturate at `u64::MAX`, which keeps them
/// above every limit a caller applies.
fn parse_non_negative_integer(input: &str) -> Result<u64, ParseError> {
    let bytes = input.as_bytes();
    // ASCII whitespace (Infra): TAB, LF, FF, CR and SPACE. Each is one byte,
    // so the index stays on a character boundary.
    let mut position = bytes
        .iter()
        .position(|byte| !matches!(byte, b'\t' | b'\n' | b'\x0C' | b'\r' | b' '))
        .ok_or(ParseError::Empty)?;
    let negative = match bytes[position] {
        b'-' => {
            position += 1;
            true
        }
        b'+' => {
            position += 1;
            false
        }
        _ => false,
    };
    let digits = &bytes[position..];
    match digits.first() {
        None => return Err(ParseError::Empty),
        Some(byte) if !byte.is_ascii_digit() => return Err(ParseError::NotADigit),
        Some(_) => {}
    }
    let value = digits
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .fold(0u64, |value, byte| {
            value
                .saturating_mul(10)
                .saturating_add(u64::from(byte - b'0'))
        });
    if negative && value != 0 {
        return Err(ParseError::Negative);
    }
    Ok(value)
}

/// The first family names whose controls Chrome sizes by the digit zero.
///
/// For these names, as the first entry of `font-family`, every character of
/// the field counts as one advance of the text `0` (with the element's
/// letter spacing) and no wider maximum width is added. The rule follows the
/// name, not the face: on Linux the recording shows these names drawn in the
/// generic family they fall back to, yet sized differently from that
/// generic family. Pass 1 of
/// text-control-natural-size-v1 shows exactly these 30 names doing so among
/// all the names it records, on Linux and on Windows.
const ZERO_WIDTH_FAMILIES: [&str; 30] = [
    "American Typewriter",
    "Apple Braille",
    "Apple LiGothic",
    "Apple LiSung",
    "Apple Symbols",
    "AppleGothic",
    "AppleMyungjo",
    "Arial Hebrew",
    "Chalkboard",
    "Cochin",
    "Corsiva Hebrew",
    "Courier",
    "Euphemia UCAS",
    "Geneva",
    "Gill Sans",
    "Hei",
    "Helvetica",
    "Hoefler Text",
    "InaiMathi",
    "Kai",
    "Lucida Grande",
    "Marker Felt",
    "Monaco",
    "Mshtakan",
    "New Peninim MT",
    "Osaka",
    "Raanana",
    "STHeiti",
    "Symbol",
    "Times",
];

/// Whether the first entry of `families` is one of [`ZERO_WIDTH_FAMILIES`].
///
/// The recording spells each name once, as listed; other spellings are not
/// recorded and keep the general rule.
fn sized_by_zero(families: &FontFamilyList) -> bool {
    match families.families.first() {
        Some(FontFamily::Named(name)) => ZERO_WIDTH_FAMILIES.contains(&name.as_str()),
        _ => false,
    }
}

/// The average and maximum character widths of the primary font, in the
/// units of its size (HTML, §15.5.6 and §15.5.17).
#[derive(Debug, Clone, Copy, PartialEq)]
struct CharacterWidths {
    average: f64,
    maximum: f64,
    /// Whether every character counts as the same width, `average` and
    /// `maximum` alike (the names of [`ZERO_WIDTH_FAMILIES`], and text
    /// measured by the font engine alone; see [`engine_zero_width`]).
    uniform: bool,
}

impl CharacterWidths {
    /// The widths the control uses, measured as Chrome does where glyphs
    /// come from `rasterizer`.
    ///
    /// HTML, §15.5.6 names the primary font's average and maximum character
    /// widths without fixing how they are measured. The values below are
    /// read from the installed face itself, so another version of a font
    /// gives its own widths. From the recordings of text-control-natural-
    /// size-v1 (pass 1 at 13.333, 16 and 37.5px; pass 2 at sizes 8 to 37.5px
    /// and device scales 1.25 to 2), Chrome takes:
    ///
    /// - the face size cut to whole hundredths of a pixel (see
    ///   [`whole_hundredths`]): the Linux rows at 13.333px and scale 1.5,
    ///   and at 13.333px and scale 2, need it;
    /// - as the average, a width in font units (see [`average_units`]) at
    ///   that size, raised to the nearest whole pixel when that is larger
    ///   and kept as it is otherwise;
    /// - as the maximum, the width of the face's bounding box (`head` table,
    ///   `xMax - xMin`) at that size, rounded to the nearest whole pixel;
    /// - for the names of [`ZERO_WIDTH_FAMILIES`], instead, the advance of
    ///   `0` (see [`glyph_for`]; for a face with no glyph for it, the font
    ///   engine's measure, which no recording covers) with the face
    ///   size cut to whole 64ths of a pixel (the rows with `size=100` and
    ///   `cols=100`, and those at scale 1.25, need it), plus the letter
    ///   spacing, for both. HTML, §15.5.6 and §15.5.17 leave letter spacing
    ///   out; the recording decides that it counts here.
    ///
    /// Not matched by this rule: Cambria, Cambria Math (also as `math`),
    /// Dotum, Gulim, MS PGothic, MS UI Gothic, PMingLiU, SimSun and Lucida
    /// Console; for these the recorded Windows widths at some sizes and
    /// scales fit no single average width, which points to per-size data in
    /// the font that this rule does not read. These faces are a known
    /// Windows gap.
    ///
    /// A face may lack these tables, hold them cut short, or declare no
    /// units per em. Such a face, and text without any face, are measured by
    /// the font engine instead: each width the tables cannot give is the
    /// advance of `0` as the engine measures it (see [`engine_zero_width`]),
    /// and a missing maximum is the average. No recording backs this rule.
    /// The tables are copied from the face on every call, only those the
    /// rule reads; no copy is kept between calls.
    fn measured_by(style: &ComputedStyle, font: &Font, rasterizer: GlyphRasterizer) -> Self {
        let Some(face) = font.primary_font() else {
            return Self::measured_by_engine(style, font);
        };
        let size = f64::from(face.size());
        if !(size.is_finite() && size > 0.0) {
            return Self::zero();
        }
        let typeface = face.typeface();
        let Some(units_per_em) = typeface.units_per_em().filter(|&units| units > 0) else {
            return Self::measured_by_engine(style, font);
        };
        let table = |tag: [u8; 4]| typeface.copy_table_data(u32::from_be_bytes(tag));
        let by_zero = sized_by_zero(&style.font_family);
        let (cmap, hhea, hmtx) = if by_zero || rasterizer != GlyphRasterizer::FreeTypeOrFontations {
            (table(*b"cmap"), table(*b"hhea"), table(*b"hmtx"))
        } else {
            (None, None, None)
        };
        let (os2, head) = if by_zero {
            (None, None)
        } else {
            (table(*b"OS/2"), table(*b"head"))
        };
        let tables = FaceTables {
            size,
            units_per_em: f64::from(units_per_em),
            cmap: cmap.as_ref().map(|data| data.as_bytes()),
            hhea: hhea.as_ref().map(|data| data.as_bytes()),
            hmtx: hmtx.as_ref().map(|data| data.as_bytes()),
            os2: os2.as_ref().map(|data| data.as_bytes()),
            head: head.as_ref().map(|data| data.as_bytes()),
        };
        Self::from_tables(style, font, rasterizer, &tables)
    }

    /// [`CharacterWidths::measured_by`] from the primary face's size, units
    /// per em and tables; `font` measures what the tables cannot give.
    fn from_tables(
        style: &ComputedStyle,
        font: &Font,
        rasterizer: GlyphRasterizer,
        tables: &FaceTables<'_>,
    ) -> Self {
        let FaceTables {
            size, units_per_em, ..
        } = *tables;
        // The advance of `character` in font units, with whether the face
        // has a glyph for it (without one, glyph 0's advance); `None` when
        // the tables cannot answer at all.
        let advance = |character: u32| {
            let (cmap, hhea, hmtx) = (tables.cmap?, tables.hhea?, tables.hmtx?);
            let glyph = glyph_for(cmap, character);
            let units = glyph_advance(hhea, hmtx, glyph.unwrap_or(0))?;
            Some((glyph.is_some(), units))
        };
        if sized_by_zero(&style.font_family) {
            let cut = (size * 64.0).floor() / 64.0;
            // Without a glyph for `0` in the `cmap` (also one cut short), the
            // font engine measures it.
            let width = advance(DIGIT_ZERO)
                .filter(|&(mapped, _)| mapped)
                .map_or_else(
                    || engine_zero_width(style, font),
                    |(_, units)| f64::from(units) * cut / units_per_em,
                )
                + f64::from(style.letter_spacing);
            return Self {
                average: width,
                maximum: width,
                uniform: true,
            };
        }
        // Font units times the size, then divided by units per em. In that
        // order the Linux rows of Ubuntu Mono fit at 20px and at 56.25px; in
        // the other order they land a pixel off.
        if rasterizer == GlyphRasterizer::CoreText {
            return Self::on_a_mac(style, font, advance(LATIN_SMALL_X), tables);
        }
        let size = whole_hundredths(size);
        let scaled = |units: f64| units * size / units_per_em;
        let x_advance = match rasterizer {
            GlyphRasterizer::DirectWrite => advance(LATIN_SMALL_X)
                .filter(|&(mapped, _)| mapped)
                .map(|(_, units)| units),
            GlyphRasterizer::FreeTypeOrFontations | GlyphRasterizer::CoreText => None,
        };
        let units = average_units(rasterizer, tables.os2.unwrap_or(&[]), x_advance);
        let average = units.map_or_else(
            || engine_zero_width(style, font),
            |units| {
                let average = scaled(units);
                average.max(average.round())
            },
        );
        let bounds = tables
            .head
            .and_then(|head| Some((be16(head, 36)? as i16, be16(head, 40)? as i16)));
        let maximum = bounds.map_or(average, |(min, max)| {
            scaled((f64::from(max) - f64::from(min)).max(0.0)).round()
        });
        Self {
            average,
            maximum,
            // Widths the font engine alone gives count every character
            // alike, as `measured_by_engine` does.
            uniform: units.is_none() && bounds.is_none(),
        }
    }

    /// The widths Chrome takes on macOS. `x` is the advance of `x` in font
    /// units, with whether the face has a glyph for it.
    ///
    /// The average is the advance of `x` in the face as it is drawn: the
    /// system's own font has other widths at each size and weight than its
    /// tables say. It is raised to the nearest whole pixel when that is
    /// larger. No width comes from the face's bounding box: a field of one
    /// character is as wide as the ascent, in whole pixels, and no narrower
    /// than the average. Chrome 147 on macOS 26 fits this in every family
    /// measured at six sizes (`docs/progress/2026-12-31-macos-support.md`).
    fn on_a_mac(
        style: &ComputedStyle,
        font: &Font,
        x: Option<(bool, u16)>,
        tables: &FaceTables<'_>,
    ) -> Self {
        let drawn = || f64::from(font.width("x"));
        let units = || average_units(GlyphRasterizer::CoreText, tables.os2?, None);
        let average = if x.is_some_and(|(mapped, _)| mapped) {
            Some(drawn())
        } else {
            units().map(|units| units * tables.size / tables.units_per_em)
        };
        let uniform = average.is_none();
        let average = average.unwrap_or_else(|| engine_zero_width(style, font));
        let average = average.max(average.round());
        let ascent = font.font_metrics().map_or(0.0, |metrics| metrics.ascent);
        let maximum = average.max(f64::from(ascent.round()));
        Self {
            average,
            maximum: if uniform { average } else { maximum },
            uniform,
        }
    }

    /// The widths of text whose face, if any, has no tables to read: every
    /// character is the advance of `0` as the font engine measures it, plus
    /// the letter spacing for the names of [`ZERO_WIDTH_FAMILIES`]. No
    /// recording backs this rule.
    fn measured_by_engine(style: &ComputedStyle, font: &Font) -> Self {
        let mut width = engine_zero_width(style, font);
        if sized_by_zero(&style.font_family) {
            width += f64::from(style.letter_spacing);
        }
        Self {
            average: width,
            maximum: width,
            uniform: true,
        }
    }

    const fn zero() -> Self {
        Self {
            average: 0.0,
            maximum: 0.0,
            uniform: false,
        }
    }

    /// HTML, §15.5.6, "converting a character width to pixels": `size - 1`
    /// average widths and one maximum width, in single precision (see
    /// [`CharacterWidths::average_width_of`]).
    ///
    /// When every character counts as the same width, the field is `size`
    /// times that width, formed as one `f32` product: the Windows recording
    /// of a name of [`ZERO_WIDTH_FAMILIES`] with `letter-spacing: 0.1em` at
    /// 16px and the default size is a whole pixel that the product gives and
    /// a sum of 19 widths and one more lands just above. Every Linux row
    /// agrees with either. Otherwise a `size` of 1 is the maximum width
    /// alone, so an average too large for an `f32` does not turn it into
    /// nothing.
    fn characters_to_pixels(&self, size: u64) -> f32 {
        if self.uniform {
            return size as f32 * self.average as f32;
        }
        let maximum = self.maximum as f32;
        if size <= 1 {
            return maximum;
        }
        (size - 1) as f32 * self.average as f32 + maximum
    }

    /// HTML, §15.5.17: `cols` average widths plus `extra`, in single
    /// precision. The widths are held in `f64` and the sums are taken in
    /// `f32`, as the Windows recording shows: for a name of
    /// [`ZERO_WIDTH_FAMILIES`] with `letter-spacing` in `em`, where the sum
    /// lands just above a whole pixel in `f64` and on it in `f32`, the
    /// recorded box is the smaller one. Every Linux row agrees with either.
    fn average_width_of(&self, cols: u64, extra: f32) -> f32 {
        cols as f32 * self.average as f32 + extra
    }
}

/// The primary face's size and units per em, and the tables the widths are
/// read from; `None` for a table the face does not have.
#[derive(Clone, Copy)]
struct FaceTables<'a> {
    size: f64,
    units_per_em: f64,
    cmap: Option<&'a [u8]>,
    hhea: Option<&'a [u8]>,
    hmtx: Option<&'a [u8]>,
    os2: Option<&'a [u8]>,
    head: Option<&'a [u8]>,
}

/// The advance of `0` as the font engine measures it, for text whose face
/// lacks the tables the widths are read from (see [`usable_zero_width`]).
///
/// This is the width CSS Values 4, §6.1.1 gives the `ch` unit. HTML,
/// §15.5.6 asks only for an average and a maximum character width; no
/// recording backs taking this one for both.
fn engine_zero_width(style: &ComputedStyle, font: &Font) -> f64 {
    let primary = font.font_metrics().map(|metrics| metrics.zero_width);
    usable_zero_width(primary, || font.width("0"), style.font_size)
}

/// The first usable width of `0`: the primary face's (`primary`), else the
/// width of the text `0` in whatever face draws it (`any_face`), else half
/// of `font_size`, which CSS Values 4, §6.1.1 assumes for `ch` when the `0`
/// cannot be measured. A usable width is finite and above zero; without
/// one and without a usable size the width is zero.
fn usable_zero_width(primary: Option<f32>, any_face: impl FnOnce() -> f32, font_size: f32) -> f64 {
    let usable = |width: f32| width.is_finite() && width > 0.0;
    if let Some(width) = primary.filter(|&width| usable(width)) {
        return f64::from(width);
    }
    let width = any_face();
    if usable(width) {
        return f64::from(width);
    }
    let half = font_size / 2.0;
    if usable(half) {
        f64::from(half)
    } else {
        0.0
    }
}

/// U+0030 DIGIT ZERO.
const DIGIT_ZERO: u32 = 0x30;
/// U+0078 LATIN SMALL LETTER X.
const LATIN_SMALL_X: u32 = 0x78;

/// The average character width in font units, as Chrome takes it where
/// glyphs come from `rasterizer`.
///
/// - Linux (FreeType or Fontations): the OpenType `OS/2` average character
///   width, `xAvgCharWidth`. It is signed; a negative value declares no
///   width. Every Linux row drawn in a DejaVu face fits it; the advance of
///   `x` does not.
/// - Windows (DirectWrite): the advance of `x`, `x_advance`, from `cmap`
///   and `hmtx`. The Windows recording fits it for most faces it records
///   (see the gap named at [`CharacterWidths::measured_by`]), and does not
///   fit `xAvgCharWidth` for proportional faces. For a face with no glyph
///   for `x`, the `OS/2` x-height (`sxHeight`, version 2 and later) is
///   taken when it is greater than zero, else `xAvgCharWidth`; no recording
///   confirms either for such a face.
/// - macOS (CoreText): the advance of `x`, as on Windows. Chrome 147 on
///   macOS 26 gives it for all 43 families recorded (`mac-text-v1`).
///
/// `None` when neither is there to read: no `OS/2` table, or one cut short.
fn average_units(rasterizer: GlyphRasterizer, os2: &[u8], x_advance: Option<u16>) -> Option<f64> {
    let average = be16(os2, 2).map(|units| f64::from(units as i16).max(0.0));
    match (rasterizer, x_advance) {
        (GlyphRasterizer::FreeTypeOrFontations, _) => average,
        (GlyphRasterizer::DirectWrite | GlyphRasterizer::CoreText, Some(units)) => {
            Some(f64::from(units))
        }
        (GlyphRasterizer::DirectWrite | GlyphRasterizer::CoreText, None) => {
            let version = be16(os2, 0).unwrap_or(0);
            let x_height = be16(os2, 86)
                .filter(|_| version >= 2)
                .map(|units| units as i16)
                .filter(|&units| units > 0);
            x_height.map(f64::from).or(average)
        }
    }
}

/// `size` cut down to whole hundredths of a pixel.
///
/// The size arrives as an `f32`, which holds most hundredths only
/// approximately (13.33 is held as 13.329999…). A size within one `f32`
/// epsilon, relative to it, of a whole number of hundredths is taken as
/// that number; any other size is cut down. The window is the `f32`'s own
/// precision, so it also takes in a few sizes that an `f32` holds exactly
/// just below a hundredth (the `f32` just below 1 counts as 1). Recorded
/// sizes such as 13.333px are well away from a hundredth and are cut to
/// 13.33px.
fn whole_hundredths(size: f64) -> f64 {
    let hundredths = size * 100.0;
    let nearest = hundredths.round();
    let held = (hundredths - nearest).abs() <= hundredths.abs() * f64::from(f32::EPSILON);
    if held {
        nearest / 100.0
    } else {
        hundredths.floor() / 100.0
    }
}

/// The big-endian 16-bit value at `offset` in `bytes`.
fn be16(bytes: &[u8], offset: usize) -> Option<u16> {
    let pair = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

/// The big-endian 32-bit value at `offset` in `bytes`.
fn be32(bytes: &[u8], offset: usize) -> Option<u32> {
    let quad = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([quad[0], quad[1], quad[2], quad[3]]))
}

/// OpenType, `hmtx` with `hhea.numberOfHMetrics`: the advance of `glyph` in
/// font units; a glyph past the last metric takes the last advance. `None`
/// when the tables are too short to answer.
fn glyph_advance(hhea: &[u8], hmtx: &[u8], glyph: u16) -> Option<u16> {
    let metrics = usize::from(be16(hhea, 34)?);
    let last = metrics.checked_sub(1)?;
    be16(hmtx, usize::from(glyph).min(last).checked_mul(4)?)
}

/// The glyph `cmap` gives a Basic Latin `character`, if the subtable it uses
/// maps it.
///
/// OpenType, `cmap`: one subtable is used, the first readable one of the
/// best kind the face has, in this order: Unicode for every plane (platform
/// 3 encoding 10, platform 0 encodings 4 and 6), Unicode for the Basic
/// Multilingual Plane (platform 3 encoding 1, platform 0 encodings 0 to 3),
/// Windows symbol (platform 3 encoding 0, where the character sits at
/// U+F000 plus its code), and Macintosh Roman (platform 1 encoding 0, whose
/// Basic Latin codes are the ASCII ones). Formats 0, 4, 6 and 12 are read.
/// Each record is read once and only the chosen subtable is searched, so the
/// time is linear in the table's size. The recordings use faces with
/// Unicode subtables of formats 4 and 12 and Windows symbol subtables; no
/// recording covers the other kinds or formats.
fn glyph_for(cmap: &[u8], character: u32) -> Option<u16> {
    const SYMBOL_AREA: u32 = 0xF000;
    let count = usize::from(be16(cmap, 2)?);
    // The best kind found so far (lower is better) and its subtable.
    let mut chosen: Option<(u8, &[u8], u32)> = None;
    for index in 0..count {
        let record = 4 + index * 8;
        let (Some(platform), Some(encoding), Some(offset)) = (
            be16(cmap, record),
            be16(cmap, record + 2),
            be32(cmap, record + 4),
        ) else {
            break;
        };
        let (kind, code) = match (platform, encoding) {
            (3, 10) | (0, 4) | (0, 6) => (0, character),
            (3, 1) | (0, 0..=3) => (1, character),
            (3, 0) => (2, SYMBOL_AREA + character),
            (1, 0) => (3, character),
            _ => continue,
        };
        if chosen.is_some_and(|(best, _, _)| best <= kind) {
            continue;
        }
        let Some(subtable) = usize::try_from(offset).ok().and_then(|at| cmap.get(at..)) else {
            continue;
        };
        if matches!(be16(subtable, 0), Some(0 | 4 | 6 | 12)) {
            chosen = Some((kind, subtable, code));
        }
    }
    let (_, subtable, code) = chosen?;
    subtable_glyph(subtable, code).filter(|&glyph| glyph != 0)
}

/// The glyph a `cmap` subtable of format 0, 4, 6 or 12 gives `character`
/// (OpenType, `cmap`).
fn subtable_glyph(table: &[u8], character: u32) -> Option<u16> {
    match be16(table, 0)? {
        // Byte encoding: one glyph byte for each of 256 character codes.
        0 => {
            let code = usize::try_from(character).ok().filter(|&code| code < 256)?;
            table.get(6 + code).map(|&glyph| u16::from(glyph))
        }
        // Segment mapping to delta values; segments are sorted by end code.
        4 => {
            let character = u16::try_from(character).ok()?;
            let segments = usize::from(be16(table, 6)? / 2);
            let ends = 14;
            let starts = ends + segments * 2 + 2;
            let deltas = starts + segments * 2;
            let range_offsets = deltas + segments * 2;
            for segment in 0..segments {
                if be16(table, ends + segment * 2)? < character {
                    continue;
                }
                let start = be16(table, starts + segment * 2)?;
                if start > character {
                    return None;
                }
                let delta = be16(table, deltas + segment * 2)?;
                let at = range_offsets + segment * 2;
                let range_offset = be16(table, at)?;
                if range_offset == 0 {
                    return Some(character.wrapping_add(delta));
                }
                let index = at + usize::from(range_offset) + usize::from(character - start) * 2;
                let glyph = be16(table, index)?;
                return (glyph != 0).then(|| glyph.wrapping_add(delta));
            }
            None
        }
        // Trimmed table mapping: a dense range of character codes.
        6 => {
            let first = u32::from(be16(table, 6)?);
            let entries = u32::from(be16(table, 8)?);
            let index = character
                .checked_sub(first)
                .filter(|&index| index < entries)?;
            be16(table, 10 + usize::try_from(index).ok()? * 2)
        }
        // Segmented coverage; groups are sorted by start code.
        12 => {
            let groups = usize::try_from(be32(table, 12)?).ok()?;
            for group in 0..groups {
                let at = 16usize.checked_add(group.checked_mul(12)?)?;
                let first = be32(table, at)?;
                if first > character {
                    return None;
                }
                let last = be32(table, at.checked_add(4)?)?;
                if character <= last {
                    let glyph = be32(table, at.checked_add(8)?)?.checked_add(character - first)?;
                    return u16::try_from(glyph).ok();
                }
            }
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::{ComputedStyleFields, GenericFontFamily, WritingMode};
    use div_text::{FontCollection, FontDescription};
    use serde_json::Value;
    use std::collections::HashMap;

    // ---- Building inputs -------------------------------------------------

    /// A used style in `family`'s face at `font_size`, with a text area's
    /// overflow as the caller leaves it (`auto`), then `update`.
    fn style(
        family: &str,
        font_size: f32,
        update: impl FnOnce(&mut ComputedStyleFields),
    ) -> ComputedStyle {
        ComputedStyle::initial().derive(|style| {
            style.font_family = FontFamilyList::single(family);
            style.font_size = font_size;
            style.overflow_x = Overflow::Auto;
            style.overflow_y = Overflow::Auto;
            update(style);
        })
    }

    /// The face `family` at `size`, from the bundled test fonts.
    fn face(family: &str, size: f32) -> Font {
        Font::new_in_collection(
            FontDescription::with_family_and_size(FontFamilyList::single(family), size),
            FontCollection::deterministic_test(),
        )
    }

    /// What the primary face of `font` declares, in font units.
    struct FaceUnits {
        per_em: f64,
        /// `OS/2` `xAvgCharWidth`.
        average: f64,
        /// The advance of `0`.
        zero: f64,
        /// The advance of `x`.
        x: f64,
    }

    /// Reads [`FaceUnits`] from the tables of `font`'s primary face.
    fn face_units(font: &Font) -> FaceUnits {
        let face = font.primary_font().unwrap();
        let typeface = face.typeface();
        let table = |tag: &[u8; 4]| {
            typeface
                .copy_table_data(u32::from_be_bytes(*tag))
                .unwrap()
                .as_bytes()
                .to_vec()
        };
        let (cmap, hhea, hmtx) = (table(b"cmap"), table(b"hhea"), table(b"hmtx"));
        let advance = |character: u32| {
            let glyph = glyph_for(&cmap, character).unwrap();
            f64::from(glyph_advance(&hhea, &hmtx, glyph).unwrap())
        };
        FaceUnits {
            per_em: f64::from(typeface.units_per_em().unwrap()),
            average: f64::from(be16(&table(b"OS/2"), 2).unwrap()),
            zero: advance(DIGIT_ZERO),
            x: advance(LATIN_SMALL_X),
        }
    }

    fn font(style: &ComputedStyle) -> Font {
        Font::new_in_collection(
            FontDescription::from_computed_style(style),
            FontCollection::deterministic_test(),
        )
    }

    struct Control<'a> {
        role: FormControlRole,
        size: Option<&'a str>,
        cols: Option<&'a str>,
        rows: Option<&'a str>,
        scrollbar_width: ScrollbarWidth,
        zoom: f64,
        field_content: Option<(LayoutUnit, LayoutUnit)>,
    }

    impl Default for Control<'_> {
        fn default() -> Self {
            Self {
                role: FormControlRole::TextArea,
                size: None,
                cols: None,
                rows: None,
                scrollbar_width: ScrollbarWidth::Auto,
                zoom: 1.0,
                field_content: None,
            }
        }
    }

    fn natural_in(style: &ComputedStyle, font: &Font, control: Control<'_>) -> (f32, f32) {
        natural_size(&NaturalSizeInputs {
            role: control.role,
            style,
            font,
            size: control.size,
            cols: control.cols,
            rows: control.rows,
            scrollbar_look: Default::default(),
            scrollbar_width: control.scrollbar_width,
            zoom: control.zoom,
            field_content: control.field_content,
        })
    }

    fn natural(style: &ComputedStyle, control: Control<'_>) -> (f32, f32) {
        natural_in(style, &font(style), control)
    }

    /// Glyphs as on Linux, where the Linux recordings were made.
    const LINUX: GlyphRasterizer = GlyphRasterizer::FreeTypeOrFontations;

    /// [`natural_in`] with widths measured as on `rasterizer`'s platform.
    fn natural_on(
        style: &ComputedStyle,
        font: &Font,
        control: Control<'_>,
        rasterizer: GlyphRasterizer,
    ) -> (f32, f32) {
        let inputs = NaturalSizeInputs {
            role: control.role,
            style,
            font,
            size: control.size,
            cols: control.cols,
            rows: control.rows,
            scrollbar_look: Default::default(),
            scrollbar_width: control.scrollbar_width,
            zoom: control.zoom,
            field_content: control.field_content,
        };
        natural_size_measured_by(&inputs, rasterizer)
    }

    /// [`natural`] with widths measured as on Linux.
    fn natural_linux(style: &ComputedStyle, control: Control<'_>) -> (f32, f32) {
        natural_on(style, &font(style), control, LINUX)
    }

    fn input(size: Option<&str>) -> Control<'_> {
        Control {
            role: FormControlRole::TextInput,
            size,
            ..Control::default()
        }
    }

    // ---- Reading the recordings -------------------------------------------

    fn read_json(relative: &str) -> Value {
        let path = format!("{}/../../{relative}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    /// One control recorded in text-control-natural-size-v1.
    #[derive(Debug, Clone)]
    struct Recorded {
        /// `pass1`, or the name of the pass-2 sweep.
        sweep: String,
        /// The family key: a recorded name, a generic keyword or `ua`.
        family: String,
        /// The control's `font-family`, one entry per name or generic
        /// keyword. For `ua`, the family the user agent style sheet gives
        /// this kind of control, as the recording reports it.
        families: Vec<String>,
        /// For a recorded name, the generic family after it; `None` for a
        /// generic keyword alone or for `ua`.
        fallback: Option<String>,
        /// Whether pass 1 found the name installed.
        present: bool,
        /// The face the control is drawn in: the face of the probe text of
        /// its family, or for `ua` that of the family the style sheet gives.
        face: String,
        /// The control's key in `core_controls` or `shape_controls`.
        control: String,
        tag: String,
        attributes: Vec<(String, String)>,
        declarations: Vec<(String, String)>,
        font_size: Option<f64>,
        scale: f64,
        /// The content box, in device pixels.
        content: (f64, f64),
    }

    /// One font file the recording identifies.
    struct RecordedFile {
        family: String,
        /// The face's PostScript name (OpenType `name` ID 6).
        postscript: String,
        /// The file's SHA-256, in lowercase hexadecimal.
        hash: String,
    }

    /// What text-control-natural-size-v1 recorded on one system.
    struct Recording {
        /// Every control, one row per measurement.
        rows: Vec<Recorded>,
        /// By family, the revision (`head.fontRevision`, three decimals) of
        /// the font file the recording identifies.
        revisions: HashMap<String, String>,
        /// Every identified file; a family may have several.
        files: Vec<RecordedFile>,
        /// The operating system build the recording names, as
        /// `10.0.<build>.<revision>` on Windows; `None` when it names none.
        build: Option<String>,
    }

    /// The controls of text-control-natural-size-v1 on `system` and the
    /// identity of its fonts and system. All reading of the file's form is
    /// here: the compact form that the capture script
    /// `tools/qualification/capture_text_control_natural_size_oracle.py`
    /// describes in its docstring and expands in `expand()`. Pass 2's
    /// `block_size` and `field_sizing` sweeps are left out: they size the box
    /// by other means than the natural size.
    fn natural_size_recording(system: &str) -> Recording {
        let d = read_json(&format!(
            "tests/fidelity/fixtures/text-control-natural-size-v1/chromium-{system}.json"
        ));
        let strings = |value: &Value| -> Vec<String> {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect()
        };
        let numbers = strings(&d["numbers"]);
        let column = |name: &str| numbers.iter().position(|c| c == name).unwrap();
        // The 19 numbers of one row of `table` at setting `s`.
        let unpack = |table: &Value, packed: &Value, s: usize| -> Vec<f64> {
            let varying = strings(&table["varying"]);
            numbers
                .iter()
                .map(|c| match table["constant"].get(c) {
                    Some(per_setting) => per_setting[s].as_f64().unwrap(),
                    None => {
                        let i = varying.iter().position(|v| v == c).unwrap();
                        packed[s * varying.len() + i].as_f64().unwrap()
                    }
                })
                .collect()
        };
        // The content box in device pixels: the border box less padding and
        // border, snapped to layout units to undo the conversion to CSS px.
        let content = |n: &[f64], scale: f64| {
            let snap = |v: f64| (v * scale * 64.0).round() / 64.0;
            let across = [
                "padding_right",
                "padding_left",
                "border_right",
                "border_left",
            ];
            let down = [
                "padding_top",
                "padding_bottom",
                "border_top",
                "border_bottom",
            ];
            let w = n[column("rect_width")] - across.iter().map(|c| n[column(c)]).sum::<f64>();
            let h = n[column("rect_height")] - down.iter().map(|c| n[column(c)]).sum::<f64>();
            (snap(w), snap(h))
        };
        let mut controls: HashMap<String, (String, Vec<(String, String)>)> = HashMap::new();
        for key in ["core_controls", "shape_controls"] {
            for (name, control) in d[key].as_object().unwrap() {
                let attributes = control["attributes"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                    .collect();
                let tag = control["tag"].as_str().unwrap().to_owned();
                controls.insert(name.clone(), (tag, attributes));
            }
        }
        let first_face = |fonts: &Value| fonts[0][0].as_str().unwrap().to_owned();
        // The face of a control whose first family is the installed `name`:
        // that face when the probe text used it at all (a face without the
        // probe's letters, such as an icon font, draws only a few of them
        // and is listed late), else the face that drew the most, which for
        // a name the system maps to another family is that family.
        let named_face = |fonts: &Value, name: &str| -> String {
            let used = fonts
                .as_array()
                .unwrap()
                .iter()
                .any(|face| face[0].as_str() == Some(name));
            if used {
                name.to_owned()
            } else {
                first_face(fonts)
            }
        };
        let references = &d["pass1"]["references"];
        let names = &d["pass1"]["names"];
        // The face a `font-family` value is drawn in: a generic keyword's
        // probe face, an installed name's own face, and for a name the
        // system lacks the face of the user agent's probe, which names no
        // family and so shows the face the system falls back to.
        let face_of = |css: &str| -> String {
            if let Some(meta) = references["meta"].get(css) {
                return first_face(&meta["probe_fonts"]);
            }
            let installed = names["present"]
                .get(css)
                .and_then(Value::as_object)
                .and_then(|probes| probes.values().next());
            match installed {
                Some(probe) => named_face(&probe[1], css),
                None => first_face(&references["meta"]["ua"]["probe_fonts"]),
            }
        };
        // For the user agent's own family, the family and face of `tag`.
        let user_agent = |tag: &str| -> (Vec<String>, String) {
            let css = references["meta"]["ua"]["computed_font_family"][tag]
                .as_str()
                .unwrap();
            (vec![css.to_owned()], face_of(css))
        };
        let mut out = Vec::new();
        let pass1_row = |family: &str,
                         fallback: Option<&str>,
                         present: bool,
                         face: String,
                         control: &str,
                         size: &Value,
                         n: &[f64]| {
            let (tag, attributes) = controls[control].clone();
            let (families, face) = match fallback {
                _ if family == "ua" => user_agent(tag.as_str()),
                Some(fallback) => (vec![family.to_owned(), fallback.to_owned()], face),
                None => (vec![family.to_owned()], face),
            };
            Recorded {
                sweep: "pass1".into(),
                family: family.to_owned(),
                families,
                fallback: fallback.map(str::to_owned),
                present,
                face,
                control: control.to_owned(),
                tag,
                attributes,
                declarations: Vec::new(),
                font_size: size.as_f64(),
                scale: 1.0,
                content: content(n, 1.0),
            }
        };
        for (key, packed) in references["rows"].as_object().unwrap() {
            let face = first_face(&references["meta"][key]["probe_fonts"]);
            for (s, setting) in references["settings"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let control = setting[0].as_str().unwrap();
                let n = unpack(references, packed, s);
                out.push(pass1_row(
                    key,
                    None,
                    true,
                    face.clone(),
                    control,
                    &setting[1],
                    &n,
                ));
            }
        }
        let same = strings(&names["same_as_fallback"]);
        for entry in names["order"].as_array().unwrap() {
            let name = entry[0].as_str().unwrap();
            let packed = if same.iter().any(|n| n == name) {
                &names["fallback_row"]
            } else {
                &names["rows"][name]
            };
            let present = names["present"].get(name);
            for (s, setting) in names["settings"].as_array().unwrap().iter().enumerate() {
                let fallback = setting[0].as_str().unwrap();
                let face = match present {
                    Some(probes) => named_face(&probes[fallback][1], name),
                    None => first_face(&references["meta"][fallback]["probe_fonts"]),
                };
                let control = setting[1].as_str().unwrap();
                let n = unpack(names, packed, s);
                out.push(pass1_row(
                    name,
                    Some(fallback),
                    present.is_some(),
                    face,
                    control,
                    &setting[2],
                    &n,
                ));
            }
        }
        let families = &d["pass2"]["families"];
        for sweep in d["pass2"]["sweeps"].as_array().unwrap() {
            let name = sweep["name"].as_str().unwrap();
            if matches!(name, "block_size" | "field_sizing") {
                continue;
            }
            let keys = strings(&sweep["keys"]);
            let fixed = &sweep["fixed"];
            for family in strings(&d["pass2"]["family_order"]) {
                let css = families[&family]["css"].as_str().unwrap_or("");
                let fallback = css.rsplit_once(", ").map(|(_, generic)| generic.to_owned());
                let face = named_face(&families[&family]["probe_fonts"], family.as_str());
                let packed = &sweep["rows"][&family];
                for (s, setting) in sweep["settings"].as_array().unwrap().iter().enumerate() {
                    let key = |k: &str| keys.iter().position(|x| x == k).map(|i| &setting[i]);
                    let text = |k: &str| key(k).and_then(Value::as_str).map(str::to_owned);
                    let (control, (tag, mut attributes)) = match text("control") {
                        Some(control) => (control.clone(), controls[&control].clone()),
                        None => {
                            let tag = fixed["tag"].as_str().unwrap().to_owned();
                            (tag.clone(), (tag, Vec::new()))
                        }
                    };
                    for attribute in ["size", "cols", "rows"] {
                        if let Some(value) = text(attribute).filter(|_| name == attribute) {
                            attributes.push((attribute.to_owned(), value));
                        }
                    }
                    let mut declarations = Vec::new();
                    for (k, property) in [
                        ("scrollbar_width", "scrollbar-width"),
                        ("overflow_x", "overflow-x"),
                        ("overflow_y", "overflow-y"),
                        ("overflow", "overflow"),
                        ("writing_mode", "writing-mode"),
                        ("line_height", "line-height"),
                    ] {
                        if let Some(value) = text(k) {
                            declarations.push((property.to_owned(), value));
                        }
                    }
                    if let (Some(property), Some(value)) = (text("property"), text("value")) {
                        declarations.push((property, value));
                    }
                    let font_size = key("font_size")
                        .or(fixed.get("font_size"))
                        .and_then(Value::as_f64);
                    let scale: f64 = text("scale").map_or(1.0, |s| s.parse().unwrap());
                    let n = unpack(sweep, packed, s);
                    let (families, face) = match &fallback {
                        _ if family == "ua" => user_agent(tag.as_str()),
                        Some(generic) => (vec![family.clone(), generic.clone()], face.clone()),
                        None => (vec![family.clone()], face.clone()),
                    };
                    out.push(Recorded {
                        sweep: name.to_owned(),
                        family: family.clone(),
                        families,
                        fallback: fallback.clone(),
                        present: true,
                        face,
                        control,
                        tag,
                        attributes,
                        declarations,
                        font_size,
                        scale,
                        content: content(&n, scale),
                    });
                }
            }
        }
        let mut revisions = HashMap::new();
        let mut files = Vec::new();
        for file in d["font_files"].as_array().into_iter().flatten() {
            let field = |i: usize| file[i].as_str().unwrap().to_owned();
            revisions.insert(field(0), field(3));
            files.push(RecordedFile {
                family: field(0),
                postscript: field(1),
                hash: field(2).to_ascii_lowercase(),
            });
        }
        // The header writes the build as `Microsoft Windows [Version
        // 10.0.26100.34034]`; the version is its last word.
        let build = d["windows_build"].as_str().and_then(|text| {
            let version = text.split_whitespace().last()?.trim_end_matches(']');
            Some(version.to_owned())
        });
        Recording {
            rows: out,
            revisions,
            files,
            build,
        }
    }

    /// The generic keyword `name`, if it is one.
    fn generic(name: &str) -> Option<GenericFontFamily> {
        Some(match name {
            "serif" => GenericFontFamily::Serif,
            "sans-serif" => GenericFontFamily::SansSerif,
            "monospace" => GenericFontFamily::Monospace,
            "cursive" => GenericFontFamily::Cursive,
            "fantasy" => GenericFontFamily::Fantasy,
            "system-ui" => GenericFontFamily::SystemUi,
            "math" => GenericFontFamily::Math,
            "emoji" => GenericFontFamily::Emoji,
            "fangsong" => GenericFontFamily::FangSong,
            "ui-serif" => GenericFontFamily::UiSerif,
            "ui-sans-serif" => GenericFontFamily::UiSansSerif,
            "ui-monospace" => GenericFontFamily::UiMonospace,
            "ui-rounded" => GenericFontFamily::UiRounded,
            _ => return None,
        })
    }

    /// The used style of a recorded control, as Div's caller passes it:
    /// lengths multiplied by the device scale, a text area's `visible`
    /// overflow as `auto`.
    fn recorded_style(row: &Recorded) -> ComputedStyle {
        let families = row
            .families
            .iter()
            .map(|name| match generic(name) {
                Some(keyword) => FontFamily::Generic(keyword),
                None => FontFamily::Named(name.clone()),
            })
            .collect();
        let scale = row.scale as f32;
        let size = row.font_size.map_or(40.0 / 3.0, |s| s as f32) * scale;
        let area = row.tag == "textarea";
        let overflow = |value: &str| match value {
            "hidden" => Overflow::Hidden,
            "scroll" => Overflow::Scroll,
            "clip" => Overflow::Clip,
            "visible" if !area => Overflow::Visible,
            _ => Overflow::Auto,
        };
        let mut style = ComputedStyle::initial();
        style.update_derived(|s| {
            s.font_family = FontFamilyList { families };
            s.font_size = size;
            let initial = if area {
                Overflow::Auto
            } else {
                Overflow::Visible
            };
            s.overflow_x = initial;
            s.overflow_y = initial;
        });
        for (property, value) in &row.declarations {
            let value = value.as_str();
            let length = |v: &str| -> f32 {
                if let Some(em) = v.strip_suffix("em") {
                    em.parse::<f32>().unwrap() * size
                } else {
                    v.trim_end_matches("px").parse::<f32>().unwrap() * scale
                }
            };
            style.update_derived(|s| match property.as_str() {
                "overflow-x" => s.overflow_x = overflow(value),
                "overflow-y" => s.overflow_y = overflow(value),
                "overflow" => {
                    s.overflow_x = overflow(value);
                    s.overflow_y = overflow(value);
                }
                "writing-mode" => {
                    s.writing_mode = match value {
                        "vertical-rl" => WritingMode::VerticalRl,
                        "vertical-lr" => WritingMode::VerticalLr,
                        _ => WritingMode::HorizontalTb,
                    }
                }
                "letter-spacing" if value != "normal" => s.letter_spacing = length(value),
                "line-height" => {
                    s.line_height = if value == "normal" {
                        LineHeight::Normal
                    } else if let Some(percent) = value.strip_suffix('%') {
                        LineHeight::Percentage(percent.parse().unwrap())
                    } else if value.ends_with("px") {
                        LineHeight::Length(length(value))
                    } else {
                        LineHeight::Number(value.parse().unwrap())
                    }
                }
                _ => {}
            });
        }
        style
    }

    fn recorded_scrollbar_width(row: &Recorded) -> ScrollbarWidth {
        match row
            .declarations
            .iter()
            .find(|(p, _)| p == "scrollbar-width")
        {
            Some((_, value)) if value == "thin" => ScrollbarWidth::Thin,
            Some((_, value)) if value == "none" => ScrollbarWidth::None,
            _ => ScrollbarWidth::Auto,
        }
    }

    const BUNDLED_FACES: [&str; 3] = ["DejaVu Sans", "DejaVu Serif", "DejaVu Sans Mono"];

    // ---- Tests from text-control-natural-size-v1 -------------------------

    /// Compares the natural size of `row`'s control in `style` and `font`,
    /// with widths measured as on `rasterizer`'s platform, with the recorded
    /// content box; the error describes a difference.
    fn compare(
        row: &Recorded,
        style: &ComputedStyle,
        font: &Font,
        rasterizer: GlyphRasterizer,
    ) -> Result<(), String> {
        let attribute = |name: &str| {
            row.attributes
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        let control = Control {
            role: if row.tag == "textarea" {
                FormControlRole::TextArea
            } else {
                FormControlRole::TextInput
            },
            size: attribute("size"),
            cols: attribute("cols"),
            rows: attribute("rows"),
            scrollbar_width: recorded_scrollbar_width(row),
            zoom: row.scale,
            field_content: None,
        };
        let (width, height) = natural_on(style, font, control, rasterizer);
        // Layout holds both sizes in 1/64 px units.
        let unit = |v: f32| f64::from(LayoutUnit::from_f32_round(v).to_f32());
        if (unit(width), unit(height)) == row.content {
            Ok(())
        } else {
            Err(format!("{row:?}: {width} x {height}"))
        }
    }

    /// `head.fontRevision` of the face `font` resolved to, with three
    /// decimals, as the recording writes it.
    fn revision(font: &Font) -> Option<String> {
        let head = font
            .primary_font()?
            .typeface()
            .copy_table_data(u32::from_be_bytes(*b"head"))?;
        let fixed = be32(head.as_bytes(), 4)? as i32;
        Some(format!("{:.3}", f64::from(fixed) / 65536.0))
    }

    // Every Linux row drawn in a face the repository carries: pass 1 for
    // every name, generic family and the user agent's own family at 13.333,
    // 16 and 37.5px, and the pass-2
    // sweeps of font size, `size`, `cols`, `rows`, overflow and
    // `scrollbar-width`, writing mode, spacing, line height and device scale.
    // This tests the rule on the repository's own fonts and runs everywhere.
    // A bundled face is compared only when its `head` revision is the one
    // the recording lists for its family; a face of another revision is left
    // out. Rows left out have their faces named on standard error.
    #[test]
    fn bundled_faces_match_the_linux_recording() {
        let Recording {
            rows,
            revisions: recorded_revisions,
            ..
        } = natural_size_recording("linux");
        let usable: Vec<&str> = BUNDLED_FACES
            .into_iter()
            .filter(|name| {
                let own = revision(&face(name, 16.0));
                own.is_some() && own.as_ref() == recorded_revisions.get(*name)
            })
            .collect();
        let mut fonts: HashMap<(String, u32), Font> = HashMap::new();
        let mut left_out: Vec<String> = Vec::new();
        let mut checked = 0;
        let mut wrong = Vec::new();
        for row in rows {
            if !usable.contains(&row.face.as_str()) {
                if !left_out.contains(&row.face) {
                    left_out.push(row.face.clone());
                }
                continue;
            }
            let style = recorded_style(&row);
            let font = fonts
                .entry((row.face.clone(), style.font_size.to_bits()))
                .or_insert_with(|| face(&row.face, style.font_size));
            checked += 1;
            if let Err(difference) = compare(&row, &style, font, LINUX) {
                wrong.push(difference);
            }
        }
        left_out.sort();
        eprintln!(
            "faces not in the repository or of another revision, left out: {}",
            left_out.join(", ")
        );
        assert!(checked > 39_000, "only {checked} rows compared");
        assert!(
            wrong.is_empty(),
            "{} of {checked} differ:\n{}",
            wrong.len(),
            wrong[..wrong.len().min(20)].join("\n")
        );
    }

    // Which first family names size by the digit zero, from pass 1 on both
    // systems: a name with no font of its own sizes like its generic family
    // unless it is listed, and a listed name never does.
    #[test]
    fn zero_width_names_are_those_the_recording_shows() {
        for system in ["linux", "windows"] {
            let rows = natural_size_recording(system).rows;
            let mut generic_rows = HashMap::new();
            for row in rows
                .iter()
                .filter(|r| r.sweep == "pass1" && r.fallback.is_none())
            {
                generic_rows.insert(
                    (
                        row.family.clone(),
                        row.control.clone(),
                        row.font_size.map(f64::to_bits),
                    ),
                    row.content,
                );
            }
            let mut differs: HashMap<(String, bool), bool> = HashMap::new();
            for row in rows.iter().filter(|r| r.sweep == "pass1") {
                let Some(fallback) = &row.fallback else {
                    continue;
                };
                let generic = generic_rows[&(
                    fallback.clone(),
                    row.control.clone(),
                    row.font_size.map(f64::to_bits),
                )];
                *differs
                    .entry((row.family.clone(), row.present))
                    .or_default() |= generic != row.content;
            }
            for ((name, present), differs) in differs {
                let listed = sized_by_zero(&FontFamilyList::single(name.clone()));
                if listed {
                    assert!(differs, "{system}: {name}");
                } else if !present {
                    assert!(!differs, "{system}: {name}");
                }
            }
            for name in ZERO_WIDTH_FAMILIES {
                assert!(
                    rows.iter().any(|r| r.family == name),
                    "{system}: {name} is not recorded"
                );
            }
        }
    }

    // ---- Identifying the system's font files -----------------------------

    /// The integer part of the `degree`th root of `value`, by bisection.
    fn integer_root(value: u128, degree: u32) -> u128 {
        let (mut low, mut high) = (0u128, 1u128 << (128 / degree));
        while low < high {
            let middle = (low + high + 1) / 2;
            match middle.checked_pow(degree) {
                Some(power) if power <= value => low = middle,
                _ => high = middle - 1,
            }
        }
        low
    }

    /// The SHA-256 digest of `data` in lowercase hexadecimal (FIPS 180-4,
    /// §6.2). The constants are computed as §4.2.2 and §5.3.3 define them:
    /// the first 32 bits of the fractional parts of the cube roots of the
    /// first 64 primes and of the square roots of the first 8.
    fn sha256(data: &[u8]) -> String {
        let primes: Vec<u128> = (2u128..)
            .filter(|&n| (2..n).all(|d| n % d != 0))
            .take(64)
            .collect();
        let fraction = |prime: u128, degree: u32| {
            (integer_root(prime << (32 * degree), degree) & 0xFFFF_FFFF) as u32
        };
        let k: Vec<u32> = primes.iter().map(|&p| fraction(p, 3)).collect();
        let mut hash: Vec<u32> = primes[..8].iter().map(|&p| fraction(p, 2)).collect();
        // §5.1.1: a one bit, zeros, and the length in bits.
        let mut message = data.to_vec();
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_be_bytes());
        for block in message.chunks_exact(64) {
            let mut w = [0u32; 64];
            for (t, word) in block.chunks_exact(4).enumerate() {
                w[t] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for t in 16..64 {
                let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
                let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
                w[t] = w[t - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[t - 7])
                    .wrapping_add(s1);
            }
            let mut v = [0u32; 8];
            v.copy_from_slice(&hash);
            for t in 0..64 {
                let [a, b, c, d, e, f, g, h] = v;
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let choice = (e & f) ^ (!e & g);
                let t1 = h
                    .wrapping_add(s1)
                    .wrapping_add(choice)
                    .wrapping_add(k[t])
                    .wrapping_add(w[t]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let majority = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(majority);
                v = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
            }
            for (word, add) in hash.iter_mut().zip(v) {
                *word = word.wrapping_add(add);
            }
        }
        hash.iter().map(|word| format!("{word:08x}")).collect()
    }

    /// One face of a font file: its family names (OpenType `name` IDs 1 and
    /// 16) and its PostScript names (ID 6).
    #[derive(Debug, Default)]
    struct FileFace {
        families: Vec<String>,
        postscript: Vec<String>,
    }

    /// The faces of a font file; a collection's faces are found through its
    /// `ttcf` header.
    fn file_faces(bytes: &[u8]) -> Vec<FileFace> {
        let starts: Vec<usize> = if bytes.get(..4) == Some(b"ttcf".as_slice()) {
            let count = be32(bytes, 8).unwrap_or(0) as usize;
            (0..count.min(bytes.len() / 4))
                .filter_map(|i| be32(bytes, 12 + i * 4).map(|o| o as usize))
                .collect()
        } else {
            vec![0]
        };
        let mut faces = Vec::new();
        for start in starts {
            let tables = be16(bytes, start + 4).map_or(0, usize::from);
            let name = (0..tables).find_map(|i| {
                let record = start + 12 + i * 16;
                (bytes.get(record..record + 4)? == b"name").then_some(())?;
                let offset = be32(bytes, record + 8)? as usize;
                let length = be32(bytes, record + 12)? as usize;
                bytes.get(offset..offset.checked_add(length)?)
            });
            let Some(table) = name else {
                continue;
            };
            let mut face = FileFace::default();
            let count = be16(table, 2).map_or(0, usize::from);
            let strings = be16(table, 4).map_or(0, usize::from);
            for i in 0..count {
                let record = 6 + i * 12;
                let (Some(platform), Some(id), Some(length), Some(offset)) = (
                    be16(table, record),
                    be16(table, record + 6),
                    be16(table, record + 8),
                    be16(table, record + 10),
                ) else {
                    break;
                };
                let list = match id {
                    1 | 16 => &mut face.families,
                    6 => &mut face.postscript,
                    _ => continue,
                };
                let begin = strings + usize::from(offset);
                let Some(text) = table.get(begin..begin + usize::from(length)) else {
                    continue;
                };
                let name: String = match platform {
                    // Unicode and Windows names are UTF-16BE.
                    0 | 3 => char::decode_utf16(
                        text.chunks_exact(2)
                            .map(|pair| u16::from_be_bytes([pair[0], pair[1]])),
                    )
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
                    // Macintosh names: the ASCII part is all a name needs.
                    1 => text.iter().map(|&b| char::from(b)).collect(),
                    _ => continue,
                };
                if !list.contains(&name) {
                    list.push(name);
                }
            }
            faces.push(face);
        }
        faces
    }

    /// Every file under `folder` whose extension marks an OpenType or
    /// TrueType font or collection.
    fn font_files_under(folder: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // The entry's own type: a link to a folder is not followed, so a
            // loop of links cannot recurse without end.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                font_files_under(&path, out);
            } else if is_font_file(&path) {
                out.push(path);
            }
        }
    }

    fn is_font_file(path: &std::path::Path) -> bool {
        path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["ttf", "otf", "ttc", "otc"].contains(&e.to_ascii_lowercase().as_str())
        })
    }

    /// The font files this system offers: on Windows the system and
    /// per-user font folders; elsewhere the files `fc-list` names, or the
    /// usual font folders when it is missing.
    fn system_font_files() -> Vec<std::path::PathBuf> {
        use std::path::PathBuf;
        let mut out = Vec::new();
        let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
        if cfg!(windows) {
            let folders = [
                env("WINDIR").map(|w| w.join("Fonts")),
                env("LOCALAPPDATA").map(|l| l.join("Microsoft").join("Windows").join("Fonts")),
            ];
            for folder in folders.into_iter().flatten() {
                font_files_under(&folder, &mut out);
            }
            return out;
        }
        let listed = std::process::Command::new("fc-list")
            .args(["--format", "%{file}\n"])
            .output()
            .ok()
            .filter(|output| output.status.success());
        if let Some(output) = listed {
            out.extend(
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(PathBuf::from)
                    .filter(|path| is_font_file(path)),
            );
            return out;
        }
        let home = env("HOME");
        let folders = [
            Some(PathBuf::from("/usr/share/fonts")),
            Some(PathBuf::from("/usr/local/share/fonts")),
            home.as_ref().map(|h| h.join(".fonts")),
            home.as_ref().map(|h| h.join(".local/share/fonts")),
        ];
        for folder in folders.into_iter().flatten() {
            font_files_under(&folder, &mut out);
        }
        out
    }

    /// This system's Windows build as `10.0.<CurrentBuild>.<UBR>`, read with
    /// `reg query`; `None` elsewhere or when the registry cannot be read.
    fn this_windows_build() -> Option<String> {
        if !cfg!(windows) {
            return None;
        }
        let value = |name: &str| -> Option<String> {
            let output = std::process::Command::new("reg")
                .args([
                    "query",
                    r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                    "/v",
                    name,
                ])
                .output()
                .ok()?;
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            let line = text
                .lines()
                .find(|line| line.split_whitespace().next() == Some(name))?;
            line.split_whitespace().last().map(str::to_owned)
        };
        let build = value("CurrentBuild")?;
        let update = value("UBR")?;
        let update = u32::from_str_radix(update.trim_start_matches("0x"), 16).ok()?;
        Some(format!("10.0.{build}.{update}"))
    }

    // FIPS 180-4 examples, the empty message, a two-block message, and a
    // repository font whose digest is known.
    #[test]
    fn sha256_follows_fips_180_4() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let path = format!(
            "{}/../div-text/fonts/DejaVuSans.ttf",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        assert_eq!(
            sha256(&bytes),
            "ae7b7855e115a5966d8b1b3f80f254ccc117ec86f9965e202ee2940453837280"
        );
        let faces = file_faces(&bytes);
        assert!(faces.iter().any(|face| {
            face.families.contains(&"DejaVu Sans".to_owned())
                && face.postscript.contains(&"DejaVuSans".to_owned())
        }));
        // A cut file names nothing it cannot read and never panics.
        for cut in [0, 3, 11, 12, 100, 1000] {
            let _ = file_faces(&bytes[..cut.min(bytes.len())]);
        }
        let _ = file_faces(b"ttcf\0\x01\0\0\xff\xff\xff\xff");
    }

    /// Faces whose recorded Windows widths the rule does not match (see
    /// `CharacterWidths::measured_by`); their rows are left out of the
    /// comparison with the Windows recording.
    const WINDOWS_WIDTH_GAP: [&str; 9] = [
        "Cambria",
        "Cambria Math",
        "Dotum",
        "Gulim",
        "MS PGothic",
        "MS UI Gothic",
        "PMingLiU",
        "SimSun",
        "Lucida Console",
    ];

    /// Whether the primary face of `font` maps a glyph to `x`, as Skia's own
    /// character mapping says and as [`glyph_for`] says, and whether its
    /// `cmap` holds a Windows symbol subtable (platform 3 encoding 0) and no
    /// Unicode one, read here record by record.
    fn x_mappings(font: &Font) -> (bool, bool, bool) {
        let Some(face) = font.primary_font() else {
            return (false, false, false);
        };
        let skia = face.sk_font().unichar_to_glyph('x' as i32) != 0;
        let Some(cmap) = face
            .typeface()
            .copy_table_data(u32::from_be_bytes(*b"cmap"))
        else {
            return (skia, false, false);
        };
        let cmap = cmap.as_bytes();
        let own = glyph_for(cmap, LATIN_SMALL_X).is_some();
        let count = usize::from(be16(cmap, 2).unwrap_or(0));
        let kinds: Vec<(u16, u16)> = (0..count)
            .map_while(|index| Some((be16(cmap, 4 + index * 8)?, be16(cmap, 6 + index * 8)?)))
            .collect();
        let unicode = kinds
            .iter()
            .any(|&kind| matches!(kind, (0, _) | (3, 1) | (3, 10)));
        let symbol_only = kinds.contains(&(3, 0)) && !unicode;
        (skia, own, symbol_only)
    }

    // Every recorded row drawn in a system font whose files are the
    // recorded ones, through the font Div resolves for the row's style.
    //
    // A face (family and PostScript name) is identified by the SHA-256 of
    // every system file that holds it. A family is compared only when each
    // of its recorded faces is on the system and every file holding it has
    // a recorded hash; otherwise Div might resolve another version. Faces
    // whose font file differs from the recorded one are not compared by the
    // test, which prints their names when it runs. Rows where Div resolves
    // another face are left out, and so are, on Windows, the faces of
    // `WINDOWS_WIDTH_GAP` and, for families whose rule reads `x`, faces with
    // no glyph for `x`; all are named on standard error. Of the rows Div
    // draws in the recorded face, at least half must be compared, on any
    // system, so these exclusions cannot leave every row out. Skia's `cmap`
    // reading and this module's must agree on `x` for every face reached,
    // except that Skia may not find it in a symbol-only `cmap`.
    //
    // The system counts as the recorded one when at least one recorded
    // family is on it and, in addition, each that is has a file with a
    // recorded hash or, on Windows, its build is the recorded build. There
    // the test fails if it compared nothing, and on the recorded build it
    // fails if no recorded family was found at all.
    #[test]
    fn system_fonts_match_the_recording_of_this_system() {
        let system = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else {
            eprintln!("no recording for this operating system; nothing compared");
            return;
        };
        let recording = natural_size_recording(system);
        let rasterizer = GlyphRasterizer::platform();
        // By recorded face, the hash of every system file holding it.
        let mut found: HashMap<(String, String), Vec<String>> = HashMap::new();
        for path in system_font_files() {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let mut held: Vec<(String, String)> = Vec::new();
            for face in file_faces(&bytes) {
                for file in &recording.files {
                    let key = (file.family.clone(), file.postscript.clone());
                    if face.families.contains(&file.family)
                        && face.postscript.contains(&file.postscript)
                        && !held.contains(&key)
                    {
                        held.push(key);
                    }
                }
            }
            if held.is_empty() {
                continue;
            }
            let hash = sha256(&bytes);
            for key in held {
                found.entry(key).or_default().push(hash.clone());
            }
        }
        let recorded_hash = |family: &str, postscript: &str, hash: &str| {
            recording.files.iter().any(|file| {
                file.family == family && file.postscript == postscript && file.hash == hash
            })
        };
        let mut families: Vec<&str> = recording.files.iter().map(|f| f.family.as_str()).collect();
        families.sort_unstable();
        families.dedup();
        let mut matching = Vec::new();
        let mut left_out = Vec::new();
        let mut present = 0;
        let mut present_with_recorded_file = 0;
        for family in families {
            let faces: Vec<(String, String)> = recording
                .files
                .iter()
                .filter(|file| file.family == family)
                .map(|file| (file.family.clone(), file.postscript.clone()))
                .collect();
            let on_system: Vec<&(String, String)> = faces
                .iter()
                .filter(|key| found.contains_key(*key))
                .collect();
            if on_system.is_empty() {
                left_out.push(format!("{family} (not on this system)"));
                continue;
            }
            present += 1;
            let some_recorded = on_system.iter().any(|key| {
                found[*key]
                    .iter()
                    .any(|hash| recorded_hash(key.0.as_str(), key.1.as_str(), hash.as_str()))
            });
            if some_recorded {
                present_with_recorded_file += 1;
            }
            let every_recorded = on_system.len() == faces.len()
                && on_system.iter().all(|key| {
                    found[*key]
                        .iter()
                        .all(|hash| recorded_hash(key.0.as_str(), key.1.as_str(), hash.as_str()))
                });
            if every_recorded {
                matching.push(family.to_owned());
            } else {
                left_out.push(format!("{family} (other files)"));
            }
        }
        let this_build = this_windows_build();
        let same_build = recording.build.is_some() && recording.build == this_build;
        let same_fonts = present > 0 && present_with_recorded_file == present;
        // A stock install of the recorded build holds recorded families; none
        // found there means the font scan failed.
        assert!(
            !(same_build && present == 0),
            "this is the recorded build, but no recorded family was found"
        );
        let recorded_system = present > 0 && (same_fonts || same_build);
        let collection = FontCollection::system();
        let mut fonts: HashMap<(String, u32), Font> = HashMap::new();
        let mut resolved_elsewhere: Vec<String> = Vec::new();
        let mut gap: Vec<String> = Vec::new();
        let mut checked = 0;
        let mut eligible = 0;
        let mut wrong = Vec::new();
        // By face reached: whether this module's `cmap` reading maps `x`.
        let mut maps_x_by_face: HashMap<String, bool> = HashMap::new();
        let mut mapping_differs: Vec<String> = Vec::new();
        for row in &recording.rows {
            if !matching.contains(&row.face) {
                continue;
            }
            let style = recorded_style(row);
            let key = (
                format!("{:?}", style.font_family),
                style.font_size.to_bits(),
            );
            let font = fonts.entry(key).or_insert_with(|| {
                Font::new_in_collection(
                    FontDescription::from_computed_style(&style),
                    collection.clone(),
                )
            });
            let resolved = font
                .primary_font()
                .map(|face| face.typeface().family_name());
            if resolved.as_deref() != Some(row.face.as_str()) {
                let note = format!("{} ({:?} resolves to {resolved:?})", row.family, row.face);
                if !resolved_elsewhere.contains(&note) {
                    resolved_elsewhere.push(note);
                }
                continue;
            }
            // Only the test's own exclusions below count against the rows
            // compared; how this system resolves families does not.
            eligible += 1;
            let font: &Font = font;
            let has_x = *maps_x_by_face.entry(row.face.clone()).or_insert_with(|| {
                let (skia, own, symbol_only) = x_mappings(font);
                // Skia may not move `x` to U+F078 in a symbol-only `cmap`;
                // any other disagreement is a fault in one of the two.
                if skia != own && !(own && !skia && symbol_only) {
                    mapping_differs.push(format!("{} (Skia {skia}, cmap {own})", row.face));
                }
                own
            });
            if system == "windows" && WINDOWS_WIDTH_GAP.contains(&row.face.as_str()) {
                if !gap.contains(&row.face) {
                    gap.push(row.face.clone());
                }
                continue;
            }
            // A further Windows gap: a face with no glyph for `x` (see
            // `average_units`), for families whose rule reads `x`.
            if system == "windows" && !has_x && !sized_by_zero(&style.font_family) {
                let note = format!("{} (no glyph for x)", row.face);
                if !gap.contains(&note) {
                    gap.push(note);
                }
                continue;
            }
            checked += 1;
            if let Err(difference) = compare(row, &style, font, rasterizer) {
                wrong.push(difference);
            }
        }
        left_out.sort();
        gap.sort();
        resolved_elsewhere.sort();
        eprintln!(
            "{system}: recorded system {recorded_system} (recorded fonts {same_fonts}, \
             recorded build {:?}, this build {this_build:?}); {checked} of {eligible} rows \
             drawn in the recorded face compared",
            recording.build
        );
        eprintln!("families left out: {}", left_out.join(", "));
        eprintln!(
            "faces and rows left out as a known Windows width gap: {}",
            gap.join(", ")
        );
        eprintln!(
            "rows where Div resolves another face, left out: {}",
            resolved_elsewhere.join("; ")
        );
        assert!(
            mapping_differs.is_empty(),
            "Skia and this module map `x` differently: {}",
            mapping_differs.join(", ")
        );
        assert!(
            wrong.is_empty(),
            "{} of {checked} differ:\n{}",
            wrong.len(),
            wrong[..wrong.len().min(20)].join("\n")
        );
        assert!(
            !recorded_system || checked > 0,
            "on the recorded system nothing was compared"
        );
        assert!(
            checked * 2 >= eligible,
            "only {checked} of {eligible} rows drawn in the recorded face were compared"
        );
    }

    // ---- Tests from device-pixel-boxes-v1 ----------------------------------

    fn device_pixel_boxes() -> Value {
        read_json("tests/fidelity/fixtures/device-pixel-boxes-v1/chromium-linux.json")
    }

    /// `(width, height)` of `step` in the `controls` case at `scale`, in
    /// device pixels.
    fn recorded(fixture: &Value, scale: &str, step: &str) -> (f64, f64) {
        let rect = &fixture["scales"][scale]["controls"][step];
        let factor: f64 = scale.parse().unwrap();
        let px =
            |index: usize| (rect[index].as_f64().expect("number") * factor * 64.0).round() / 64.0;
        (px(2), px(3))
    }

    /// The size values `tools/qualification/capture_device_pixel_boxes_oracle.py`
    /// sets, with the trimmed names it records them under.
    const RECORDED_SIZES: [(&str, &str); 6] = [
        ("7", "7"),
        (" \t+3suffix", "+3suffix"),
        ("0", "0"),
        ("-3", "-3"),
        ("word", "word"),
        ("2147483648", "2147483648"),
    ];

    // A 16px Ahem field and text area with no border or padding, at every
    // recorded device scale: `size` values valid and not, `cols` and `rows`,
    // and a vertical text area.
    #[test]
    fn ahem_controls_match_the_device_pixel_recording() {
        let fixture = device_pixel_boxes();
        for scale in ["1", "1.25", "1.5", "1.75", "2", "3"] {
            let zoom: f64 = scale.parse().unwrap();
            let size = (16.0 * zoom) as f32;
            let horizontal = style("Ahem", size, |_| {});
            let at = |control: Control<'_>| {
                let (w, h) = natural_linux(&horizontal, Control { zoom, ..control });
                (f64::from(w), f64::from(h))
            };
            assert_eq!(
                at(input(None)),
                recorded(&fixture, scale, "input"),
                "{scale}"
            );
            for (value, name) in RECORDED_SIZES {
                let step = format!("size={name}");
                assert_eq!(
                    at(input(Some(value))),
                    recorded(&fixture, scale, &step),
                    "{scale} {step}"
                );
            }
            assert_eq!(
                at(Control::default()),
                recorded(&fixture, scale, "textarea"),
                "{scale}"
            );
            let cols = Control {
                cols: Some("9"),
                ..Control::default()
            };
            assert_eq!(at(cols), recorded(&fixture, scale, "cols"), "{scale}");
            let both = || Control {
                cols: Some("9"),
                rows: Some("3"),
                zoom,
                ..Control::default()
            };
            assert_eq!(
                at(both()),
                recorded(&fixture, scale, "cols_rows"),
                "{scale}"
            );
            let vertical = style("Ahem", size, |s| s.writing_mode = WritingMode::VerticalRl);
            let (w, h) = natural_linux(&vertical, both());
            assert_eq!(
                (f64::from(w), f64::from(h)),
                recorded(&fixture, scale, "vertical"),
                "{scale}"
            );
            let (w, h) = natural_linux(
                &vertical,
                Control {
                    zoom,
                    ..Control::default()
                },
            );
            assert_eq!(
                (f64::from(w), f64::from(h)),
                recorded(&fixture, scale, "vertical_default"),
                "{scale}"
            );
        }
    }

    // ---- Rules from the specifications -------------------------------------

    // HTML, §2.3.4.1 and §2.3.4.2.
    #[test]
    fn non_negative_integers_follow_the_html_parsing_rules() {
        assert_eq!(parse_non_negative_integer("7"), Ok(7));
        assert_eq!(parse_non_negative_integer(" \t\n\x0C\r+3suffix"), Ok(3));
        assert_eq!(parse_non_negative_integer("007"), Ok(7));
        assert_eq!(parse_non_negative_integer("0"), Ok(0));
        assert_eq!(parse_non_negative_integer("-0"), Ok(0));
        assert_eq!(parse_non_negative_integer("7px"), Ok(7));
        assert_eq!(parse_non_negative_integer("1e2"), Ok(1));
        assert_eq!(parse_non_negative_integer("12.9"), Ok(12));
        assert_eq!(parse_non_negative_integer("-3"), Err(ParseError::Negative));
        assert_eq!(
            parse_non_negative_integer("word"),
            Err(ParseError::NotADigit)
        );
        assert_eq!(
            parse_non_negative_integer("+-3"),
            Err(ParseError::NotADigit)
        );
        assert_eq!(parse_non_negative_integer(""), Err(ParseError::Empty));
        assert_eq!(parse_non_negative_integer(" \t"), Err(ParseError::Empty));
        assert_eq!(parse_non_negative_integer("-"), Err(ParseError::Empty));
        assert_eq!(parse_non_negative_integer("+"), Err(ParseError::Empty));
        // Only ASCII whitespace is skipped and only ASCII digits count, so a
        // no-break space or an Arabic-Indic digit stops the parse without
        // splitting a character.
        assert_eq!(
            parse_non_negative_integer("\u{a0}5"),
            Err(ParseError::NotADigit)
        );
        assert_eq!(
            parse_non_negative_integer("\u{663}"),
            Err(ParseError::NotADigit)
        );
        assert_eq!(parse_non_negative_integer("4\u{663}"), Ok(4));
        assert_eq!(
            parse_non_negative_integer("99999999999999999999999999"),
            Ok(u64::MAX)
        );
    }

    // HTML, §4.10.5.3.2 and §4.10.11, and the size=2147483648 recording:
    // only `size` has an upper limit.
    #[test]
    fn attribute_counts_fall_back_to_their_defaults() {
        assert_eq!(field_size(None), 20);
        assert_eq!(field_size(Some("7")), 7);
        assert_eq!(field_size(Some("0")), 20);
        assert_eq!(field_size(Some("-3")), 20);
        assert_eq!(field_size(Some("2147483647")), 2_147_483_647);
        assert_eq!(field_size(Some("2147483648")), 20);
        assert_eq!(field_size(Some("99999999999999999999999")), 20);
        assert_eq!(area_count(None, 2), 2);
        assert_eq!(area_count(Some("0"), 2), 2);
        assert_eq!(area_count(Some("-3"), 2), 2);
        assert_eq!(area_count(Some("word"), 2), 2);
        assert_eq!(area_count(Some(""), 2), 2);
        assert_eq!(area_count(Some("2147483648"), 20), 2_147_483_648);
        assert_eq!(area_count(Some("3000000000"), 20), 3_000_000_000);
        assert_eq!(area_count(Some("99999999999999999999999"), 20), u64::MAX);
    }

    // `cols` and `rows` past 2147483647 keep counting: the text area grows
    // further and its size stays finite.
    #[test]
    fn large_cols_and_rows_saturate() {
        let ahem = style("Ahem", 16.0, |_| {});
        let area = |cols: &str, rows: &str| {
            natural(
                &ahem,
                Control {
                    cols: Some(cols),
                    rows: Some(rows),
                    ..Control::default()
                },
            )
        };
        let limit = area("2147483647", "2147483647");
        let past = area("3000000000", "3000000000");
        assert!(past.0.is_finite() && past.1.is_finite());
        assert!(past.0 > limit.0 && past.1 > limit.1, "{past:?} {limit:?}");
        let default = natural(&ahem, Control::default());
        assert!(past.0 > default.0 && past.1 > default.1);
        let huge = area("99999999999999999999999", "99999999999999999999999");
        assert!(huge.0.is_finite() && huge.1.is_finite() && huge.0 >= past.0);
        let tall = style("Ahem", 16.0, |s| {
            s.line_height = LineHeight::Length(f32::MAX)
        });
        let (width, height) = natural(
            &tall,
            Control {
                rows: Some("99999999999999999999999"),
                ..Control::default()
            },
        );
        assert!(width.is_finite() && height.is_finite() && height > 0.0);
    }

    // A size on the hundredths grid stays there although an `f32` holds it
    // only approximately; any other size is cut down.
    #[test]
    fn the_size_is_cut_to_whole_hundredths() {
        let cut = |size: f32| whole_hundredths(f64::from(size));
        assert_eq!(cut(13.33), 13.33);
        assert_eq!(cut(40.0 / 3.0), 13.33);
        assert_eq!(cut(16.0), 16.0);
        assert_eq!(cut(37.5), 37.5);
        assert_eq!(cut(0.07), 0.07);
        assert_eq!(cut(13.339), 13.33);
        assert_eq!(cut(20.0 * 4.0 / 3.0), 26.66);
        for hundredths in 1..100_000u32 {
            let size = hundredths as f32 / 100.0;
            assert_eq!(cut(size), f64::from(hundredths) / 100.0, "{size}");
        }
        assert_eq!(cut(0.999_999_94), 1.0);
        // The bundled DejaVu Sans at 13.91px, held as 13.909999…: its `OS/2`
        // average is taken at 13.91px, not 13.90px.
        let style = style("DejaVu Sans", 13.91, |_| {});
        let font = font(&style);
        let units = face_units(&font);
        let widths = CharacterWidths::measured_by(&style, &font, LINUX);
        assert_eq!(widths.average, units.average * 13.91 / units.per_em);
    }

    #[test]
    fn vertical_writing_modes_exchange_width_and_height() {
        for role in [FormControlRole::TextArea, FormControlRole::TextInput] {
            let control = || Control {
                role,
                cols: Some("9"),
                rows: Some("3"),
                size: Some("5"),
                ..Control::default()
            };
            let (width, height) = natural(&style("DejaVu Sans", 20.0, |_| {}), control());
            for mode in [
                WritingMode::VerticalRl,
                WritingMode::VerticalLr,
                WritingMode::SidewaysRl,
                WritingMode::SidewaysLr,
            ] {
                let vertical = style("DejaVu Sans", 20.0, |style| style.writing_mode = mode);
                assert_eq!(natural(&vertical, control()), (height, width), "{mode:?}");
            }
        }
    }

    // HTML, §15.5.6: `(size - 1) × avg + max`, rounded up to a device pixel.
    #[test]
    fn a_field_is_size_minus_one_average_widths_and_one_maximum_width() {
        let style = style("DejaVu Sans", 20.0, |_| {});
        let widths =
            CharacterWidths::measured_by(&style, &font(&style), GlyphRasterizer::platform());
        assert!(widths.average > 0.0 && widths.maximum > widths.average);
        for (value, count) in [(None, 20), (Some("1"), 1), (Some("7"), 7), (Some("x"), 20)] {
            let expected = (f64::from(count - 1) * widths.average + widths.maximum).ceil();
            assert_eq!(
                f64::from(natural(&style, input(value)).0),
                expected,
                "{value:?}"
            );
        }
    }

    // A listed first name sizes every character by the digit zero and its
    // letter spacing; the same face under another name does not.
    #[test]
    fn listed_names_size_by_the_digit_zero() {
        let dejavu = face("DejaVu Serif", 16.0);
        let named = |name: &str, spacing: f32| {
            ComputedStyle::initial().derive(|s| {
                s.font_family = FontFamilyList::single(name);
                s.font_size = 16.0;
                s.letter_spacing = spacing;
            })
        };
        let units = face_units(&dejavu);
        let zero = units.zero / units.per_em * 16.0;
        assert_eq!(
            CharacterWidths::measured_by(
                &named("Times", 0.0),
                &dejavu,
                GlyphRasterizer::platform()
            ),
            CharacterWidths {
                average: zero,
                maximum: zero,
                uniform: true,
            }
        );
        for spacing in [0.0, 3.0, -1.0] {
            let listed = natural_in(&named("Helvetica", spacing), &dejavu, input(Some("7")));
            assert_eq!(
                f64::from(listed.0),
                (7.0 * (zero + f64::from(spacing))).ceil()
            );
        }
        let plain = natural_in(&named("DejaVu Serif", 0.0), &dejavu, input(Some("7")));
        let spaced = natural_in(&named("DejaVu Serif", 3.0), &dejavu, input(Some("7")));
        assert_eq!(plain, spaced);
        assert_ne!(
            plain,
            natural_in(&named("Helvetica", 0.0), &dejavu, input(Some("7")))
        );
        // Only the first name counts, spelled as recorded.
        let second = ComputedStyle::initial().derive(|s| {
            s.font_family = FontFamilyList {
                families: vec![
                    FontFamily::Named("DejaVu Serif".into()),
                    FontFamily::Named("Helvetica".into()),
                ],
            };
            s.font_size = 16.0;
        });
        assert_eq!(natural_in(&second, &dejavu, input(Some("7"))), plain);
        assert_eq!(
            natural_in(&named("helvetica", 0.0), &dejavu, input(Some("7"))),
            plain
        );
    }

    /// The glyph `cmap` gives the digit zero.
    fn zero_glyph(cmap: &[u8]) -> Option<u16> {
        glyph_for(cmap, DIGIT_ZERO)
    }

    /// The advance of the digit zero, or of glyph 0 without one; `None` when
    /// the tables are too short to answer.
    fn zero_advance(cmap: &[u8], hhea: &[u8], hmtx: &[u8]) -> Option<u16> {
        glyph_advance(hhea, hmtx, zero_glyph(cmap).unwrap_or(0))
    }

    /// A `cmap` with one subtable for `platform` and `encoding`.
    fn cmap(platform: u16, encoding: u16, subtable: &[u16]) -> Vec<u8> {
        [0, 1, platform, encoding, 0, 12]
            .iter()
            .chain(subtable)
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    // OpenType `cmap` formats 0, 4, 6 and 12, the order of subtable kinds,
    // `hmtx` past the last metric, and tables cut short.
    #[test]
    fn the_zero_advance_comes_from_cmap_and_hmtx() {
        // Glyphs 0 to 2 advance 100, 200 and 300; later glyphs share 300.
        let hhea: Vec<u8> = [0u16; 17]
            .iter()
            .chain(&[3u16])
            .flat_map(|v| v.to_be_bytes())
            .collect();
        let hmtx: Vec<u8> = [100u16, 0, 200, 0, 300, 0]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        // Format 4: `0`-`9` at glyphs 2-11 by delta, then the closing segment.
        let delta = 2u16.wrapping_sub(0x30);
        let format4 = [
            4, 32, 0, 4, 4, 1, 0, 0x39, 0xFFFF, 0, 0x30, 0xFFFF, delta, 1, 0, 0,
        ];
        assert_eq!(zero_glyph(&cmap(3, 1, &format4)), Some(2));
        assert_eq!(zero_advance(&cmap(3, 1, &format4), &hhea, &hmtx), Some(300));
        // The same table read through a glyph array.
        let array: [u16; 17] = [
            4, 34, 0, 4, 4, 1, 0, 0x39, 0xFFFF, 0, 0x30, 0xFFFF, 0, 1, 4, 0, 7,
        ];
        assert_eq!(zero_glyph(&cmap(0, 3, &array)), Some(7));
        assert_eq!(zero_advance(&cmap(0, 3, &array), &hhea, &hmtx), Some(300));
        // Format 12.
        let format12: [u16; 14] = [12, 0, 0, 28, 0, 0, 0, 1, 0, 0x2F, 0, 0x40, 0, 1];
        assert_eq!(zero_glyph(&cmap(3, 10, &format12)), Some(2));
        // A symbol font holds the digit at U+F030 and `x` at U+F078.
        let symbol: [u16; 14] = [12, 0, 0, 28, 0, 0, 0, 1, 0, 0xF030, 0, 0xF030, 0, 1];
        assert_eq!(zero_glyph(&cmap(3, 0, &symbol)), Some(1));
        let symbol_x: [u16; 14] = [12, 0, 0, 28, 0, 0, 0, 1, 0, 0xF078, 0, 0xF078, 0, 4];
        assert_eq!(glyph_for(&cmap(3, 0, &symbol_x), LATIN_SMALL_X), Some(4));
        assert_eq!(glyph_for(&cmap(3, 0, &symbol_x), DIGIT_ZERO), None);
        // No mapping: glyph 0.
        let empty: [u16; 12] = [4, 24, 0, 2, 2, 0, 0, 0xFFFF, 0, 0xFFFF, 1, 0];
        assert_eq!(zero_glyph(&cmap(3, 1, &empty)), None);
        assert_eq!(zero_advance(&cmap(3, 1, &empty), &hhea, &hmtx), Some(100));
        // Format 0 on the Macintosh platform: byte 0x30 holds glyph 9.
        let mut bytes = [0u8; 256];
        bytes[0x30] = 9;
        let format0: Vec<u8> = [0u16, 1, 1, 0, 0, 12, 0, 262, 0]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .chain(bytes)
            .collect();
        assert_eq!(zero_glyph(&format0), Some(9));
        // Format 6: codes 0x2E to 0x31 at glyphs 4 to 7.
        let format6: [u16; 9] = [6, 18, 0, 0x2E, 4, 4, 5, 6, 7];
        assert_eq!(zero_glyph(&cmap(0, 3, &format6)), Some(6));
        assert_eq!(zero_glyph(&cmap(1, 0, &format6)), Some(6));
        // Format 12 stops at the first group past the character: groups are
        // sorted, so a later group is never read.
        let past: [u16; 20] = [
            12, 0, 0, 40, 0, 0, 0, 2, 0, 0x40, 0, 0x50, 0, 1, 0, 0x30, 0, 0x30, 0, 5,
        ];
        assert_eq!(zero_glyph(&cmap(3, 10, &past)), None);
        // A full Unicode subtable is used before a BMP one, a BMP one before
        // a symbol one, and a symbol one before a Macintosh one, whatever
        // the record order.
        fn two(first: (u16, u16, &[u16]), second: (u16, u16, &[u16])) -> Vec<u8> {
            let at = 20 + first.2.len() as u16 * 2;
            [0u16, 2, first.0, first.1, 0, 20, second.0, second.1, 0, at]
                .iter()
                .chain(first.2)
                .chain(second.2)
                .flat_map(|v| v.to_be_bytes())
                .collect()
        }
        let full: [u16; 14] = [12, 0, 0, 28, 0, 0, 0, 1, 0, 0x2F, 0, 0x40, 0, 10];
        assert_eq!(zero_glyph(&two((3, 1, &format4), (3, 10, &full))), Some(11));
        assert_eq!(zero_glyph(&two((3, 1, &format4), (0, 4, &full))), Some(11));
        assert_eq!(zero_glyph(&two((3, 0, &symbol), (3, 1, &array))), Some(7));
        assert_eq!(zero_glyph(&two((1, 0, &format6), (3, 0, &symbol))), Some(1));
        assert_eq!(zero_glyph(&two((3, 1, &empty), (3, 1, &format4))), None);
        // A subtable of a format not read is passed over.
        let format2: [u16; 3] = [2, 6, 0];
        assert_eq!(
            zero_glyph(&two((3, 1, &format2), (3, 1, &format4))),
            Some(2)
        );
        // 65,535 records naming one large subtable that does not map the
        // digit: the subtable is chosen once and searched once.
        let groups = 20_000u32;
        let records = 65_535usize;
        let subtable_at = 4 + records * 8;
        let mut many: Vec<u8> = vec![0, 0];
        many.extend_from_slice(&(records as u16).to_be_bytes());
        for _ in 0..records {
            many.extend_from_slice(&[0, 3, 0, 10]);
            many.extend_from_slice(&(subtable_at as u32).to_be_bytes());
        }
        many.extend_from_slice(&[0, 12, 0, 0]);
        many.extend_from_slice(&(16 + groups * 12).to_be_bytes());
        many.extend_from_slice(&[0, 0, 0, 0]);
        many.extend_from_slice(&groups.to_be_bytes());
        for group in 0..groups {
            let start = 0x1_0000 + group * 4;
            for value in [start, start + 1, group + 1] {
                many.extend_from_slice(&value.to_be_bytes());
            }
        }
        assert_eq!(zero_glyph(&many), None);
        // Short or empty tables answer nothing and never panic.
        let whole = cmap(3, 1, &format4);
        for cut in 0..whole.len() {
            let _ = zero_advance(&whole[..cut], &hhea, &hmtx);
        }
        assert_eq!(zero_advance(&whole, &hhea[..10], &hmtx), None);
        assert_eq!(zero_advance(&whole, &hhea, &[]), None);
        assert_eq!(zero_advance(&whole, &[0; 36], &hmtx), None);
    }

    // The `line_height` recording: a line height above the font size is
    // kept, even below the normal line; one not above it gives the normal
    // line.
    #[test]
    fn a_field_line_is_its_line_height_only_above_the_font_size() {
        let normal = natural(&style("DejaVu Sans", 20.0, |_| {}), input(None)).1;
        assert!(normal > 21.0);
        let with = |line_height: LineHeight| {
            let style = style("DejaVu Sans", 20.0, |style| style.line_height = line_height);
            natural(&style, input(None)).1
        };
        assert_eq!(with(LineHeight::Length(40.0)), 40.0);
        assert_eq!(with(LineHeight::Length(21.0)), 21.0);
        assert_eq!(with(LineHeight::Length(20.0)), normal);
        assert_eq!(with(LineHeight::Number(1.0)), normal);
        assert_eq!(with(LineHeight::Length(5.0)), normal);
        let short = style("DejaVu Sans", 20.0, |style| {
            style.line_height = LineHeight::Length(5.0)
        });
        // A field never has room for a scrollbar.
        let none = Control {
            scrollbar_width: ScrollbarWidth::None,
            ..input(None)
        };
        assert_eq!(natural(&short, none), natural(&short, input(None)));
    }

    // A line height equal to the font size gives the normal line also when
    // the font size rounds up to the next layout unit (13.333px at a device
    // scale of 1.25).
    #[test]
    fn a_line_as_high_as_the_font_size_gives_the_normal_line() {
        let size = 40.0_f32 / 3.0 * 1.25;
        let normal = natural(&style("DejaVu Sans", size, |_| {}), input(None)).1;
        for line_height in [
            LineHeight::Number(1.0),
            LineHeight::Percentage(100.0),
            LineHeight::Length(size),
        ] {
            let style = style("DejaVu Sans", size, |s| s.line_height = line_height);
            assert_eq!(natural(&style, input(None)).1, normal, "{line_height:?}");
        }
        let above = style("DejaVu Sans", size, |s| {
            s.line_height = LineHeight::Length(17.0)
        });
        assert_eq!(natural(&above, input(None)).1, 17.0);
    }

    // The average in font units: `xAvgCharWidth` on Linux; on Windows and
    // macOS the advance of `x`, else the x-height, else `xAvgCharWidth`.
    #[test]
    fn the_average_follows_the_platform() {
        let os2 = |version: u16, average: i16, x_height: i16| -> Vec<u8> {
            let mut table = vec![0u8; 96];
            table[0..2].copy_from_slice(&version.to_be_bytes());
            table[2..4].copy_from_slice(&average.to_be_bytes());
            table[86..88].copy_from_slice(&x_height.to_be_bytes());
            table
        };
        let windows = GlyphRasterizer::DirectWrite;
        let macos = GlyphRasterizer::CoreText;
        let average = |rasterizer, os2: &[u8], x| average_units(rasterizer, os2, x);
        assert_eq!(average(LINUX, &os2(4, 900, 500), Some(1000)), Some(900.0));
        assert_eq!(average(macos, &os2(4, 900, 500), Some(1000)), Some(1000.0));
        assert_eq!(average(LINUX, &os2(4, -5, 500), Some(1000)), Some(0.0));
        assert_eq!(
            average(windows, &os2(4, 900, 500), Some(1000)),
            Some(1000.0)
        );
        assert_eq!(average(windows, &os2(4, 900, 500), None), Some(500.0));
        assert_eq!(average(windows, &os2(4, 900, 0), None), Some(900.0));
        // Version 1 has no x-height.
        assert_eq!(average(windows, &os2(1, 900, 500), None), Some(900.0));
        assert_eq!(average(windows, &os2(4, 900, 500)[..4], None), Some(900.0));
        // Nothing to read.
        assert_eq!(average(windows, &[], None), None);
        assert_eq!(average(windows, &[], Some(1000)), Some(1000.0));
        assert_eq!(average(LINUX, &os2(4, 900, 500)[..3], Some(1000)), None);
        // The bundled DejaVu Sans at 16px, whose averages are not whole
        // pixels.
        let style = style("DejaVu Sans", 16.0, |_| {});
        let font = font(&style);
        let units = face_units(&font);
        assert_ne!(units.average, units.x);
        let linux = CharacterWidths::measured_by(&style, &font, LINUX);
        assert_eq!(linux.average, units.average * 16.0 / units.per_em);
        let windows = CharacterWidths::measured_by(&style, &font, windows);
        assert_eq!(windows.average, units.x * 16.0 / units.per_em);
        assert_eq!(windows.maximum, linux.maximum);
    }

    // A field of one character is its maximum width alone, also when the
    // average is too large for an `f32`; a uniform width is `size` times
    // that width as one product.
    #[test]
    fn a_one_character_field_is_its_maximum_width() {
        let saturated = CharacterWidths {
            average: f64::MAX,
            maximum: 5.0,
            uniform: false,
        };
        assert_eq!(saturated.characters_to_pixels(1), 5.0);
        assert_eq!(saturated.characters_to_pixels(0), 5.0);
        assert_eq!(saturated.characters_to_pixels(2), f32::INFINITY);
        assert_eq!(
            whole_pixels_up(f64::from(saturated.characters_to_pixels(2))),
            f32::MAX
        );
        let uniform = |width: f64| CharacterWidths {
            average: width,
            maximum: width,
            uniform: true,
        };
        assert_eq!(uniform(f64::MAX).characters_to_pixels(1), f32::INFINITY);
        // A width of 9.6 (an `f32` 1.6 added): twenty are exactly 192 as one
        // product, and above 192 as nineteen plus one.
        let width = 8.0 + f64::from(1.6_f32);
        assert_eq!(uniform(width).characters_to_pixels(20), 192.0);
        assert!(19.0 * (width as f32) + width as f32 > 192.0);
        assert_eq!(uniform(width).characters_to_pixels(5), 48.0);
    }

    /// The tables the widths read (`cmap`, `hhea`, `hmtx`, `OS/2`, `head`),
    /// copied from the primary face of `font`.
    fn copied_tables(font: &Font) -> [Option<Vec<u8>>; 5] {
        let typeface = font.primary_font().unwrap().typeface();
        [*b"cmap", *b"hhea", *b"hmtx", *b"OS/2", *b"head"].map(|tag| {
            typeface
                .copy_table_data(u32::from_be_bytes(tag))
                .map(|data| data.as_bytes().to_vec())
        })
    }

    /// [`FaceTables`] for `font`'s primary face with the tables `copies`.
    fn tables_of<'a>(font: &Font, copies: &'a [Option<Vec<u8>>; 5]) -> FaceTables<'a> {
        let face = font.primary_font().unwrap();
        let table = |index: usize| copies[index].as_deref();
        FaceTables {
            size: f64::from(face.size()),
            units_per_em: f64::from(face.typeface().units_per_em().unwrap()),
            cmap: table(0),
            hhea: table(1),
            hmtx: table(2),
            os2: table(3),
            head: table(4),
        }
    }

    // A face whose tables are missing or cut short is measured by the font
    // engine: its widths are the engine's advance of `0`, non-zero and
    // sane, and a control has a usable width. With every table whole, the
    // widths are those of the table rule.
    #[test]
    fn a_face_without_tables_is_measured_by_the_font_engine() {
        // A zero-width name is drawn here in a bundled face of its own.
        for (family, drawn_in, zero_name) in [
            ("DejaVu Sans", "DejaVu Sans", false),
            ("Ahem", "Ahem", false),
            ("Times", "DejaVu Serif", true),
        ] {
            for spacing in [0.0, 2.0] {
                let style = style(family, 16.0, |s| s.letter_spacing = spacing);
                let font = face(drawn_in, 16.0);
                let engine = f64::from(font.font_metrics().unwrap().zero_width);
                assert!(engine > 0.0 && engine < 32.0, "{family}: {engine}");
                let whole = copied_tables(&font);
                for rasterizer in [LINUX, GlyphRasterizer::DirectWrite] {
                    // Whole tables: the table rule, as the face gives it.
                    assert_eq!(
                        CharacterWidths::from_tables(
                            &style,
                            &font,
                            rasterizer,
                            &tables_of(&font, &whole)
                        ),
                        CharacterWidths::measured_by(&style, &font, rasterizer),
                        "{family}"
                    );
                    // No tables at all.
                    let none: [Option<Vec<u8>>; 5] = Default::default();
                    let widths = CharacterWidths::from_tables(
                        &style,
                        &font,
                        rasterizer,
                        &tables_of(&font, &none),
                    );
                    let expected = if zero_name {
                        engine + f64::from(spacing)
                    } else {
                        engine
                    };
                    assert_eq!(
                        (widths.average, widths.maximum, widths.uniform),
                        (expected, expected, true),
                        "{family}"
                    );
                    let field = whole_pixels_up(f64::from(widths.characters_to_pixels(20)));
                    assert!(
                        field >= 20.0 * engine as f32 && field < 640.0,
                        "{family}: {field}"
                    );
                    // Each table cut to each short length, alone: never a
                    // panic, always a usable width.
                    for index in 0..5 {
                        for length in 0..64 {
                            let mut cut = whole.clone();
                            if let Some(table) = cut[index].as_mut() {
                                table.truncate(length);
                            }
                            let widths = CharacterWidths::from_tables(
                                &style,
                                &font,
                                rasterizer,
                                &tables_of(&font, &cut),
                            );
                            assert!(
                                widths.average.is_finite()
                                    && widths.average > 0.0
                                    && widths.maximum.is_finite()
                                    && widths.maximum > 0.0,
                                "{family}, table {index} cut to {length}: {widths:?}"
                            );
                        }
                    }
                }
            }
        }
        // Without `OS/2` only the average comes from the engine; without
        // `head` the maximum is the average.
        let style = style("DejaVu Sans", 16.0, |_| {});
        let font = font(&style);
        let engine = f64::from(font.font_metrics().unwrap().zero_width);
        let whole = copied_tables(&font);
        let complete = CharacterWidths::measured_by(&style, &font, LINUX);
        let mut without_os2 = whole.clone();
        without_os2[3] = None;
        let widths =
            CharacterWidths::from_tables(&style, &font, LINUX, &tables_of(&font, &without_os2));
        assert_eq!(
            (widths.average, widths.maximum, widths.uniform),
            (engine, complete.maximum, false)
        );
        let mut without_head = whole.clone();
        without_head[4] = None;
        let widths =
            CharacterWidths::from_tables(&style, &font, LINUX, &tables_of(&font, &without_head));
        assert_eq!(
            (widths.average, widths.maximum, widths.uniform),
            (complete.average, complete.average, false)
        );
        // Without both, the engine's width counts every character alike, as
        // for a face with no tables at all.
        let mut without_both = whole.clone();
        without_both[3] = None;
        without_both[4] = None;
        let widths =
            CharacterWidths::from_tables(&style, &font, LINUX, &tables_of(&font, &without_both));
        assert_eq!(
            (widths.average, widths.maximum, widths.uniform),
            (engine, engine, true)
        );
        assert_eq!(widths.characters_to_pixels(20), 20.0 * engine as f32);
    }

    // A zero-width name in a face whose `cmap` maps no `0`, whole or cut
    // short, and whose glyph 0 advances nothing: the font engine measures
    // the `0`, so the field keeps a width.
    #[test]
    fn a_zero_width_name_without_a_mapped_zero_is_measured_by_the_engine() {
        let font = face("DejaVu Serif", 16.0);
        let engine = f64::from(font.font_metrics().unwrap().zero_width);
        assert!(engine > 0.0);
        // Format 0 mapping no character; one metric, glyph 0 advancing 0.
        let unmapped: Vec<u16> = [0, 262, 0].into_iter().chain([0; 128]).collect();
        let mut hhea = vec![0u8; 36];
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = vec![0u8; 4];
        for spacing in [0.0, 2.0] {
            let style = ComputedStyle::initial().derive(|s| {
                s.font_family = FontFamilyList::single("Times");
                s.font_size = 16.0;
                s.letter_spacing = spacing;
            });
            for cmap in [
                cmap(3, 1, &unmapped),
                Vec::new(),
                cmap(3, 1, &unmapped)[..10].to_vec(),
            ] {
                let tables = FaceTables {
                    size: 16.0,
                    units_per_em: 2048.0,
                    cmap: Some(&cmap),
                    hhea: Some(&hhea),
                    hmtx: Some(&hmtx),
                    os2: None,
                    head: None,
                };
                let widths = CharacterWidths::from_tables(&style, &font, LINUX, &tables);
                let width = engine + f64::from(spacing);
                assert_eq!(
                    (widths.average, widths.maximum, widths.uniform),
                    (width, width, true)
                );
                let field = natural_in(&style, &font, input(None)).0;
                assert!(field > 0.0);
            }
        }
    }

    // The usable width of `0`: the primary face's, else any face's, else
    // half the font size (CSS Values 4, §6.1.1), else zero.
    #[test]
    fn the_engine_zero_width_falls_back_to_half_an_em() {
        assert_eq!(usable_zero_width(Some(9.0), || 7.5, 16.0), 9.0);
        assert_eq!(usable_zero_width(Some(0.0), || 7.5, 16.0), 7.5);
        assert_eq!(usable_zero_width(None, || 7.5, 16.0), 7.5);
        assert_eq!(
            usable_zero_width(Some(f32::NAN), || f32::INFINITY, 16.0),
            8.0
        );
        assert_eq!(usable_zero_width(Some(-3.0), || -1.0, 20.0), 10.0);
        assert_eq!(usable_zero_width(None, || 0.0, 0.0), 0.0);
        assert_eq!(usable_zero_width(None, || 0.0, f32::NAN), 0.0);
        assert_eq!(usable_zero_width(None, || 0.0, -4.0), 0.0);
        // `f32::MAX / 2` is finite.
        assert_eq!(
            usable_zero_width(None, || 0.0, f32::MAX),
            f64::from(f32::MAX / 2.0)
        );
    }

    // CSS Overflow 3, §3.1 with the `textarea_overflow` recording: `scroll`
    // in the inline axis keeps a scrollbar's room in the block size;
    // `hidden` in the block axis keeps none in the inline size.
    #[test]
    fn overflow_decides_which_scrollbar_has_room() {
        let auto = natural(&style("Ahem", 16.0, |_| {}), Control::default());
        let scroll_x = style("Ahem", 16.0, |style| style.overflow_x = Overflow::Scroll);
        assert_eq!(
            natural(&scroll_x, Control::default()),
            (auto.0, auto.1 + 15.0)
        );
        let hidden_y = style("Ahem", 16.0, |style| style.overflow_y = Overflow::Hidden);
        assert_eq!(
            natural(&hidden_y, Control::default()),
            (auto.0 - 15.0, auto.1)
        );
        let vertical_hidden_x = style("Ahem", 16.0, |style| {
            style.writing_mode = WritingMode::VerticalRl;
            style.overflow_x = Overflow::Hidden;
        });
        assert_eq!(
            natural(&vertical_hidden_x, Control::default()),
            (auto.1, auto.0 - 15.0)
        );
    }

    // A text field ignores `cols` and `rows`; a text area ignores `size`.
    #[test]
    fn each_control_reads_only_its_own_attributes() {
        let style = style("Ahem", 16.0, |_| {});
        let field = natural(&style, input(None));
        let crossed = Control {
            cols: Some("3"),
            rows: Some("9"),
            ..input(None)
        };
        assert_eq!(natural(&style, crossed), field);
        let area = natural(&style, Control::default());
        let crossed = Control {
            size: Some("3"),
            ..Control::default()
        };
        assert_eq!(natural(&style, crossed), area);
    }

    // everyday-css-boxes-v1 `field-textarea` and `field-rows`: under
    // `field-sizing: content` the measured text is the size, whatever the
    // attributes and the scrollbar.
    #[test]
    fn field_sizing_content_takes_the_measured_text() {
        let measured = Some((LayoutUnit::from_f32(50.0), LayoutUnit::from_f32(60.0)));
        // A text area is the measured text; a single-line field is as wide
        // as its text and one line high (see `a_content_sized_field_is_one_line_high`).
        let line = natural(&style("Ahem", 16.0, |_| {}), input(None)).1;
        for (role, block) in [
            (FormControlRole::TextArea, 60.0),
            (FormControlRole::TextInput, line),
        ] {
            let control = || Control {
                role,
                size: Some("30"),
                cols: Some("30"),
                rows: Some("5"),
                field_content: measured,
                ..Control::default()
            };
            let horizontal = style("Ahem", 16.0, |_| {});
            assert_eq!(natural(&horizontal, control()), (50.0, block));
            let vertical = style("Ahem", 16.0, |style| {
                style.writing_mode = WritingMode::VerticalLr
            });
            assert_eq!(natural(&vertical, control()), (block, 50.0));
        }
    }

    // everyday-css-boxes-v1 `field-input` and `field-rows`, at `font:
    // 0/20px`: a single-line field under `field-sizing: content` is one line
    // high, the line of a field sized by its attributes, whatever the
    // measured text; a text area keeps the measured size.
    #[test]
    fn a_content_sized_field_is_one_line_high() {
        let measured = |inline: f32, block: f32| {
            Some((LayoutUnit::from_f32(inline), LayoutUnit::from_f32(block)))
        };
        let control = |role, inline: f32, block: f32| Control {
            role,
            size: Some("30"),
            field_content: measured(inline, block),
            ..Control::default()
        };
        let field = FormControlRole::TextInput;
        let area = FormControlRole::TextArea;
        let zero_size = |mode: WritingMode| {
            style("Ahem", 0.0, |s| {
                s.line_height = LineHeight::Length(20.0);
                s.writing_mode = mode;
            })
        };
        let horizontal = zero_size(WritingMode::HorizontalTb);
        for block in [0.0, 26.0] {
            assert_eq!(
                natural(&horizontal, control(field, 50.0, block)),
                (50.0, 20.0)
            );
        }
        assert_eq!(natural(&horizontal, control(field, 1.0, 0.0)), (1.0, 20.0));
        assert_eq!(natural(&horizontal, control(area, 50.0, 0.0)), (50.0, 0.0));
        let vertical = zero_size(WritingMode::VerticalLr);
        assert_eq!(natural(&vertical, control(field, 50.0, 0.0)), (20.0, 50.0));
        assert_eq!(natural(&vertical, control(area, 50.0, 0.0)), (0.0, 50.0));
        // A used line height between the font size and a taller normal line:
        // the field keeps the used line, as a field sized by its attributes
        // does, even when the measured text is a normal line high.
        let normal = natural(&style("DejaVu Sans", 20.0, |_| {}), input(None)).1;
        assert!(normal > 22.0, "{normal}");
        let between = style("DejaVu Sans", 20.0, |s| {
            s.line_height = LineHeight::Length(22.0)
        });
        assert_eq!(
            natural(&between, control(field, 50.0, normal)),
            (50.0, 22.0)
        );
        // Every line height: the content-sized field's line is the
        // attribute-sized field's, in whole layout units.
        for line_height in [
            LineHeight::Normal,
            LineHeight::Number(1.0),
            LineHeight::Number(1.5),
            LineHeight::Percentage(150.0),
            LineHeight::Length(5.0),
            LineHeight::Length(22.0),
        ] {
            for size in [16.0, 40.0 / 3.0 * 1.25, 20.0] {
                let style = style("DejaVu Sans", size, |s| s.line_height = line_height);
                let fixed = natural(&style, input(None)).1;
                let content = natural(&style, control(field, 50.0, 0.0)).1;
                assert_eq!(
                    content,
                    LayoutUnit::from_f32(fixed).to_f32(),
                    "{line_height:?} at {size}"
                );
            }
        }
    }

    // No input the signature allows makes the function panic or return a
    // negative size.
    #[test]
    fn hostile_values_neither_panic_nor_go_negative() {
        let long = "9".repeat(400);
        for (family, size, spacing) in [
            ("Ahem", 0.0, 0.0),
            ("Ahem", 16.0, -1000.0),
            ("Times", 16.0, -1000.0),
        ] {
            let style = style(family, size, |s| s.letter_spacing = spacing);
            for value in ["", "-", "+", "\u{10ffff}", long.as_str(), "  \u{663}"] {
                let control = Control {
                    cols: Some(value),
                    rows: Some(value),
                    ..Control::default()
                };
                let (width, height) = natural(&style, control);
                assert!(width >= 0.0 && height >= 0.0, "{value:?}");
                let (width, height) = natural(&style, input(Some(value)));
                assert!(width >= 0.0 && height >= 0.0, "{value:?}");
            }
        }
        let empty = style("Ahem", 16.0, |s| {
            s.font_family = FontFamilyList {
                families: Vec::new(),
            }
        });
        let (width, height) = natural(&empty, Control::default());
        assert!(width.is_finite() && height.is_finite());
    }
}

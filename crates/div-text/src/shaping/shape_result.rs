//! ShapeResult — output of text shaping.
//!
//! Mirrors Blink's `ShapeResult` (`platform/fonts/shaping/shape_result.h`).
//! Contains glyph runs with IDs, positions, and per-character metadata
//! for cursor placement, hit testing, and line breaking.

use std::ops::Range;
use std::sync::Arc;

use skia_safe::{font::Edging, FontHinting, Matrix, PathBuilder, Point, TextBlob, TextBlobBuilder};
use skrifa::{
    instance::Size,
    outline::{
        DrawSettings, Engine, GlyphStyles, HintingInstance, HintingOptions, OutlinePen, SmoothMode,
        Target,
    },
    FontRef, GlyphId as SkrifaGlyphId, MetadataProvider,
};

use crate::font::FontPlatformData;

/// Selects the outline rasterizer used when a shaped run becomes a Skia
/// text blob. Chromium's Linux controls and hinted author text use
/// Fontations-compatible paths; unhinted author strikes retain their resolved
/// Skia font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextRasterPolicy {
    #[default]
    Skia,
    ChromiumNativeControl,
    ChromiumEmbeddedDocument,
    ChromiumAuthorLcd,
    /// Physical monochrome strike used by rotated text and ruby.
    ChromiumAliased,
    /// Ordinary author text, respecting the resolved font hinting setting.
    ChromiumAuthorAliased,
}

/// Match Chromium's retained 10px LCD mask in the one fixed-point phase cell
/// where direct Skia switches to the following cached mask early. Larger
/// strikes use Skia's native phase boundary.
fn chromium_lcd_raster_x(device_x: f32, font_size: f32) -> f32 {
    let phase = device_x.rem_euclid(1.0);
    if (font_size - 10.0).abs() < f32::EPSILON && (24.0 / 64.0..25.0 / 64.0).contains(&phase) {
        device_x - phase + 1.0 / 3.0
    } else {
        device_x
    }
}

/// The font a run's strike is built from: the resolved font itself, or an
/// adjusted copy (compatible outlines, or the physical size).
enum RasterFont<'a> {
    Resolved(&'a skia_safe::Font),
    Adjusted(skia_safe::Font),
}

impl RasterFont<'_> {
    fn font(&self) -> &skia_safe::Font {
        match self {
            Self::Resolved(font) => font,
            Self::Adjusted(font) => font,
        }
    }
}

/// A run's effective raster policy and the font its strike is built from,
/// shared by every blob builder so that a run rasterizes the same way
/// whoever positions its glyphs. `device_scale` is finite and positive;
/// `device_matrix` is the matrix the blob is drawn under, if known.
fn run_raster<'a>(
    run: &'a ShapeResultRun,
    raster_policy: TextRasterPolicy,
    device_scale: f32,
    device_matrix: Option<&Matrix>,
) -> (TextRasterPolicy, RasterFont<'a>) {
    let source_font = run.font_data.sk_font();
    // Author text follows the resolved face's raster parameters. A
    // registered alias and a fallback run must not inherit another
    // face's edging from the authored family list or enclosing blob.
    let raster_policy = match raster_policy {
        TextRasterPolicy::ChromiumAuthorLcd | TextRasterPolicy::ChromiumAuthorAliased => {
            match source_font.edging() {
                Edging::Alias => TextRasterPolicy::ChromiumAuthorAliased,
                Edging::SubpixelAntiAlias => TextRasterPolicy::ChromiumAuthorLcd,
                Edging::AntiAlias => TextRasterPolicy::Skia,
            }
        }
        policy => policy,
    };
    // Linux Chromium instantiates a web font with Fontations, whose
    // outlines and hinting `web_font_outlines` reproduces; system
    // faces, and the test collection standing in for them, keep the
    // resolved FreeType font. Monochrome strikes keep the policies
    // above.
    let web_font = raster_policy == TextRasterPolicy::Skia
        && crate::font::GlyphRasterizer::platform()
            == crate::font::GlyphRasterizer::FreeTypeOrFontations
        && source_font.edging() != Edging::Alias
        && run
            .font_data
            .source_info()
            .application_face()
            .is_some_and(|face| face.is_web_font());
    let scaled = (device_scale - 1.0).abs() > f32::EPSILON;
    let aliased = matches!(
        raster_policy,
        TextRasterPolicy::ChromiumAliased | TextRasterPolicy::ChromiumAuthorAliased
    );
    // Chromium asks FreeType/fontations for the device-size aliased
    // strike. Building the compatible outline at the CSS size and
    // scaling its already grid-fitted path widened every rotated Ahem
    // glyph by another device pixel (and two pixels at 1.5x/2x).
    // Hint at the physical size once and keep that custom outline at
    // its unit font size; glyph positions are converted by the caller.
    let physical_outline = (web_font || aliased) && scaled;
    let physical_source_font;
    let compatible_source_font = if physical_outline {
        let mut font = source_font.clone();
        font.set_size(source_font.size() * device_scale);
        physical_source_font = font;
        &physical_source_font
    } else {
        source_font
    };
    // Windows Chromium rasterizes these faces with DirectWrite, the
    // scaler behind `source_font`; only Linux Chromium substitutes
    // Fontations outlines.
    let compatible_font = if web_font {
        super::web_font_outlines::web_font(compatible_source_font, &run.glyphs, device_matrix)
    } else {
        (raster_policy != TextRasterPolicy::Skia
            && crate::font::GlyphRasterizer::platform()
                == crate::font::GlyphRasterizer::FreeTypeOrFontations)
            .then(|| fontations_compatible_font(compatible_source_font, &run.glyphs, raster_policy))
            .flatten()
    };
    let raster_font = match compatible_font {
        // The compatible outline is already at the physical size.
        Some(font) if physical_outline || !scaled => RasterFont::Adjusted(font),
        Some(mut font) => {
            let size = font.size();
            font.set_size(size * device_scale);
            RasterFont::Adjusted(font)
        }
        None if scaled => {
            let mut font = source_font.clone();
            font.set_size(source_font.size() * device_scale);
            RasterFont::Adjusted(font)
        }
        // Keep the legacy unit-scale font object byte-for-byte unchanged.
        // Calling set_size with its existing value still rebuilds Skia's
        // strike descriptor and shifts aliased Ahem masks by one row in
        // fragmented paint.
        None => RasterFont::Resolved(source_font),
    };
    (raster_policy, raster_font)
}

/// The x handed to Skia for a glyph whose origin is `local_x` from the blob
/// origin. Monochrome runs keep their local positions. LCD runs select a
/// mask phase from the enclosing device origin.
fn raster_x(
    local_x: f32,
    device_origin_x: Option<f32>,
    raster_policy: TextRasterPolicy,
    font_size: f32,
) -> f32 {
    if raster_policy == TextRasterPolicy::ChromiumAuthorAliased {
        return local_x;
    }
    device_origin_x.map_or(local_x, |origin| {
        let mut device_x = origin + local_x;
        if matches!(
            raster_policy,
            TextRasterPolicy::ChromiumNativeControl | TextRasterPolicy::ChromiumAuthorLcd
        ) {
            // Blink hands native-control glyph origins to Skia in
            // LayoutUnit coordinates. Preserve that 1/64-device-
            // pixel boundary before Skia selects its LCD phase.
            device_x = (device_x * 64.0).round() / 64.0;
        }
        chromium_lcd_raster_x(device_x, font_size) - origin
    })
}

/// The glyphs of a run that cover the run-relative characters
/// `[start, end)`, or `None` if the range splits a cluster.
fn whole_cluster_glyphs(run: &ShapeResultRun, start: usize, end: usize) -> Option<Range<usize>> {
    if run.clusters.is_empty() {
        // Without cluster data only a one-to-one run can be split safely.
        return (run.num_glyphs == run.num_characters).then_some(start..end);
    }
    let is_boundary =
        |index: usize| index == 0 || index == run.num_characters || run.clusters.contains(&index);
    if !is_boundary(start) || !is_boundary(end) {
        return None;
    }
    let mut first = usize::MAX;
    let mut last = 0;
    let mut count = 0;
    for (glyph, &cluster) in run.clusters.iter().enumerate() {
        if (start..end).contains(&cluster) {
            first = first.min(glyph);
            last = last.max(glyph);
            count += 1;
        }
    }
    if count == 0 {
        return Some(0..0);
    }
    // A range whose glyphs are not contiguous in run order cannot be one
    // positioned run.
    (last + 1 - first == count).then_some(first..last + 1)
}

pub(super) struct SkiaPathPen(pub(super) PathBuilder);

impl Default for SkiaPathPen {
    fn default() -> Self {
        Self(PathBuilder::new())
    }
}

impl OutlinePen for SkiaPathPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x, -y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x, -y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to((cx0, -cy0), (x, -y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to((cx0, -cy0), (cx1, -cy1), (x, -y));
    }

    fn close(&mut self) {
        self.0.close();
    }
}

/// Skia's `kSkSideTooBigForAtlas`: a glyph whose device text size exceeds
/// this is drawn from its unhinted path instead of a hinted mask.
const SKIA_MAX_ATLAS_GLYPH_SIZE: f32 = 256.0;

fn fontations_compatible_font(
    source_font: &skia_safe::Font,
    glyphs: &[u16],
    raster_policy: TextRasterPolicy,
) -> Option<skia_safe::Font> {
    use super::compatible_typefaces::{compatible_typeface, CompatibleKey, HintingKind};
    let size = source_font.size();
    let kind = match raster_policy {
        TextRasterPolicy::ChromiumNativeControl
        | TextRasterPolicy::ChromiumAuthorLcd
        | TextRasterPolicy::ChromiumEmbeddedDocument => HintingKind::Light,
        // An explicitly unhinted resolved strike must keep its original
        // outline. Monochrome coverage alone does not enable outline fitting.
        // Chromium's aliased Ahem strike is the exception: it is grid-fitted
        // even when Fontconfig asks for no hinting, and its rows and columns
        // equal the strong-hinted outline. Skia draws a glyph larger than its
        // atlas limit as an unhinted path, so that fitting stops there.
        TextRasterPolicy::ChromiumAuthorAliased
            if source_font.hinting() == FontHinting::None
                && !(source_font
                    .typeface()
                    .family_name()
                    .eq_ignore_ascii_case("Ahem")
                    && size <= SKIA_MAX_ATLAS_GLYPH_SIZE) =>
        {
            return None;
        }
        TextRasterPolicy::ChromiumAliased | TextRasterPolicy::ChromiumAuthorAliased => {
            HintingKind::Strong
        }
        TextRasterPolicy::Skia => return None,
    };
    // The resolved typeface includes authored variation settings and derived
    // weight, width, slant and optical size. Reading its original font bytes
    // alone loses that instance and paints the default glyph outline.
    let coordinates = source_font.typeface().variation_design_position()?;
    let key = CompatibleKey {
        typeface: source_font.typeface().unique_id(),
        coordinates: coordinates
            .iter()
            .map(|coordinate| (*coordinate.axis, coordinate.value.to_bits()))
            .collect(),
        size_bits: size.to_bits(),
        hinting: kind,
    };
    let typeface = compatible_typeface(key, glyphs, |missing| {
        let (font_data, ttc_index) = source_font.typeface().to_font_data()?;
        let font_ref = FontRef::from_index(&font_data, ttc_index as u32).ok()?;
        let outlines = font_ref.outline_glyphs();
        let normalized_location = font_ref
            .axes()
            .location(coordinates.iter().map(|coordinate| {
                (
                    skrifa::Tag::new(&(*coordinate.axis).to_be_bytes()),
                    coordinate.value,
                )
            }));
        let location = skrifa::instance::LocationRef::from(&normalized_location);
        let hinting = match kind {
            HintingKind::Light => {
                let glyph_styles = GlyphStyles::new(&outlines);
                HintingInstance::new(
                    &outlines,
                    Size::new(size),
                    location,
                    HintingOptions {
                        engine: Engine::Auto(Some(glyph_styles)),
                        target: Target::Smooth {
                            mode: SmoothMode::Light,
                            symmetric_rendering: true,
                            preserve_linear_metrics: false,
                        },
                    },
                )
                .ok()?
            }
            HintingKind::Strong => HintingInstance::new(
                &outlines,
                Size::new(size),
                location,
                skrifa::outline::HintingMode::Strong,
            )
            .ok()?,
        };
        let mut paths = Vec::with_capacity(missing.len());
        for &glyph_id in missing {
            let glyph = outlines.get(SkrifaGlyphId::new(glyph_id as u32))?;
            let mut pen = SkiaPathPen::default();
            glyph
                .draw(DrawSettings::hinted(&hinting, false), &mut pen)
                .ok()?;
            paths.push((glyph_id, pen.0.detach()));
        }
        Some(paths)
    })?;
    let mut font = source_font.with_size(1.0)?;
    font.set_typeface(typeface);
    font.set_hinting(FontHinting::None);
    let native_control = matches!(
        raster_policy,
        TextRasterPolicy::ChromiumNativeControl | TextRasterPolicy::ChromiumAuthorLcd
    );
    let embedded_document = raster_policy == TextRasterPolicy::ChromiumEmbeddedDocument;
    // Ordinary author monochrome strikes use integer glyph positions unless
    // the resolved font positions glyphs at subpixel phases; the fitted
    // outline keeps that choice. Rotated/ruby strikes retain their
    // fractional local positions before the paint transform maps them into
    // the device axes.
    font.set_subpixel(
        raster_policy != TextRasterPolicy::ChromiumAuthorAliased || source_font.is_subpixel(),
    );
    font.set_linear_metrics(native_control);
    font.set_edging(if native_control {
        Edging::SubpixelAntiAlias
    } else if embedded_document {
        Edging::AntiAlias
    } else {
        Edging::Alias
    });
    Some(font)
}

/// Direction of text flow within a run or result.
///
/// Blink: `TextDirection` in `platform/text/text_direction.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

impl TextDirection {
    /// Whether this direction is left-to-right.
    #[inline]
    pub fn is_ltr(self) -> bool {
        self == TextDirection::Ltr
    }

    /// Whether this direction is right-to-left.
    #[inline]
    pub fn is_rtl(self) -> bool {
        self == TextDirection::Rtl
    }
}

/// Result of shaping a text range. Contains glyph IDs, positions, and metadata.
///
/// Blink: `ShapeResult` in `platform/fonts/shaping/shape_result.h`.
pub struct ShapeResult {
    /// Glyph runs (one per font/direction change).
    pub runs: Vec<ShapeResultRun>,
    /// Total advance width of all runs.
    pub width: f32,
    /// Number of characters in the original text.
    pub num_characters: usize,
    /// Direction of the text.
    pub direction: TextDirection,
    /// Per-character data for cursor positioning and line breaking.
    pub character_data: Vec<ShapeResultCharacterData>,
}

/// A contiguous run of glyphs using the same font.
///
/// Blink: `ShapeResult::RunInfo` in `platform/fonts/shaping/shape_result.h`.
pub struct ShapeResultRun {
    /// Font used for this run.
    pub font_data: Arc<FontPlatformData>,
    /// Glyph IDs from the font.
    pub glyphs: Vec<u16>,
    /// Advance width for each glyph, in px: `advance_units` converted.
    pub advances: Vec<f32>,
    /// Advance of each glyph in 1/65536 px, HarfBuzz's 16.16 fixed point, as
    /// Blink's `TextRunLayoutUnit` keeps it. Widths sum these exactly.
    pub advance_units: Vec<i32>,
    /// X/Y offset for each glyph (for combining marks, kerning adjustments).
    pub offsets: Vec<(f32, f32)>,
    /// Per-glyph cluster mapping: character index (relative to run start) each glyph belongs to.
    pub clusters: Vec<usize>,
    /// Start character index in original text.
    pub start_index: usize,
    /// Number of characters covered by this run.
    pub num_characters: usize,
    /// Number of glyphs (may differ from num_characters due to ligatures/decomposition).
    pub num_glyphs: usize,
    /// Direction of this run.
    pub direction: TextDirection,
}

/// HarfBuzz positions per px: advances are 16.16 fixed point.
const UNITS_PER_PX: f32 = 65536.0;

/// Blink's `TextRunLayoutUnit(float)`: `px * 65536` truncated toward zero,
/// saturating (NaN becomes 0), as Rust's float to integer cast does.
#[inline]
pub(crate) fn px_to_units(px: f32) -> i32 {
    (px * UNITS_PER_PX) as i32
}

/// Blink's `FixedPoint::ToFloat`: the raw value converted to `f32`, then
/// divided by 65536.
#[inline]
pub(crate) fn units_to_px(units: i64) -> f32 {
    units as f32 / UNITS_PER_PX
}

/// The units of an advance already held in px, rounded to the nearest unit
/// (exact for any advance that came from units).
#[inline]
fn px_to_nearest_units(px: f32) -> i64 {
    (f64::from(px) * f64::from(UNITS_PER_PX)).round() as i64
}

impl ShapeResultRun {
    /// Each advance in 1/65536 px (`TextRunLayoutUnit(float)`), for a run
    /// built from px advances.
    pub fn units_from_px(advances: &[f32]) -> Vec<i32> {
        advances
            .iter()
            .map(|&advance| px_to_units(advance))
            .collect()
    }

    /// The run's width in 1/65536 px: the `i64` sum of its advances
    /// (Blink's `InlineLayoutUnit`).
    pub fn width_units(&self) -> i64 {
        self.advance_units
            .iter()
            .map(|&units| i64::from(units))
            .sum()
    }

    /// Add `units` to glyph `index`'s advance, saturating, as Blink's
    /// `HarfBuzzRunGlyphData::AddAdvance` does, and keep `advances` in step.
    pub(crate) fn add_advance_units(&mut self, index: usize, units: i32) {
        let total = self.advance_units[index].saturating_add(units);
        self.set_advance_units(index, total);
    }

    /// Set glyph `index`'s advance in 1/65536 px, and its px value with it.
    pub(crate) fn set_advance_units(&mut self, index: usize, units: i32) {
        self.advance_units[index] = units;
        self.advances[index] = units_to_px(i64::from(units));
    }
}

/// Per-character metadata for cursor positioning and line breaking.
///
/// Blink: character-index data within `ShapeResult` for offset-to-position mapping.
#[derive(Clone, Debug)]
pub struct ShapeResultCharacterData {
    /// Cumulative advance from the start of the ShapeResult to this character.
    pub x_position: f32,
    /// Whether this character starts a new grapheme cluster.
    pub is_cluster_base: bool,
    /// Whether it's safe to break the line before this character.
    pub safe_to_break_before: bool,
}

impl ShapeResult {
    /// Create an empty ShapeResult for zero-length text.
    pub fn empty(direction: TextDirection) -> Self {
        Self {
            runs: Vec::new(),
            width: 0.0,
            num_characters: 0,
            direction,
            character_data: Vec::new(),
        }
    }

    /// Total width of the shaped text.
    #[inline]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The width of `runs`: the `i64` sum of every glyph's units, converted
    /// once. Blink instead keeps each run's width as a float and adds those
    /// (`ShapeResult::InsertRun`, `ApplySpacingOrExpansion`), so a result of
    /// several runs past 256 px can differ by a rounding step. Named gap in
    /// `docs/progress/t8-harfbuzz-units-2026-11-19.md`.
    ///
    /// The multi-run width change closes that gap: each run's units convert
    /// to a float once, and those floats are added in visual order
    /// (`ShapeResult::ApplySpacingOrExpansion`).
    /// Div's fallback splice stores right-to-left runs in logical order, so
    /// they are walked from the last character here.
    pub(crate) fn width_from_runs(runs: &[ShapeResultRun]) -> f32 {
        let add = |total: f32, run: &ShapeResultRun| total + units_to_px(run.width_units());
        if runs.iter().all(|run| run.direction == TextDirection::Rtl) {
            let mut visual: Vec<&ShapeResultRun> = runs.iter().collect();
            visual.sort_by_key(|run| std::cmp::Reverse(run.start_index));
            visual.into_iter().fold(0.0, add)
        } else {
            runs.iter().fold(0.0, add)
        }
    }

    /// The width of runs just shaped, given in the order Blink inserts them:
    /// each run's units clamped to zero and converted to a float once, and
    /// those floats added (`ComputeGlyphPositions`, `ShapeResult::InsertRun`).
    pub(crate) fn width_of_inserted_runs<'a>(
        runs: impl Iterator<Item = &'a ShapeResultRun>,
    ) -> f32 {
        runs.fold(0.0, |total, run| {
            total + units_to_px(run.width_units().max(0))
        })
    }

    /// Each character's `x_position` from a running sum in 1/65536 px of the
    /// character advances.
    fn rebuild_x_positions(&mut self) {
        let mut x = 0i64;
        for i in 0..self.num_characters.min(self.character_data.len()) {
            self.character_data[i].x_position = units_to_px(x);
            x += px_to_nearest_units(self.char_advance_for(i));
        }
    }

    /// Number of glyphs across all runs.
    pub fn num_glyphs(&self) -> usize {
        self.runs.iter().map(|r| r.num_glyphs).sum()
    }

    /// Get the X position for a character offset (for cursor placement).
    ///
    /// Blink: `ShapeResult::XPositionForOffset`.
    pub fn x_position_for_offset(&self, offset: usize) -> f32 {
        if self.character_data.is_empty() {
            return 0.0;
        }
        if offset >= self.num_characters {
            return self.width;
        }
        self.character_data[offset].x_position
    }

    /// Get the character offset for an X position (for hit testing).
    ///
    /// Returns the offset of the character whose center is closest to `x`.
    /// Blink: `ShapeResult::OffsetForPosition`.
    pub fn offset_for_x_position(&self, x: f32) -> usize {
        if self.character_data.is_empty() || x <= 0.0 {
            return 0;
        }
        if x >= self.width {
            return self.num_characters;
        }

        // Binary search for the character whose range contains x.
        // Each character spans from character_data[i].x_position to the next
        // character's x_position (or width for the last character).
        for i in 0..self.num_characters {
            let char_start = self.character_data[i].x_position;
            let char_end = if i + 1 < self.num_characters {
                self.character_data[i + 1].x_position
            } else {
                self.width
            };
            let mid = (char_start + char_end) / 2.0;
            if x < mid {
                return i;
            }
        }
        self.num_characters
    }

    /// Check if it's safe to break before a character offset.
    ///
    /// Blink: `ShapeResult::SafeToBreakBefore`.
    pub fn safe_to_break_before(&self, offset: usize) -> bool {
        if offset == 0 {
            return true;
        }
        if offset >= self.num_characters {
            return true;
        }
        self.character_data[offset].safe_to_break_before
    }

    /// Width of a sub-range of characters.
    ///
    /// Blink: `ShapeResult::Width` with range parameters.
    pub fn width_for_range(&self, start: usize, end: usize) -> f32 {
        if start >= end || self.character_data.is_empty() {
            return 0.0;
        }
        let start = start.min(self.num_characters);
        let end = end.min(self.num_characters);
        if start >= end {
            return 0.0;
        }
        let start_x = if start == 0 {
            0.0
        } else {
            self.character_data[start].x_position
        };
        let end_x = if end >= self.num_characters {
            self.width
        } else {
            self.character_data[end].x_position
        };
        end_x - start_x
    }

    /// Get a sub-range of the shape result (for line breaking).
    ///
    /// Blink: `ShapeResult::SubRange`.
    pub fn sub_range(&self, start: usize, end: usize) -> ShapeResult {
        if start >= end || self.character_data.is_empty() {
            return ShapeResult::empty(self.direction);
        }
        let start = start.min(self.num_characters);
        let end = end.min(self.num_characters);
        if start >= end {
            return ShapeResult::empty(self.direction);
        }
        let sub_width = self.width_for_range(start, end);
        let start_x = if start > 0 {
            self.character_data[start].x_position
        } else {
            0.0
        };

        // Build sub-range character data, shifting x_positions to start at 0.
        let character_data: Vec<ShapeResultCharacterData> = (start..end)
            .map(|i| ShapeResultCharacterData {
                x_position: self.character_data[i].x_position - start_x,
                is_cluster_base: self.character_data[i].is_cluster_base,
                safe_to_break_before: if i == start {
                    true
                } else {
                    self.character_data[i].safe_to_break_before
                },
            })
            .collect();

        // Build sub-range runs by clipping to the [start, end) character range.
        let mut sub_runs = Vec::new();
        for run in &self.runs {
            let run_start = run.start_index;
            let run_end = run.start_index + run.num_characters;

            // Skip runs that don't overlap with [start, end).
            if run_end <= start || run_start >= end {
                continue;
            }

            let clip_start = start.max(run_start);
            let clip_end = end.min(run_end);

            // Find which glyphs correspond to the clipped character range.
            // Use cluster data stored in the run to map characters to glyphs.
            let (glyph_start, glyph_end) =
                Self::glyph_range_for_char_range(run, clip_start - run_start, clip_end - run_start);

            if glyph_start >= glyph_end {
                continue;
            }

            sub_runs.push(ShapeResultRun {
                font_data: Arc::clone(&run.font_data),
                glyphs: run.glyphs[glyph_start..glyph_end].to_vec(),
                advance_units: run.advance_units[glyph_start..glyph_end].to_vec(),
                advances: run.advances[glyph_start..glyph_end].to_vec(),
                offsets: run.offsets[glyph_start..glyph_end].to_vec(),
                clusters: if !run.clusters.is_empty() {
                    let char_offset = clip_start - run_start;
                    run.clusters[glyph_start..glyph_end]
                        .iter()
                        .map(|c| c.saturating_sub(char_offset))
                        .collect()
                } else {
                    Vec::new()
                },
                start_index: clip_start - start,
                num_characters: clip_end - clip_start,
                num_glyphs: glyph_end - glyph_start,
                direction: run.direction,
            });
        }

        ShapeResult {
            runs: sub_runs,
            width: sub_width,
            num_characters: end - start,
            direction: self.direction,
            character_data,
        }
    }

    /// Build a Skia TextBlob from this shape result for rendering.
    ///
    /// Returns `None` if the result has no glyphs.
    pub fn to_text_blob(&self) -> Option<TextBlob> {
        self.to_text_blob_with_raster_policy(None, TextRasterPolicy::Skia)
    }

    /// Build a text blob using Chromium's Linux 10px LCD phase boundary.
    ///
    /// Skia's direct FreeType path changes its cached RGB mask at 24/64 px,
    /// while the pinned Chromium FreeType display-list path retains the prior
    /// phase until 25/64 px. Positions in that single fixed-point cell are
    /// represented at the middle third without changing logical advances or
    /// fragment geometry.
    pub fn to_text_blob_with_lcd_origin(&self, device_origin_x: Option<f32>) -> Option<TextBlob> {
        self.to_text_blob_with_raster_policy(device_origin_x, TextRasterPolicy::Skia)
    }

    /// Build a text blob with an explicit platform raster policy.
    pub fn to_text_blob_with_raster_policy(
        &self,
        device_origin_x: Option<f32>,
        raster_policy: TextRasterPolicy,
    ) -> Option<TextBlob> {
        self.to_text_blob_with_raster_policy_at_scale(device_origin_x, raster_policy, 1.0)
    }

    /// Build a blob whose glyph strike and positions are expressed in
    /// physical pixels. Callers apply the inverse local scale while recording
    /// so layout origins and advances remain logical.
    pub fn to_text_blob_with_raster_policy_at_scale(
        &self,
        device_origin_x: Option<f32>,
        raster_policy: TextRasterPolicy,
        device_scale: f32,
    ) -> Option<TextBlob> {
        self.to_text_blob_under(device_origin_x, raster_policy, device_scale, None)
    }

    /// [`Self::to_text_blob_with_raster_policy_at_scale`] for a blob drawn
    /// under `device_matrix`: the matrix from the blob's units (physical
    /// pixels when `device_scale` is not 1) to device pixels, of which only
    /// the scale and skew count. `None` stands for the identity.
    ///
    /// Linux web fonts take their mask and hinting from it as Chromium's
    /// Fontations scaler does: grayscale above Skia's LCD size limit, and
    /// unhinted outlines unless the glyphs are axis-aligned.
    pub fn to_text_blob_under(
        &self,
        device_origin_x: Option<f32>,
        raster_policy: TextRasterPolicy,
        device_scale: f32,
        device_matrix: Option<&Matrix>,
    ) -> Option<TextBlob> {
        if self.runs.is_empty() || self.num_glyphs() == 0 {
            return None;
        }

        let device_scale = if device_scale.is_finite() && device_scale > 0.0 {
            device_scale
        } else {
            1.0
        };

        let mut builder = TextBlobBuilder::new();
        let mut fingerprint = crate::blob_fingerprint::BlobFingerprint::new();
        let mut run_x = 0.0f32;

        for run in &self.runs {
            if run.num_glyphs == 0 {
                continue;
            }
            let (raster_policy, raster_font) =
                run_raster(run, raster_policy, device_scale, device_matrix);
            let font_size = run.font_data.sk_font().size();
            let (glyphs_out, positions_out) =
                builder.alloc_run_pos(raster_font.font(), run.num_glyphs, None);
            glyphs_out.copy_from_slice(&run.glyphs);

            let mut x = run_x;
            for i in 0..run.num_glyphs {
                let local_x = x + run.offsets[i].0;
                let raster_x = raster_x(local_x, device_origin_x, raster_policy, font_size);
                positions_out[i] =
                    Point::new(raster_x * device_scale, run.offsets[i].1 * device_scale);
                x += run.advances[i];
            }
            fingerprint.run(raster_font.font(), glyphs_out, positions_out);
            run_x = x;
        }

        fingerprint.register(builder.make())
    }

    /// Build a blob for the glyphs of `characters`, each at a position the
    /// caller gives, for text that places its characters itself (SVG text's
    /// `x`, `y`, `dx`, `dy` and anchoring).
    ///
    /// `characters` indexes this result's characters. `placements` holds one
    /// glyph origin per glyph of the range, in run order, measured from the
    /// blob origin in the units of the advances. It replaces the
    /// advance-accumulated x and the glyph offset. Each run keeps the raster
    /// font and policy [`Self::to_text_blob_with_raster_policy_at_scale`]
    /// gives it, and positions scale by `device_scale` the same way, so
    /// placements equal to the advances give the same blob. With
    /// `device_scale` 1 the run's font is used as resolved, for a caller
    /// that shaped at a scaled size and paints under the inverse scale.
    ///
    /// Returns `None` for an empty range, for a range that splits a cluster,
    /// and when `placements` does not hold one entry per glyph of the range.
    pub fn to_positioned_text_blob(
        &self,
        characters: Range<usize>,
        placements: &[(f32, f32)],
        raster_policy: TextRasterPolicy,
        device_scale: f32,
        device_origin_x: Option<f32>,
    ) -> Option<TextBlob> {
        self.to_positioned_text_blob_under(
            characters,
            placements,
            raster_policy,
            device_scale,
            device_origin_x,
            None,
        )
    }

    /// [`Self::to_positioned_text_blob`] for a blob drawn under
    /// `device_matrix`, as [`Self::to_text_blob_under`] takes it.
    pub fn to_positioned_text_blob_under(
        &self,
        characters: Range<usize>,
        placements: &[(f32, f32)],
        raster_policy: TextRasterPolicy,
        device_scale: f32,
        device_origin_x: Option<f32>,
        device_matrix: Option<&Matrix>,
    ) -> Option<TextBlob> {
        let start = characters.start;
        let end = characters.end.min(self.num_characters);
        if start >= end {
            return None;
        }
        let device_scale = if device_scale.is_finite() && device_scale > 0.0 {
            device_scale
        } else {
            1.0
        };

        let mut pieces = Vec::new();
        let mut glyph_count = 0;
        for run in &self.runs {
            let run_start = run.start_index;
            let run_end = run_start + run.num_characters;
            if run.num_glyphs == 0 || run_end <= start || run_start >= end {
                continue;
            }
            let glyphs = whole_cluster_glyphs(
                run,
                start.max(run_start) - run_start,
                end.min(run_end) - run_start,
            )?;
            if glyphs.is_empty() {
                continue;
            }
            glyph_count += glyphs.len();
            pieces.push((run, glyphs));
        }
        if glyph_count == 0 || glyph_count != placements.len() {
            return None;
        }

        let mut builder = TextBlobBuilder::new();
        let mut fingerprint = crate::blob_fingerprint::BlobFingerprint::new();
        let mut placements = placements.iter();
        for (run, glyphs) in pieces {
            let (raster_policy, raster_font) =
                run_raster(run, raster_policy, device_scale, device_matrix);
            let font_size = run.font_data.sk_font().size();
            let (glyphs_out, positions_out) =
                builder.alloc_run_pos(raster_font.font(), glyphs.len(), None);
            glyphs_out.copy_from_slice(&run.glyphs[glyphs]);
            for (position, &(x, y)) in positions_out.iter_mut().zip(&mut placements) {
                let raster_x = raster_x(x, device_origin_x, raster_policy, font_size);
                *position = Point::new(raster_x * device_scale, y * device_scale);
            }
            fingerprint.run(raster_font.font(), glyphs_out, positions_out);
        }
        fingerprint.register(builder.make())
    }

    /// Find the glyph range within a run that covers a given character range.
    ///
    /// Uses the run's cluster data for precise mapping. Falls back to
    /// proportional mapping when cluster data is unavailable.
    ///
    /// When multiple glyphs share the same cluster value (combining marks,
    /// decompositions), they are grouped together. The character coverage
    /// of a cluster group is `[cluster_value, next_different_cluster_value)`.
    pub fn glyph_range_for_char_range(
        run: &ShapeResultRun,
        char_start: usize,
        char_end: usize,
    ) -> (usize, usize) {
        if run.num_characters == 0 {
            return (0, 0);
        }

        // Use cluster data for precise glyph-to-character mapping.
        // Group glyphs with the same cluster value together. The coverage
        // of a cluster group is [cluster_value, next_different_cluster_value).
        if !run.clusters.is_empty() {
            // Build sorted unique cluster values with their glyph indices.
            let mut glyph_by_cluster: Vec<(usize, usize)> = run
                .clusters
                .iter()
                .enumerate()
                .map(|(gi, &c)| (c, gi))
                .collect();
            glyph_by_cluster.sort_by_key(|(c, gi)| (*c, *gi));

            // Deduplicate cluster values to find distinct cluster boundaries.
            let mut unique_clusters: Vec<usize> =
                glyph_by_cluster.iter().map(|(c, _)| *c).collect();
            unique_clusters.dedup();

            let mut glyph_start = run.num_glyphs;
            let mut glyph_end = 0;
            for (_idx, &(cluster, gi)) in glyph_by_cluster.iter().enumerate() {
                // Find the next *different* cluster value.
                let unique_pos = unique_clusters.iter().position(|&c| c == cluster).unwrap();
                let next_cluster = if unique_pos + 1 < unique_clusters.len() {
                    unique_clusters[unique_pos + 1]
                } else {
                    run.num_characters
                };
                // Glyph covers characters [cluster, next_cluster).
                // Include if it overlaps with [char_start, char_end).
                if cluster < char_end && next_cluster > char_start {
                    glyph_start = glyph_start.min(gi);
                    glyph_end = glyph_end.max(gi + 1);
                }
            }
            if glyph_start >= glyph_end {
                return (0, 0);
            }
            return (glyph_start, glyph_end);
        }

        // For 1:1 mapping (common in Latin text):
        if run.num_glyphs == run.num_characters {
            let gs = char_start.min(run.num_glyphs);
            let ge = char_end.min(run.num_glyphs);
            return (gs, ge);
        }

        // For non-1:1 mapping without cluster data, use proportional mapping.
        // Use floor() for start and ceil() for end to guarantee at least one
        // glyph for any non-empty character range.
        let ratio = run.num_glyphs as f32 / run.num_characters as f32;
        let gs = (char_start as f32 * ratio).floor() as usize;
        let ge = (char_end as f32 * ratio).ceil() as usize;
        (gs.min(run.num_glyphs), ge.min(run.num_glyphs))
    }

    /// Apply justification by distributing extra width to space glyphs.
    ///
    /// Finds all space characters (U+0020) in the result and adds
    /// `extra_per_space` to their corresponding glyph advances, then
    /// shifts subsequent glyph positions so the total width is correct.
    /// The last `exclude_trailing` space characters are skipped so that
    /// trailing spaces (which hang in pre-wrap) are not expanded.
    ///
    /// Blink: `ShapeResult::ApplyExpansion`.
    pub fn apply_justification(
        &mut self,
        extra_per_space: f32,
        text: &str,
        exclude_trailing: usize,
    ) {
        if extra_per_space <= 0.0 || self.runs.is_empty() {
            return;
        }

        let chars: Vec<char> = text.chars().collect();

        // Pre-compute the set of character indices that are trailing spaces
        // (the last N spaces in LOGICAL order). This avoids depending on
        // glyph iteration order, which differs between LTR and RTL runs.
        let mut trailing_space_indices: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        if exclude_trailing > 0 {
            let mut remaining = exclude_trailing;
            for (i, &ch) in chars.iter().enumerate().rev() {
                if remaining == 0 {
                    break;
                }
                if ch == ' ' {
                    trailing_space_indices.insert(i);
                    remaining -= 1;
                }
            }
        }

        let extra_units = px_to_units(extra_per_space);
        for run in &mut self.runs {
            let run_start = run.start_index;
            for gi in 0..run.num_glyphs {
                // Map glyph to character index using cluster data.
                let char_idx = if !run.clusters.is_empty() {
                    run_start + run.clusters[gi]
                } else if run.num_glyphs == run.num_characters {
                    run_start + gi
                } else {
                    continue;
                };

                if char_idx < chars.len() && chars[char_idx] == ' ' {
                    if !trailing_space_indices.contains(&char_idx) {
                        run.add_advance_units(gi, extra_units);
                    }
                }
            }
        }

        self.width = Self::width_from_runs(&self.runs);

        // Rebuild character_data x_positions to reflect adjusted advances.
        if !self.character_data.is_empty() && !chars.is_empty() {
            self.rebuild_x_positions();
        }
    }

    /// Apply inter-character justification by distributing extra space
    /// between all character boundaries (not just spaces).
    ///
    /// `extra_per_gap` is added to each glyph's advance. For a run with
    /// N characters, there are N-1 internal gaps. Each glyph that starts
    /// a character gets `extra_per_gap` added except the last character
    /// in the entire result.
    ///
    /// Blink: `ShapeResult::ApplyExpansion` with inter-character mode.
    pub fn apply_inter_character_justification(&mut self, extra_per_gap: f32) {
        if extra_per_gap <= 0.0 || self.runs.is_empty() || self.num_characters <= 1 {
            return;
        }

        let extra_units = px_to_units(extra_per_gap);
        let total_chars = self.num_characters;
        // We need to expand gaps between every adjacent pair of characters
        // across the entire result. That's (total_chars - 1) gaps total.
        for run in &mut self.runs {
            let run_start = run.start_index;
            if !run.clusters.is_empty() {
                // With cluster data: determine each glyph's character coverage
                // using unique cluster boundaries. For a ligature covering N
                // characters, add extra_per_gap * (N - 1) to the first glyph
                // in the cluster group (if it's not covering the last character).
                // Skip duplicate-cluster glyphs (don't add extra spacing).
                let mut sorted_pairs: Vec<(usize, usize)> = run
                    .clusters
                    .iter()
                    .enumerate()
                    .map(|(gi, &c)| (c, gi))
                    .collect();
                sorted_pairs.sort_by_key(|(c, gi)| (*c, *gi));

                let mut unique_clusters: Vec<usize> =
                    sorted_pairs.iter().map(|(c, _)| *c).collect();
                unique_clusters.dedup();

                // Track which cluster groups we've already processed.
                let mut processed_clusters = std::collections::HashSet::new();
                for &(cluster, gi) in &sorted_pairs {
                    if processed_clusters.contains(&cluster) {
                        // Duplicate-cluster glyph — skip.
                        continue;
                    }
                    processed_clusters.insert(cluster);

                    let abs_cluster = run_start + cluster;
                    let unique_pos = unique_clusters.iter().position(|&c| c == cluster).unwrap();
                    let next_cluster = if unique_pos + 1 < unique_clusters.len() {
                        unique_clusters[unique_pos + 1]
                    } else {
                        run.num_characters
                    };
                    let chars_covered = next_cluster - cluster;
                    let abs_end = run_start + next_cluster;

                    // Count gaps: each character boundary within/after this
                    // cluster contributes a gap, except the very last character
                    // in the entire result.
                    let mut gaps = 0usize;
                    // Internal gaps within a ligature cluster.
                    if chars_covered > 1 {
                        gaps += chars_covered - 1;
                    }
                    // Boundary gap after this cluster (if not the last char overall).
                    if abs_end <= total_chars - 1 {
                        gaps += 1;
                    } else if abs_end > total_chars - 1 && abs_cluster < total_chars - 1 {
                        // Cluster ends at last char but starts before — count
                        // only the internal gaps up to the second-to-last char.
                        let chars_before_last = (total_chars - 1).saturating_sub(abs_cluster);
                        gaps = chars_before_last;
                    }

                    if gaps > 0 {
                        let gaps = i32::try_from(gaps).unwrap_or(i32::MAX);
                        run.add_advance_units(gi, extra_units.saturating_mul(gaps));
                    }
                }
            } else if run.num_glyphs == run.num_characters {
                // 1:1 mapping
                for gi in 0..run.num_glyphs {
                    let char_idx = run_start + gi;
                    if char_idx < total_chars - 1 {
                        run.add_advance_units(gi, extra_units);
                    }
                }
            } else {
                // Non-1:1 without clusters: distribute proportionally.
                // Add extra to all glyphs except last.
                let gaps_in_run = if run_start + run.num_characters >= total_chars {
                    run.num_characters.saturating_sub(1)
                } else {
                    run.num_characters
                };
                if gaps_in_run > 0 && run.num_glyphs > 0 {
                    let per_glyph = (extra_per_gap * gaps_in_run as f32) / run.num_glyphs as f32;
                    let per_glyph = px_to_units(per_glyph);
                    for gi in 0..run.num_glyphs {
                        run.add_advance_units(gi, per_glyph);
                    }
                }
            }
        }

        self.width = Self::width_from_runs(&self.runs);

        // Rebuild character_data x_positions.
        if !self.character_data.is_empty() {
            self.rebuild_x_positions();
        }
    }

    /// Compute the advance width for a specific character from the glyph runs.
    fn char_advance_for(&self, char_idx: usize) -> f32 {
        for run in &self.runs {
            let run_start = run.start_index;
            let run_end = run.start_index + run.num_characters;
            if char_idx >= run_start && char_idx < run_end {
                let local_idx = char_idx - run_start;
                if run.num_glyphs == run.num_characters {
                    // For RTL runs, glyphs are in visual order so glyph
                    // local_idx may map to a different character. Use cluster
                    // data when available to find the correct glyph.
                    if !run.clusters.is_empty() {
                        for gi in 0..run.num_glyphs {
                            if run.clusters[gi] == local_idx {
                                return run.advances[gi];
                            }
                        }
                    }
                    return run.advances[local_idx];
                } else {
                    // Non-1:1 mapping: use cluster data for precise advance.
                    // Issue 6 fix: distribute based on cluster boundaries
                    // rather than averaging uniformly.
                    if !run.clusters.is_empty() {
                        // Build unique cluster groups and sum advances of
                        // all glyphs sharing the same cluster value.
                        let mut glyph_by_cluster: Vec<(usize, usize)> = run
                            .clusters
                            .iter()
                            .enumerate()
                            .map(|(gi, &c)| (c, gi))
                            .collect();
                        glyph_by_cluster.sort_by_key(|(c, _)| *c);

                        let mut unique_clusters: Vec<usize> =
                            glyph_by_cluster.iter().map(|(c, _)| *c).collect();
                        unique_clusters.dedup();

                        for (uc_idx, &uc) in unique_clusters.iter().enumerate() {
                            let next_cluster = if uc_idx + 1 < unique_clusters.len() {
                                unique_clusters[uc_idx + 1]
                            } else {
                                run.num_characters
                            };
                            if local_idx >= uc && local_idx < next_cluster {
                                // Sum advances of all glyphs in this cluster group.
                                let cluster_advance: f32 = run
                                    .clusters
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, &c)| c == uc)
                                    .map(|(gi, _)| run.advances[gi])
                                    .sum();
                                let chars_in_cluster = next_cluster - uc;
                                return cluster_advance / chars_in_cluster as f32;
                            }
                        }
                    }
                    let total: f32 = run.advances.iter().sum();
                    return total / run.num_characters.max(1) as f32;
                }
            }
        }
        0.0
    }
}
impl std::fmt::Debug for ShapeResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShapeResult")
            .field("width", &self.width)
            .field("num_characters", &self.num_characters)
            .field("num_glyphs", &self.num_glyphs())
            .field("runs", &self.runs.len())
            .field("direction", &self.direction)
            .finish()
    }
}

impl std::fmt::Debug for ShapeResultRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShapeResultRun")
            .field("num_glyphs", &self.num_glyphs)
            .field("num_characters", &self.num_characters)
            .field("start_index", &self.start_index)
            .field("direction", &self.direction)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::chromium_lcd_raster_x;

    /// The same glyphs of the same font drawn the same way get the same
    /// typeface object in every frame, so a text blob of them keeps its
    /// fingerprint (RFC 0006 A1, A4). Other glyphs get their own typeface
    /// and leave the first one as it was.
    #[test]
    fn compatible_fonts_reuse_one_typeface_per_glyph_set() {
        use skia_safe::{Font, FontMgr};

        // A live font client, as an engine holds one: when the last one goes
        // (another test's), the cache is released.
        let _client = crate::font::FontCollection::system();
        let bytes = include_bytes!("../../fonts/DejaVuSans.ttf");
        let face = FontMgr::default().new_from_data(bytes, None).unwrap();
        let glyph = |c: char| face.unichar_to_glyph(c as i32);
        let down = [glyph('d'), glyph('o'), glyph('w'), glyph('n')];
        let up = [glyph('u'), glyph('p')];
        for policy in [
            super::TextRasterPolicy::ChromiumNativeControl,
            super::TextRasterPolicy::ChromiumEmbeddedDocument,
            super::TextRasterPolicy::ChromiumAliased,
        ] {
            let source = Font::from_typeface(&face, 13.0);
            let id = |glyphs: &[u16]| {
                super::fontations_compatible_font(&source, glyphs, policy)
                    .unwrap()
                    .typeface()
                    .unique_id()
            };
            let first = id(&down);
            assert_eq!(id(&down), first, "{policy:?}");
            assert_eq!(
                id(&[down[3], down[0], down[1], down[2]]),
                first,
                "{policy:?}"
            );
            let other = id(&up);
            assert_ne!(other, first, "{policy:?}");
            assert_eq!(id(&down), first, "{policy:?}");
            let font = super::fontations_compatible_font(&source, &down, policy).unwrap();
            for g in down {
                assert!(
                    font.get_path(g).is_some_and(|path| !path.is_empty()),
                    "{policy:?} {g}"
                );
            }
        }
    }

    #[test]
    fn aliased_ahem_is_grid_fitted_up_to_skias_atlas_limit() {
        use skia_safe::{Font, FontHinting, FontMgr};

        // Chromium 147 draws an aliased Ahem square one row taller than its
        // font size when that size is 3 mod 5 and the glyph fits Skia's
        // atlas, and exactly its font size once Skia draws it as a path.
        let bytes = include_bytes!("../../fonts/Ahem.ttf");
        let face = FontMgr::default().new_from_data(bytes, None).unwrap();
        let x = face.unichar_to_glyph('X' as i32);
        for (size, rows) in [(13.0, 14.0), (18.0, 19.0), (20.0, 20.0), (253.0, 254.0)] {
            let mut source = Font::from_typeface(&face, size);
            source.set_hinting(FontHinting::None);
            let fitted = super::fontations_compatible_font(
                &source,
                &[x],
                super::TextRasterPolicy::ChromiumAuthorAliased,
            )
            .unwrap();
            let bounds = fitted.get_path(x).unwrap().bounds().round();
            assert_eq!(bounds.height() as f32, rows, "Ahem at {size}px");
        }
        let mut subpixel = Font::from_typeface(&face, 16.0);
        subpixel.set_hinting(FontHinting::None);
        subpixel.set_subpixel(true);
        let fitted = super::fontations_compatible_font(
            &subpixel,
            &[x],
            super::TextRasterPolicy::ChromiumAuthorAliased,
        )
        .unwrap();
        assert!(fitted.is_subpixel(), "a subpixel source keeps its phases");
        let mut path_sized = Font::from_typeface(&face, 258.0);
        path_sized.set_hinting(FontHinting::None);
        assert!(super::fontations_compatible_font(
            &path_sized,
            &[x],
            super::TextRasterPolicy::ChromiumAuthorAliased,
        )
        .is_none());
    }

    #[test]
    fn fontations_keeps_the_resolved_variable_font_instance() {
        use skia_safe::font_arguments::{variation_position::Coordinate, VariationPosition};
        use skia_safe::{Font, FontArguments, FontMgr};

        // This independent WPT font defines the varied A as the upper-half
        // block and its default A as the lower-half block.
        let bytes = include_bytes!("../../tests/data/variabletest_box.ttf");
        let face = FontMgr::default().new_from_data(bytes, None).unwrap();
        let a = face.unichar_to_glyph('A' as i32);
        let upper = face.unichar_to_glyph('\u{2580}' as i32);
        let lower = face.unichar_to_glyph('\u{2584}' as i32);
        assert!(a != 0 && upper != 0 && lower != 0);
        let coordinates = [Coordinate {
            axis: u32::from_be_bytes(*b"UPWD").into(),
            value: 350.0,
        }];
        let varied_face = face
            .clone_with_arguments(&FontArguments::new().set_variation_design_position(
                VariationPosition {
                    coordinates: &coordinates,
                },
            ))
            .unwrap();
        for size in [20.0, 40.0, 64.0, 200.0] {
            let reference = Font::from_typeface(&face, size);
            let varied = Font::from_typeface(&varied_face, size);
            for policy in [
                super::TextRasterPolicy::ChromiumNativeControl,
                super::TextRasterPolicy::ChromiumEmbeddedDocument,
                super::TextRasterPolicy::ChromiumAuthorLcd,
                super::TextRasterPolicy::ChromiumAliased,
            ] {
                let expected =
                    super::fontations_compatible_font(&reference, &[a, upper, lower], policy)
                        .unwrap();
                let actual = super::fontations_compatible_font(&varied, &[a], policy).unwrap();
                let render_ink = |font: &Font, glyph| {
                    let dimension = size.ceil() as i32 + 8;
                    let mut surface =
                        skia_safe::surfaces::raster_n32_premul((dimension, dimension)).unwrap();
                    let canvas = surface.canvas();
                    canvas.clear(skia_safe::Color::WHITE);
                    canvas.translate((4.0, size + 4.0));
                    let mut paint = skia_safe::Paint::default();
                    paint
                        .set_color(skia_safe::Color::BLACK)
                        .set_anti_alias(true);
                    canvas.draw_path(&font.get_path(glyph).unwrap(), &paint);
                    surface
                        .image_snapshot()
                        .encode(None, skia_safe::EncodedImageFormat::PNG, None)
                        .unwrap()
                        .as_bytes()
                        .to_vec()
                };
                // Equal path bounds include degenerate contours and cannot prove
                // that the variation was applied. Compare the same glyph
                // before and after mutation; different characters can use
                // different automatic hinting styles.
                let upper_ink = render_ink(&expected, upper);
                let lower_ink = render_ink(&expected, lower);
                assert!(
                    upper_ink != lower_ink,
                    "independent reference glyphs must have different ink"
                );
                assert!(
                    render_ink(&actual, a) != render_ink(&expected, a),
                    "the resolved variable instance must reach outline painting: {size}, {policy:?}"
                );
            }
        }
    }

    #[test]
    fn chromium_lcd_phase_retains_only_the_24_to_25_sixty_fourths_cell() {
        let retained = chromium_lcd_raster_x(269.384_77, 10.0);
        assert!((retained - (269.0 + 1.0 / 3.0)).abs() < 0.000_01);
        assert_eq!(chromium_lcd_raster_x(269.390_625, 10.0), 269.390_625);
        assert_eq!(chromium_lcd_raster_x(269.374_97, 10.0), 269.374_97);
        assert_eq!(chromium_lcd_raster_x(269.384_77, 20.0), 269.384_77);
    }
}

//! FontPlatformData — wraps a resolved Skia typeface with cached metrics.
//!
//! Mirrors Blink's `FontPlatformData` (platform/fonts/font_platform_data.h).
//! Each instance owns an `SkTypeface`, a configured `SkFont`, and pre-computed
//! `FontMetrics` for the resolved size.

use div_geometry::{
    physical_font_size, RasterBackend, RasterConfiguration, TextEdging, TextHinting,
    TextRasterConfiguration,
};
use skia_safe::{
    font_style::Slant as SkSlant, Font as SkFont, FontHinting, FontMetrics as SkFontMetrics,
    FontStyle as SkFontStyle, GlyphId, Rect, Typeface,
};

use super::collection::FontCacheLifetime;
use super::metrics::FontMetrics;
use super::render_settings::AppliedPlatformFontSettings;
use super::source::FontSelectionSource;
use super::{FontFeatureDefault, FontMetricOverrides};

/// Glyph rasterizer behind Chromium's typefaces on the build target.
///
/// Blink's `WebFontTypefaceFactory` instantiates conventional web fonts with
/// Fontations on Linux and with DirectWrite (`DefaultFontMgr()->makeFromData`)
/// on Windows; system faces use FreeType and DirectWrite respectively. Paint
/// replays that reproduce a coverage row of the Linux FreeType/Fontations
/// aliased masks do not apply to DirectWrite masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphRasterizer {
    FreeTypeOrFontations,
    DirectWrite,
}

impl GlyphRasterizer {
    /// The rasterizer the target platform's Chromium uses.
    pub const fn platform() -> Self {
        if cfg!(windows) {
            Self::DirectWrite
        } else {
            Self::FreeTypeOrFontations
        }
    }
}

/// Face-specific values resolved by `FontCollection` before a platform font
/// instance is constructed.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResolvedFontConfiguration {
    pub allow_synthetic_weight: bool,
    pub allow_synthetic_style: bool,
    pub feature_defaults: Vec<FontFeatureDefault>,
    pub metric_overrides: FontMetricOverrides,
}

/// Resolved platform font data — Skia typeface + font + cached metrics.
///
/// Blink: `FontPlatformData` in `platform/fonts/font_platform_data.h`.
/// Created by `FontCache` when resolving a `FontDescription` to a typeface.
pub struct FontPlatformData {
    typeface: Typeface,
    sk_font: SkFont,
    shaping_font: SkFont,
    size: f32,
    metrics: FontMetrics,
    vertical_metrics: Option<VerticalMetrics>,
    synthetic_bold: bool,
    /// Oblique angle in degrees for synthetic oblique synthesis.
    /// 0.0 for normal/italic styles. CSS default oblique is 14°.
    synthetic_oblique_angle: f32,
    feature_defaults: Vec<FontFeatureDefault>,
    source: FontSelectionSource,
    applied_font_settings: AppliedPlatformFontSettings,
    // Resolved font data can outlive the collection that selected it. Keep the
    // strike cache lifetime active until these owned font objects are released.
    _cache_lifetime: FontCacheLifetime,
}

/// OpenType `vhea`/`vmtx` data retained with a resolved face.
///
/// Skia exposes horizontal glyph placement but does not surface the vertical
/// origin and advance used by CSS Writing Modes. Keeping this face-level table
/// avoids reconstructing vertical metrics from horizontal ascent heuristics.
struct VerticalMetrics {
    advances: Vec<u16>,
    top_side_bearings: Vec<i16>,
    units_per_em: f32,
}

impl VerticalMetrics {
    fn from_typeface(typeface: &Typeface) -> Option<Self> {
        const VHEA: u32 = u32::from_be_bytes(*b"vhea");
        const VMTX: u32 = u32::from_be_bytes(*b"vmtx");

        let vhea = typeface.copy_table_data(VHEA)?;
        let vhea = vhea.as_bytes();
        let number_of_long_metrics = read_u16(vhea, 34)? as usize;
        let glyph_count = typeface.count_glyphs();
        if number_of_long_metrics == 0 || number_of_long_metrics > glyph_count {
            return None;
        }

        let vmtx = typeface.copy_table_data(VMTX)?;
        let vmtx = vmtx.as_bytes();
        let required = number_of_long_metrics.checked_mul(4)?.checked_add(
            glyph_count
                .checked_sub(number_of_long_metrics)?
                .checked_mul(2)?,
        )?;
        if vmtx.len() < required {
            return None;
        }

        let mut advances = Vec::with_capacity(glyph_count);
        let mut top_side_bearings = Vec::with_capacity(glyph_count);
        for glyph in 0..glyph_count {
            if glyph < number_of_long_metrics {
                advances.push(read_u16(vmtx, glyph * 4)?);
                top_side_bearings.push(read_i16(vmtx, glyph * 4 + 2)?);
            } else {
                advances.push(*advances.last()?);
                let offset = number_of_long_metrics * 4 + (glyph - number_of_long_metrics) * 2;
                top_side_bearings.push(read_i16(vmtx, offset)?);
            }
        }

        Some(Self {
            advances,
            top_side_bearings,
            units_per_em: typeface.units_per_em()? as f32,
        })
    }
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes([
        *data.get(offset)?,
        *data.get(offset + 1)?,
    ]))
}

fn read_i16(data: &[u8], offset: usize) -> Option<i16> {
    read_u16(data, offset).map(|value| value as i16)
}

/// Blink's Linux subpixel-positioning borrow in
/// `FontMetrics::AscentDescentWithHacks`: after rounding, a descent that
/// rounded down takes one pixel from the ascent. The unrounded values move by
/// the same pixel, so their rounding gives Blink's integer metrics and their
/// sum is unchanged.
fn linux_subpixel_ascent_borrow(ascent: f32, descent: f32) -> Option<(f32, f32)> {
    (descent.round() < descent && ascent.round() >= 1.0).then(|| (ascent - 1.0, descent + 1.0))
}

fn resolve_hinting(
    requested_hinting: TextHinting,
    requested_edging: TextEdging,
    family_name: &str,
    size: f32,
    device_scale_factor: f64,
) -> FontHinting {
    let is_ahem = family_name.eq_ignore_ascii_case("Ahem");
    let computed_size = size / device_scale_factor as f32;
    // The unit-scale 20px proportional strike is light-fitted by the pinned
    // Chromium font profile. Its unhinted outline moves the first ink row,
    // while a 20px physical strike reached from a fractional device scale
    // follows the unfitted policy.
    let unit_scale_20px_strike =
        (device_scale_factor - 1.0).abs() <= f64::EPSILON && (computed_size - 20.0).abs() <= 1.0e-4;
    match requested_hinting {
        // Chromium's Fontconfig `hinting=false` path still grid-fits the
        // aliased 8px Ahem face. Skia's direct API needs slight hinting to
        // reproduce those glyph bounds, while larger Ahem sizes remain truly
        // unhinted. Select by face and computed size, not by test identity.
        TextHinting::None if requested_edging == TextEdging::Alias && is_ahem && size <= 8.0 => {
            FontHinting::Slight
        }
        // Chromium also grid-fits glyphs supplied by a fallback face (for
        // example arrows absent from Ahem) before applying the same aliased
        // coverage threshold.
        TextHinting::None if requested_edging == TextEdging::Alias && !is_ahem => {
            FontHinting::Slight
        }
        TextHinting::None => FontHinting::None,
        // Chromium asks Fontconfig for render parameters for every resolved
        // family and physical strike. The pinned proportional Sans/Serif
        // faces are generally returned without outline fitting, while the
        // exact 16px and 24px strikes remain lightly fitted. The pinned
        // monospace face keeps light fitting at every strike. Preserve those
        // family/strike distinctions instead of applying one global SkFont
        // hinting mode to all document-owned fonts.
        TextHinting::Slight
            if requested_edging == TextEdging::SubpixelAntiAlias
                && (family_name.eq_ignore_ascii_case("DejaVu Sans")
                    || family_name.eq_ignore_ascii_case("DejaVu Serif"))
                && (computed_size >= 16.0 || device_scale_factor > 1.0)
                && (size - 16.0).abs() > 1.0e-4
                && (size - 24.0).abs() > 1.0e-4
                && !unit_scale_20px_strike =>
        {
            FontHinting::None
        }
        // At a fractional physical Ahem strike, Skia's light-fitting drops
        // the trailing coverage cell that Chromium keeps. Integral strikes
        // retain light fitting; removing it there regresses exact glyphs.
        TextHinting::Slight
            if requested_edging == TextEdging::SubpixelAntiAlias
                && is_ahem
                && (size - size.round()).abs() > 1.0e-4 =>
        {
            FontHinting::None
        }
        TextHinting::Slight => FontHinting::Slight,
        TextHinting::Normal => FontHinting::Normal,
        TextHinting::Full => FontHinting::Full,
    }
}

impl FontPlatformData {
    /// Create platform data from a resolved Skia typeface and size.
    ///
    /// Configures the `SkFont` with subpixel positioning and slight hinting
    /// (matching Blink's default Linux/ChromeOS configuration), then extracts
    /// and caches all typographic metrics.
    pub fn new(typeface: Typeface, size: f32) -> Self {
        Self::with_oblique_angle(typeface, size, 0.0)
    }

    /// Create platform data with a specific oblique angle for synthetic oblique.
    ///
    /// The angle is stored and can be retrieved via `synthetic_oblique_angle()`
    /// for applying a skew transform during text painting.
    pub fn with_oblique_angle(typeface: Typeface, size: f32, oblique_angle: f32) -> Self {
        let requested_weight = typeface.font_style().weight();
        Self::with_synthetic_styles(typeface, size, oblique_angle, requested_weight)
    }

    /// Create platform data while retaining the requested weight so a family
    /// without a bold face can synthesize the CSS-selected weight.
    pub fn with_synthetic_styles(
        typeface: Typeface,
        size: f32,
        oblique_angle: f32,
        requested_weight: skia_safe::font_style::Weight,
    ) -> Self {
        Self::with_synthetic_styles_and_native_metrics(
            typeface,
            size,
            oblique_angle,
            requested_weight,
            false,
            false,
            false,
        )
    }

    /// Create platform data with an optional native-control raster policy.
    /// Native widget labels are rendered by Chromium's platform theme and do
    /// not inherit the alias/no-hint profile used for deterministic author
    /// text in pixel comparisons.
    pub fn with_synthetic_styles_and_native_metrics(
        typeface: Typeface,
        size: f32,
        oblique_angle: f32,
        requested_weight: skia_safe::font_style::Weight,
        native_control_text: bool,
        embedded_document_text: bool,
        native_button_text_metrics: bool,
    ) -> Self {
        Self::with_resolved_configuration(
            typeface,
            size,
            oblique_angle,
            requested_weight,
            native_control_text,
            embedded_document_text,
            native_button_text_metrics,
            RasterConfiguration::default(),
            1.0,
            ResolvedFontConfiguration {
                allow_synthetic_weight: true,
                allow_synthetic_style: true,
                ..ResolvedFontConfiguration::default()
            },
        )
    }

    pub(crate) fn with_resolved_configuration(
        typeface: Typeface,
        size: f32,
        oblique_angle: f32,
        requested_weight: skia_safe::font_style::Weight,
        native_control_text: bool,
        embedded_document_text: bool,
        native_button_text_metrics: bool,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
        configuration: ResolvedFontConfiguration,
    ) -> Self {
        Self::with_source_configuration(
            typeface,
            size,
            oblique_angle,
            requested_weight,
            native_control_text,
            embedded_document_text,
            native_button_text_metrics,
            raster_configuration,
            device_scale_factor,
            configuration,
            FontSelectionSource::external(),
        )
    }

    pub(crate) fn with_source_configuration(
        typeface: Typeface,
        size: f32,
        mut oblique_angle: f32,
        requested_weight: skia_safe::font_style::Weight,
        native_control_text: bool,
        embedded_document_text: bool,
        native_button_text_metrics: bool,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
        configuration: ResolvedFontConfiguration,
        source: FontSelectionSource,
    ) -> Self {
        // The display's device pixels per CSS pixel, whether the size is in
        // CSS pixels or already in device pixels (RFC 0011).
        let display_scale = device_scale_factor * raster_configuration.display_scale();
        let source = source.with_external_typeface(&typeface);
        let cache_lifetime = FontCacheLifetime::new();
        // Font matching may return a regular face when a family has no bold
        // member (Ahem is the canonical example). CSS font synthesis requires
        // a synthetic bold face in that case; SkFont does not infer it from
        // the requested FontStyle after typeface matching.
        let synthetic_bold = configuration.allow_synthetic_weight
            && requested_weight >= skia_safe::font_style::Weight::SEMI_BOLD
            && typeface.font_style().weight() < skia_safe::font_style::Weight::SEMI_BOLD;
        if !configuration.allow_synthetic_style {
            oblique_angle = 0.0;
        }
        let mut sk_font = SkFont::from_typeface(&typeface, size);
        sk_font.set_embolden(synthetic_bold);
        let family_name = typeface.family_name();
        let deterministic_aliased_face = [
            "Ahem",
            "Droid Sans Fallback",
            "Noto Sans Devanagari",
            "Noto Color Emoji",
            "DejaVu Sans",
        ]
        .iter()
        .any(|family| family_name.eq_ignore_ascii_case(family));
        // The comparison Fontconfig profile disables antialiasing only for
        // its explicitly pinned deterministic faces.  A CSS family outside
        // that set (for example the monospace face used by ::first-line)
        // still receives Chromium's ordinary LCD/subpixel raster policy.
        let escapes_aliased_profile = !native_control_text
            && !embedded_document_text
            && raster_configuration.author_text.edging == TextEdging::Alias
            && !deterministic_aliased_face;
        let chromium_backend = matches!(
            raster_configuration.backend,
            RasterBackend::ChromiumLinux | RasterBackend::GaneshGl
        );
        // Windows Blink builds every SkFont in `FontPlatformData::CreateSkFont`
        // from one process-wide render style: it never applies a per-face or
        // per-control Fontconfig answer, never sets hinting (SkFont's default
        // stays) and links subpixel positioning to antialiasing.
        let windows_chromium =
            chromium_backend && GlyphRasterizer::platform() == GlyphRasterizer::DirectWrite;
        let settings = if windows_chromium {
            raster_configuration.author_text
        } else if native_control_text {
            raster_configuration.native_text
        } else if embedded_document_text {
            raster_configuration.embedded_text
        } else if escapes_aliased_profile {
            TextRasterConfiguration::chromium_lcd()
        } else {
            raster_configuration.author_text
        };
        let subpixel = if windows_chromium {
            settings.edging != TextEdging::Alias
        } else {
            settings.subpixel_positioning
        } && !native_button_text_metrics;
        sk_font.set_subpixel(subpixel);
        let hinting = if windows_chromium {
            FontHinting::Normal
        } else {
            resolve_hinting(
                settings.hinting,
                settings.edging,
                family_name.as_str(),
                physical_font_size(size, device_scale_factor),
                display_scale,
            )
        };
        sk_font.set_hinting(hinting);
        sk_font.set_linear_metrics(subpixel && !windows_chromium);
        sk_font.set_embedded_bitmaps(true);
        match settings.edging {
            TextEdging::Alias => {
                sk_font.set_edging(skia_safe::font::Edging::Alias);
            }
            TextEdging::SubpixelAntiAlias => {
                sk_font.set_edging(skia_safe::font::Edging::SubpixelAntiAlias);
            }
            TextEdging::AntiAlias => {
                sk_font.set_edging(skia_safe::font::Edging::AntiAlias);
            }
        }
        sk_font.set_force_auto_hinting(settings.force_autohint);

        // Apply synthetic oblique via skew if angle is non-zero.
        if oblique_angle != 0.0 {
            sk_font.set_skew_x(-oblique_angle.to_radians().tan());
        }

        // Blink's WebFontRenderStyle::ApplyToSkFont force-enables subpixel
        // metrics outside web-test mode unless the resolved hinting is Full.
        // Its linear-metrics flag still follows the requested positioning
        // preference. Keep that metric font separate from the application's
        // explicit raster positioning policy: changing advances must not
        // silently change the owned font used to build paint strikes.
        // Windows Blink shapes with the same `CreateSkFont` font it paints.
        //
        // Linux Chromium resolves full hinting whenever Fontconfig disables
        // antialiasing (`ui/gfx/font_render_params_linux.cc`), so aliased
        // text is never force-positioned at subpixels and its HarfBuzz
        // advances round to whole pixels (`SkFontGetGlyphWidthForHarfBuzz`).
        // The raster hinting of the paint strike stays as configured.
        let mut shaping_font = sk_font.clone();
        if chromium_backend && !windows_chromium {
            let chromium_full_hinting =
                hinting == FontHinting::Full || settings.edging == TextEdging::Alias;
            shaping_font.set_subpixel(!chromium_full_hinting || subpixel);
            shaping_font.set_linear_metrics(subpixel);
        }

        let (_, sk_metrics) = sk_font.metrics();
        let mut metrics = Self::convert_metrics(&sk_metrics, &typeface, &sk_font);
        if let Some(value) = configuration.metric_overrides.ascent {
            metrics.ascent = value * size;
        }
        if let Some(value) = configuration.metric_overrides.descent {
            metrics.descent = value * size;
        }
        if let Some(value) = configuration.metric_overrides.line_gap {
            metrics.line_gap = value * size;
        }
        // Windows Blink keeps `FontMetrics::AscentDescentWithHacks`' rounded
        // ascent and descent for layout (its fractional path serves canvas
        // text only). DirectWrite's unrounded GDI-compatible values, such as
        // Ahem's 13.008 at 16px, would otherwise move text fragment edges.
        if windows_chromium {
            // Layout applies Blink's integer metric rounding (`int_ascent`,
            // the central split, half-leading) to linear design-unit metrics,
            // as FreeType reports them on Linux. DirectWrite's default
            // GDI-compatible metrics are already grid-fitted (16px Ahem:
            // 13.008, 12px: 9.996), so rounding them again moves fragment
            // edges by up to half a device pixel at fractional scales.
            let mut linear = sk_font.clone();
            linear.set_linear_metrics(true);
            let (_, linear_metrics) = linear.metrics();
            if configuration.metric_overrides.ascent.is_none() {
                metrics.ascent = -linear_metrics.ascent;
            }
            if configuration.metric_overrides.descent.is_none() {
                metrics.descent = linear_metrics.descent;
            }
        }
        // Linux Chromium turns on subpixel positioning above a device scale
        // of 1, and then requests no hinting (`gfx::GetFontRenderParams`).
        // Blink's `FontMetrics::AscentDescentWithHacks` reads that same render
        // style: when the descent rounded down, it moves one pixel from the
        // ascent to the descent. That raises the baseline by one CSS pixel
        // and keeps the content area. Fontconfig disables subpixel
        // positioning for aliased text, including a pinned deterministic
        // face drawn as control text (a `::scroll-button` label in Ahem):
        // Chromium asks Fontconfig per face, not per control.
        // A face of an `@font-face` rule keeps its ascent, `local()` ones
        // included (`web-font-baseline-v1`).
        let css_face = source
            .application_face()
            .is_some_and(|face| face.is_css_face());
        let fontconfig_aliased_face = raster_configuration.author_text.edging == TextEdging::Alias
            && deterministic_aliased_face;
        if chromium_backend
            && !windows_chromium
            && display_scale > 1.0
            && settings.edging != TextEdging::Alias
            && !fontconfig_aliased_face
            && !css_face
        {
            if let Some((ascent, descent)) =
                linux_subpixel_ascent_borrow(metrics.ascent, metrics.descent)
            {
                metrics.ascent = ascent;
                metrics.descent = descent;
                sk_font.set_hinting(FontHinting::None);
                shaping_font.set_hinting(FontHinting::None);
            }
        }
        // Skia measures a font of size zero as if it had some size.
        if size <= 0.0 {
            metrics = FontMetrics {
                ascent: 0.0,
                descent: 0.0,
                line_gap: 0.0,
                line_spacing: 0.0,
                x_height: 0.0,
                cap_height: 0.0,
                zero_width: 0.0,
                underline_offset: 0.0,
                underline_thickness: 0.0,
                strikeout_position: 0.0,
                strikeout_thickness: 0.0,
                overline_offset: 0.0,
                units_per_em: metrics.units_per_em,
            };
        }
        metrics.line_spacing = metrics.ascent + metrics.descent + metrics.line_gap;
        let vertical_metrics = VerticalMetrics::from_typeface(&typeface);
        let applied_font_settings = AppliedPlatformFontSettings::capture(
            &sk_font,
            &shaping_font,
            raster_configuration,
            settings,
            device_scale_factor,
            native_control_text,
            embedded_document_text,
            native_button_text_metrics,
        );

        Self {
            typeface,
            sk_font,
            shaping_font,
            size,
            metrics,
            vertical_metrics,
            synthetic_bold,
            synthetic_oblique_angle: oblique_angle,
            feature_defaults: configuration.feature_defaults,
            source,
            applied_font_settings,
            _cache_lifetime: cache_lifetime,
        }
    }

    /// The underlying Skia typeface.
    #[inline]
    pub fn typeface(&self) -> &Typeface {
        &self.typeface
    }

    /// The configured Skia font (typeface + size + hinting settings).
    #[inline]
    pub fn sk_font(&self) -> &SkFont {
        &self.sk_font
    }

    /// Borrow immutable selection facts without querying or retaining a registry.
    pub fn source_info(&self) -> &FontSelectionSource {
        &self.source
    }

    /// Borrow actual owned source/shaping settings before final device/scaler setup.
    /// Reading this snapshot performs no selection, allocation, or platform query.
    pub fn applied_font_settings(&self) -> &AppliedPlatformFontSettings {
        &self.applied_font_settings
    }

    /// Resolved font for shared shaping metrics, independent of paint strikes.
    #[inline]
    pub(crate) fn shaping_font(&self) -> &SkFont {
        &self.shaping_font
    }

    /// The resolved font size in CSS pixels.
    #[inline]
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Pre-computed typographic metrics.
    #[inline]
    pub fn metrics(&self) -> &FontMetrics {
        &self.metrics
    }

    /// Reference advance for native `ch` declarations. This query follows
    /// Blink's ZeroInlineSize without changing shaped glyph advances.
    pub(crate) fn zero_inline_size(&self, orientation: div_style::FontOrientation) -> f32 {
        let upright = orientation == div_style::FontOrientation::VerticalUpright;
        let glyph = self.sk_font.unichar_to_glyph('0' as i32);
        if glyph == 0 {
            return self.size * if upright { 1.0 } else { 0.5 };
        }
        if upright {
            return self
                .vertical_metrics
                .as_ref()
                .and_then(|metrics| {
                    metrics
                        .advances
                        .get(glyph as usize)
                        .map(|advance| *advance as f32 * self.size / metrics.units_per_em)
                })
                .unwrap_or_else(|| self.metrics.int_ascent() + self.metrics.int_descent());
        }
        if self.sk_font.is_subpixel() {
            self.metrics.zero_width
        } else {
            self.metrics.zero_width.round()
        }
    }

    /// OpenType vertical advance for a glyph, falling back to one em for a
    /// face without `vhea`/`vmtx` data.
    pub fn vertical_advance(&self, glyph: GlyphId) -> f32 {
        self.vertical_metrics
            .as_ref()
            .and_then(|metrics| {
                metrics
                    .advances
                    .get(glyph as usize)
                    .map(|advance| (*advance, metrics.units_per_em))
            })
            .map(|(advance, units_per_em)| advance as f32 * self.size / units_per_em)
            .unwrap_or(self.size)
    }

    /// Baseline Y relative to a glyph's vertical advance cell.
    ///
    /// OpenType defines the vertical origin as glyph `yMax` plus the `vmtx`
    /// top-side-bearing. Skia bounds use a downward-positive device axis, so
    /// `-bounds.top` is the scaled `yMax` contribution.
    pub fn vertical_origin_y(&self, glyph: GlyphId) -> f32 {
        let Some(metrics) = &self.vertical_metrics else {
            return self.metrics.ascent;
        };
        let Some(top_side_bearing) = metrics.top_side_bearings.get(glyph as usize) else {
            return self.metrics.ascent;
        };
        let mut bounds = [Rect::default()];
        self.sk_font.get_bounds(&[glyph], &mut bounds, None);
        -bounds[0].top + *top_side_bearing as f32 * self.size / metrics.units_per_em
    }

    /// Whether CSS requested a bold weight that the selected family lacked.
    #[inline]
    pub fn is_synthetic_bold(&self) -> bool {
        self.synthetic_bold
    }

    /// The oblique angle in degrees used for synthetic oblique.
    /// Returns 0.0 for normal and italic styles.
    #[inline]
    pub fn synthetic_oblique_angle(&self) -> f32 {
        self.synthetic_oblique_angle
    }

    /// Defaults supplied by the selected application face. CSS declarations
    /// are appended after these values so author settings win by tag.
    pub fn feature_defaults(&self) -> &[FontFeatureDefault] {
        &self.feature_defaults
    }

    /// Convert Skia's `SkFontMetrics` to our `FontMetrics`.
    ///
    /// Key corrections:
    /// - Skia's ascent is NEGATIVE (distance above baseline as negative Y).
    ///   We store it as POSITIVE.
    /// - underline/strikeout values use Optional accessors in skia-safe.
    fn convert_metrics(sk: &SkFontMetrics, typeface: &Typeface, sk_font: &SkFont) -> FontMetrics {
        let ascent = -sk.ascent; // Make positive
        let descent = sk.descent; // Already positive in Skia
        let line_gap = sk.leading;

        // Measure '0' width for CSS `ch` unit
        let zero_width = {
            let (w, _) = sk_font.measure_str("0", None);
            w
        };

        // Units per em from the font's head table
        let units_per_em = typeface.units_per_em().map(|u| u as u16).unwrap_or(1000);

        FontMetrics {
            ascent,
            descent,
            line_gap,
            line_spacing: ascent + descent + line_gap,
            x_height: sk.x_height,
            cap_height: sk.cap_height,
            zero_width,
            underline_offset: sk.underline_position().unwrap_or(ascent * 0.125),
            underline_thickness: sk.underline_thickness().unwrap_or(ascent * 0.05),
            strikeout_position: sk.strikeout_position().unwrap_or(ascent * 0.35),
            strikeout_thickness: sk.strikeout_thickness().unwrap_or(ascent * 0.05),
            overline_offset: ascent,
            units_per_em,
        }
    }

    /// Convert our `FontStyleEnum` + weight + stretch to Skia's `SkFontStyle`.
    pub fn to_sk_font_style(
        weight: f32,
        stretch: f32,
        style: &div_style::FontStyleEnum,
    ) -> SkFontStyle {
        let sk_weight = weight as i32;
        let sk_width = Self::stretch_to_sk_width(stretch);
        let sk_slant = match style {
            div_style::FontStyleEnum::Normal => SkSlant::Upright,
            div_style::FontStyleEnum::Italic => SkSlant::Italic,
            div_style::FontStyleEnum::Oblique(_) => SkSlant::Oblique,
        };
        SkFontStyle::new(
            skia_safe::font_style::Weight::from(sk_weight),
            skia_safe::font_style::Width::from(sk_width),
            sk_slant,
        )
    }

    /// Convert CSS `font-stretch` percentage to Skia's width scale (1–9).
    /// Mapping based on CSS Fonts spec § 3.3.
    fn stretch_to_sk_width(stretch: f32) -> i32 {
        match stretch.round() as i32 {
            ..=62 => 1,     // UltraCondensed (50%)
            63..=74 => 2,   // ExtraCondensed (62.5%)
            75..=86 => 3,   // Condensed (75%)
            87..=93 => 4,   // SemiCondensed (87.5%)
            94..=106 => 5,  // Normal (100%)
            107..=118 => 6, // SemiExpanded (112.5%)
            119..=137 => 7, // Expanded (125%)
            138..=174 => 8, // ExtraExpanded (150%)
            _ => 9,         // UltraExpanded (200%)
        }
    }
}

impl std::fmt::Debug for FontPlatformData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontPlatformData")
            .field("size", &self.size)
            .field("metrics", &self.metrics)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_metric_subpixel_force_is_separate_from_raster_and_linear_flags() {
        let face = skia_safe::FontMgr::default()
            .new_from_data(include_bytes!("../../fonts/Ahem.ttf"), None)
            .unwrap();
        for backend in [
            RasterBackend::ChromiumLinux,
            RasterBackend::GaneshGl,
            RasterBackend::Skia,
        ] {
            for hinting in [TextHinting::None, TextHinting::Normal, TextHinting::Full] {
                for requested_subpixel in [false, true] {
                    let mut configuration =
                        RasterConfiguration::deterministic_aliased(requested_subpixel);
                    configuration.backend = backend;
                    configuration.author_text.hinting = hinting;
                    let data = FontPlatformData::with_resolved_configuration(
                        face.clone(),
                        16.0,
                        0.0,
                        skia_safe::font_style::Weight::NORMAL,
                        false,
                        false,
                        false,
                        configuration,
                        1.0,
                        ResolvedFontConfiguration::default(),
                    );
                    if backend != RasterBackend::Skia
                        && GlyphRasterizer::platform() == GlyphRasterizer::DirectWrite
                    {
                        // Windows Blink: aliased text never positions at
                        // subpixels, keeps SkFont's default hinting and
                        // shapes with the font it paints.
                        assert!(!data.sk_font().is_subpixel());
                        assert!(!data.sk_font().is_linear_metrics());
                        assert_eq!(data.sk_font().hinting(), FontHinting::Normal);
                        assert!(!data.shaping_font().is_subpixel());
                        assert!(!data.shaping_font().is_linear_metrics());
                        continue;
                    }
                    assert_eq!(data.sk_font().is_subpixel(), requested_subpixel);
                    assert_eq!(data.sk_font().is_linear_metrics(), requested_subpixel);
                    assert_eq!(data.shaping_font().is_linear_metrics(), requested_subpixel);
                    // Aliased Linux Chromium text resolves full hinting, so its
                    // shaping font is never force-positioned at subpixels.
                    let force = backend != RasterBackend::Skia
                        && hinting != TextHinting::Full
                        && configuration.author_text.edging != TextEdging::Alias;
                    assert_eq!(
                        data.shaping_font().is_subpixel(),
                        force || requested_subpixel
                    );
                    assert_eq!(data.shaping_font().hinting(), data.sk_font().hinting());
                    assert_eq!(data.shaping_font().edging(), data.sk_font().edging());
                }
            }
        }
    }

    #[test]
    fn windows_chromium_text_follows_one_process_wide_render_style() {
        if GlyphRasterizer::platform() != GlyphRasterizer::DirectWrite {
            return;
        }
        let face = skia_safe::FontMgr::default()
            .new_from_data(include_bytes!("../../fonts/Ahem.ttf"), None)
            .unwrap();
        let build = |configuration: RasterConfiguration, native_control: bool| {
            FontPlatformData::with_resolved_configuration(
                face.clone(),
                18.72,
                0.0,
                skia_safe::font_style::Weight::NORMAL,
                native_control,
                false,
                false,
                configuration,
                1.0,
                ResolvedFontConfiguration::default(),
            )
        };
        // The aliased comparison profile reaches native-control text too,
        // and aliased advances are whole pixels as in Blink's HarfBuzz
        // callbacks for a non-subpixel SkFont.
        for native_control in [false, true] {
            let aliased = build(
                RasterConfiguration::deterministic_aliased(true),
                native_control,
            );
            assert_eq!(aliased.sk_font().edging(), skia_safe::font::Edging::Alias);
            assert!(!aliased.shaping_font().is_subpixel());
        }
        let lcd = build(RasterConfiguration::chromium_linux_lcd(), false);
        assert_eq!(
            lcd.sk_font().edging(),
            skia_safe::font::Edging::SubpixelAntiAlias
        );
        assert!(lcd.sk_font().is_subpixel() && lcd.shaping_font().is_subpixel());
        assert!(!lcd.sk_font().is_linear_metrics());
        assert_eq!(lcd.sk_font().hinting(), FontHinting::Normal);
        // Layout receives linear metrics, as on Linux, not DirectWrite's
        // grid-fitted 13.008 and 3.008 for 16px Ahem.
        let linear = FontPlatformData::with_resolved_configuration(
            face.clone(),
            16.0,
            0.0,
            skia_safe::font_style::Weight::NORMAL,
            false,
            false,
            false,
            RasterConfiguration::deterministic_aliased(false),
            1.25,
            ResolvedFontConfiguration::default(),
        );
        assert!((linear.metrics().ascent - 12.8).abs() < 1.0e-4);
        assert!((linear.metrics().descent - 3.2).abs() < 1.0e-4);
        // The plain Skia backend keeps the application's requested policy.
        let skia = build(RasterConfiguration::default(), false);
        assert_eq!(skia.sk_font().hinting(), FontHinting::Slight);
        assert!(skia.sk_font().is_subpixel());
    }

    #[test]
    fn linux_subpixel_borrow_moves_a_pixel_only_when_descent_rounds_down() {
        // DejaVu Sans Mono at 10px: 9.28 and 2.36 round to 9 and 2, then
        // borrow to 8 and 3, as Chrome 147 paints at 2x.
        let (ascent, descent) = linux_subpixel_ascent_borrow(9.28, 2.36).unwrap();
        assert_eq!((ascent.round(), descent.round()), (8.0, 3.0));
        assert!((ascent + descent - 11.64).abs() < 1.0e-4);
        // At 13px the descent 3.07 also rounds down.
        let (ascent, descent) = linux_subpixel_ascent_borrow(12.06, 3.07).unwrap();
        assert_eq!((ascent.round(), descent.round()), (11.0, 4.0));
        // At 11px, 12px and 16px it rounds up, so nothing moves.
        assert_eq!(linux_subpixel_ascent_borrow(10.21, 2.59), None);
        assert_eq!(linux_subpixel_ascent_borrow(11.14, 2.83), None);
        assert_eq!(linux_subpixel_ascent_borrow(14.85, 3.78), None);
        // Integral metrics, such as Ahem at 10px, never borrow.
        assert_eq!(linux_subpixel_ascent_borrow(8.0, 2.0), None);
        // Blink needs a rounded ascent of at least 1 to borrow from.
        assert_eq!(linux_subpixel_ascent_borrow(0.4, 0.3), None);
    }

    #[test]
    fn linux_subpixel_borrow_skips_faces_fontconfig_aliases() {
        if GlyphRasterizer::platform() == GlyphRasterizer::DirectWrite {
            return;
        }
        let face = skia_safe::FontMgr::default()
            .new_from_data(include_bytes!("../../fonts/Ahem.ttf"), None)
            .unwrap();
        let build = |configuration: RasterConfiguration, native_control: bool| {
            FontPlatformData::with_resolved_configuration(
                face.clone(),
                16.0,
                0.0,
                skia_safe::font_style::Weight::NORMAL,
                native_control,
                false,
                false,
                configuration,
                2.0,
                ResolvedFontConfiguration::default(),
            )
        };
        // 16px Ahem: 12.8 and 3.2, so the descent rounds down. Under LCD
        // author text at 2x Blink moves a pixel to the descent.
        let lcd = build(RasterConfiguration::chromium_linux_lcd(), false);
        assert!((lcd.metrics().ascent - 11.8).abs() < 1.0e-4);
        assert!((lcd.metrics().descent - 4.2).abs() < 1.0e-4);
        // The aliased comparison Fontconfig disables antialiasing for Ahem,
        // so Chromium has no subpixel positioning to borrow under, even for
        // a control label whose own profile is LCD.
        for native_control in [false, true] {
            let aliased = build(
                RasterConfiguration::deterministic_aliased(false),
                native_control,
            );
            assert!((aliased.metrics().ascent - 12.8).abs() < 1.0e-4);
            assert!((aliased.metrics().descent - 3.2).abs() < 1.0e-4);
        }
    }

    #[test]
    fn aliased_ahem_hinting_tracks_computed_font_size() {
        assert_eq!(
            resolve_hinting(TextHinting::None, TextEdging::Alias, "Ahem", 8.0, 1.0),
            FontHinting::Slight
        );
        assert_eq!(
            resolve_hinting(TextHinting::None, TextEdging::Alias, "Ahem", 10.0, 1.0),
            FontHinting::None
        );
        // An 8 CSS-pixel face at 2x selects the 16 physical-pixel strike; it
        // must not take the special 8px grid-fit path.
        assert_eq!(
            resolve_hinting(
                TextHinting::None,
                TextEdging::Alias,
                "Ahem",
                physical_font_size(8.0, 2.0),
                2.0,
            ),
            FontHinting::None
        );
    }

    #[test]
    fn lcd_ahem_hinting_tracks_physical_strike_fraction() {
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "Ahem",
                physical_font_size(50.0, 1.25),
                1.25,
            ),
            FontHinting::None
        );
        for (css_size, scale) in [(16.0, 1.0), (16.0, 1.5), (50.0, 1.5)] {
            assert_eq!(
                resolve_hinting(
                    TextHinting::Slight,
                    TextEdging::SubpixelAntiAlias,
                    "Ahem",
                    physical_font_size(css_size, scale),
                    scale,
                ),
                FontHinting::Slight
            );
        }
    }

    #[test]
    fn author_lcd_light_hinting_is_immutable_across_device_scales() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            assert_eq!(
                resolve_hinting(
                    TextHinting::Slight,
                    TextEdging::SubpixelAntiAlias,
                    "DejaVu Sans Mono",
                    16.0 * scale as f32,
                    scale,
                ),
                FontHinting::Slight
            );
        }
    }

    #[test]
    fn chromium_lcd_hinting_tracks_pinned_fontconfig_family_policy() {
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans",
                20.0,
                1.0,
            ),
            FontHinting::Slight
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans",
                20.0,
                1.25,
            ),
            FontHinting::None
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Serif",
                20.0,
                1.25,
            ),
            FontHinting::None
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans Mono",
                20.0,
                1.25,
            ),
            FontHinting::Slight
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans",
                30.0,
                1.25,
            ),
            FontHinting::None
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans",
                24.0,
                1.0,
            ),
            FontHinting::Slight
        );
        assert_eq!(
            resolve_hinting(
                TextHinting::Slight,
                TextEdging::SubpixelAntiAlias,
                "DejaVu Sans",
                12.5,
                1.25,
            ),
            FontHinting::None
        );
    }

    #[test]
    fn stretch_62_5_maps_to_extra_condensed() {
        // 62.5% is the CSS keyword value for extra-condensed (Skia width 2).
        // Before the fix, `62.5 as i32` truncated to 62 → UltraCondensed (1).
        assert_eq!(
            FontPlatformData::stretch_to_sk_width(62.5),
            2,
            "62.5% should map to ExtraCondensed (2), not UltraCondensed (1)"
        );
    }

    #[test]
    fn stretch_keyword_values_map_correctly() {
        assert_eq!(FontPlatformData::stretch_to_sk_width(50.0), 1); // UltraCondensed
        assert_eq!(FontPlatformData::stretch_to_sk_width(62.5), 2); // ExtraCondensed
        assert_eq!(FontPlatformData::stretch_to_sk_width(75.0), 3); // Condensed
        assert_eq!(FontPlatformData::stretch_to_sk_width(87.5), 4); // SemiCondensed
        assert_eq!(FontPlatformData::stretch_to_sk_width(100.0), 5); // Normal
        assert_eq!(FontPlatformData::stretch_to_sk_width(112.5), 6); // SemiExpanded
        assert_eq!(FontPlatformData::stretch_to_sk_width(125.0), 7); // Expanded
        assert_eq!(FontPlatformData::stretch_to_sk_width(150.0), 8); // ExtraExpanded
        assert_eq!(FontPlatformData::stretch_to_sk_width(200.0), 9); // UltraExpanded
    }

    #[test]
    fn stretch_boundary_values_round_correctly() {
        // 62.4 rounds to 62 → UltraCondensed (1)
        assert_eq!(FontPlatformData::stretch_to_sk_width(62.4), 1);
        // 62.5 rounds to 63 → ExtraCondensed (2)
        assert_eq!(FontPlatformData::stretch_to_sk_width(62.5), 2);
        // 87.4 rounds to 87 → SemiCondensed (4)
        assert_eq!(FontPlatformData::stretch_to_sk_width(87.4), 4);
        // 87.5 rounds to 88 → SemiCondensed (4)
        assert_eq!(FontPlatformData::stretch_to_sk_width(87.5), 4);
    }

    // ── Issue 6 (R26): oblique angle preserved ──────────────────────────

    #[test]
    fn oblique_with_angle_stores_angle() {
        use skia_safe::FontMgr;
        // Create a font with an oblique angle and verify it's stored.
        let mgr = FontMgr::default();
        let sk_style = FontPlatformData::to_sk_font_style(
            400.0,
            100.0,
            &div_style::FontStyleEnum::Oblique(20.0),
        );
        if let Some(typeface) = mgr.match_family_style("sans-serif", sk_style) {
            let data = FontPlatformData::with_oblique_angle(typeface, 16.0, 20.0);
            assert_eq!(data.synthetic_oblique_angle(), 20.0);
        }
    }

    #[test]
    fn oblique_default_angle_differs_from_zero() {
        use skia_safe::FontMgr;
        // The CSS default oblique angle is 14°. Verify it's stored.
        let mgr = FontMgr::default();
        let sk_style = FontPlatformData::to_sk_font_style(
            400.0,
            100.0,
            &div_style::FontStyleEnum::Oblique(14.0),
        );
        if let Some(typeface) = mgr.match_family_style("sans-serif", sk_style) {
            let data_oblique = FontPlatformData::with_oblique_angle(typeface.clone(), 16.0, 14.0);
            let data_normal = FontPlatformData::new(typeface, 16.0);
            assert_eq!(data_oblique.synthetic_oblique_angle(), 14.0);
            assert_eq!(data_normal.synthetic_oblique_angle(), 0.0);
        }
    }
}

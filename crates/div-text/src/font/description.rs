//! What a style asks of its fonts.
//!
//! Specifications: CSS Fonts 4 for the font properties, CSS Text 3, §7
//! "Spacing", for the spacing properties, and CSS Writing Modes 4, §5.1
//! "Orienting Text", for the orientation.

use div_geometry::{RasterConfiguration, TextEdging, TextHinting};
use div_style::{
    ComputedStyle, FontFamilyList, FontFeature, FontKerning, FontLanguageOverride,
    FontOpticalSizing, FontOrientation, FontPalette, FontSizeAdjust, FontSmoothing, FontStretch,
    FontStyleEnum, FontSynthesis, FontVariantAlternates, FontVariantCaps, FontVariantEastAsian,
    FontVariantEmoji, FontVariantLigatures, FontVariantNumeric, FontVariantPosition, FontVariation,
    FontWeight, TextAutospace, TextRendering, TextSpacingTrim,
};

/// Everything that decides which faces render a run of text and how they are
/// shaped and rasterized.
///
/// Section numbers are those of CSS Fonts 4 unless a field names another
/// specification.
#[derive(Debug, Clone)]
pub struct FontDescription {
    // What selects a face (CSS Fonts 4, §5.2 "Matching font styles").
    /// `font-family`, the families to try in order (§2.1).
    pub family: FontFamilyList,
    /// `font-width`, also named `font-stretch`, in percent (§2.3).
    pub stretch: FontStretch,
    /// `font-style` (§2.4).
    pub style: FontStyleEnum,
    /// `font-weight` (§2.2).
    pub weight: FontWeight,

    // How large the face is.
    /// `font-size` as the style computed it, in CSS pixels (§2.5).
    pub specified_size: f32,
    /// The size faces are made at, in CSS pixels, before `size_adjust`
    /// (§2.5).
    pub size: f32,
    /// `font-size-adjust` (§2.6).
    pub size_adjust: FontSizeAdjust,
    /// The aspect value (§2.6) `font-size-adjust: from-font` stands for: that
    /// of the first available font, once it is known.
    pub(crate) resolved_from_font_aspect: Option<f32>,
    /// `font-optical-sizing` (§8.1).
    pub font_optical_sizing: FontOpticalSizing,

    // What may be synthesized when the family lacks it (§2.8).
    /// `font-synthesis-weight` (§2.8.1).
    pub font_synthesis_weight: FontSynthesis,
    /// `font-synthesis-style` (§2.8.2).
    pub font_synthesis_style: FontSynthesis,
    /// `font-synthesis-small-caps` (§2.8.3).
    pub font_synthesis_small_caps: FontSynthesis,
    /// `font-synthesis-position` (§2.8.4).
    pub font_synthesis_position: FontSynthesis,

    // Which glyphs of the face are used, in the order the settings apply (§7.2).
    /// The content language, which selects language-specific glyphs (§6.2).
    pub locale: Option<String>,
    /// `font-language-override` (§6.13).
    pub language_override: FontLanguageOverride,
    /// `font-kerning` (§6.3).
    pub kerning: FontKerning,
    /// `font-variant-ligatures` (§6.4).
    pub variant_ligatures: FontVariantLigatures,
    /// `font-variant-position` (§6.5).
    pub variant_position: FontVariantPosition,
    /// `font-variant-caps` (§6.6).
    pub variant_caps: FontVariantCaps,
    /// `font-variant-numeric` (§6.7).
    pub variant_numeric: FontVariantNumeric,
    /// `font-variant-alternates` (§6.8).
    pub variant_alternates: FontVariantAlternates,
    /// `font-variant-east-asian` (§6.10).
    pub variant_east_asian: FontVariantEastAsian,
    /// `font-variation-settings` (§8.2).
    pub variation_settings: Vec<FontVariation>,
    /// `font-feature-settings` (§6.12).
    pub feature_settings: Vec<FontFeature>,

    // Color fonts (§9).
    /// `font-palette` (§9.1).
    pub palette: FontPalette,
    /// `font-variant-emoji` (§9.3).
    pub variant_emoji: FontVariantEmoji,

    // How glyphs are set along the line.
    /// How the line turns its glyphs (CSS Writing Modes 4, §5.1).
    pub orientation: FontOrientation,
    /// `word-spacing` in CSS pixels (CSS Text 3, §7.1).
    pub word_spacing: f32,
    /// `letter-spacing` in CSS pixels (CSS Text 3, §7.2).
    pub letter_spacing: f32,
    /// `text-autospace`.
    pub text_autospace: TextAutospace,
    /// `text-spacing-trim`.
    pub text_spacing_trim: TextSpacingTrim,

    // How glyphs reach the device.
    /// `text-rendering`.
    pub text_rendering: TextRendering,
    /// `-webkit-font-smoothing`.
    pub font_smoothing: FontSmoothing,
    /// Device pixels in one CSS pixel; positive and finite.
    pub device_scale_factor: f64,
    /// How glyphs are rasterized on the target device.
    pub raster_configuration: RasterConfiguration,
    /// The text belongs to an embedded document.
    pub embedded_document_text: bool,
    /// The text belongs to a native control.
    pub native_control_text: bool,
    /// The text is measured as a native button's label.
    pub native_button_text_metrics: bool,
}

impl Default for FontDescription {
    /// The initial value of every property, on a device with one pixel per
    /// CSS pixel. `medium`, the initial `font-size`, is 16px (CSS Fonts 4,
    /// §2.5).
    fn default() -> Self {
        Self {
            family: FontFamilyList::default(),
            stretch: FontStretch::NORMAL,
            style: FontStyleEnum::Normal,
            weight: FontWeight::NORMAL,
            specified_size: 16.0,
            size: 16.0,
            size_adjust: FontSizeAdjust::None,
            resolved_from_font_aspect: None,
            font_optical_sizing: FontOpticalSizing::Auto,
            font_synthesis_weight: FontSynthesis::Auto,
            font_synthesis_style: FontSynthesis::Auto,
            font_synthesis_small_caps: FontSynthesis::Auto,
            font_synthesis_position: FontSynthesis::Auto,
            locale: None,
            language_override: FontLanguageOverride::NORMAL,
            kerning: FontKerning::Auto,
            variant_ligatures: FontVariantLigatures::NORMAL,
            variant_position: FontVariantPosition::Normal,
            variant_caps: FontVariantCaps::Normal,
            variant_numeric: FontVariantNumeric::NORMAL,
            variant_alternates: FontVariantAlternates::Normal,
            variant_east_asian: FontVariantEastAsian::NORMAL,
            variation_settings: Vec::new(),
            feature_settings: Vec::new(),
            palette: FontPalette::Normal,
            variant_emoji: FontVariantEmoji::Normal,
            orientation: FontOrientation::Horizontal,
            word_spacing: 0.0,
            letter_spacing: 0.0,
            text_autospace: TextAutospace::default(),
            text_spacing_trim: TextSpacingTrim::default(),
            text_rendering: TextRendering::Auto,
            font_smoothing: FontSmoothing::Auto,
            device_scale_factor: 1.0,
            raster_configuration: RasterConfiguration::default(),
            embedded_document_text: false,
            native_control_text: false,
            native_button_text_metrics: false,
        }
    }
}

/// `configuration` with what `-webkit-font-smoothing` asks for.
///
/// The property has an effect on macOS only, as in Chromium: `antialiased`
/// draws glyphs without the font smoothing of the system, so strokes are
/// thinner, and `none` without soft edges. Lines of Helvetica, Times and Menlo
/// have the pixels of Chromium 147 on macOS 26 at scales of 1 and 2.
fn smoothed(
    mut configuration: RasterConfiguration,
    smoothing: FontSmoothing,
) -> RasterConfiguration {
    if !cfg!(target_os = "macos") {
        return configuration;
    }
    for text in [
        &mut configuration.author_text,
        &mut configuration.native_text,
        &mut configuration.embedded_text,
    ] {
        match smoothing {
            FontSmoothing::Auto | FontSmoothing::SubpixelAntialiased => {}
            FontSmoothing::Antialiased => text.hinting = TextHinting::None,
            FontSmoothing::None => text.edging = TextEdging::Alias,
        }
    }
    configuration
}

impl FontDescription {
    /// What `style` asks of its fonts.
    ///
    /// `text-size-adjust` changes no size on a desktop page, as measured in
    /// Chrome 147.0.7727.50, so it is not read.
    pub fn from_computed_style(style: &ComputedStyle) -> Self {
        Self {
            family: style.font_family.clone(),
            stretch: style.font_stretch,
            style: style.font_style,
            weight: style.font_weight,
            specified_size: style.font_size,
            size: style.font_size,
            size_adjust: style.font_size_adjust,
            resolved_from_font_aspect: None,
            font_optical_sizing: style.font_optical_sizing,
            font_synthesis_weight: style.font_synthesis_weight,
            font_synthesis_style: style.font_synthesis_style,
            font_synthesis_small_caps: style.font_synthesis_small_caps,
            font_synthesis_position: style.font_synthesis_position,
            locale: style.locale.clone(),
            language_override: style.font_language_override,
            kerning: style.font_kerning,
            variant_ligatures: style.font_variant_ligatures,
            variant_position: style.font_variant_position,
            variant_caps: style.font_variant_caps,
            variant_numeric: style.font_variant_numeric,
            variant_alternates: style.font_variant_alternates,
            variant_east_asian: style.font_variant_east_asian,
            variation_settings: style.font_variation_settings.clone(),
            feature_settings: style.font_feature_settings.clone(),
            palette: style.font_palette.clone(),
            variant_emoji: style.font_variant_emoji,
            orientation: div_style::font_orientation(style.writing_mode, style.text_orientation),
            word_spacing: style.word_spacing,
            letter_spacing: style.letter_spacing,
            text_autospace: style.text_autospace,
            text_spacing_trim: style.text_spacing_trim,
            text_rendering: style.text_rendering,
            font_smoothing: style.font_smoothing,
            device_scale_factor: style.device_scale_factor,
            raster_configuration: smoothed(style.raster_configuration, style.font_smoothing),
            embedded_document_text: style.embedded_document_text,
            native_control_text: style.native_control_text,
            native_button_text_metrics: style.native_button_text_metrics,
        }
    }

    /// `family` at `size` CSS pixels, and the initial value of every other
    /// property.
    pub fn with_family_and_size(family: FontFamilyList, size: f32) -> Self {
        Self {
            family,
            specified_size: size,
            size,
            ..Self::default()
        }
    }

    /// The initial value of every property.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The size, in CSS pixels, of the face made for a used font size of `size`
/// CSS pixels.
///
/// CSS Fonts 4, §5.2 "Matching font styles", lets a user agent match the font
/// size within a tolerance. This truncates the device size to hundredths of a
/// pixel, in single precision throughout. That reproduces which sizes have the
/// same text width in `font-size-precision-v1`, recorded in Chrome 147 at
/// scales 1, 1.5 and 2; double precision does not.
///
/// `device_scale_factor` must be positive and finite.
pub fn font_cache_size(size: f32, device_scale_factor: f64) -> f32 {
    truncated_device_size(size, device_scale_factor) / device_scale_factor as f32
}

/// The device size by which a font cache finds the face made for a used font
/// size of `size` CSS pixels.
///
/// Sizes with one key share the face made for the first of them. The key
/// truncates the device size twice. The second pass can lose another
/// hundredth, because a hundredth has no exact binary form, so two sizes can
/// share a key although [`font_cache_size`] differs. The page-long runs of
/// `font-size-precision-v1` have the same width for such sizes, which a single
/// pass does not reproduce.
///
/// `device_scale_factor` must be positive and finite.
pub fn font_cache_key_size(size: f32, device_scale_factor: f64) -> f32 {
    truncate_to_hundredths(truncated_device_size(size, device_scale_factor))
}

fn truncated_device_size(size: f32, device_scale_factor: f64) -> f32 {
    debug_assert!(device_scale_factor.is_finite() && device_scale_factor > 0.0);
    truncate_to_hundredths(size * device_scale_factor as f32)
}

fn truncate_to_hundredths(value: f32) -> f32 {
    (value * 100.0).trunc() / 100.0
}

#[cfg(test)]
mod unit_tests {
    use div_style::{TextOrientation, TextSizeAdjust, WritingMode};

    use super::*;

    #[test]
    fn cache_size_truncates_the_device_size() {
        assert_eq!(font_cache_size(16.0, 1.0), 16.0);
        assert_eq!(font_cache_size(16.009, 1.0), 16.0);
        assert_eq!(font_cache_size(16.01, 1.0), 16.01);
        // 16.009px is 32.018 device pixels, which truncate to 32.01.
        assert_eq!(font_cache_size(16.009, 2.0), 32.01 / 2.0);
        assert_eq!(font_cache_size(0.0, 2.0), 0.0);
    }

    #[test]
    fn cache_key_is_a_device_size() {
        assert_eq!(font_cache_key_size(16.0, 1.5), 24.0);
        assert_eq!(
            font_cache_key_size(16.001, 1.0),
            font_cache_key_size(16.009, 1.0)
        );
        assert_ne!(
            font_cache_key_size(16.009, 1.0),
            font_cache_key_size(16.01, 1.0)
        );
    }

    #[test]
    fn cache_size_is_computed_in_f32() {
        // `font-size-precision-v1` has one width for both sizes at scale 2.
        // In f64, 13.33px gives 26.65 device pixels and 13.331px gives 26.66.
        assert_eq!(font_cache_size(13.33, 2.0), 26.66 / 2.0);
        assert_eq!(font_cache_size(13.331, 2.0), 26.66 / 2.0);
        // In f64, these are 0 and 0.28.
        assert_eq!(font_cache_size(0.01, 1.0), 0.01);
        assert_eq!(font_cache_size(0.29, 1.0), 0.29);
    }

    #[test]
    fn cache_key_truncates_twice() {
        // The page-long runs of `font-size-precision-v1` have one width for
        // 16.20px and 16.22px. One pass gives 16.22px the key 16.21.
        assert_eq!(font_cache_size(16.22, 1.0), 16.21);
        assert_eq!(font_cache_key_size(16.22, 1.0), 16.2);
        assert_eq!(font_cache_key_size(16.2, 1.0), 16.2);
    }

    #[test]
    fn style_values_reach_the_description() {
        let mut style = ComputedStyle::initial();
        style.update_derived(|computed| {
            computed.font_size = 20.0;
            computed.font_weight = FontWeight::BOLD;
            computed.font_stretch = FontStretch::CONDENSED;
            computed.font_style = FontStyleEnum::Italic;
            computed.font_size_adjust = FontSizeAdjust::ExHeight(0.5);
            computed.letter_spacing = 1.5;
            computed.word_spacing = 2.5;
            computed.locale = Some("ja".to_owned());
            computed.writing_mode = WritingMode::VerticalRl;
            computed.text_orientation = TextOrientation::Upright;
            computed.device_scale_factor = 2.0;
            computed.native_control_text = true;
        });
        let description = FontDescription::from_computed_style(&style);
        assert_eq!((description.size, description.specified_size), (20.0, 20.0));
        assert_eq!(description.weight, FontWeight::BOLD);
        assert_eq!(description.stretch, FontStretch::CONDENSED);
        assert_eq!(description.style, FontStyleEnum::Italic);
        assert_eq!(description.size_adjust, FontSizeAdjust::ExHeight(0.5));
        assert_eq!(description.letter_spacing, 1.5);
        assert_eq!(description.word_spacing, 2.5);
        assert_eq!(description.locale.as_deref(), Some("ja"));
        assert_eq!(description.orientation, FontOrientation::VerticalUpright);
        assert_eq!(description.device_scale_factor, 2.0);
        assert!(description.native_control_text);
        assert!(!description.embedded_document_text);
    }

    #[test]
    fn text_size_adjust_changes_no_size_on_a_desktop_page() {
        for adjust in [
            TextSizeAdjust::Auto,
            TextSizeAdjust::None,
            TextSizeAdjust::Percentage(0.0),
            TextSizeAdjust::Percentage(50.0),
            TextSizeAdjust::Percentage(100.0),
            TextSizeAdjust::Percentage(200.0),
            TextSizeAdjust::Percentage(1000.0),
        ] {
            let mut style = ComputedStyle::initial();
            style.update_derived(|computed| {
                computed.font_size = 20.0;
                computed.text_size_adjust = adjust;
            });
            let description = FontDescription::from_computed_style(&style);
            assert_eq!(
                (description.specified_size, description.size),
                (20.0, 20.0),
                "{adjust:?}"
            );
        }
    }

    #[test]
    fn the_initial_style_gives_the_default_description() {
        let mut from_style = FontDescription::from_computed_style(&ComputedStyle::initial());
        let default = FontDescription::default();
        // The device belongs to the document, not to a property.
        from_style.raster_configuration = default.raster_configuration;
        from_style.device_scale_factor = default.device_scale_factor;
        assert_eq!(format!("{from_style:?}"), format!("{default:?}"));
    }
}

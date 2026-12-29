//! div-text — Font resolution, metrics, text measurement, and shaping.
//!
//! Parts are ported from or follow Blink's font subsystem:
//! - `third_party/blink/renderer/platform/fonts/`
//! - `third_party/blink/renderer/platform/fonts/shaping/`
//!
//! Each such file names its sources, and `THIRD_PARTY.md` lists them with
//! their notices.
//!
//! This crate provides:
//! - Font resolution via Skia's `SkFontMgr`
//! - Font metrics extraction from `SkFontMetrics`
//! - Font caching and fallback chains
//! - Simple text measurement via `SkFont::measure_str`
//! - Text shaping with HarfBuzz, called directly as Blink does (RFC 0013)
//! - Bidirectional text analysis (UAX#9) via `unicode-bidi`
//! - Text transform (uppercase, lowercase, capitalize, full-width)

pub mod bidi;
#[doc(hidden)]
pub mod blob_fingerprint;
pub mod char_orientation;
pub mod emoji;
pub mod emphasis;
pub mod emphasis_units;
pub mod font;
pub mod hyphenation;
pub mod shaping;
#[cfg(feature = "startup-timing")]
#[doc(hidden)]
pub mod startup;
pub mod transform;

pub use bidi::{BidiParagraph, BidiRun};
pub use char_orientation::is_upright_in_mixed_vertical;
pub use emoji::{
    contains_emoji, is_emoji, is_emoji_modifier, is_emoji_presentation_selector,
    is_regional_indicator, is_tag_character, is_text_presentation_selector, is_zero_width_joiner,
};
pub use emphasis::should_draw_emphasis_mark;
pub use emphasis_units::{emphasis_units, EmphasisUnit};
pub use transform::apply_text_transform;

pub use font::features::collect_font_features;
pub use font::{
    used_line_height, used_line_height_metrics, Font, FontAxisRange, FontBaseline, FontCache,
    FontCollection, FontCollectionError, FontCollectionStats, FontContainerFormat, FontDescription,
    FontFaceDescriptor, FontFaceHandle, FontFaceInfo, FontFallbackList, FontFeatureDefault,
    FontMetricOverrides, FontMetrics, FontPaletteBase, FontPaletteEntryOverride, FontPaletteHandle,
    FontPaletteValuesDescriptor, FontPlatformData, FontRelativeLengthResolver, FontRelativeUnit,
    FontStyleRange, FontUnicodeRange, GlyphRasterizer, SheetFaceLimits, UsedLineHeightMetrics,
};
pub use font::{
    AppliedPlatformFontSettings, AppliedSkFontSettings, FontFaceSourceInfo, FontInstantiation,
    FontProviderConstruction, FontRenderHintStyle, FontRenderPreference, FontRenderQueryIntent,
    FontRenderStyle, FontSelectionOrigin, FontSelectionSource,
};

pub use shaping::{
    RunSegment, RunSegmenter, ShapeResult, ShapeResultCharacterData, ShapeResultRun, TextDirection,
    TextShaper,
};

/// Installs Skia's CPU-specific raster stages, as Chromium does at startup
/// through `SkGraphics::Init`. Without it Skia keeps its baseline SSE
/// stages, while Chromium runs the AVX2 and FMA stages on a CPU that has
/// them, and their rounding differs.
///
/// `SkGraphics::Init` replaces process-wide function tables, so it must
/// happen before any thread uses Skia: a thread drawing through the
/// baseline stages while another installs the CPU-specific ones corrupts
/// the heap. Div calls this wherever it creates a Skia user (every font
/// collection, and so every document; shapers; engines; compositors; paint
/// recording and rasterization), and the `Once` makes that call
/// happen-before everything the caller does next. Code that draws with
/// `skia_safe` before creating any of those calls it first. It is safe to
/// call again.
pub fn initialize_skia() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(skia_safe::graphics::init);
}

/// Runs [`initialize_skia`] when the binary loads, before `main` and before
/// any test thread starts. Only for test binaries that draw with `skia_safe`
/// directly; library code calls [`initialize_skia`] where it creates Skia
/// users.
#[doc(hidden)]
#[macro_export]
macro_rules! initialize_skia_at_load {
    () => {
        #[used]
        #[cfg_attr(target_os = "linux", link_section = ".init_array")]
        #[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
        #[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
        static INITIALIZE_SKIA_AT_LOAD: extern "C" fn() = {
            extern "C" fn initialize() {
                $crate::initialize_skia();
            }
            initialize
        };
    };
}

// The unit tests draw with `skia_safe` directly (for example
// `fontations_keeps_the_resolved_variable_font_instance`) while others
// create Skia users on parallel threads, so this binary initializes Skia
// when it loads, before any test runs.
#[cfg(test)]
initialize_skia_at_load!();

pub use hyphenation::{
    find_soft_hyphens, is_soft_hyphen, last_soft_hyphen_before, strip_soft_hyphens, Hyphenation,
    HyphenationDictionaryHandle, HyphenationRegistry, HyphenationRegistryError, SOFT_HYPHEN,
};

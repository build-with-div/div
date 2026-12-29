//! Font subsystem — resolution, metrics, caching, and fallback.
//!
//! - `description`: what a style asks of its fonts (family, weight, size and
//!   the rest).
//! - `platform`: a resolved Skia typeface with its cached metrics.
//! - `collection`: the document's own faces and a bounded cache of instances.
//! - `fallback`: the faces a description resolves to, in the order text
//!   tries them.
//! - `font`: what text uses, a description and the faces it resolves to.
//! - `metrics`: font metrics and the baseline a line aligns on.
//!
//! The replacement of description.rs, fallback.rs, font.rs and metrics.rs,
//! and the names they keep, are recorded in
//! `licensing/provenance-approvals.toml`.

pub mod cache;
mod collection;
#[cfg(test)]
pub(crate) use collection::sfnt_member;
mod description;
mod fallback;
pub mod features;
mod font;
pub(crate) mod instance_key;
mod line_design;
#[cfg(any(test, target_os = "macos"))]
mod macos_generics;
mod metrics;
mod missing;
mod platform;
mod relative;
mod render_settings;
mod source;

pub use cache::FontCache;
#[doc(hidden)]
pub use collection::FontCacheLifetime;
pub use collection::{
    FontAxisRange, FontCollection, FontCollectionError, FontCollectionStats, FontContainerFormat,
    FontFaceDescriptor, FontFaceHandle, FontFaceInfo, FontFeatureDefault, FontMetricOverrides,
    FontPaletteBase, FontPaletteEntryOverride, FontPaletteHandle, FontPaletteValuesDescriptor,
    FontStyleRange, FontUnicodeRange, SheetFaceLimits,
};
pub use description::{font_cache_key_size, font_cache_size, FontDescription};
pub use fallback::FontFallbackList;
pub use font::Font;
pub use metrics::{FontBaseline, FontMetrics};
pub use platform::{FontPlatformData, GlyphRasterizer};
pub use relative::{
    used_line_height, used_line_height_metrics, FontRelativeLengthResolver, FontRelativeUnit,
    UsedLineHeightMetrics,
};
pub use render_settings::{
    AppliedPlatformFontSettings, AppliedSkFontSettings, FontRenderHintStyle, FontRenderPreference,
    FontRenderStyle,
};
pub use source::{
    FontFaceSourceInfo, FontInstantiation, FontProviderConstruction, FontRenderQueryIntent,
    FontSelectionOrigin, FontSelectionSource,
};

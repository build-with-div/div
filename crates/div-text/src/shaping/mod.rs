//! Text shaping — glyph shaping with HarfBuzz, called directly (RFC 0013).
//!
//! Mirrors Blink's shaping subsystem (`platform/fonts/shaping/`); the files
//! that port or follow it name their sources, and the crate's `THIRD_PARTY.md`
//! lists them with their notices.
//! Takes text + font and produces positioned glyphs for rendering.
//!
//! Architecture:
//! - `RunSegmenter` splits text into uniform runs by Unicode script.
//! - `TextShaper` shapes each run with HarfBuzz (`harfbuzz.rs`).
//! - `ShapeResult` holds the output: glyph IDs, positions, and metadata.

mod bidi_runs;
mod byte_offsets;
mod clusters;
mod compatible_typefaces;
mod coordinates;
mod glyph_typefaces;
mod harfbuzz;
#[cfg(test)]
mod lifetime_tests;
#[cfg(test)]
mod long_text_tests;
mod script_runs;
mod segmenter;
mod shape_cache;
mod shape_result;
mod shaper;
mod spacing;
pub(crate) mod steps;
mod web_font_outlines;

#[doc(hidden)]
pub use byte_offsets::ByteOffsets;
pub(crate) use compatible_typefaces::release_compatible_typefaces;
pub(crate) use harfbuzz::release_parent_fonts;
pub use segmenter::{RunSegment, RunSegmenter, Script};
pub(crate) use shape_cache::ShapeCache;
#[doc(hidden)]
pub use shape_cache::ShapeCacheStats;
pub use shape_result::{
    ShapeResult, ShapeResultCharacterData, ShapeResultRun, TextDirection, TextRasterPolicy,
};
pub use shaper::TextShaper;
pub use spacing::cursive_ranges;
pub(crate) use web_font_outlines::release_web_font_outlines;

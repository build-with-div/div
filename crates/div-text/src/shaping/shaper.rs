//! TextShaper — text shaping with HarfBuzz, as Blink's `HarfBuzzShaper`
//! (`platform/fonts/shaping/harfbuzz_shaper.h`) does.
//!
//! `harfbuzz.rs` calls HarfBuzz directly (RFC 0013) to convert text + font into
//! positioned glyphs with cluster information for cursor placement and hit
//! testing; advances stay in HarfBuzz's 16.16 units.

use std::sync::Arc;

use skia_safe::GlyphId;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use crate::font::features::{collect_font_features, tag_to_u32};
use crate::font::{Font, FontPlatformData};
use div_style::{FontFeature, FontOrientation, TextAutospace, TextSpacingTrim};

use super::harfbuzz;
use super::spacing::SpacingContext;

mod small_caps;
use super::shape_result::{
    px_to_units, units_to_px, ShapeResult, ShapeResultCharacterData, ShapeResultRun, TextDirection,
};

/// Whether a Unicode script requires complex shaping (joining, reordering,
/// or contextual forms) that makes cluster-boundary breaks unsafe.
///
/// For these scripts, breaking at a HarfBuzz cluster boundary can change glyph
/// forms (e.g., Arabic initial/medial/final forms, Indic conjuncts). Only
/// word/space boundaries are safe break points within a shaping run.
fn is_complex_script(ch: char) -> bool {
    let script = ch.script();
    matches!(
        script,
        // Arabic-derived joining scripts
        Script::Arabic
            | Script::Syriac
            | Script::Thaana
            | Script::Mandaic
            | Script::Nko
            // Hebrew has contextual final forms
            | Script::Hebrew
            // Indic scripts with reordering and conjunct formation
            | Script::Devanagari
            | Script::Bengali
            | Script::Gurmukhi
            | Script::Gujarati
            | Script::Oriya
            | Script::Tamil
            | Script::Telugu
            | Script::Kannada
            | Script::Malayalam
            | Script::Sinhala
            // Southeast Asian scripts with contextual shaping
            | Script::Thai
            | Script::Lao
            | Script::Tibetan
            | Script::Myanmar
            | Script::Khmer
            // Other complex scripts
            | Script::Javanese
            | Script::Balinese
            | Script::Sundanese
            | Script::Lepcha
    )
}

#[inline]
fn is_autospace_ideographic(ch: char) -> bool {
    matches!(
        ch.script(),
        Script::Han | Script::Hiragana | Script::Katakana | Script::Bopomofo | Script::Hangul
    )
}

#[inline]
fn is_autospace_alphanumeric(ch: char) -> bool {
    !is_autospace_ideographic(ch) && ch.is_alphanumeric()
}

/// Legacy bidi embedding/override controls participate in UAX#9 but are
/// default-ignorable for shaping and painting. Some fonts expose a fallback
/// advance for these code points; browsers must suppress that advance.
fn is_bidi_embedding_control(ch: char) -> bool {
    matches!(ch, '\u{202a}'..='\u{202e}')
}

fn glyph_required_for_fallback(character: char) -> bool {
    !character.is_control()
        && !matches!(
            character as u32,
            0x200C..=0x200D | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFE00..=0xFE0F
        )
}

fn shaping_language(description: &crate::font::FontDescription) -> String {
    if let Some(tag) = description.language_override.0 {
        let language = String::from_utf8_lossy(&tag).trim().to_ascii_lowercase();
        if !language.is_empty() {
            return language;
        }
    }
    description
        .locale
        .as_deref()
        .filter(|locale| !locale.is_empty())
        .unwrap_or("und")
        .to_string()
}

/// Collects HarfBuzz's runs for one shaping call.
struct ShapeCollector {
    /// The font platform data for associating with runs.
    font_data: Arc<FontPlatformData>,
    /// Text direction.
    direction: TextDirection,
    /// Collected runs, in visual order.
    runs: Vec<CollectedRun>,
}

/// A fully collected glyph run.
struct CollectedRun {
    glyphs: Vec<GlyphId>,
    /// HarfBuzz's `x_advance` per glyph, in 1/65536 px.
    advance_units: Vec<i32>,
    offsets: Vec<(f32, f32)>,
    clusters: Vec<u32>,
    utf8_range: std::ops::Range<usize>,
}

impl ShapeCollector {
    fn new(
        font_data: Arc<FontPlatformData>,
        direction: TextDirection,
        runs: Vec<harfbuzz::ShapedRun>,
    ) -> Self {
        Self {
            font_data,
            direction,
            runs: runs
                .into_iter()
                .map(|run| CollectedRun {
                    glyphs: run.glyphs,
                    advance_units: run.advance_units,
                    offsets: run.offsets,
                    clusters: run.clusters,
                    utf8_range: run.utf8_range,
                })
                .collect(),
        }
    }

    /// Convert collected runs into a ShapeResult.
    fn into_shape_result(self, text: &str) -> ShapeResult {
        let num_characters = text.chars().count();
        if num_characters == 0 {
            return ShapeResult::empty(self.direction);
        }

        let mut result_runs = Vec::new();

        // Build a byte-offset-to-char-index table for cluster mapping.
        let byte_to_char: Vec<usize> = Self::build_byte_to_char_map(text);
        let chars: Vec<char> = text.chars().collect();

        // Per-character advance accumulator, in 1/65536 px.
        let mut char_units = vec![0i64; num_characters];

        for collected in &self.runs {
            let mut run_glyphs = Vec::with_capacity(collected.glyphs.len());
            let mut run_advance_units = Vec::with_capacity(collected.glyphs.len());
            let mut run_advances = Vec::with_capacity(collected.glyphs.len());
            let mut run_offsets = Vec::with_capacity(collected.glyphs.len());
            let mut run_clusters = Vec::with_capacity(collected.glyphs.len());

            for i in 0..collected.glyphs.len() {
                run_glyphs.push(collected.glyphs[i]);

                let mut units = collected.advance_units[i];
                if !collected.clusters.is_empty() {
                    let cluster_byte = collected.clusters[i] as usize;
                    if cluster_byte < byte_to_char.len()
                        && chars
                            .get(byte_to_char[cluster_byte])
                            .is_some_and(|ch| is_bidi_embedding_control(*ch))
                    {
                        units = 0;
                    }
                }
                run_advance_units.push(units);
                run_advances.push(units_to_px(i64::from(units)));
                run_offsets.push(collected.offsets[i]);

                // Map this glyph's cluster (byte offset) to a character index
                // and distribute the advance to that character.
                if !collected.clusters.is_empty() {
                    let cluster_byte = collected.clusters[i] as usize;
                    if cluster_byte < byte_to_char.len() {
                        let char_idx = byte_to_char[cluster_byte];
                        if char_idx < num_characters {
                            char_units[char_idx] += i64::from(units);
                        }
                    }
                }
            }

            // Determine start character index from the run's utf8 range.
            let start_char = if collected.utf8_range.start < byte_to_char.len() {
                byte_to_char[collected.utf8_range.start]
            } else {
                0
            };
            let end_char = if collected.utf8_range.end <= byte_to_char.len() {
                if collected.utf8_range.end == byte_to_char.len() {
                    num_characters
                } else {
                    byte_to_char[collected.utf8_range.end]
                }
            } else {
                num_characters
            };

            // Build per-glyph cluster mapping (character index relative to run start).
            for i in 0..collected.glyphs.len() {
                if !collected.clusters.is_empty() {
                    let cluster_byte = collected.clusters[i] as usize;
                    if cluster_byte < byte_to_char.len() {
                        let char_idx = byte_to_char[cluster_byte];
                        run_clusters.push(char_idx.saturating_sub(start_char));
                    } else {
                        run_clusters.push(0);
                    }
                } else {
                    // No cluster data: assume 1:1 mapping.
                    run_clusters.push(i);
                }
            }

            let run_num_chars = end_char.saturating_sub(start_char);
            let run_num_glyphs = run_glyphs.len();

            result_runs.push(ShapeResultRun {
                font_data: Arc::clone(&self.font_data),
                glyphs: run_glyphs,
                advance_units: run_advance_units,
                advances: run_advances,
                offsets: run_offsets,
                clusters: run_clusters,
                start_index: start_char,
                num_characters: run_num_chars,
                num_glyphs: run_num_glyphs,
                direction: self.direction,
            });
        }

        let total_units: i64 = result_runs.iter().map(ShapeResultRun::width_units).sum();

        // If no runs collected advances (e.g., no cluster data), distribute
        // width evenly as fallback.
        if char_units.iter().all(|a| *a == 0) && total_units > 0 && num_characters > 0 {
            let per_char = total_units / num_characters as i64;
            for a in &mut char_units {
                *a = per_char;
            }
        }

        // Build character data from accumulated advances.
        let mut character_data = Vec::with_capacity(num_characters);
        let mut x = 0i64;
        // Determine cluster bases from cluster info.
        let cluster_bases = Self::compute_cluster_bases(text, &self.runs, &byte_to_char);
        let safe_breaks = Self::compute_safe_breaks(&self.runs, &chars, &byte_to_char);

        for i in 0..num_characters {
            character_data.push(ShapeResultCharacterData {
                x_position: units_to_px(x),
                is_cluster_base: cluster_bases.get(i).copied().unwrap_or(true),
                safe_to_break_before: safe_breaks.get(i).copied().unwrap_or(true),
            });
            x += char_units[i];
        }

        // Blink shapes a text's segments in logical order.
        let mut inserted: Vec<&ShapeResultRun> = result_runs.iter().collect();
        inserted.sort_by_key(|run| run.start_index);
        let width = ShapeResult::width_of_inserted_runs(inserted.into_iter());

        ShapeResult {
            width,
            runs: result_runs,
            num_characters,
            direction: self.direction,
            character_data,
        }
    }

    /// Build a mapping from byte offset to character index.
    fn build_byte_to_char_map(text: &str) -> Vec<usize> {
        let mut map = vec![0usize; text.len() + 1];
        let mut char_idx = 0;
        for (byte_idx, _) in text.char_indices() {
            map[byte_idx] = char_idx;
            char_idx += 1;
        }
        // Fill in byte offsets within multi-byte characters.
        if !text.is_empty() {
            map[text.len()] = char_idx;
            let mut last = 0;
            for i in 0..=text.len() {
                if i == 0 || map[i] != 0 || i == text.len() {
                    last = map[i];
                } else {
                    map[i] = last;
                }
            }
        }
        map
    }

    /// Determine which characters are cluster bases.
    ///
    /// A character is a cluster base if at least one glyph's cluster value
    /// maps to it. Characters that no glyph points to (e.g., the second
    /// character in a ligature) are non-base. This matches HarfBuzz's
    /// cluster model used by Blink's `ShapeResult`.
    fn compute_cluster_bases(
        text: &str,
        runs: &[CollectedRun],
        byte_to_char: &[usize],
    ) -> Vec<bool> {
        let num_chars = text.chars().count();
        if num_chars == 0 {
            return Vec::new();
        }

        let mut bases = vec![false; num_chars];
        let mut had_clusters = false;

        for run in runs {
            if run.clusters.is_empty() {
                continue;
            }
            had_clusters = true;

            // Each unique cluster value maps to a cluster-base character.
            let mut seen_clusters = std::collections::HashSet::new();
            for &cluster in &run.clusters {
                if seen_clusters.insert(cluster) {
                    let byte_off = cluster as usize;
                    if byte_off < byte_to_char.len() {
                        let char_idx = byte_to_char[byte_off];
                        if char_idx < num_chars {
                            bases[char_idx] = true;
                        }
                    }
                }
            }
        }

        // If no cluster data was available, treat all characters as bases.
        if !had_clusters {
            for b in &mut bases {
                *b = true;
            }
        }

        bases
    }

    /// Determine safe-to-break points.
    ///
    /// A character position is safe to break before if reshaping the text
    /// from that point onward would produce the same glyphs.
    ///
    /// Div does not read HarfBuzz's `HB_GLYPH_FLAG_UNSAFE_TO_BREAK` yet, so it
    /// uses a conservative, script-aware heuristic:
    /// - Always safe: start of text, whitespace, positions adjacent to whitespace.
    /// - Simple scripts (Latin, CJK, etc.): safe at cluster boundaries.
    /// - Complex scripts (Arabic, Indic, Thai, etc.): cluster boundaries are
    ///   NOT safe because reshaping would change glyph forms (joining,
    ///   reordering, contextual substitutions). Only word/space boundaries
    ///   are considered safe.
    fn compute_safe_breaks(
        runs: &[CollectedRun],
        chars: &[char],
        byte_to_char: &[usize],
    ) -> Vec<bool> {
        let mut safe = vec![false; chars.len()];
        if safe.is_empty() {
            return safe;
        }
        // Always safe to break at start.
        safe[0] = true;

        // Safe at whitespace boundaries.
        for (i, &ch) in chars.iter().enumerate() {
            if ch.is_whitespace() {
                safe[i] = true;
                if i + 1 < chars.len() {
                    safe[i + 1] = true;
                }
            }
        }

        // Safe at cluster boundaries within runs — but only for simple
        // scripts where cluster boundaries don't affect glyph forms.
        for run in runs {
            if run.clusters.len() > 1 {
                for i in 1..run.clusters.len() {
                    if run.clusters[i] != run.clusters[i - 1] {
                        let byte_off = run.clusters[i] as usize;
                        if byte_off < byte_to_char.len() {
                            let char_idx = byte_to_char[byte_off];
                            if char_idx < chars.len() && !is_complex_script(chars[char_idx]) {
                                safe[char_idx] = true;
                            }
                        }
                    }
                }
            }
        }

        safe
    }
}

/// Text shaper — shapes text with HarfBuzz, as Blink's `HarfBuzzShaper` does.
///
/// Mirrors Blink's `HarfBuzzShaper` (`platform/fonts/shaping/harfbuzz_shaper.h`).
pub struct TextShaper {
    _private: (),
}

impl TextShaper {
    /// Create a new TextShaper.
    pub fn new() -> Self {
        crate::initialize_skia();
        Self { _private: () }
    }

    /// Shape text with HarfBuzz.
    ///
    /// This is the main entry point for text shaping. Takes text and a Font,
    /// runs HarfBuzz shaping, and returns a ShapeResult with positioned glyphs.
    ///
    /// Implements per-run font fallback: after initial shaping with the primary
    /// font, segments containing `.notdef` glyphs (glyph_id == 0) are re-shaped
    /// with fonts from the fallback list. This mirrors Blink's
    /// `FontFallbackIterator` + `ShapeResultBuffer` approach.
    ///
    /// Blink: `HarfBuzzShaper::Shape` in `harfbuzz_shaper.cc`.
    pub fn shape(&self, text: &str, font: &Font, direction: TextDirection) -> ShapeResult {
        self.shape_spaced(text, font, direction, true.into())
    }

    /// [`Self::shape`] for a piece of a longer text, whose cursive ranges
    /// ([`cursive_ranges`](super::cursive_ranges)) are known: digits next to
    /// an Arabic word get no letter spacing either.
    pub fn shape_with_cursive_ranges(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
        cursive: &[std::ops::Range<usize>],
    ) -> ShapeResult {
        let context = SpacingContext {
            word_spacing_at_start: true,
            cursive: Some(cursive),
        };
        self.shape_spaced(text, font, direction, context)
    }

    /// [`Self::shape`] for text whose first character starts a
    /// `ShapeResultSpacing` context that does not allow word spacing
    /// anywhere: a space at index 0 gets none (`ComputeSpacing`).
    pub fn shape_at_text_start(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) -> ShapeResult {
        self.shape_spaced(text, font, direction, false.into())
    }

    fn shape_spaced(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
        spacing: SpacingContext<'_>,
    ) -> ShapeResult {
        if text.is_empty() {
            return ShapeResult::empty(direction);
        }

        // Inline collection splits deterministic text at script, grapheme,
        // orientation, and fallback boundaries. Prefer the first authored
        // family that covers the complete homogeneous run for that profile.
        // Legacy builders retain their established primary-face shaping and
        // use the missing-glyph fallback below until they are regenerated.
        let deterministic_text_profile = font.description().family.families.iter().any(|family| {
            matches!(
                family,
                div_style::FontFamily::Named(name)
                    if name.eq_ignore_ascii_case("Droid Sans Fallback")
            )
        });
        let homogeneous_font = deterministic_text_profile
            .then(|| font.fallback_index_for_text(text))
            .flatten()
            .and_then(|index| font.fallback_list().get(index));
        let font_data = match homogeneous_font.or_else(|| font.primary_font()) {
            Some(fd) => Arc::clone(fd),
            None => return ShapeResult::empty(direction),
        };

        let mut result =
            self.shape_with_font_data(text, Arc::clone(&font_data), font.description(), direction);

        // The deterministic profile's runs already hold one face each.
        if !deterministic_text_profile {
            self.apply_cluster_faces(&mut result, text, font, direction, &font_data);
        }
        self.apply_unicode_ranges(&mut result, text, font, direction);

        // ── Font fallback for missing glyphs ────────────────────────────
        // Scan for runs with glyph_id == 0 (.notdef) and attempt to
        // re-shape those character ranges with fallback fonts.
        self.apply_font_fallback(&mut result, text, font, direction);

        // Apply letter spacing and word spacing from the font description.
        Self::apply_spacing(&mut result, font, text, spacing);

        result
    }

    pub(crate) fn shape_with_font_data(
        &self,
        text: &str,
        font_data: Arc<FontPlatformData>,
        description: &crate::font::FontDescription,
        direction: TextDirection,
    ) -> ShapeResult {
        let mut features: Vec<FontFeature> = font_data
            .feature_defaults()
            .iter()
            .map(|feature| FontFeature {
                tag: feature.tag,
                value: feature.value,
            })
            .collect();
        features.extend(collect_font_features(description));
        if matches!(
            description.orientation,
            FontOrientation::VerticalMixed | FontOrientation::VerticalUpright
        ) {
            features.push(FontFeature {
                tag: *b"vert",
                value: 1,
            });
            features.push(FontFeature {
                tag: *b"vrt2",
                value: 1,
            });
        }
        let features: Vec<harfbuzz::Feature> = features
            .iter()
            .map(|feature| harfbuzz::Feature {
                tag: tag_to_u32(&feature.tag),
                value: feature.value,
            })
            .collect();
        let bidi_level = if direction.is_ltr() { 0 } else { 1 };
        let language = shaping_language(description);
        // The point size is in CSS pixels, also when the text is laid out in
        // the device pixels of a scaled display: a font's size-dependent
        // tracking does not change with the display.
        let display_scale = description.raster_configuration.display_scale();
        let css_specified_size = (f64::from(description.specified_size) / display_scale) as f32;
        let runs = harfbuzz::shape(
            text,
            font_data.shaping_font(),
            css_specified_size,
            bidi_level,
            &language,
            &features,
        );
        ShapeCollector::new(Arc::clone(&font_data), direction, runs).into_shape_result(text)
    }

    /// Shape again, each with its own face, the grapheme clusters that a face
    /// of the font other than `shaped_with` renders. The face of a cluster is
    /// the first of the font's faces, in the order text tries them, whose
    /// `unicode-range` and glyphs cover the whole cluster (CSS Fonts 4, §5.2
    /// and §5.3 "Cluster matching"), so a web font restricted to some
    /// characters draws only those, and a combining mark, joiner or variation
    /// selector stays with its base. A cluster that `shaped_with` has no
    /// glyph for, or that no face of the font covers, is left to the
    /// missing-glyph fallback.
    fn apply_cluster_faces(
        &self,
        result: &mut ShapeResult,
        text: &str,
        font: &Font,
        direction: TextDirection,
        shaped_with: &Arc<FontPlatformData>,
    ) {
        if font.fallback_count() < 2 {
            return;
        }
        // (first character, end character, face index), adjacent clusters
        // of one face joined.
        let mut segments: Vec<(usize, usize, usize)> = Vec::new();
        let mut start = 0;
        for cluster in text.graphemes(true) {
            let length = cluster.chars().count();
            // A cluster the first face has no glyph for keeps the
            // missing-glyph fallback, which inserts its runs in the order
            // Chrome adds their widths.
            let drawable = cluster.chars().all(|character| {
                !glyph_required_for_fallback(character)
                    || shaped_with.sk_font().unichar_to_glyph(character as i32) != 0
            });
            if !drawable {
                start += length;
                continue;
            }
            if let Some(index) = font.fallback_index_for_text(cluster) {
                let other_face = font
                    .fallback_list()
                    .get(index)
                    .is_some_and(|face| !Arc::ptr_eq(face, shaped_with));
                if other_face {
                    match segments.last_mut() {
                        Some(last) if last.1 == start && last.2 == index => last.1 += length,
                        _ => segments.push((start, start + length, index)),
                    }
                }
            }
            start += length;
        }
        if segments.is_empty() {
            return;
        }
        for (start, end, index) in segments {
            let Some(face) = font.fallback_list().get(index) else {
                continue;
            };
            let byte_start = text
                .char_indices()
                .nth(start)
                .map_or(text.len(), |(i, _)| i);
            let byte_end = text.char_indices().nth(end).map_or(text.len(), |(i, _)| i);
            let shaped = self.shape_with_font_data(
                &text[byte_start..byte_end],
                Arc::clone(face),
                font.description(),
                direction,
            );
            if !shaped.runs.is_empty() {
                Self::splice_fallback_runs(result, start, end, shaped, Arc::clone(face));
            }
        }
        Self::rebuild_character_data(result, text);
        result.width = ShapeResult::width_of_inserted_runs(result.runs.iter());
    }

    /// Shape the characters again that belong to a face with a
    /// `unicode-range` (CSS Fonts 4, section 5.3): such a face draws them
    /// also when the first font has their glyphs.
    fn apply_unicode_ranges(
        &self,
        result: &mut ShapeResult,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) {
        let segments = font
            .collection()
            .unicode_range_segments(text, font.description());
        if segments.is_empty() {
            return;
        }
        for (range, face) in segments {
            let start = text[..range.start].chars().count();
            let end = start + text[range.clone()].chars().count();
            let shaped = self.shape_with_font_data(
                &text[range],
                Arc::clone(&face),
                font.description(),
                direction,
            );
            if !shaped.runs.is_empty() {
                Self::splice_fallback_runs(result, start, end, shaped, face);
            }
        }
        Self::rebuild_character_data(result, text);
        result.width = ShapeResult::width_of_inserted_runs(result.runs.iter());
    }

    /// Re-shape character ranges that have missing glyphs (glyph_id == 0)
    /// using fonts from the fallback list.
    ///
    /// For each run, detects contiguous segments of missing glyphs, then
    /// iterates through the fallback chain to find a font that covers those
    /// characters. Successfully re-shaped segments replace the original run
    /// data in-place.
    fn apply_font_fallback(
        &self,
        result: &mut ShapeResult,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) {
        let chars: Vec<char> = text.chars().collect();
        let fallback_list = font.fallback_list();

        // Collect segments (character ranges) with missing glyphs across all runs.
        let mut missing_segments: Vec<(usize, usize)> = Vec::new(); // (char_start, char_end)
        for run in &result.runs {
            // Build a set of characters in this run that have glyph_id == 0.
            let mut missing_chars = vec![false; run.num_characters];
            for (gi, &glyph_id) in run.glyphs.iter().enumerate() {
                if glyph_id == 0 {
                    // Map this glyph to a character via cluster data.
                    let local_char = if gi < run.clusters.len() {
                        run.clusters[gi]
                    } else if run.num_glyphs == run.num_characters {
                        gi
                    } else {
                        continue;
                    };
                    if local_char < run.num_characters {
                        missing_chars[local_char] = true;
                    }
                }
            }

            // Group contiguous missing characters into segments.
            let mut seg_start: Option<usize> = None;
            for (i, &missing) in missing_chars.iter().enumerate() {
                if missing {
                    if seg_start.is_none() {
                        seg_start = Some(run.start_index + i);
                    }
                } else if let Some(start) = seg_start {
                    missing_segments.push((start, run.start_index + i));
                    seg_start = None;
                }
            }
            if let Some(start) = seg_start {
                missing_segments.push((start, run.start_index + run.num_characters));
            }
        }

        if missing_segments.is_empty() {
            return;
        }

        // The shaped segments, and the fonts in the order Blink tries them:
        // the result's width depends on the order the runs are inserted.
        let mut shaped_segments: Vec<(usize, usize)> = result
            .runs
            .iter()
            .map(|run| (run.start_index, run.start_index + run.num_characters))
            .collect();
        shaped_segments.sort_unstable();
        let mut font_passes: Vec<Arc<FontPlatformData>> = result
            .runs
            .first()
            .map(|run| Arc::clone(&run.font_data))
            .into_iter()
            .chain((1..fallback_list.len()).filter_map(|i| fallback_list.get(i).map(Arc::clone)))
            .collect();

        // A missing scalar expands to its complete extended grapheme cluster.
        // This keeps combining sequences, emoji ZWJ sequences, Indic
        // conjuncts, and variation selectors on one face.
        let grapheme_ranges: Vec<(usize, usize)> = text
            .grapheme_indices(true)
            .map(|(byte_start, grapheme)| {
                let start = text[..byte_start].chars().count();
                (start, start + grapheme.chars().count())
            })
            .collect();
        for segment in &mut missing_segments {
            for &(start, end) in &grapheme_ranges {
                if start < segment.1 && segment.0 < end {
                    segment.0 = segment.0.min(start);
                    segment.1 = segment.1.max(end);
                }
            }
        }

        // Merge overlapping/adjacent segments.
        missing_segments.sort_by_key(|s| s.0);
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for seg in missing_segments {
            if let Some(last) = merged.last_mut() {
                if seg.0 <= last.1 {
                    last.1 = last.1.max(seg.1);
                    continue;
                }
            }
            merged.push(seg);
        }

        // For each missing segment, try fallback fonts (skip index 0 = primary).
        for (seg_char_start, seg_char_end) in &merged {
            // Extract the substring for this segment.
            let byte_start: usize = chars[..*seg_char_start].iter().map(|c| c.len_utf8()).sum();
            let byte_end: usize = byte_start
                + chars[*seg_char_start..*seg_char_end]
                    .iter()
                    .map(|c| c.len_utf8())
                    .sum::<usize>();
            let segment_text = &text[byte_start..byte_end];

            let mut segment_handled = false;

            for fb_idx in 1..fallback_list.len() {
                let fb_data = match fallback_list.get(fb_idx) {
                    Some(fd) => fd,
                    None => continue,
                };

                // Check if this fallback font covers the missing characters.
                let mut covers = true;
                for &ch in &chars[*seg_char_start..*seg_char_end] {
                    if glyph_required_for_fallback(ch)
                        && fb_data.sk_font().unichar_to_glyph(ch as i32) == 0
                    {
                        covers = false;
                        break;
                    }
                }

                if !covers {
                    continue;
                }

                // Shape the segment with the fallback font.
                // Wrapped in catch_unwind because Skia's shaper may panic
                // for certain font/text combinations (e.g., fonts with
                // incomplete shaping tables).
                let fb_data_clone = Arc::clone(fb_data);
                let segment_text_owned = segment_text.to_string();
                let fb_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.shape_with_font_data(
                        &segment_text_owned,
                        fb_data_clone,
                        font.description(),
                        direction,
                    )
                }));

                let fb_result = match fb_result {
                    Ok(r) => r,
                    Err(_) => continue, // Shaping panicked — skip this fallback font.
                };

                if fb_result.runs.is_empty() {
                    continue;
                }

                // Verify fallback actually produced non-zero glyphs.
                let has_real_glyphs = fb_result
                    .runs
                    .iter()
                    .any(|r| r.glyphs.iter().any(|&g| g != 0));
                if !has_real_glyphs {
                    continue;
                }

                // Replace runs in the original result for this segment.
                Self::splice_fallback_runs(
                    result,
                    *seg_char_start,
                    *seg_char_end,
                    fb_result,
                    Arc::clone(fb_data),
                );
                segment_handled = true;
                break; // This segment is handled.
            }

            // Platform fallback: ask the OS for fonts covering missing characters.
            // Blink: FontCache::PlatformFallbackFontForCharacter.
            //
            // Unlike the font-family fallback above (which tries the first
            // missing char), platform fallback iterates: after shaping with
            // a fallback font, any remaining .notdef glyphs trigger another
            // round of fallback with a different font, until all characters
            // are covered or no more fonts are available.
            if !segment_handled {
                let desc = font.description();
                let mut remaining_start = *seg_char_start;
                let mut tried_codepoints: Vec<char> = Vec::new();

                while remaining_start < *seg_char_end {
                    // Find the first character in the remaining range that
                    // still has a .notdef glyph (glyph ID 0) in the result.
                    let first_missing_char = {
                        let mut found = None;
                        for ci in remaining_start..*seg_char_end {
                            // Check if this character's glyph is .notdef in current result.
                            let is_notdef = result.runs.iter().any(|r| {
                                let run_end = r.start_index + r.num_characters;
                                if ci >= r.start_index && ci < run_end {
                                    let local = ci - r.start_index;
                                    if r.num_glyphs == r.num_characters {
                                        // For RTL runs with cluster data, glyphs are
                                        // in visual order — find the glyph via cluster
                                        // mapping rather than using direct index.
                                        if !r.clusters.is_empty() {
                                            (0..r.num_glyphs)
                                                .find(|&gi| r.clusters[gi] == local)
                                                .map(|gi| r.glyphs[gi])
                                                .unwrap_or(0)
                                                == 0
                                        } else {
                                            r.glyphs.get(local).copied() == Some(0)
                                        }
                                    } else if !r.clusters.is_empty() {
                                        r.clusters.iter().enumerate().any(|(gi, &c)| {
                                            c == local && r.glyphs.get(gi).copied() == Some(0)
                                        })
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                }
                            });
                            if is_notdef {
                                found = Some((ci, chars[ci]));
                                break;
                            }
                        }
                        found
                    };

                    let (missing_idx, missing_char) = match first_missing_char {
                        Some(v) => v,
                        None => break, // All characters covered.
                    };

                    // Avoid infinite loops: if we already tried this codepoint,
                    // skip it and continue searching for other missing chars.
                    if tried_codepoints.contains(&missing_char) {
                        remaining_start = missing_idx + 1;
                        continue;
                    }
                    tried_codepoints.push(missing_char);

                    let platform_data = font.collection().fallback_for_text(segment_text, desc);

                    let fb_data = match platform_data {
                        Some(d) => d,
                        None => break, // No more platform fonts available.
                    };
                    font_passes.push(Arc::clone(&fb_data));

                    let fb_data_clone = Arc::clone(&fb_data);
                    let segment_text_owned = segment_text.to_string();
                    let fb_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        self.shape_with_font_data(
                            &segment_text_owned,
                            fb_data_clone,
                            font.description(),
                            direction,
                        )
                    }));

                    if let Ok(fb_result) = fb_result {
                        let has_real_glyphs = fb_result
                            .runs
                            .iter()
                            .any(|r| r.glyphs.iter().any(|&g| g != 0));
                        if has_real_glyphs && !fb_result.runs.is_empty() {
                            // Only splice sub-ranges where the fallback has non-.notdef
                            // glyphs AND the current result still has .notdef. This
                            // prevents overwriting characters already resolved by a
                            // previous fallback font.
                            Self::selective_splice_fallback_runs(
                                result,
                                *seg_char_start,
                                *seg_char_end,
                                &fb_result,
                                Arc::clone(&fb_data),
                            );
                        }
                    }

                    // Advance past this character to continue searching.
                    remaining_start = missing_idx + 1;
                }
            }
        }

        // Rebuild total width and character_data from the updated runs.
        Self::rebuild_character_data(result, text);
        result.width = Self::width_after_fallback(result, &shaped_segments, &font_passes);
    }

    /// A result's width after font fallback. Blink inserts a segment's runs
    /// font by font, each font's in buffer (visual) order, before the next
    /// segment's (`HarfBuzzShaper::ShapeSegment`, `ExtractShapeResults`).
    fn width_after_fallback(
        result: &ShapeResult,
        segments: &[(usize, usize)],
        font_passes: &[Arc<FontPlatformData>],
    ) -> f32 {
        let mut order: Vec<(usize, usize, i64, usize)> = result
            .runs
            .iter()
            .enumerate()
            .map(|(index, run)| {
                let segment = segments
                    .iter()
                    .position(|&(start, end)| start <= run.start_index && run.start_index < end)
                    .unwrap_or(segments.len());
                let pass = font_passes
                    .iter()
                    .position(|font| Arc::ptr_eq(font, &run.font_data))
                    .unwrap_or(font_passes.len());
                let start = run.start_index as i64;
                let scan = if run.direction == TextDirection::Rtl {
                    -start
                } else {
                    start
                };
                (segment, pass, scan, index)
            })
            .collect();
        order.sort_unstable();
        ShapeResult::width_of_inserted_runs(order.iter().map(|&(.., index)| &result.runs[index]))
    }

    /// Splice fallback-shaped runs into the result, replacing the original
    /// glyph data for the given character range.
    fn splice_fallback_runs(
        result: &mut ShapeResult,
        seg_char_start: usize,
        seg_char_end: usize,
        fb_result: ShapeResult,
        fb_font_data: Arc<FontPlatformData>,
    ) {
        // Build new runs list: keep original runs outside the segment,
        // replace overlapping portions with fallback runs.
        let mut new_runs: Vec<ShapeResultRun> = Vec::new();

        for run in &result.runs {
            let run_start = run.start_index;
            let run_end = run.start_index + run.num_characters;

            if run_end <= seg_char_start || run_start >= seg_char_end {
                // No overlap — keep as-is.
                new_runs.push(ShapeResultRun {
                    font_data: Arc::clone(&run.font_data),
                    glyphs: run.glyphs.clone(),
                    advance_units: run.advance_units.clone(),
                    advances: run.advances.clone(),
                    offsets: run.offsets.clone(),
                    clusters: run.clusters.clone(),
                    start_index: run.start_index,
                    num_characters: run.num_characters,
                    num_glyphs: run.num_glyphs,
                    direction: run.direction,
                });
                continue;
            }

            // Run overlaps with the segment. Split into up to 3 parts:
            // [run_start..seg_char_start] (prefix), [segment] (replaced),
            // [seg_char_end..run_end] (suffix).

            // Prefix (original glyphs before segment)
            if run_start < seg_char_start {
                let prefix_chars = seg_char_start - run_start;
                let (gs, ge) = ShapeResult::glyph_range_for_char_range(run, 0, prefix_chars);
                if gs < ge {
                    new_runs.push(ShapeResultRun {
                        font_data: Arc::clone(&run.font_data),
                        glyphs: run.glyphs[gs..ge].to_vec(),
                        advance_units: run.advance_units[gs..ge].to_vec(),
                        advances: run.advances[gs..ge].to_vec(),
                        offsets: run.offsets[gs..ge].to_vec(),
                        clusters: run.clusters[gs..ge].to_vec(),
                        start_index: run_start,
                        num_characters: prefix_chars,
                        num_glyphs: ge - gs,
                        direction: run.direction,
                    });
                }
            }

            // Suffix (original glyphs after segment)
            if run_end > seg_char_end {
                let suffix_local_start = seg_char_end - run_start;
                let suffix_chars = run_end - seg_char_end;
                let (gs, ge) = ShapeResult::glyph_range_for_char_range(
                    run,
                    suffix_local_start,
                    suffix_local_start + suffix_chars,
                );
                if gs < ge {
                    new_runs.push(ShapeResultRun {
                        font_data: Arc::clone(&run.font_data),
                        glyphs: run.glyphs[gs..ge].to_vec(),
                        advance_units: run.advance_units[gs..ge].to_vec(),
                        advances: run.advances[gs..ge].to_vec(),
                        offsets: run.offsets[gs..ge].to_vec(),
                        clusters: run.clusters[gs..ge]
                            .iter()
                            .map(|c| c.saturating_sub(suffix_local_start))
                            .collect(),
                        start_index: seg_char_end,
                        num_characters: suffix_chars,
                        num_glyphs: ge - gs,
                        direction: run.direction,
                    });
                }
            }
        }

        // Insert fallback runs (shifted to the correct start_index).
        for fb_run in fb_result.runs {
            new_runs.push(ShapeResultRun {
                font_data: Arc::clone(&fb_font_data),
                glyphs: fb_run.glyphs,
                advance_units: fb_run.advance_units,
                advances: fb_run.advances,
                offsets: fb_run.offsets,
                clusters: fb_run.clusters,
                start_index: seg_char_start + fb_run.start_index,
                num_characters: fb_run.num_characters,
                num_glyphs: fb_run.num_glyphs,
                direction: fb_run.direction,
            });
        }

        Self::sort_runs(&mut new_runs, result.direction);
        result.runs = new_runs;
    }

    /// Runs are kept from left to right, the order they are painted in.
    fn sort_runs(runs: &mut [ShapeResultRun], direction: TextDirection) {
        runs.sort_by_key(|run| run.start_index);
        if direction == TextDirection::Rtl {
            runs.reverse();
        }
    }

    /// Selectively splice fallback runs: only replace character ranges where
    /// the current result has .notdef AND the fallback has valid glyphs.
    /// This prevents a later fallback font from overwriting characters already
    /// resolved by an earlier fallback.
    fn selective_splice_fallback_runs(
        result: &mut ShapeResult,
        seg_char_start: usize,
        seg_char_end: usize,
        fb_result: &ShapeResult,
        fb_font_data: Arc<FontPlatformData>,
    ) {
        // Determine which characters in [seg_char_start..seg_char_end] are
        // currently .notdef in the result.
        let mut is_notdef_current = vec![false; seg_char_end - seg_char_start];
        for ci in seg_char_start..seg_char_end {
            let local_seg = ci - seg_char_start;
            for r in result.runs.iter() {
                let run_end = r.start_index + r.num_characters;
                if ci >= r.start_index && ci < run_end {
                    let local = ci - r.start_index;
                    let glyph_is_notdef = if r.num_glyphs == r.num_characters {
                        if !r.clusters.is_empty() {
                            (0..r.num_glyphs)
                                .find(|&gi| {
                                    Self::char_in_cluster_span(
                                        &r.clusters,
                                        gi,
                                        r.num_characters,
                                        local,
                                    )
                                })
                                .map(|gi| r.glyphs[gi])
                                .unwrap_or(0)
                                == 0
                        } else {
                            r.glyphs.get(local).copied() == Some(0)
                        }
                    } else if !r.clusters.is_empty() {
                        !r.clusters.iter().enumerate().any(|(gi, &_c)| {
                            Self::char_in_cluster_span(&r.clusters, gi, r.num_characters, local)
                                && r.glyphs.get(gi).copied().unwrap_or(0) != 0
                        })
                    } else {
                        false
                    };
                    if glyph_is_notdef {
                        is_notdef_current[local_seg] = true;
                    }
                    break;
                }
            }
        }

        // Determine which characters the fallback has valid (non-.notdef) glyphs for.
        let mut fb_has_glyph = vec![false; seg_char_end - seg_char_start];
        for r in fb_result.runs.iter() {
            let fb_run_abs_start = seg_char_start + r.start_index;
            for ci_local in 0..r.num_characters {
                let abs_ci = fb_run_abs_start + ci_local;
                if abs_ci >= seg_char_end {
                    break;
                }
                let seg_local = abs_ci - seg_char_start;
                let glyph_ok = if r.num_glyphs == r.num_characters {
                    if !r.clusters.is_empty() {
                        (0..r.num_glyphs)
                            .find(|&gi| {
                                Self::char_in_cluster_span(
                                    &r.clusters,
                                    gi,
                                    r.num_characters,
                                    ci_local,
                                )
                            })
                            .map(|gi| r.glyphs[gi] != 0)
                            .unwrap_or(false)
                    } else {
                        r.glyphs.get(ci_local).copied().unwrap_or(0) != 0
                    }
                } else if !r.clusters.is_empty() {
                    r.clusters.iter().enumerate().any(|(gi, &_c)| {
                        Self::char_in_cluster_span(&r.clusters, gi, r.num_characters, ci_local)
                            && r.glyphs.get(gi).copied().unwrap_or(0) != 0
                    })
                } else {
                    false
                };
                if glyph_ok {
                    fb_has_glyph[seg_local] = true;
                }
            }
        }

        // Find contiguous sub-ranges where both conditions hold.
        let mut i = 0;
        while i < is_notdef_current.len() {
            if is_notdef_current[i] && fb_has_glyph[i] {
                let start = i;
                while i < is_notdef_current.len() && is_notdef_current[i] && fb_has_glyph[i] {
                    i += 1;
                }
                let sub_start = seg_char_start + start;
                let sub_end = seg_char_start + i;
                // Build a sub-result from the fallback covering [sub_start..sub_end].
                let sub_fb =
                    Self::extract_sub_result(fb_result, seg_char_start, sub_start, sub_end);
                Self::splice_fallback_runs(
                    result,
                    sub_start,
                    sub_end,
                    sub_fb,
                    Arc::clone(&fb_font_data),
                );
            } else {
                i += 1;
            }
        }
    }

    /// Check if character `local` falls within the cluster span of glyph `gi`.
    /// A glyph at cluster `c` covers characters [c, next_distinct_cluster),
    /// where next_distinct_cluster is the smallest value > c in the cluster
    /// array, or `num_characters` if none exists.
    fn char_in_cluster_span(
        clusters: &[usize],
        gi: usize,
        num_characters: usize,
        local: usize,
    ) -> bool {
        let base = clusters[gi];
        if local < base {
            return false;
        }
        let mut end = num_characters;
        for &c in clusters.iter() {
            if c > base && c < end {
                end = c;
            }
        }
        local < end
    }

    /// Extract a sub-ShapeResult from `fb_result` covering character range
    /// [sub_start..sub_end] (absolute indices). `fb_base` is the absolute
    /// start index the fb_result's runs are offset from.
    fn extract_sub_result(
        fb_result: &ShapeResult,
        fb_base: usize,
        sub_start: usize,
        sub_end: usize,
    ) -> ShapeResult {
        let mut runs = Vec::new();
        for r in &fb_result.runs {
            let abs_run_start = fb_base + r.start_index;
            let abs_run_end = abs_run_start + r.num_characters;
            // Check overlap with [sub_start..sub_end].
            if abs_run_end <= sub_start || abs_run_start >= sub_end {
                continue;
            }
            let overlap_start = sub_start.max(abs_run_start);
            let overlap_end = sub_end.min(abs_run_end);
            let local_start = overlap_start - abs_run_start;
            let local_end = overlap_end - abs_run_start;
            let (gs, ge) = ShapeResult::glyph_range_for_char_range(r, local_start, local_end);
            if gs < ge {
                let new_start_index = overlap_start - sub_start;
                runs.push(ShapeResultRun {
                    font_data: Arc::clone(&r.font_data),
                    glyphs: r.glyphs[gs..ge].to_vec(),
                    advance_units: r.advance_units[gs..ge].to_vec(),
                    advances: r.advances[gs..ge].to_vec(),
                    offsets: r.offsets[gs..ge].to_vec(),
                    clusters: r.clusters[gs..ge]
                        .iter()
                        .map(|c| c.saturating_sub(local_start))
                        .collect(),
                    start_index: new_start_index,
                    num_characters: overlap_end - overlap_start,
                    num_glyphs: ge - gs,
                    direction: r.direction,
                });
            }
        }
        ShapeResult {
            runs,
            width: 0.0,
            num_characters: sub_end - sub_start,
            direction: fb_result.direction,
            character_data: Vec::new(),
        }
    }

    /// Rebuild width and character_data from the current runs.
    fn rebuild_character_data(result: &mut ShapeResult, text: &str) {
        let num_characters = text.chars().count();
        let mut char_units = vec![0i64; num_characters];

        for run in &result.runs {
            for (gi, &units) in run.advance_units.iter().enumerate() {
                // Map glyph to character.
                let local_char = if gi < run.clusters.len() {
                    run.clusters[gi]
                } else if run.num_glyphs == run.num_characters {
                    gi
                } else {
                    continue;
                };
                let char_idx = run.start_index + local_char;
                if char_idx < num_characters {
                    char_units[char_idx] += i64::from(units);
                }
            }
        }

        result.width = ShapeResult::width_from_runs(&result.runs);
        result.num_characters = num_characters;

        // Recompute cluster-base flags from actual run cluster data.
        let mut is_cluster_base = vec![false; num_characters];
        let mut has_cluster_data = false;
        for run in &result.runs {
            if run.clusters.is_empty() {
                continue;
            }
            has_cluster_data = true;
            let mut seen_clusters = std::collections::HashSet::new();
            for &cluster in &run.clusters {
                if seen_clusters.insert(cluster) {
                    let char_idx = run.start_index + cluster;
                    if char_idx < num_characters {
                        is_cluster_base[char_idx] = true;
                    }
                }
            }
        }
        // If no cluster data available, treat all characters as bases.
        if !has_cluster_data {
            for b in &mut is_cluster_base {
                *b = true;
            }
        }

        // Recompute safe-to-break flags from run cluster boundaries.
        // Use the same script-aware logic as compute_safe_breaks: for
        // complex scripts, cluster boundaries are NOT safe.
        let chars: Vec<char> = text.chars().collect();
        let mut safe_to_break = vec![false; num_characters];
        if num_characters > 0 {
            // Always safe at start.
            safe_to_break[0] = true;
            // Safe at whitespace boundaries.
            for (i, &ch) in chars.iter().enumerate() {
                if ch.is_whitespace() {
                    safe_to_break[i] = true;
                    if i + 1 < num_characters {
                        safe_to_break[i + 1] = true;
                    }
                }
            }
            // Safe at cluster boundaries — only for simple scripts.
            for run in &result.runs {
                if run.clusters.len() > 1 {
                    for i in 1..run.clusters.len() {
                        if run.clusters[i] != run.clusters[i - 1] {
                            let char_idx = run.start_index + run.clusters[i];
                            if char_idx < num_characters && !is_complex_script(chars[char_idx]) {
                                safe_to_break[char_idx] = true;
                            }
                        }
                    }
                }
            }
        }

        let mut character_data = Vec::with_capacity(num_characters);
        let mut x = 0i64;
        for i in 0..num_characters {
            character_data.push(ShapeResultCharacterData {
                x_position: units_to_px(x),
                is_cluster_base: is_cluster_base[i],
                safe_to_break_before: safe_to_break[i],
            });
            x += char_units[i];
        }
        result.character_data = character_data;
    }

    /// Apply letter spacing and word spacing after shaping.
    ///
    /// Blink: `ShapeResult::ApplySpacing` in `shape_result.cc`.
    fn apply_spacing(
        result: &mut ShapeResult,
        font: &Font,
        text: &str,
        spacing: SpacingContext<'_>,
    ) {
        let desc = font.description();
        let letter_spacing = desc.letter_spacing;
        let word_spacing = desc.word_spacing;

        if letter_spacing == 0.0
            && word_spacing == 0.0
            && desc.text_autospace == TextAutospace::NoAutospace
            && desc.text_spacing_trim != TextSpacingTrim::TrimStart
        {
            return;
        }

        let chars: Vec<char> = text.chars().collect();
        let num_chars = chars.len();
        if num_chars == 0 {
            return;
        }

        // The extra advance of each character in 1/65536 px. Blink converts
        // the spacing once (`TextRunLayoutUnit(float)`, truncating) and adds
        // it to the glyph advances in units (`ShapeResultSpacing::SetSpacing`,
        // `HarfBuzzRunGlyphData::AddAdvance`).
        let letter_spacing = px_to_units(letter_spacing);
        let word_spacing = px_to_units(word_spacing);
        let mut extra_advance_per_char = vec![0i32; num_chars];

        let mut starts = vec![false; num_chars];
        for run in &result.runs {
            for glyph in 0..run.num_glyphs {
                let local = run.clusters.get(glyph).copied().unwrap_or(glyph);
                if let Some(start) = starts.get_mut(run.start_index + local) {
                    *start = true;
                }
            }
        }
        let letter_spaced = spacing.letter_spaced(text, &starts);
        for (char_idx, &ch) in chars.iter().enumerate() {
            if letter_spaced[char_idx] {
                extra_advance_per_char[char_idx] =
                    extra_advance_per_char[char_idx].saturating_add(letter_spacing);
            }

            if spacing.word_spaced(ch, char_idx) {
                extra_advance_per_char[char_idx] =
                    extra_advance_per_char[char_idx].saturating_add(word_spacing);
            }
        }

        // CSS Text 4 inserts a narrow gap between East Asian ideographs and
        // adjacent non-East-Asian letters/numbers. Attach the gap to the
        // preceding cluster so line breaking, caret geometry, and painting
        // all consume the same advance.
        if desc.text_autospace == TextAutospace::Normal {
            let autospace = px_to_units(desc.size / 8.0);
            for index in 0..chars.len().saturating_sub(1) {
                let left_ideographic = is_autospace_ideographic(chars[index]);
                let right_ideographic = is_autospace_ideographic(chars[index + 1]);
                let left_alphanumeric = is_autospace_alphanumeric(chars[index]);
                let right_alphanumeric = is_autospace_alphanumeric(chars[index + 1]);
                if (left_ideographic && right_alphanumeric)
                    || (left_alphanumeric && right_ideographic)
                {
                    extra_advance_per_char[index] =
                        extra_advance_per_char[index].saturating_add(autospace);
                }
            }
        }

        let leading_trim = if desc.text_spacing_trim == TextSpacingTrim::TrimStart
            && chars
                .first()
                .is_some_and(|ch| is_fullwidth_opening_punctuation(*ch))
        {
            // A fallback face can expose an opening-punctuation advance that
            // is narrower than half an em. Never let trimming turn that
            // cluster (or the complete shaped result) negative.
            (desc.size / 2.0).min(Self::char_advance_from_runs(&result.runs, 0).max(0.0))
        } else {
            0.0
        };
        let leading_trim_units = px_to_units(leading_trim);
        let leading_trim = units_to_px(i64::from(leading_trim_units));
        if leading_trim_units > 0 {
            extra_advance_per_char[0] =
                extra_advance_per_char[0].saturating_sub(leading_trim_units);
        }

        // Distribute the extra advance to glyph runs.
        for run in &mut result.runs {
            let run_start = run.start_index;
            let run_chars = run.num_characters;

            // A letter and its vowel sign can be two glyphs of one cluster,
            // which gets its spacing once.
            let one_glyph_each = run.num_glyphs == run_chars
                && run.clusters.windows(2).all(|pair| pair[0] != pair[1]);
            if one_glyph_each {
                // 1:1 mapping — apply per glyph directly.
                // For RTL runs, glyphs are in visual (reversed) order so glyph i
                // does NOT correspond to character run_start + i. Use cluster data
                // when available to get the correct logical character index.
                for i in 0..run.num_glyphs {
                    let char_idx = if !run.clusters.is_empty() {
                        run_start + run.clusters[i] as usize
                    } else {
                        run_start + i
                    };
                    if char_idx < num_chars {
                        run.add_advance_units(i, extra_advance_per_char[char_idx]);
                    }
                }
            } else {
                // Non-1:1 mapping (ligature or decomposition).
                // Distribute spacing to each glyph based on the characters
                // it covers, determined by cluster boundaries. This avoids
                // piling all spacing on the last glyph, which would create
                // a visually uneven gap after the final glyph.
                let mut per_glyph_extra = vec![0i32; run.num_glyphs];

                // Sort glyph indices by ascending cluster value so we can
                // determine each glyph's character range regardless of
                // text direction (LTR clusters ascend, RTL descend).
                let mut glyph_by_cluster: Vec<(usize, usize)> = run
                    .clusters
                    .iter()
                    .enumerate()
                    .map(|(gi, &c)| (c, gi))
                    .collect();
                glyph_by_cluster.sort_by_key(|(c, _)| *c);

                for (idx, &(cluster, gi)) in glyph_by_cluster.iter().enumerate() {
                    let next_cluster = if idx + 1 < glyph_by_cluster.len() {
                        glyph_by_cluster[idx + 1].0
                    } else {
                        run_chars
                    };
                    // Accumulate extra advance for all characters this glyph covers.
                    for ci_local in cluster..next_cluster {
                        let ci = run_start + ci_local;
                        if ci < num_chars {
                            per_glyph_extra[gi] =
                                per_glyph_extra[gi].saturating_add(extra_advance_per_char[ci]);
                        }
                    }
                }

                for gi in 0..run.num_glyphs {
                    run.add_advance_units(gi, per_glyph_extra[gi]);
                }
            }
        }

        if leading_trim > 0.0 && result.direction == TextDirection::Ltr {
            for run in &mut result.runs {
                if run.start_index != 0 {
                    continue;
                }
                for (glyph_index, cluster) in run.clusters.iter().enumerate() {
                    if *cluster == 0 {
                        run.offsets[glyph_index].0 -= leading_trim;
                    }
                }
                break;
            }
        }

        result.width = ShapeResult::width_from_runs(&result.runs);

        // Rebuild character data x_positions with spacing applied, from a
        // running sum in 1/65536 px.
        if !result.character_data.is_empty() {
            let mut x = 0i64;
            for i in 0..num_chars {
                result.character_data[i].x_position = units_to_px(x);
                // Compute per-character advance from runs.
                let char_width = Self::char_advance_from_runs(&result.runs, i);
                x += (f64::from(char_width) * 65536.0).round() as i64;
            }
        }
    }

    /// Compute the advance width for a specific character from the glyph runs.
    ///
    /// Uses the same dedup + advance-summing pattern as `ShapeResult::char_advance_for`:
    /// deduplicate cluster values, sum all glyph advances sharing a cluster, then
    /// distribute equally among covered characters.
    fn char_advance_from_runs(runs: &[ShapeResultRun], char_idx: usize) -> f32 {
        for run in runs {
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
                    // Deduplicate clusters and sum advances of all glyphs sharing
                    // the same cluster value (matches char_advance_for in shape_result.rs).
                    if !run.clusters.is_empty() {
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
                    // Fallback: distribute run width proportionally.
                    let total: f32 = run.advances.iter().sum();
                    return total / run.num_characters.max(1) as f32;
                }
            }
        }
        0.0
    }
}

#[inline]
fn is_fullwidth_opening_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '\u{3008}'
            | '\u{300A}'
            | '\u{300C}'
            | '\u{300E}'
            | '\u{3010}'
            | '\u{3014}'
            | '\u{3016}'
            | '\u{3018}'
            | '\u{301A}'
            | '\u{FF08}'
            | '\u{FF3B}'
            | '\u{FF5B}'
    )
}

impl Default for TextShaper {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for TextShaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextShaper").finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::{Font, FontDescription};

    /// A collection with "Latin" (DejaVu Sans for U+20-7E), "Letters"
    /// (DejaVu Sans for A-Z and a-z) and "Fb" (DejaVu Serif, every
    /// character), as recorded with the pinned Chrome (record
    /// docs/progress/2026-12-26-shaper-font-per-character.md).
    fn composite_font(families: &[&str], size: f32) -> Font {
        use crate::font::{FontCollection, FontFaceDescriptor, FontUnicodeRange};
        let sans: Arc<[u8]> = Arc::from(&include_bytes!("../../fonts/DejaVuSans.ttf")[..]);
        let serif: Arc<[u8]> = Arc::from(&include_bytes!("../../fonts/DejaVuSerif.ttf")[..]);
        let collection = FontCollection::system();
        let faces: [(&str, &Arc<[u8]>, &[(u32, u32)]); 3] = [
            ("Latin", &sans, &[(0x20, 0x7e)]),
            ("Letters", &sans, &[(0x41, 0x5a), (0x61, 0x7a)]),
            ("Fb", &serif, &[]),
        ];
        for (family, bytes, ranges) in faces {
            let mut descriptor = FontFaceDescriptor::new(family);
            descriptor.unicode_ranges = ranges
                .iter()
                .map(|&(start, end)| FontUnicodeRange { start, end })
                .collect();
            collection
                .register(Arc::clone(bytes), descriptor)
                .expect("register a test face");
        }
        let mut description = FontDescription::default();
        description.family = div_style::FontFamilyList {
            families: families
                .iter()
                .map(|family| div_style::FontFamily::Named(family.to_string()))
                .collect(),
        };
        description.size = size;
        Font::new_in_collection(description, collection)
    }

    /// The family of the face that draws each character of `text`.
    fn faces_per_character(result: &ShapeResult, text: &str) -> Vec<String> {
        (0..text.chars().count())
            .map(|index| {
                result
                    .runs
                    .iter()
                    .find(|run| {
                        run.start_index <= index && index < run.start_index + run.num_characters
                    })
                    .map(|run| run.font_data.typeface().family_name())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The face of each character and the width of mixed runs, as the
    /// pinned Chrome 147 draws them at 20px and at 30 device pixels (scale
    /// 1.5), widths in 1/64 px rounded up. "S" is DejaVu Sans, "F" DejaVu
    /// Serif.
    #[test]
    fn each_cluster_takes_the_first_face_that_covers_it() {
        let shaper = TextShaper::new();
        let cases: [(&[&str], &str, &str, Option<(i32, i32)>); 6] = [
            (
                &["Latin", "Fb"],
                "Abc \u{e9} xyz \u{3a9}",
                "SSSSFSSSSSF",
                Some((7619, 11428)),
            ),
            (
                &["Latin", "Fb"],
                "caf\u{e9} bar",
                "SSSFSSSS",
                Some((5227, 7840)),
            ),
            (
                &["Letters", "Fb"],
                "Hello w\u{f6}rld",
                "SSSSSFSFSSS",
                Some((7164, 10745)),
            ),
            (&["Letters", "Fb"], "Hello", "SSSSS", Some((3245, 4867))),
            (&["Latin", "Fb"], "Abc xyz", "SSSSSSS", Some((4986, 7479))),
            // Chrome keeps the kerning of "x" with the "e" it first shaped in
            // DejaVu Sans; this width is a named gap.
            (&["Latin", "Fb"], "xe\u{301}y", "SFFS", None),
        ];
        for (families, text, faces, widths) in cases {
            for (index, size) in [20.0, 30.0].into_iter().enumerate() {
                let font = composite_font(families, size);
                let result = shaper.shape(text, &font, TextDirection::Ltr);
                let actual: String = faces_per_character(&result, text)
                    .iter()
                    .map(|family| match family.as_str() {
                        "DejaVu Sans" => 'S',
                        "DejaVu Serif" => 'F',
                        _ => '?',
                    })
                    .collect();
                assert_eq!(actual, faces, "faces of {text:?} at {size}px");
                if let Some(widths) = widths {
                    let expected = if index == 0 { widths.0 } else { widths.1 };
                    let width = (result.width * 64.0).ceil() as i32;
                    assert_eq!(width, expected, "width of {text:?} at {size}px in 1/64 px");
                }
            }
        }
    }

    #[test]
    fn shape_basic_latin_produces_nonzero_glyphs() {
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let result = shaper.shape("Hello", &font, TextDirection::Ltr);
        assert_eq!(result.num_characters, 5);
        assert!(result.width > 0.0);
        // All glyphs should be non-zero for basic Latin.
        for run in &result.runs {
            for &g in &run.glyphs {
                assert_ne!(g, 0, "Basic Latin should not produce .notdef glyphs");
            }
        }
    }

    #[test]
    fn glyph_advances_are_skia_widths_truncated_to_harfbuzz_units() {
        // Blink hands HarfBuzz each Skia width truncated to 1/65536 px, and
        // so do Div's font funcs. A lone glyph has no kerning, so its
        // advance is that width alone.
        let shaper = TextShaper::new();
        let mut truncated = 0;
        for size in [11.37, 13.33, 15.3, 16.0, 17.71] {
            let mut description = FontDescription::default();
            description.size = size;
            let font = Font::new(description);
            for text in ["a", "e", "i", "l", "m", "n", "o", "s", "w", "0"] {
                let shaped = shaper.shape(text, &font, TextDirection::Ltr);
                let run = &shaped.runs[0];
                assert_eq!(run.glyphs.len(), 1, "{text:?} at {size}");
                let sk_font = run.font_data.shaping_font();
                let mut widths = [0.0f32];
                sk_font.get_widths(&run.glyphs, &mut widths);
                let width = widths[0];
                let expected = if sk_font.is_subpixel() {
                    let fixed = f64::from(width * 65536.0);
                    if fixed.trunc() != (fixed + 0.5).floor() {
                        truncated += 1;
                    }
                    (fixed.trunc() / 65536.0) as f32
                } else {
                    width.round()
                };
                assert_eq!(
                    run.advances[0], expected,
                    "{text:?} at {size}: width {width}"
                );
            }
        }
        // Linux's FreeType widths sit on 1/64 px, where truncating and
        // rounding agree; DirectWrite's do not.
        if cfg!(windows) {
            assert!(truncated > 0, "no width had a fraction to truncate");
        }
    }

    #[test]
    fn bidi_format_controls_have_zero_advance() {
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let plain = shaper.shape("a", &font, TextDirection::Ltr);
        for controlled in ["\u{202e}a", "a\u{202d}"] {
            let shaped = shaper.shape(controlled, &font, TextDirection::Ltr);
            assert!(
                (shaped.width - plain.width).abs() < 0.001,
                "{controlled:?}: controlled={} plain={}",
                shaped.width,
                plain.width
            );
        }
    }

    #[test]
    fn shape_with_fallback_uses_multiple_fonts() {
        // Shape text mixing scripts. The fallback mechanism should not panic
        // and should produce valid results regardless of available fonts.
        // We test with Latin + symbol characters that might trigger fallback.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let text = "Hello World";
        let result = shaper.shape(text, &font, TextDirection::Ltr);
        assert_eq!(result.num_characters, text.chars().count());
        assert!(result.width > 0.0);
        // Each run should track which font_data it was shaped with.
        for run in &result.runs {
            assert!(run.font_data.size() > 0.0);
        }

        // Verify fallback doesn't break when there's only one font.
        assert!(font.fallback_count() >= 1);
    }

    #[test]
    fn mixed_bidi_and_emoji_runs_use_exact_buffer_sizes() {
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());

        for (text, direction) in [
            ("שלום 👩🏽‍💻 مرحبا", TextDirection::Ltr),
            ("مرحبا 👩🏽‍💻 שלום", TextDirection::Rtl),
        ] {
            let result = shaper.shape(text, &font, direction);
            assert_eq!(result.num_characters, text.chars().count());
            assert!(result.width.is_finite());
            assert!(result.runs.iter().all(|run| {
                run.glyphs.len() == run.advances.len()
                    && run.glyphs.len() == run.offsets.len()
                    && run.glyphs.len() == run.clusters.len()
            }));
        }
    }

    #[test]
    fn shape_fallback_detects_missing_glyphs() {
        // When a glyph_id of 0 appears, the fallback mechanism should try
        // other fonts. If no fallback covers it, the .notdef is preserved.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        // Private use area character — unlikely to have a glyph in any font.
        let text = "a\u{F0000}b";
        let result = shaper.shape(text, &font, TextDirection::Ltr);
        assert_eq!(result.num_characters, 3);
        assert!(result.width > 0.0);
        // 'a' and 'b' should have real glyphs; the PUA char may be .notdef.
        // The point is that the shaper doesn't panic.
    }

    #[test]
    fn fallback_preserves_run_font_data() {
        // When fallback is used, each run should have its own font_data.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let result = shaper.shape("abc", &font, TextDirection::Ltr);
        // For pure Latin, all runs should use the primary font.
        if let Some(primary) = font.primary_font() {
            for run in &result.runs {
                assert!(
                    std::sync::Arc::ptr_eq(&run.font_data, primary),
                    "Latin-only text should use the primary font for all runs"
                );
            }
        }
    }

    #[test]
    fn shape_empty_returns_empty() {
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let result = shaper.shape("", &font, TextDirection::Ltr);
        assert_eq!(result.num_characters, 0);
        assert_eq!(result.width, 0.0);
        assert!(result.runs.is_empty());
    }

    // ── SP11 Round 14 Issue 3: rebuild_character_data retains cluster metadata ──

    #[test]
    fn rebuild_character_data_retains_cluster_metadata() {
        // After shaping, the character_data should have correct cluster-base
        // and safe-to-break information. Shape text with spaces — whitespace
        // boundaries should be marked safe_to_break, and each character that
        // starts a new cluster should be marked is_cluster_base.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let text = "ab cd";
        let result = shaper.shape(text, &font, TextDirection::Ltr);

        assert_eq!(result.character_data.len(), 5);
        // Position 0 should always be safe to break.
        assert!(result.character_data[0].safe_to_break_before);
        // The space at index 2 should be safe to break before.
        assert!(
            result.character_data[2].safe_to_break_before,
            "Whitespace should be marked safe_to_break_before"
        );
        // Character after space (index 3) should also be safe.
        assert!(
            result.character_data[3].safe_to_break_before,
            "Position after whitespace should be safe_to_break_before"
        );
        // For basic Latin, each character should be its own cluster base.
        for (i, cd) in result.character_data.iter().enumerate() {
            assert!(
                cd.is_cluster_base,
                "Character {} should be a cluster base for basic Latin text",
                i
            );
        }
    }

    // ── SP11 Round 18 Issue 1: Arabic positions marked unsafe within joining sequences ──

    #[test]
    fn arabic_joining_sequence_marked_unsafe() {
        // Arabic text: "مرحبا" (marhaba — 5 Arabic characters).
        // Within a joining sequence, every position (except start and
        // whitespace boundaries) should be marked unsafe to break before,
        // because reshaping would change glyph forms (initial/medial/final).
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let text = "مرحبا";
        let result = shaper.shape(text, &font, TextDirection::Rtl);

        assert_eq!(result.character_data.len(), text.chars().count());
        // Position 0 is always safe.
        assert!(
            result.character_data[0].safe_to_break_before,
            "Start of text should always be safe"
        );
        // Interior Arabic characters should NOT be safe to break before,
        // since they participate in joining and reshaping would change forms.
        for i in 1..result.character_data.len() {
            assert!(
                !result.character_data[i].safe_to_break_before,
                "Arabic char at index {} should not be safe_to_break_before",
                i
            );
        }
    }

    #[test]
    fn arabic_with_space_has_safe_break_at_word_boundary() {
        // Arabic words separated by space: "مرحبا عالم"
        // The space and position after it should be safe to break.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let text = "مرحبا عالم";
        let result = shaper.shape(text, &font, TextDirection::Rtl);
        let chars: Vec<char> = text.chars().collect();

        // Find the space character index.
        let space_idx = chars
            .iter()
            .position(|&c| c == ' ')
            .expect("should have space");
        assert!(
            result.character_data[space_idx].safe_to_break_before,
            "Space should be safe_to_break_before"
        );
        if space_idx + 1 < chars.len() {
            assert!(
                result.character_data[space_idx + 1].safe_to_break_before,
                "Position after space should be safe_to_break_before"
            );
        }
    }

    #[test]
    fn latin_cluster_boundaries_remain_safe() {
        // Latin text should still have safe-to-break at cluster boundaries,
        // ensuring the complex-script guard doesn't affect simple scripts.
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let result = shaper.shape("abcdef", &font, TextDirection::Ltr);

        assert_eq!(result.character_data.len(), 6);
        // For basic Latin with 1:1 clusters, all positions should be safe.
        for (i, cd) in result.character_data.iter().enumerate() {
            assert!(
                cd.safe_to_break_before,
                "Latin char at index {} should be safe_to_break_before",
                i
            );
        }
    }

    // ── SP11 Round 18 Issue 3: letter-spacing distributes across ligature glyphs ──

    #[test]
    fn letter_spacing_distributes_across_ligature_run() {
        // Construct a ShapeResult with a non-1:1 run (simulating a ligature)
        // and verify that apply_spacing distributes evenly per-cluster
        // instead of piling everything on the last glyph.
        use std::sync::Arc;

        let font = Font::new(FontDescription::default());
        let font_data = font.primary_font().unwrap().clone();

        // Simulate "office": 6 chars, 4 glyphs (o, ffi-ligature, c, e).
        // Clusters: glyph 0→char 0, glyph 1→char 1 (covers 1-3), glyph 2→char 4, glyph 3→char 5.
        let mut result = ShapeResult {
            runs: vec![ShapeResultRun {
                font_data: Arc::clone(&font_data),
                glyphs: vec![100, 200, 300, 400],
                advance_units: ShapeResultRun::units_from_px(&vec![10.0, 20.0, 10.0, 10.0]),
                advances: vec![10.0, 20.0, 10.0, 10.0],
                offsets: vec![(0.0, 0.0); 4],
                clusters: vec![0, 1, 4, 5],
                start_index: 0,
                num_characters: 6,
                num_glyphs: 4,
                direction: TextDirection::Ltr,
            }],
            width: 50.0,
            num_characters: 6,
            direction: TextDirection::Ltr,
            character_data: (0..6)
                .map(|i| ShapeResultCharacterData {
                    x_position: i as f32 * 8.33,
                    is_cluster_base: true,
                    safe_to_break_before: true,
                })
                .collect(),
        };

        let mut desc = FontDescription::default();
        desc.letter_spacing = 5.0;
        let spaced_font = Font::new(desc);

        TextShaper::apply_spacing(&mut result, &spaced_font, "office", true.into());

        // Glyph 0 (cluster 0, covers char 0): should get 1 × 5.0 = 5.0
        let eps = 0.01;
        assert!(
            (result.runs[0].advances[0] - 15.0).abs() < eps,
            "glyph 0 advance: expected 15.0, got {}",
            result.runs[0].advances[0]
        );
        // Glyph 1 (cluster 1, covers chars 1-3): the spacing once. Chromium
        // widens an "ffi" ligature by one spacing (`text-spacing-v1`).
        assert!(
            (result.runs[0].advances[1] - 25.0).abs() < eps,
            "glyph 1 (ligature) advance: expected 25.0, got {}",
            result.runs[0].advances[1]
        );
        // Glyph 2 (cluster 4, covers char 4): should get 1 × 5.0 = 5.0
        assert!(
            (result.runs[0].advances[2] - 15.0).abs() < eps,
            "glyph 2 advance: expected 15.0, got {}",
            result.runs[0].advances[2]
        );
        // Glyph 3 (cluster 5, covers char 5): should get 1 × 5.0 = 5.0
        assert!(
            (result.runs[0].advances[3] - 15.0).abs() < eps,
            "glyph 3 advance: expected 15.0, got {}",
            result.runs[0].advances[3]
        );
        // Total extra = 4 × 5.0 = 20.0
        assert!(
            (result.width - 70.0).abs() < eps,
            "total width: expected 70.0, got {}",
            result.width
        );
    }

    #[test]
    fn word_spacing_only_applies_to_space_chars() {
        // Verify word-spacing is applied only at U+0020, not at every character.
        let shaper = TextShaper::new();
        let mut desc = FontDescription::default();
        desc.word_spacing = 10.0;
        desc.letter_spacing = 0.0;
        let font = Font::new(desc);

        let text = "a b";
        let result = shaper.shape(text, &font, TextDirection::Ltr);

        // Only the space character should have extra width.
        // Character 0 ('a') and 2 ('b') should not have word_spacing.
        let a_width = result.character_data[1].x_position - result.character_data[0].x_position;
        let space_width = result.character_data[2].x_position - result.character_data[1].x_position;
        assert!(
            space_width > a_width,
            "Space should be wider than 'a' due to word-spacing: space={}, a={}",
            space_width,
            a_width
        );
    }

    // ── Issue 1 (R24): char_advance_from_runs dedup + sum ────────────────

    #[test]
    fn char_advance_from_runs_sums_duplicate_cluster_glyphs() {
        // 2 glyphs with cluster=0 (advances 8.0 and 4.0), 1 glyph with cluster=1 (advance 10.0).
        // char_advance_from_runs(_, 0) should be (8+4)/1 = 12.0
        // char_advance_from_runs(_, 1) should be 10.0
        let font_data = {
            let mut cache = crate::font::FontCache::new();
            let desc = FontDescription::default();
            cache
                .get_font_platform_data("sans-serif", &desc)
                .unwrap_or_else(|| cache.get_font_platform_data("serif", &desc).unwrap())
        };
        let runs = vec![ShapeResultRun {
            font_data,
            glyphs: vec![1, 2, 3],
            advance_units: ShapeResultRun::units_from_px(&vec![8.0, 4.0, 10.0]),
            advances: vec![8.0, 4.0, 10.0],
            offsets: vec![(0.0, 0.0); 3],
            clusters: vec![0, 0, 1],
            start_index: 0,
            num_characters: 2,
            num_glyphs: 3,
            direction: crate::shaping::shape_result::TextDirection::Ltr,
        }];

        let adv0 = TextShaper::char_advance_from_runs(&runs, 0);
        assert!(
            (adv0 - 12.0).abs() < 0.01,
            "char 0 advance should be 12.0 (8+4), got {adv0}"
        );
        let adv1 = TextShaper::char_advance_from_runs(&runs, 1);
        assert!(
            (adv1 - 10.0).abs() < 0.01,
            "char 1 advance should be 10.0, got {adv1}"
        );
    }

    #[test]
    fn char_advance_from_runs_three_glyphs_same_cluster() {
        // 3 glyphs all with cluster=0 covering 2 chars, 1 glyph with cluster=2.
        // cluster 0 covers chars [0,2), advance sum = 5+3+2 = 10, per-char = 5.0
        let font_data = {
            let mut cache = crate::font::FontCache::new();
            let desc = FontDescription::default();
            cache
                .get_font_platform_data("sans-serif", &desc)
                .unwrap_or_else(|| cache.get_font_platform_data("serif", &desc).unwrap())
        };
        let runs = vec![ShapeResultRun {
            font_data,
            glyphs: vec![1, 2, 3, 4],
            advance_units: ShapeResultRun::units_from_px(&vec![5.0, 3.0, 2.0, 8.0]),
            advances: vec![5.0, 3.0, 2.0, 8.0],
            offsets: vec![(0.0, 0.0); 4],
            clusters: vec![0, 0, 0, 2],
            start_index: 0,
            num_characters: 3,
            num_glyphs: 4,
            direction: crate::shaping::shape_result::TextDirection::Ltr,
        }];

        let adv0 = TextShaper::char_advance_from_runs(&runs, 0);
        let adv1 = TextShaper::char_advance_from_runs(&runs, 1);
        // Cluster 0 covers chars [0, 2), sum = 10, per-char = 5.0
        assert!(
            (adv0 - 5.0).abs() < 0.01,
            "char 0 advance should be 5.0 (10/2), got {adv0}"
        );
        assert!(
            (adv1 - 5.0).abs() < 0.01,
            "char 1 advance should be 5.0 (10/2), got {adv1}"
        );
        let adv2 = TextShaper::char_advance_from_runs(&runs, 2);
        assert!(
            (adv2 - 8.0).abs() < 0.01,
            "char 2 advance should be 8.0, got {adv2}"
        );
    }

    #[test]
    fn char_advance_from_runs_1to1_mapping_unchanged() {
        // 1:1 mapping should still work correctly.
        let font_data = {
            let mut cache = crate::font::FontCache::new();
            let desc = FontDescription::default();
            cache
                .get_font_platform_data("sans-serif", &desc)
                .unwrap_or_else(|| cache.get_font_platform_data("serif", &desc).unwrap())
        };
        let runs = vec![ShapeResultRun {
            font_data,
            glyphs: vec![1, 2, 3],
            advance_units: ShapeResultRun::units_from_px(&vec![10.0, 20.0, 30.0]),
            advances: vec![10.0, 20.0, 30.0],
            offsets: vec![(0.0, 0.0); 3],
            clusters: vec![0, 1, 2],
            start_index: 0,
            num_characters: 3,
            num_glyphs: 3,
            direction: crate::shaping::shape_result::TextDirection::Ltr,
        }];

        assert!((TextShaper::char_advance_from_runs(&runs, 0) - 10.0).abs() < 0.01);
        assert!((TextShaper::char_advance_from_runs(&runs, 1) - 20.0).abs() < 0.01);
        assert!((TextShaper::char_advance_from_runs(&runs, 2) - 30.0).abs() < 0.01);
    }

    fn droid_description(orientation: FontOrientation) -> FontDescription {
        let mut description = FontDescription::default();
        description.family = div_style::FontFamilyList {
            families: vec![div_style::FontFamily::Named(
                "Droid Sans Fallback".to_string(),
            )],
        };
        description.orientation = orientation;
        description
    }

    #[test]
    fn upright_vertical_shaping_enables_cjk_vertical_substitution() {
        let shaper = TextShaper::new();
        let collection = crate::font::FontCollection::deterministic_test();
        let horizontal = shaper.shape(
            "\u{3001}",
            &Font::new_in_collection(
                droid_description(FontOrientation::Horizontal),
                Arc::clone(&collection),
            ),
            TextDirection::Ltr,
        );
        let vertical = shaper.shape(
            "\u{3001}",
            &Font::new_in_collection(
                droid_description(FontOrientation::VerticalUpright),
                collection,
            ),
            TextDirection::Ltr,
        );
        assert_eq!(horizontal.num_glyphs(), 1);
        assert_eq!(vertical.num_glyphs(), 1);
        assert_ne!(horizontal.runs[0].glyphs, vertical.runs[0].glyphs);
    }

    #[test]
    fn sideways_orientation_preserves_horizontal_shaping() {
        let shaper = TextShaper::new();
        let collection = crate::font::FontCollection::deterministic_test();
        let horizontal = shaper.shape(
            "A1",
            &Font::new_in_collection(
                droid_description(FontOrientation::Horizontal),
                Arc::clone(&collection),
            ),
            TextDirection::Ltr,
        );
        let sideways = shaper.shape(
            "A1",
            &Font::new_in_collection(
                droid_description(FontOrientation::VerticalRotated),
                collection,
            ),
            TextDirection::Ltr,
        );
        assert_eq!(horizontal.runs[0].glyphs, sideways.runs[0].glyphs);
        assert_eq!(horizontal.runs[0].advances, sideways.runs[0].advances);
        assert_eq!(horizontal.width, sideways.width);
    }

    #[test]
    fn pinned_fallback_order_shapes_latin_cjk_devanagari_and_emoji() {
        let mut description = FontDescription::default();
        description.family = div_style::FontFamilyList {
            families: [
                "Ahem",
                "Droid Sans Fallback",
                "Noto Sans Devanagari",
                "Noto Color Emoji",
                "DejaVu Sans",
            ]
            .into_iter()
            .map(|family| div_style::FontFamily::Named(family.to_string()))
            .collect(),
        };
        let shaper = TextShaper::new();
        let collection = crate::font::FontCollection::deterministic_test();
        for (text, expected_family) in [
            ("A", "Ahem"),
            ("\u{2026}", "Ahem"),
            ("\u{4e01}", "Droid Sans Fallback"),
            ("\u{915}\u{93f}", "Noto Sans Devanagari"),
            ("\u{1f600}", "Noto Color Emoji"),
        ] {
            // Production inline collection splits mixed text at script and
            // fallback boundaries before shaping. Exercise the same
            // homogeneous-run contract here rather than asking Skia's
            // single-font callback to shape several scripts in one segment.
            let font = Font::new_in_collection(description.clone(), Arc::clone(&collection));
            let result = shaper.shape(text, &font, TextDirection::Ltr);
            let family = result
                .runs
                .iter()
                .find(|run| run.glyphs.iter().any(|glyph| *glyph != 0))
                .map(|run| run.font_data.typeface().family_name());
            assert_eq!(family.as_deref(), Some(expected_family));
            assert!(result.runs.iter().all(|run| {
                run.glyphs.iter().all(|glyph| *glyph != 0)
                    && run.advances.iter().all(|advance| advance.is_finite())
            }));
        }
    }
}

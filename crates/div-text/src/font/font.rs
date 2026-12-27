//! A font as text uses it: a description and the faces it resolves to.
//!
//! Specification: CSS Fonts 4, §5 "Font Matching Algorithm".

use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use super::collection::FontCollection;
use super::description::FontDescription;
use super::fallback::{needs_glyph, FontFallbackList};
use super::metrics::FontMetrics;
use super::platform::FontPlatformData;

/// A [`FontDescription`] with the faces that render it.
pub struct Font {
    description: FontDescription,
    fallback_list: FontFallbackList,
}

impl Font {
    /// Resolves `description` among the faces registered in `collection` and
    /// the installed fonts.
    pub fn new_in_collection(
        mut description: FontDescription,
        collection: Arc<FontCollection>,
    ) -> Self {
        let fallback_list = FontFallbackList::new_in_collection(&description, collection);
        if fallback_list.is_empty() {
            super::missing::report();
        }
        // Faces found later for single characters match the same x-height.
        description.resolved_from_font_aspect = fallback_list.resolved_from_font_aspect();
        Self {
            description,
            fallback_list,
        }
    }

    /// Resolves `description` among the installed fonts.
    pub fn new(description: FontDescription) -> Self {
        Self::new_in_collection(description, FontCollection::system())
    }

    /// The collection the faces were resolved in.
    #[inline]
    pub fn collection(&self) -> &Arc<FontCollection> {
        self.fallback_list.collection()
    }

    /// What the text asked for.
    #[inline]
    pub fn description(&self) -> &FontDescription {
        &self.description
    }

    /// The size the description asks for, in CSS pixels.
    #[inline]
    pub fn size(&self) -> f32 {
        self.description.size
    }

    /// The first available font (CSS Fonts 4, §5.2 "Matching font styles"), or
    /// what stands in for it. `None` when no face resolved.
    #[inline]
    pub fn primary_font(&self) -> Option<&Arc<FontPlatformData>> {
        self.fallback_list.primary()
    }

    /// The metrics of the first available font, which font-relative lengths
    /// and `line-height` use (CSS Fonts 4, §5.2).
    #[inline]
    pub fn font_metrics(&self) -> Option<&FontMetrics> {
        self.primary_font().map(|font| font.metrics())
    }

    /// The faces of this font, the primary face first.
    #[inline]
    pub fn fallback_list(&self) -> &FontFallbackList {
        &self.fallback_list
    }

    /// The number of faces, the primary face included.
    #[inline]
    pub fn fallback_count(&self) -> usize {
        self.fallback_list.len()
    }

    /// The index in [`Font::fallback_list`] of the first face, in the order
    /// text tries them, that supports all of `text` (CSS Fonts 4, §5.2 and
    /// §5.3).
    ///
    /// Text that needs no glyph stays in the primary face. `None` when no
    /// face of the list supports the text, which leaves it to installed font
    /// fallback.
    pub fn fallback_index_for_text(&self, text: &str) -> Option<usize> {
        self.fallback_list.index_for_text(text)
    }

    /// The face that renders `cluster`: one of this font's faces, else an
    /// installed font, else the primary face with its missing-character glyph
    /// (CSS Fonts 4, §5.2).
    fn font_for_cluster(&self, cluster: &str) -> Option<Arc<FontPlatformData>> {
        self.fallback_index_for_text(cluster)
            .and_then(|index| self.fallback_list.get(index).cloned())
            .or_else(|| {
                self.collection()
                    .fallback_for_text(cluster, &self.description)
            })
            .or_else(|| self.primary_font().cloned())
    }

    /// The width of `text` in CSS pixels before shaping: the glyph advances
    /// alone, without kerning, ligatures, letter spacing or word spacing.
    ///
    /// Each grapheme cluster is measured in the face that renders it (CSS
    /// Fonts 4, §5.3 "Cluster matching"). Characters that are not drawn, such
    /// as controls and joiners, have no width.
    ///
    /// The width of each cluster, the sum of its glyphs' advances, is cut to
    /// whole 1/65536 px. The cut widths are added exactly, and the total is
    /// rounded to an `f32` once. The rule is taken from recordings of Chrome 147:
    /// calculated with it from the font file and rounded up to 1/64 px, the
    /// width of 1000 letters `n` is the recorded one at all 20 sizes of
    /// `advance-truncation-v1`. The recorded widths of texts in several faces
    /// (`multi-run-width-v1`) can differ in the last digits of the `f32`.
    pub fn width(&self, text: &str) -> f32 {
        const UNITS_PER_PX: f64 = 65_536.0;
        let units: i64 = text
            .graphemes(true)
            .map(|cluster| (f64::from(self.cluster_width(cluster)) * UNITS_PER_PX) as i64)
            .sum();
        (units as f64 / UNITS_PER_PX) as f32
    }

    fn cluster_width(&self, cluster: &str) -> f32 {
        let drawn: String = cluster
            .chars()
            .filter(|&character| needs_glyph(character))
            .collect();
        if drawn.is_empty() {
            return 0.0;
        }
        self.font_for_cluster(cluster)
            .map_or(0.0, |font| font.sk_font().measure_str(&drawn, None).0)
    }
}

impl std::fmt::Debug for Font {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Font")
            .field("description", &self.description)
            .field("fallback_list", &self.fallback_list)
            .finish()
    }
}

#[cfg(test)]
mod unit_tests {
    use div_style::{FontFamily, FontFamilyList, FontSizeAdjust};

    use super::*;

    fn font(families: &[&str], size: f32) -> Font {
        let families = families
            .iter()
            .map(|&family| FontFamily::Named(family.into()))
            .collect();
        Font::new_in_collection(
            FontDescription::with_family_and_size(FontFamilyList { families }, size),
            FontCollection::deterministic_test(),
        )
    }

    #[test]
    fn metrics_and_size_come_from_the_primary_face_and_the_description() {
        let font = font(&["Ahem", "DejaVu Sans"], 20.0);
        let primary = font.primary_font().expect("Ahem");
        assert_eq!(primary.typeface().family_name(), "Ahem");
        assert_eq!(font.font_metrics(), Some(primary.metrics()));
        assert_eq!(font.size(), 20.0);
        assert_eq!(font.fallback_count(), 2);
        assert_eq!(font.fallback_list().len(), 2);
    }

    #[test]
    fn from_font_reaches_the_description() {
        let mut description =
            FontDescription::with_family_and_size(FontFamilyList::single("DejaVu Sans"), 20.0);
        description.size_adjust = FontSizeAdjust::FromFont;
        let font = Font::new_in_collection(description, FontCollection::deterministic_test());
        assert!(font.description().resolved_from_font_aspect.is_some());
        assert_eq!(font.size(), 20.0);
    }

    #[test]
    fn debug_output_shows_the_family() {
        assert!(format!("{:?}", font(&["Ahem"], 20.0)).contains("Ahem"));
    }

    /// Widths that Chrome 147 measured on Linux and on Windows.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    mod recorded_widths {
        use super::*;

        /// An Ahem space at 20px, from `text-measure-spaces` in
        /// `canvas-traces-v1`. Every letter of the font is as wide.
        ///
        /// The font makes them 1000 units wide in an em of 1000 units. The
        /// recorded 19.999984741210938 is what rounding to whole numbers twice
        /// gives: 20 * 64 * 65536 / 1000 = 83886.08 to 83886, and
        /// 1000 * 83886 / 64 = 1310718.75 to 1310719, in 1/65536 px.
        #[cfg(target_os = "linux")]
        const AHEM_ADVANCE: f32 = 1_310_719.0 / 65_536.0;
        /// An Ahem space at 20px, from the same trace.
        #[cfg(target_os = "windows")]
        const AHEM_ADVANCE: f32 = 20.0;

        /// `XXXXXXXЖXXXXXXXXX` in `17.3px Ahem, DejaVu Sans`, from
        /// `multi-run-width-v1`: 295.1152038574219. Adding the advances in
        /// `f32` gives 295.115234375.
        #[cfg(target_os = "linux")]
        const TWO_SCRIPTS: f32 = 295.1152;
        /// The same text on Windows: 295.2637939453125. Adding the advances in
        /// `f32` gives 295.26397705078125.
        #[cfg(target_os = "windows")]
        const TWO_SCRIPTS: f32 = 295.2638;

        #[test]
        fn width_adds_the_advances() {
            let font = font(&["Ahem"], 20.0);
            assert_eq!(font.width(""), 0.0);
            assert_eq!(font.width("X"), AHEM_ADVANCE);
            assert_eq!(font.width("XXX"), 3.0 * AHEM_ADVANCE);
        }

        #[test]
        fn width_above_256px_is_as_recorded() {
            let font = font(&["Ahem", "DejaVu Sans"], 17.3);
            assert_eq!(font.width("XXXXXXXЖXXXXXXXXX"), TWO_SCRIPTS);
        }

        /// An inline block with 1000 letters `n` in DejaVu Sans at 13.33px, from
        /// `advance-truncation-v1`, which is Windows only. The recorded widths are
        /// whole 1/64 px, and layout rounds a text's width up to them. Without the
        /// cut to 1/65536 px, the exact sum gives 8448.421875, and a sum in `f32`
        /// 8448.34375.
        #[cfg(target_os = "windows")]
        #[test]
        fn width_cuts_each_advance_to_whole_units() {
            let width = font(&["DejaVu Sans"], 13.33).width(&"n".repeat(1000));
            assert_eq!((width * 64.0).ceil() / 64.0, 8448.40625);
        }

        #[test]
        fn width_has_no_spacing() {
            let mut description =
                FontDescription::with_family_and_size(FontFamilyList::single("Ahem"), 20.0);
            description.letter_spacing = 5.0;
            description.word_spacing = 7.0;
            let font = Font::new_in_collection(description, FontCollection::deterministic_test());
            assert_eq!(font.width("X X"), 3.0 * AHEM_ADVANCE);
        }

        #[test]
        fn width_leaves_out_characters_that_are_not_drawn() {
            let font = font(&["Ahem"], 20.0);
            assert_eq!(
                font.width("\u{202A}X\u{200D}X\u{202C}\n"),
                2.0 * AHEM_ADVANCE
            );
        }

        #[test]
        fn width_uses_the_face_that_renders_each_cluster() {
            let both = font(&["Ahem", "Noto Sans Devanagari"], 20.0);
            assert_eq!(both.fallback_index_for_text("X"), Some(0));
            assert_eq!(both.fallback_index_for_text("क"), Some(1));
            // The letter is 1561 units wide in an em of 2048 units, which gives
            // whole 1/65536 px at this size.
            let ka = 1561.0 * 20.0 / 2048.0;
            assert_eq!(both.width("क"), ka);
            assert_eq!(both.width("Xक"), AHEM_ADVANCE + ka);
        }
    }
}

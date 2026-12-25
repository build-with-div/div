//! A bounded cache of shaping results, owned by a font collection.
//!
//! Layout shapes the same short texts again and again: once to measure a
//! box, again to place its lines, and again on the next frame. Shaping is a
//! function of the text, its direction, the font description (features,
//! language, sizes, spacing, orientation and device scale among them), the
//! resolved fonts and the collection's registered faces, so a result is
//! reused only when all of these are the same.
//!
//! A result keeps its fonts alive, and a font can be much larger than the
//! result: one with vertical metrics holds a table of all its glyphs. So the
//! cache has two bounds, one for the bytes of the results and one for the
//! number of distinct fonts. Without the second, a text whose size keeps
//! changing would keep every font it was ever shaped with.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::Hasher;
use std::sync::Arc;

use super::{ShapeResult, ShapeResultCharacterData, ShapeResultRun, TextDirection, TextShaper};
use crate::font::instance_key::{hash_description, same_description};
use crate::font::{Font, FontDescription, FontPlatformData};

/// How many bytes of results a collection keeps unless told otherwise. The
/// fonts they use are not in this figure; [`MAX_HELD_FONTS`] bounds them.
pub(crate) const DEFAULT_SHAPE_CACHE_LIMIT: usize = 16 * 1024 * 1024;

/// How many distinct fonts the results may keep alive: as many as the
/// collection's cache of font instances holds.
const MAX_HELD_FONTS: usize = 256;

/// What a [`ShapeCache`] holds and how it has been used.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShapeCacheStats {
    /// Results held.
    pub entries: usize,
    /// Estimated bytes held, without the fonts.
    pub bytes: usize,
    /// Fonts kept alive, counted once in each generation.
    pub fonts: usize,
    /// Lookups that found a result.
    pub hits: u64,
    /// Lookups that found none.
    pub misses: u64,
}

/// The shaped texts of one resolved font.
struct FontShapes {
    description: FontDescription,
    /// Holding the fonts keeps their addresses from being reused, so
    /// comparing addresses compares fonts.
    fonts: Vec<Arc<FontPlatformData>>,
    left_to_right: HashMap<Box<str>, Arc<ShapeResult>>,
    right_to_left: HashMap<Box<str>, Arc<ShapeResult>>,
}

impl FontShapes {
    fn new(font: &Font) -> Self {
        Self {
            description: font.description().clone(),
            fonts: font.fallback_list().iter().cloned().collect(),
            left_to_right: HashMap::new(),
            right_to_left: HashMap::new(),
        }
    }

    fn is_for(&self, font: &Font) -> bool {
        self.fonts.len() == font.fallback_count()
            && self
                .fonts
                .iter()
                .zip(font.fallback_list().iter())
                .all(|(held, wanted)| Arc::ptr_eq(held, wanted))
            && same_description(&self.description, font.description())
    }

    fn texts(&mut self, direction: TextDirection) -> &mut HashMap<Box<str>, Arc<ShapeResult>> {
        if direction.is_ltr() {
            &mut self.left_to_right
        } else {
            &mut self.right_to_left
        }
    }

    fn cost(&self) -> usize {
        std::mem::size_of::<Self>() + self.fonts.len() * std::mem::size_of::<usize>()
    }
}

/// Results by the hash of their font's description.
#[derive(Default)]
struct Shapes {
    fonts: HashMap<u64, Vec<FontShapes>>,
    /// Every font the descriptions and the results use, by address.
    held: HashMap<*const FontPlatformData, Arc<FontPlatformData>>,
    entries: usize,
    bytes: usize,
}

impl Shapes {
    fn find(&mut self, hash: u64, font: &Font) -> Option<&mut FontShapes> {
        self.fonts
            .get_mut(&hash)?
            .iter_mut()
            .find(|shapes| shapes.is_for(font))
    }

    /// The fonts that keeping `result` would add to the ones held.
    fn fonts_added_by(&self, font: &Font, result: &ShapeResult) -> Vec<Arc<FontPlatformData>> {
        let mut added: Vec<Arc<FontPlatformData>> = Vec::new();
        let used_by_runs = result.runs.iter().map(|run| &run.font_data);
        for data in font.fallback_list().iter().chain(used_by_runs) {
            if !self.held.contains_key(&Arc::as_ptr(data))
                && !added.iter().any(|known| Arc::ptr_eq(known, data))
            {
                added.push(Arc::clone(data));
            }
        }
        added
    }

    fn insert(
        &mut self,
        hash: u64,
        font: &Font,
        direction: TextDirection,
        text: &str,
        result: Arc<ShapeResult>,
        added_fonts: Vec<Arc<FontPlatformData>>,
    ) {
        for data in added_fonts {
            self.held.insert(Arc::as_ptr(&data), data);
        }
        let cost = result_cost(text, &result);
        let bucket = self.fonts.entry(hash).or_default();
        let index = bucket
            .iter()
            .position(|shapes| shapes.is_for(font))
            .unwrap_or_else(|| {
                bucket.push(FontShapes::new(font));
                self.bytes += bucket[bucket.len() - 1].cost();
                bucket.len() - 1
            });
        if bucket[index]
            .texts(direction)
            .insert(text.into(), result)
            .is_none()
        {
            self.entries += 1;
            self.bytes += cost;
        }
    }
}

/// The estimated bytes one result keeps alive, without its shared fonts.
fn result_cost(text: &str, result: &ShapeResult) -> usize {
    use std::mem::{size_of, size_of_val};
    let runs: usize = result
        .runs
        .iter()
        .map(|run| {
            size_of::<ShapeResultRun>()
                + size_of_val(run.glyphs.as_slice())
                + size_of_val(run.advances.as_slice())
                + size_of_val(run.advance_units.as_slice())
                + size_of_val(run.offsets.as_slice())
                + size_of_val(run.clusters.as_slice())
        })
        .sum();
    text.len()
        + size_of::<(Box<str>, Arc<ShapeResult>)>()
        + size_of::<ShapeResult>()
        + result.character_data.len() * size_of::<ShapeResultCharacterData>()
        + runs
}

/// Shaping results in two generations. New and reused results go to the
/// recent one. When it holds half of either limit it becomes the older one and
/// the previous older one is dropped, so what was not used for a while goes.
pub(crate) struct ShapeCache {
    limit: usize,
    recent: Shapes,
    older: Shapes,
    hits: u64,
    misses: u64,
}

impl ShapeCache {
    pub(crate) fn new() -> Self {
        Self {
            limit: DEFAULT_SHAPE_CACHE_LIMIT,
            recent: Shapes::default(),
            older: Shapes::default(),
            hits: 0,
            misses: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.recent = Shapes::default();
        self.older = Shapes::default();
    }

    pub(crate) fn set_limit(&mut self, bytes: usize) {
        self.limit = bytes;
        self.clear();
    }

    pub(crate) fn stats(&self) -> ShapeCacheStats {
        ShapeCacheStats {
            entries: self.recent.entries + self.older.entries,
            bytes: self.recent.bytes + self.older.bytes,
            fonts: self.recent.held.len() + self.older.held.len(),
            hits: self.hits,
            misses: self.misses,
        }
    }

    fn get(
        &mut self,
        hash: u64,
        font: &Font,
        direction: TextDirection,
        text: &str,
    ) -> Option<Arc<ShapeResult>> {
        let recent = self
            .recent
            .find(hash, font)
            .and_then(|shapes| shapes.texts(direction).get(text).cloned());
        if recent.is_some() {
            self.hits += 1;
            return recent;
        }
        let Some(result) = self
            .older
            .find(hash, font)
            .and_then(|shapes| shapes.texts(direction).remove(text))
        else {
            self.misses += 1;
            return None;
        };
        self.hits += 1;
        self.older.entries -= 1;
        self.older.bytes -= result_cost(text, &result);
        self.insert(hash, font, direction, text, Arc::clone(&result));
        Some(result)
    }

    fn insert(
        &mut self,
        hash: u64,
        font: &Font,
        direction: TextDirection,
        text: &str,
        result: Arc<ShapeResult>,
    ) {
        let half = self.limit / 2;
        // One long text must not push every short one out.
        if result_cost(text, &result) > half / 4 {
            return;
        }
        let mut added_fonts = self.recent.fonts_added_by(font, &result);
        let too_many_fonts = !added_fonts.is_empty()
            && self.recent.entries > 0
            && self.recent.held.len() + added_fonts.len() > MAX_HELD_FONTS / 2;
        if self.recent.bytes >= half || too_many_fonts {
            self.older = std::mem::take(&mut self.recent);
            added_fonts = self.recent.fonts_added_by(font, &result);
        }
        self.recent
            .insert(hash, font, direction, text, result, added_fonts);
    }
}

impl TextShaper {
    /// [`Self::shape`], reusing the result when the font's collection has
    /// shaped the same text with the same font before.
    pub fn shape_shared(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) -> Arc<ShapeResult> {
        let mut hasher = DefaultHasher::new();
        hash_description(font.description(), &mut hasher);
        let hash = hasher.finish();

        let collection = font.collection();
        let (generation, found) = collection.with_shape_cache(|generation, cache| {
            (generation, cache.get(hash, font, direction, text))
        });
        if let Some(result) = found {
            return result;
        }
        let result = Arc::new(self.shape(text, font, direction));
        collection.with_shape_cache(|now, cache| {
            // A face registered meanwhile may change the result.
            if now == generation {
                cache.insert(hash, font, direction, text, Arc::clone(&result));
            }
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::FontCollection;
    use div_style::{FontFamilyList, FontFeature, GenericFontFamily};

    fn sans(size: f32) -> FontDescription {
        FontDescription::with_family_and_size(
            FontFamilyList::generic(GenericFontFamily::SansSerif),
            size,
        )
    }

    fn assert_same(shared: &ShapeResult, plain: &ShapeResult, what: &str) {
        assert_eq!(format!("{shared:?}"), format!("{plain:?}"), "{what}");
    }

    const TEXTS: [&str; 6] = [
        "office",
        "a b  c",
        "AV To. 1/2",
        "\u{5d0}\u{5d1} abc",
        "\u{645}\u{631}\u{62d}\u{628}\u{627}",
        "x\u{301} \u{1f600} \u{65e5}\u{672c}",
    ];

    #[test]
    fn everything_that_changes_a_result_is_in_the_key() {
        let changes: [fn(&mut FontDescription); 13] = [
            |_| {},
            |d| d.size = 21.0,
            |d| d.specified_size = 21.0,
            |d| d.device_scale_factor = 1.5,
            |d| d.letter_spacing = 1.5,
            |d| d.word_spacing = 3.0,
            |d| d.weight = div_style::FontWeight::BOLD,
            |d| d.kerning = div_style::FontKerning::None,
            |d| d.locale = Some("ar".into()),
            |d| d.variant_ligatures.common = div_style::LigatureState::Disabled,
            |d| d.family = FontFamilyList::generic(GenericFontFamily::Monospace),
            |d| d.orientation = div_style::FontOrientation::VerticalUpright,
            |d| {
                d.feature_settings.push(FontFeature {
                    tag: *b"liga",
                    value: 0,
                })
            },
        ];
        let collection = FontCollection::system();
        let shaper = TextShaper::new();
        // The second round reads what the first one stored.
        for round in 0..2 {
            for (index, change) in changes.iter().enumerate() {
                let mut description = sans(16.0);
                change(&mut description);
                let font = Font::new_in_collection(description, Arc::clone(&collection));
                for text in TEXTS {
                    for direction in [TextDirection::Ltr, TextDirection::Rtl] {
                        assert_same(
                            &shaper.shape_shared(text, &font, direction),
                            &shaper.shape(text, &font, direction),
                            &format!("round {round}, change {index}, {text:?} {direction:?}"),
                        );
                    }
                }
            }
        }
        let stats = collection.shape_cache_stats();
        let lookups = (changes.len() * TEXTS.len() * 2) as u64;
        assert_eq!((stats.hits, stats.misses), (lookups, lookups));
        assert_eq!(stats.entries as u64, lookups);
    }

    #[test]
    fn a_registered_face_empties_the_cache() {
        let collection = FontCollection::system();
        let shaper = TextShaper::new();
        let font = Font::new_in_collection(sans(16.0), Arc::clone(&collection));
        let first = shaper.shape_shared("text", &font, TextDirection::Ltr);
        assert!(Arc::ptr_eq(
            &first,
            &shaper.shape_shared("text", &font, TextDirection::Ltr)
        ));
        let face = crate::font::FontFaceDescriptor::new("Registered");
        let bytes: Arc<[u8]> = include_bytes!("../../fonts/Ahem.ttf").as_slice().into();
        collection.register(bytes, face).expect("register Ahem");
        assert_eq!(collection.shape_cache_stats().entries, 0);
        assert!(!Arc::ptr_eq(
            &first,
            &shaper.shape_shared("text", &font, TextDirection::Ltr)
        ));
    }

    #[test]
    fn the_cache_stays_within_its_limit_and_keeps_what_is_used() {
        const LIMIT: usize = 64 * 1024;
        let collection = FontCollection::system();
        collection.set_shape_cache_limit(LIMIT);
        let shaper = TextShaper::new();
        let font = Font::new_in_collection(sans(16.0), Arc::clone(&collection));
        let used = shaper.shape_shared("used", &font, TextDirection::Ltr);
        for n in 0..2_000 {
            shaper.shape_shared(&format!("text {n}"), &font, TextDirection::Ltr);
            assert!(Arc::ptr_eq(
                &used,
                &shaper.shape_shared("used", &font, TextDirection::Ltr)
            ));
            assert!(collection.shape_cache_stats().bytes <= LIMIT + LIMIT / 4);
        }
        let stats = collection.shape_cache_stats();
        assert!(stats.entries < 2_000 && stats.entries > 10, "{stats:?}");

        // A text too long for the cache is shaped, not stored.
        let long = "long ".repeat(4_000);
        shaper.shape_shared(&long, &font, TextDirection::Ltr);
        assert_eq!(collection.shape_cache_stats().entries, stats.entries);
    }

    #[test]
    fn a_text_whose_size_keeps_changing_does_not_keep_every_font() {
        use std::sync::Weak;

        const SIZES: usize = 2_000;
        let collection = FontCollection::system();
        let shaper = TextShaper::new();
        let steady = Font::new_in_collection(sans(16.0), Arc::clone(&collection));
        let used = shaper.shape_shared("used", &steady, TextDirection::Ltr);
        let mut seen: HashMap<*const FontPlatformData, Weak<FontPlatformData>> = HashMap::new();
        let mut made = 0;
        for step in 0..SIZES {
            let size = 10.0 + step as f32 * 0.02;
            let font = Font::new_in_collection(sans(size), Arc::clone(&collection));
            let result = shaper.shape_shared("zoom \u{65e5}\u{672c}", &font, TextDirection::Ltr);
            for run in &result.runs {
                let known = seen.get(&Arc::as_ptr(&run.font_data));
                if known.map_or(true, |known| known.strong_count() == 0) {
                    made += 1;
                    seen.insert(Arc::as_ptr(&run.font_data), Arc::downgrade(&run.font_data));
                }
            }
            assert!(collection.shape_cache_stats().fonts <= MAX_HELD_FONTS);
            // What is used all the time stays.
            assert!(Arc::ptr_eq(
                &used,
                &shaper.shape_shared("used", &steady, TextDirection::Ltr)
            ));
        }
        let alive = seen.values().filter(|font| font.strong_count() > 0).count();
        println!("{made} fonts made, {alive} alive");
        // Nearby sizes can share a font, and whether the ideographs come from a
        // second face depends on the system.
        assert!(made > 4 * MAX_HELD_FONTS, "{made} fonts made");
        // The collection keeps up to 256 instances of its own.
        assert!(alive <= MAX_HELD_FONTS + 256, "{alive} fonts alive");
    }

    #[test]
    fn many_texts_that_fall_back_to_one_face_stay_cached() {
        let collection = FontCollection::system();
        for (bytes, start, end) in [
            (include_bytes!("../../fonts/Ahem.ttf").as_slice(), 0, 0xff),
            (
                include_bytes!("../../fonts/DejaVuSans.ttf").as_slice(),
                0x400,
                0x4ff,
            ),
        ] {
            let mut face = crate::font::FontFaceDescriptor::new("Two faces");
            face.unicode_ranges = vec![crate::font::FontUnicodeRange { start, end }];
            collection.register(bytes.into(), face).expect("register");
        }
        let family = div_style::FontFamily::Named("Two faces".to_owned());
        let description =
            FontDescription::with_family_and_size(FontFamilyList::new([family]).unwrap(), 16.0);
        let font = Font::new_in_collection(description, Arc::clone(&collection));
        let shaper = TextShaper::new();
        // Ahem, the first face, has no Cyrillic.
        let letter = |n: u32| char::from_u32(0x430 + n).unwrap();
        let labels: Vec<String> = (0..300)
            .map(|n| [letter(n / 32), letter(n % 32)].iter().collect())
            .collect();
        for label in &labels {
            let result = shaper.shape_shared(label, &font, TextDirection::Ltr);
            assert!(result.runs.iter().all(|run| !run.glyphs.contains(&0)));
        }
        for label in &labels {
            shaper.shape_shared(label, &font, TextDirection::Ltr);
        }
        let stats = collection.shape_cache_stats();
        assert_eq!((stats.hits, stats.misses), (300, 300), "{stats:?}");
        assert!(stats.fonts < 10, "{stats:?}");
    }

    #[test]
    fn a_limit_of_zero_turns_the_cache_off() {
        let collection = FontCollection::system();
        collection.set_shape_cache_limit(0);
        let shaper = TextShaper::new();
        let font = Font::new_in_collection(sans(16.0), Arc::clone(&collection));
        for _ in 0..2 {
            shaper.shape_shared("text", &font, TextDirection::Ltr);
        }
        let stats = collection.shape_cache_stats();
        assert_eq!((stats.entries, stats.hits, stats.misses), (0, 0, 2));
    }
}

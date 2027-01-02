//! The faces a description resolves to, in the order text tries them.
//!
//! Specification: CSS Fonts 4, §5 "Font Matching Algorithm".

use std::cmp::Reverse;
use std::sync::Arc;

use div_style::{FontFamily, FontFamilyList, FontSizeAdjust};
use skia_safe::Font as SkFont;

use super::collection::{family_name, FontCollection};
use super::description::FontDescription;
use super::platform::FontPlatformData;

/// The faces of a description's families, the primary face first.
///
/// The primary face is the first available font: the first one whose
/// `unicode-range` does not exclude the space, or the default font when there
/// is none (CSS Fonts 4, §5.2 "Matching font styles"). When no default font
/// resolves either, the first face takes its place.
///
/// The other faces keep the order in which text tries them, which is the order
/// of their families in `font-family`.
///
/// A composite font (§4.5.1 "Using character ranges to define composite
/// fonts") is not complete here. Of a family with several faces for different
/// ranges, the list has the face the collection resolves first and, only when
/// that one's range excludes the space, the face with the space, the last
/// defined of the two first. Characters that only another face of the family
/// covers go to the next family.
pub struct FontFallbackList {
    fonts: Vec<Arc<FontPlatformData>>,
    /// How many of the other faces text tries before the primary face.
    tried_before_primary: usize,
    resolved_from_font_aspect: Option<f32>,
    // Rust drops fields in declaration order: the faces go before the
    // collection that made them.
    collection: Arc<FontCollection>,
}

impl FontFallbackList {
    /// Resolves `description` among the faces registered in `collection` and
    /// the installed fonts.
    ///
    /// `font-size-adjust: from-font` takes the aspect value (CSS Fonts 4,
    /// §2.6 "Relative sizing") from the primary face, so that face keeps its
    /// size and the others are resized to match its x-height.
    pub fn new_in_collection(
        description: &FontDescription,
        collection: Arc<FontCollection>,
    ) -> Self {
        // An aspect found for another list says nothing about this one.
        let mut description = description.clone();
        description.resolved_from_font_aspect = None;
        let mut matched = MatchedFonts::resolve(&collection, &description);
        if description.size_adjust == FontSizeAdjust::FromFont {
            let primary = matched.fonts.first().cloned();
            description.resolved_from_font_aspect = primary.as_deref().and_then(aspect_value);
            if description.resolved_from_font_aspect.is_some() {
                matched = MatchedFonts::resolve(&collection, &description);
                if let (Some(resized), Some(primary)) = (matched.fonts.first_mut(), primary) {
                    *resized = primary;
                }
            }
        }
        Self {
            fonts: matched.fonts,
            tried_before_primary: matched.tried_before_primary,
            resolved_from_font_aspect: description.resolved_from_font_aspect,
            collection,
        }
    }

    /// Resolves `description` among the installed fonts.
    pub fn new(description: &FontDescription) -> Self {
        Self::new_in_collection(description, FontCollection::system())
    }

    /// The collection the faces were resolved in.
    #[inline]
    pub fn collection(&self) -> &Arc<FontCollection> {
        &self.collection
    }

    /// The aspect value `font-size-adjust: from-font` stands for in this
    /// list. `None` for every other value, and for a primary face without a
    /// usable x-height.
    pub(crate) fn resolved_from_font_aspect(&self) -> Option<f32> {
        self.resolved_from_font_aspect
    }

    /// The first available font, which gives a line its metrics (CSS Fonts 4,
    /// §5.2), or what stands in for it. `None` when no face resolved.
    #[inline]
    pub fn primary(&self) -> Option<&Arc<FontPlatformData>> {
        self.fonts.first()
    }

    /// The index of the first face, in the order text tries them, that
    /// supports all of `text` (CSS Fonts 4, §5.2 "Matching font styles" and
    /// §5.3 "Cluster matching").
    ///
    /// Text that needs no glyph stays in the primary face. `None` leaves the
    /// text to installed font fallback.
    pub(super) fn index_for_text(&self, text: &str) -> Option<usize> {
        if self.is_empty() {
            return None;
        }
        if !text.chars().any(needs_glyph) {
            return Some(0);
        }
        (1..=self.tried_before_primary)
            .chain([0])
            .chain(self.tried_before_primary + 1..self.len())
            .find(|&index| {
                let font = &self.fonts[index];
                text.chars()
                    .filter(|&character| needs_glyph(character))
                    .all(|character| supports(font, character))
            })
    }

    /// The faces, the primary face first.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<FontPlatformData>> {
        self.fonts.iter()
    }

    /// The face at `index`; the primary face is at 0.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&Arc<FontPlatformData>> {
        self.fonts.get(index)
    }

    /// The number of faces.
    #[inline]
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// Whether nothing resolved, not even the default font.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }
}

impl std::fmt::Debug for FontFallbackList {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FontFallbackList")
            .field("fonts", &self.fonts)
            .field("resolved_from_font_aspect", &self.resolved_from_font_aspect)
            .field("collection", &self.collection)
            .finish_non_exhaustive()
    }
}

/// The faces of a description, the primary face first.
struct MatchedFonts {
    fonts: Vec<Arc<FontPlatformData>>,
    /// Less than the number of faces, or 0 when there are none.
    tried_before_primary: usize,
}

impl MatchedFonts {
    fn resolve(collection: &FontCollection, description: &FontDescription) -> Self {
        let fonts = description
            .family
            .families
            .iter()
            .flat_map(|family| family_faces(collection, family, description))
            .collect();
        let matched = Self::from_tried_order(fonts, || default_font(collection, description));
        #[cfg(target_os = "macos")]
        let matched = matched.and_default_font(collection, description);
        matched
    }

    /// On macOS Chromium 147 tries its default font, Times, after the families
    /// and before it asks the system: a Cyrillic letter in Papyrus is one of
    /// Times, where CoreText would take Helvetica (`mac-text-v1/faces.json`).
    #[cfg(target_os = "macos")]
    fn and_default_font(
        mut self,
        collection: &FontCollection,
        description: &FontDescription,
    ) -> Self {
        if let Some(times) = installed_times(collection, description) {
            if !self.fonts.iter().any(|font| Arc::ptr_eq(font, &times)) {
                self.fonts.push(times);
            }
        }
        self
    }

    /// Puts the primary face first. `fonts` holds the faces of all families in
    /// the order text tries them.
    fn from_tried_order(
        mut fonts: Vec<Arc<FontPlatformData>>,
        default_font: impl FnOnce() -> Option<Arc<FontPlatformData>>,
    ) -> Self {
        let first_available = fonts.iter().position(|font| in_unicode_range(font, ' '));
        let tried_before_primary = if let Some(index) = first_available {
            fonts[..=index].rotate_right(1);
            index
        } else if let Some(font) = default_font() {
            // Text tries the default font after every family.
            fonts.insert(0, font);
            fonts.len() - 1
        } else {
            0
        };
        Self {
            fonts,
            tried_before_primary,
        }
    }
}

/// The user agent's default font: the initial value of `font-family` (CSS
/// Fonts 4, §2.1 "Font family").
fn default_font(
    collection: &FontCollection,
    description: &FontDescription,
) -> Option<Arc<FontPlatformData>> {
    #[cfg(target_os = "macos")]
    if let Some(times) = installed_times(collection, description) {
        return Some(times);
    }
    FontFamilyList::default()
        .families
        .iter()
        .find_map(|family| collection.resolve_family(family_name(family), description))
}

/// Chromium's default font on macOS, unless the application has registered a
/// font of its own for Div's.
#[cfg(target_os = "macos")]
fn installed_times(
    collection: &FontCollection,
    description: &FontDescription,
) -> Option<Arc<FontPlatformData>> {
    let installed = |face: &Arc<FontPlatformData>| face.source_info().application_face().is_none();
    let own = (FontFamilyList::default().families.iter())
        .filter_map(|family| collection.resolve_family(family_name(family), description))
        .any(|face| !installed(&face));
    if own {
        return None;
    }
    (collection.resolve_family("Times", description)).filter(installed)
}

/// The installed family that CoreText starts from when it looks for a font with
/// a missing character: that of the first available font. It finds others for
/// Times than for Helvetica, and the interface's own for San Francisco. Empty,
/// which is CoreText's default, for a font of the application.
#[cfg(target_os = "macos")]
pub(super) fn family_to_start_from(
    collection: &FontCollection,
    description: &FontDescription,
) -> String {
    (description.family.families.iter())
        .filter_map(|family| collection.resolve_family(family_name(family), description))
        .find(|face| in_unicode_range(face, ' '))
        .or_else(|| default_font(collection, description))
        .filter(|face| face.source_info().application_face().is_none())
        .map(|face| face.typeface().family_name())
        .map(super::macos_generics::name_for_coretext)
        .unwrap_or_default()
}

/// The faces of the font `family` resolves to, in the order text tries them.
///
/// Faces of one family that differ only in `unicode-range` are one composite
/// font (CSS Fonts 4, §4.5.1 "Using character ranges to define composite
/// fonts"). The collection cannot list them: it resolves a family to the first
/// one registered and finds another only by a character it has a glyph for. So
/// this has the face the family resolves to and, when that one's range excludes
/// the space, the face with the space. Any other face is missing.
fn family_faces(
    collection: &FontCollection,
    family: &FontFamily,
    description: &FontDescription,
) -> Vec<Arc<FontPlatformData>> {
    let Some(face) = collection.resolve_family(family_name(family), description) else {
        return Vec::new();
    };
    if in_unicode_range(&face, ' ') {
        return vec![face];
    }
    let mut family_only = description.clone();
    family_only.family = FontFamilyList {
        families: vec![family.clone()],
    };
    let with_space = collection
        .fallback_for_character(' ', &family_only)
        .filter(|candidate| in_one_composite_font(&face, candidate));
    let mut faces: Vec<_> = [face].into_iter().chain(with_space).collect();
    last_defined_first(&mut faces);
    faces
}

/// Orders the faces of a composite font as a character checks them: the last
/// one defined comes first (CSS Fonts 4, §4.5.1 and §5.2). Faces are defined by
/// registering them, so the order of definition is that of registration.
fn last_defined_first(faces: &mut [Arc<FontPlatformData>]) {
    faces.sort_by_key(|font| {
        let face = font.source_info().application_face();
        Reverse(face.map(|face| face.registration_generation()))
    });
}

/// Whether two registered faces belong to one composite font: they have the
/// same family, style, weight range and stretch range. Other descriptors, such
/// as `size-adjust`, are not compared, although CSS Fonts 4, §5.2 asks for
/// identical values of all but `unicode-range`.
fn in_one_composite_font(first: &FontPlatformData, second: &FontPlatformData) -> bool {
    let (Some(first), Some(second)) = (
        first.source_info().application_face(),
        second.source_info().application_face(),
    ) else {
        return false;
    };
    let (first, second) = (
        &first.face_info().descriptor,
        &second.face_info().descriptor,
    );
    first.family.eq_ignore_ascii_case(&second.family)
        && first.style == second.style
        && first.weight == second.weight
        && first.stretch == second.stretch
}

/// Whether the face may render `character`. An installed font, and a face
/// without the descriptor, has the whole of Unicode as its range (CSS Fonts 4,
/// §4.5 "Character range: the unicode-range descriptor" and §5.2).
fn in_unicode_range(font: &FontPlatformData, character: char) -> bool {
    let Some(face) = font.source_info().application_face() else {
        return true;
    };
    let ranges = &face.face_info().descriptor.unicode_ranges;
    ranges.is_empty()
        || ranges
            .iter()
            .any(|range| (range.start..=range.end).contains(&u32::from(character)))
}

/// Whether the face has a glyph for `character` and may use it: its effective
/// character map (CSS Fonts 4, §4.5).
fn supports(font: &FontPlatformData, character: char) -> bool {
    in_unicode_range(font, character) && font.sk_font().unichar_to_glyph(character as i32) != 0
}

/// Whether `character` is drawn. Control characters, joiners, bidi controls
/// and variation selectors only change the text around them, so a face
/// without them still supports the text. The collection and the shaper leave
/// out the same characters.
pub(super) fn needs_glyph(character: char) -> bool {
    !character.is_control()
        && !matches!(
            character,
            '\u{200C}'..='\u{200D}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FE00}'..='\u{FE0F}'
        )
}

/// The aspect value of a face: its x-height divided by its size (CSS Fonts 4,
/// §2.6). Measured without the device's raster settings, as the collection
/// measures the faces it resizes.
fn aspect_value(font: &FontPlatformData) -> Option<f32> {
    let size = font.size();
    let (_, metrics) = SkFont::from_typeface(font.typeface(), size).metrics();
    let aspect = metrics.x_height / size;
    (aspect.is_finite() && aspect > 0.0).then_some(aspect)
}

#[cfg(test)]
mod unit_tests {
    use super::super::collection::{
        FontAxisRange, FontFaceDescriptor, FontFaceHandle, FontUnicodeRange,
    };
    use super::super::description::font_cache_size;
    use super::*;

    const SANS: &str = "DejaVu Sans";
    const SERIF: &str = "DejaVu Serif";
    const MONO: &str = "DejaVu Sans Mono";
    /// The family of the default font. Tests register a face for it, so they
    /// do not depend on the installed fonts.
    const DEFAULT: &str = "sans-serif";
    const CYRILLIC: &[(char, char)] = &[('А', 'я')];
    const LATIN: &[(char, char)] = &[(' ', '~')];

    /// The bytes of a face in the test collection.
    fn test_face(family: &str) -> Arc<[u8]> {
        let font = FontCollection::deterministic_test()
            .resolve_family(family, &FontDescription::default())
            .expect("a face of the test collection");
        let face = font
            .source_info()
            .application_face()
            .expect("the test collection registers its faces");
        Arc::clone(face.bytes())
    }

    /// Registers the test face `source` as `family`, for `ranges` only.
    fn register(
        collection: &FontCollection,
        family: &str,
        source: &str,
        ranges: &[(char, char)],
    ) -> FontFaceHandle {
        let mut descriptor = FontFaceDescriptor::new(family);
        descriptor.unicode_ranges = ranges
            .iter()
            .map(|&(start, end)| FontUnicodeRange {
                start: start.into(),
                end: end.into(),
            })
            .collect();
        collection
            .register(test_face(source), descriptor)
            .expect("register a test face")
    }

    /// Faces of one family, defined in this order. The collection resolves a
    /// family to one face, so each is resolved while it is the only one.
    fn defined_faces(faces: &[(&str, &[(char, char)])]) -> Vec<Arc<FontPlatformData>> {
        let collection = FontCollection::system();
        faces
            .iter()
            .map(|&(source, ranges)| {
                let handle = register(&collection, "Composite", source, ranges);
                let font = collection
                    .resolve_family("Composite", &FontDescription::default())
                    .expect("the registered face");
                collection.unregister(handle).expect("a registered face");
                font
            })
            .collect()
    }

    /// What `last_defined_first` and `from_tried_order` make of all the faces of
    /// a composite font, without a default font. [`family_faces`] does not find
    /// all of them, so this is not the list a family gets.
    fn composite_list(mut faces: Vec<Arc<FontPlatformData>>) -> FontFallbackList {
        last_defined_first(&mut faces);
        let matched = MatchedFonts::from_tried_order(faces, || None);
        FontFallbackList {
            fonts: matched.fonts,
            tried_before_primary: matched.tried_before_primary,
            resolved_from_font_aspect: None,
            collection: FontCollection::system(),
        }
    }

    fn description(families: &[&str]) -> FontDescription {
        let families = families
            .iter()
            .map(|&family| FontFamily::Named(family.into()))
            .collect();
        FontDescription::with_family_and_size(FontFamilyList { families }, 20.0)
    }

    /// The families of the faces, without the default font that ends each list
    /// on macOS.
    fn families(list: &FontFallbackList) -> Vec<String> {
        list.iter()
            .map(|font| font.typeface().family_name())
            .filter(|name| !cfg!(target_os = "macos") || name != "Times")
            .collect()
    }

    #[test]
    fn faces_follow_the_family_list() {
        let list = FontFallbackList::new_in_collection(
            &description(&["Ahem", "No Such Family", "DejaVu Serif"]),
            FontCollection::deterministic_test(),
        );
        assert_eq!(families(&list), ["Ahem", "DejaVu Serif"]);
        assert_eq!(list.len(), 2);
        assert!(Arc::ptr_eq(list.primary().unwrap(), list.get(0).unwrap()));
        assert!(list.get(2).is_none());
    }

    #[test]
    fn the_default_font_stands_in_for_missing_families() {
        let collection = FontCollection::system();
        register(&collection, DEFAULT, "Ahem", &[]);
        for names in [&["No Such Family"][..], &[]] {
            let list =
                FontFallbackList::new_in_collection(&description(names), Arc::clone(&collection));
            assert_eq!(families(&list), ["Ahem"]);
        }
    }

    #[test]
    fn the_primary_face_may_hold_the_space() {
        let collection = FontCollection::system();
        register(&collection, "Letters", SERIF, &[('A', 'Z')]);
        register(&collection, "Whole", SANS, &[]);
        let list =
            FontFallbackList::new_in_collection(&description(&["Letters", "Whole"]), collection);
        assert_eq!(families(&list), ["DejaVu Sans", "DejaVu Serif"]);
        // The first family still renders the characters in its range.
        assert_eq!(list.index_for_text("AB"), Some(1));
        assert_eq!(list.index_for_text("Ab"), Some(0));
    }

    #[test]
    fn the_default_font_is_primary_when_no_face_holds_the_space() {
        let collection = FontCollection::system();
        register(&collection, DEFAULT, SANS, &[]);
        register(&collection, "Letters", SERIF, &[('A', 'Z')]);
        let list = FontFallbackList::new_in_collection(&description(&["Letters"]), collection);
        assert_eq!(families(&list), [SANS, SERIF]);
        assert_eq!(list.index_for_text("A"), Some(1));
        assert_eq!(list.index_for_text("a"), Some(0));
    }

    #[test]
    fn a_face_without_the_space_is_primary_when_there_is_no_default_font() {
        let list = composite_list(defined_faces(&[(SANS, CYRILLIC)]));
        assert_eq!(families(&list), [SANS]);
        assert!(list.primary().is_some());
        assert_eq!(list.index_for_text("я"), Some(0));
        assert_eq!(list.index_for_text("a"), None);
    }

    #[test]
    fn a_list_without_faces_supports_no_text() {
        let list = composite_list(Vec::new());
        assert!(list.is_empty());
        assert!(list.primary().is_none());
        assert_eq!(list.index_for_text("a"), None);
        assert_eq!(list.index_for_text(""), None);
    }

    #[test]
    fn a_composite_font_gives_its_characters_before_the_next_family() {
        let collection = FontCollection::system();
        register(&collection, "Composite", SERIF, CYRILLIC);
        register(&collection, "Composite", SANS, LATIN);
        register(&collection, "Next", MONO, &[]);
        let list =
            FontFallbackList::new_in_collection(&description(&["Composite", "Next"]), collection);
        assert_eq!(families(&list), [SANS, SERIF, MONO]);
        assert_eq!(list.index_for_text("a"), Some(0));
        assert_eq!(list.index_for_text("я"), Some(1));
        assert_eq!(list.index_for_text("Ω"), Some(2));
    }

    #[test]
    fn a_later_composite_font_has_its_face_with_the_space() {
        let collection = FontCollection::system();
        register(&collection, "First", "Ahem", &[(' ', ' ')]);
        register(&collection, "Composite", SERIF, CYRILLIC);
        register(&collection, "Composite", SANS, LATIN);
        let list =
            FontFallbackList::new_in_collection(&description(&["First", "Composite"]), collection);
        assert_eq!(families(&list), ["Ahem", SANS, SERIF]);
        assert_eq!(list.index_for_text("a"), Some(1));
        assert_eq!(list.index_for_text("я"), Some(2));
    }

    #[test]
    fn last_defined_first_and_from_tried_order_place_separate_ranges() {
        for faces in [
            [(SANS, LATIN), (SERIF, CYRILLIC)],
            [(SERIF, CYRILLIC), (SANS, LATIN)],
        ] {
            let list = composite_list(defined_faces(&faces));
            assert_eq!(families(&list), [SANS, SERIF]);
            assert_eq!(list.index_for_text("a"), Some(0));
            assert_eq!(list.index_for_text("я"), Some(1));
        }
    }

    #[test]
    fn last_defined_first_orders_overlapping_faces() {
        // The ranges of the `JapaneseWithGentium` example of CSS Fonts 4,
        // §4.5.1. A family with these faces gets only the first one.
        let list = composite_list(defined_faces(&[(SANS, &[]), (SERIF, LATIN)]));
        assert_eq!(families(&list), [SERIF, SANS]);
        assert_eq!(list.index_for_text("a"), Some(0));
        assert_eq!(list.index_for_text("я"), Some(1));

        let list = composite_list(defined_faces(&[(SERIF, LATIN), (SANS, &[])]));
        assert_eq!(families(&list), [SANS, SERIF]);
        assert_eq!(list.index_for_text("a"), Some(0));
        assert_eq!(list.index_for_text("я"), Some(0));
    }

    #[test]
    fn a_face_of_another_weight_is_not_in_the_composite_font() {
        let collection = FontCollection::system();
        register(&collection, DEFAULT, SANS, &[]);
        register(&collection, "Split", SERIF, &[('A', 'Z')]);
        let mut bold = FontFaceDescriptor::new("Split");
        bold.weight = FontAxisRange::new(700.0, 700.0);
        collection
            .register(test_face("Ahem"), bold)
            .expect("register the bold face");
        let list = FontFallbackList::new_in_collection(&description(&["Split"]), collection);
        assert_eq!(families(&list), [SANS, SERIF]);
    }

    #[test]
    fn text_without_glyphs_stays_in_the_primary_face() {
        let list = FontFallbackList::new_in_collection(
            &description(&["Ahem"]),
            FontCollection::deterministic_test(),
        );
        for text in ["", "\n", "\u{200D}", "\u{202E}\u{2069}", "\u{FE0F}"] {
            assert_eq!(list.index_for_text(text), Some(0), "{text:?}");
        }
        assert_eq!(list.index_for_text("\u{10FFFD}"), None);
    }

    #[test]
    fn from_font_resizes_other_faces_to_the_aspect_of_the_primary_face() {
        let mut description = description(&["Ahem", "DejaVu Sans"]);
        let collection = FontCollection::deterministic_test();
        let plain = FontFallbackList::new_in_collection(&description, Arc::clone(&collection));
        assert_eq!(plain.resolved_from_font_aspect(), None);
        let other_aspect = aspect_value(plain.get(1).unwrap()).unwrap();

        description.size_adjust = FontSizeAdjust::FromFont;
        // Left over from another list.
        description.resolved_from_font_aspect = Some(9.0);
        let adjusted = FontFallbackList::new_in_collection(&description, collection);
        let aspect = aspect_value(plain.primary().unwrap()).unwrap();
        assert_ne!(aspect, other_aspect);
        assert_eq!(adjusted.resolved_from_font_aspect(), Some(aspect));
        assert_eq!(adjusted.primary().unwrap().size(), 20.0);
        // The font size times a / a', as CSS Fonts 4, §2.6 defines it.
        assert_eq!(
            adjusted.get(1).unwrap().size(),
            font_cache_size(20.0 * aspect / other_aspect, 1.0)
        );
    }

    #[test]
    fn debug_output_shows_the_faces() {
        let list = FontFallbackList::new_in_collection(
            &description(&["Ahem"]),
            FontCollection::deterministic_test(),
        );
        assert!(format!("{list:?}").contains("size: 20.0"));
    }
}

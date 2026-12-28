//! What Fontconfig's rules say about the installed fonts.
//!
//! This reads Fontconfig's list of the fonts and opens no font file.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::ptr;
use std::sync::{Mutex, OnceLock, PoisonError};

use skia_safe::{font_style::Slant, FontStyle};

type Config = c_void;
type Pattern = c_void;
type CharSet = c_void;

#[repr(C)]
struct FontSet {
    count: c_int,
    capacity: c_int,
    fonts: *mut *mut Pattern,
}

#[repr(C)]
struct Value {
    kind: c_int,
    data: ValueData,
}

/// The largest member decides the size.
#[repr(C)]
#[derive(Clone, Copy)]
union ValueData {
    string: *const c_char,
    number: f64,
}

// Fontconfig's documented C interface, as of 2.12.5. Skia links the same
// library.
const MATCH_PATTERN: c_int = 0;
const RESULT_MATCH: c_int = 0;
const SYSTEM_FONTS: c_int = 0;
const APPLICATION_FONTS: c_int = 1;
const STRING: c_int = 3;
const WEAK: c_int = 0;

#[link(name = "fontconfig")]
extern "C" {
    fn FcInitLoadConfigAndFonts() -> *mut Config;
    fn FcConfigGetFonts(config: *mut Config, set: c_int) -> *mut FontSet;
    fn FcConfigSubstitute(config: *mut Config, pattern: *mut Pattern, kind: c_int) -> c_int;
    fn FcDefaultSubstitute(pattern: *mut Pattern);
    fn FcFontSetSort(
        config: *mut Config,
        sets: *mut *mut FontSet,
        count: c_int,
        pattern: *mut Pattern,
        trim: c_int,
        characters: *mut *mut CharSet,
        result: *mut c_int,
    ) -> *mut FontSet;
    fn FcFontSetDestroy(set: *mut FontSet);
    fn FcPatternCreate() -> *mut Pattern;
    fn FcPatternDestroy(pattern: *mut Pattern);
    fn FcPatternAddString(
        pattern: *mut Pattern,
        object: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn FcPatternAddWeak(
        pattern: *mut Pattern,
        object: *const c_char,
        value: Value,
        append: c_int,
    ) -> c_int;
    fn FcPatternAddInteger(pattern: *mut Pattern, object: *const c_char, value: c_int) -> c_int;
    fn FcPatternGetString(
        pattern: *const Pattern,
        object: *const c_char,
        index: c_int,
        value: *mut *const c_char,
    ) -> c_int;
    fn FcPatternGetWithBinding(
        pattern: *const Pattern,
        object: *const c_char,
        index: c_int,
        value: *mut Value,
        binding: *mut c_int,
    ) -> c_int;
    fn FcPatternGetCharSet(
        pattern: *const Pattern,
        object: *const c_char,
        index: c_int,
        value: *mut *const CharSet,
    ) -> c_int;
    fn FcCharSetHasChar(set: *const CharSet, character: c_uint) -> c_int;
    fn FcWeightFromOpenType(weight: c_int) -> c_int;
}

/// A style in Fontconfig's units.
pub(super) struct Style {
    pub(super) slant: c_int,
    pub(super) weight: c_int,
    pub(super) width: c_int,
}

impl Style {
    pub(super) fn new(style: FontStyle) -> Self {
        // In percent, from ultra-condensed (1) to ultra-expanded (9).
        const WIDTHS: [c_int; 9] = [50, 63, 75, 87, 100, 113, 125, 150, 200];
        let width = (*style.width()).clamp(1, 9) as usize - 1;
        Self {
            slant: match style.slant() {
                Slant::Upright => 0,
                Slant::Italic => 100,
                Slant::Oblique => 110,
            },
            // SAFETY: the function takes and returns a number.
            weight: unsafe { FcWeightFromOpenType(*style.weight()) },
            width: WIDTHS[width],
        }
    }
}

/// The families that a name stands for.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Ranking {
    /// The name of each family with a usable font, the preferred one first.
    /// A family can have several names. This is the one that the rules use.
    pub(super) families: Vec<String>,
    /// How many fonts the name stands for, if all of them can be used and are
    /// of the first family.
    pub(super) alone: Option<usize>,
}

/// `None` if `name` stands for no font that Fontconfig knows.
pub(super) fn rank(name: &str) -> Option<Ranking> {
    #[cfg(test)]
    super::tests::RANKINGS.set(super::tests::RANKINGS.get() + 1);
    with_installed(|installed| {
        let request = installed.request_family(name)?;
        let wanted = request.families();
        let fonts = installed.fonts_named(&wanted);
        if fonts.is_empty() {
            return None;
        }
        let usable: Vec<Font> = fonts.iter().copied().filter(Font::is_usable).collect();
        let places: HashMap<String, usize> = wanted
            .iter()
            .enumerate()
            .rev()
            .map(|(place, name)| (name.to_lowercase(), place))
            .collect();
        let mut ranking = Ranking::default();
        for font in installed.sort(&request, &usable) {
            let place = font
                .names()
                .filter_map(|name| places.get(&name.to_lowercase()))
                .min();
            if let Some(name) = place.map(|&place| &wanted[place]) {
                if !ranking.families.contains(name) {
                    ranking.families.push(name.clone());
                }
            }
        }
        if let Some(first) = ranking.families.first() {
            ranking.alone = all_usable_with_name(&fonts, first);
        }
        Some(ranking)
    })
}

/// How many fonts `name` stands for, if all of them can be used and have
/// this name.
pub(super) fn fonts_if_alone(name: &str) -> Option<usize> {
    with_installed(|installed| {
        let request = installed.request_family(name)?;
        let fonts = installed.fonts_named(&request.families());
        all_usable_with_name(&fonts, name)
    })
}

fn all_usable_with_name(fonts: &[Font], name: &str) -> Option<usize> {
    let name = name.to_lowercase();
    fonts
        .iter()
        .all(|font| font.is_usable() && font.names().any(|own| own.to_lowercase() == name))
        .then_some(fonts.len())
}

/// A name of the family of each usable font with a glyph for `character`, the
/// preferred one first.
pub(super) fn families_with_character(
    character: char,
    family: &str,
    style: FontStyle,
    locales: &[&str],
) -> Vec<String> {
    with_installed(|installed| {
        let family = CString::new(family).ok()?;
        let locales: Vec<CString> = locales
            .iter()
            .filter_map(|locale| CString::new(*locale).ok())
            .collect();
        let style = Style::new(style);
        let request = installed.request(|pattern| {
            let family = Value {
                kind: STRING,
                data: ValueData {
                    string: family.as_ptr(),
                },
            };
            // SAFETY: the pattern is live and keeps copies of the strings.
            unsafe {
                // Weak: the language counts more.
                FcPatternAddWeak(pattern, c"family".as_ptr(), family, 0);
                for locale in &locales {
                    FcPatternAddString(pattern, c"lang".as_ptr(), locale.as_ptr());
                }
                FcPatternAddInteger(pattern, c"slant".as_ptr(), style.slant);
                FcPatternAddInteger(pattern, c"weight".as_ptr(), style.weight);
                FcPatternAddInteger(pattern, c"width".as_ptr(), style.width);
            }
        })?;
        let fonts: Vec<Font> = installed
            .fonts
            .iter()
            .copied()
            .filter(|font| font.is_usable() && font.has_character(character))
            .collect();
        let mut families = Vec::new();
        for font in installed.sort(&request, &fonts) {
            if let Some(name) = font.names().next() {
                if !families.iter().any(|known| known == name) {
                    families.push(name.to_owned());
                }
            }
        }
        Some(families)
    })
    .unwrap_or_default()
}

/// The first name of each font that `name` stands for.
#[cfg(test)]
pub(super) fn families_for_name(name: &str) -> Vec<String> {
    with_installed(|installed| {
        let request = installed.request_family(name)?;
        let fonts = installed.fonts_named(&request.families());
        let first = |font: &Font| Some(font.names().next()?.to_owned());
        fonts.iter().map(first).collect()
    })
    .unwrap()
}

/// Fontconfig's rules and fonts as they were when first needed.
///
/// This is a configuration of our own, so that nobody else can replace it, and
/// it is never given back. It is loaded once for the process, while each font
/// manager loads its own. So a font installed later can be in one of them only.
struct Installed {
    config: *mut Config,
    fonts: Vec<Font>,
    /// The places in `fonts` of the fonts with a name, which is in lower case.
    by_name: HashMap<String, Vec<usize>>,
}

// SAFETY: the pointers belong to no thread, and the lock around the only value
// of this type lets one thread at a time use them.
unsafe impl Send for Installed {}

/// Fontconfig before 2.13.93 is not safe to use from two threads at a time, so
/// `ask` has the lock. Skia has a lock of its own, which this can't take.
fn with_installed<T>(ask: impl FnOnce(&Installed) -> Option<T>) -> Option<T> {
    static INSTALLED: OnceLock<Option<Mutex<Installed>>> = OnceLock::new();
    let installed = INSTALLED
        .get_or_init(|| Installed::load().map(Mutex::new))
        .as_ref()?;
    ask(&installed.lock().unwrap_or_else(PoisonError::into_inner))
}

impl Installed {
    fn load() -> Option<Self> {
        // SAFETY: the function takes nothing. It returns a configuration for
        // the caller to keep, or null.
        let config = unsafe { FcInitLoadConfigAndFonts() };
        if config.is_null() {
            return None;
        }
        let mut fonts = Vec::new();
        for set in [SYSTEM_FONTS, APPLICATION_FONTS] {
            // SAFETY: the set belongs to the configuration, which is never
            // changed or destroyed.
            unsafe { fonts.extend(patterns(FcConfigGetFonts(config, set))) };
        }
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, font) in fonts.iter().enumerate() {
            for name in font.names() {
                let of_name = by_name.entry(name.to_lowercase()).or_default();
                if of_name.last() != Some(&index) {
                    of_name.push(index);
                }
            }
        }
        Some(Self {
            config,
            fonts,
            by_name,
        })
    }

    /// The fonts with one of these names, in the order of the font list.
    fn fonts_named(&self, names: &[String]) -> Vec<Font> {
        let mut found: Vec<usize> = names
            .iter()
            .filter_map(|name| self.by_name.get(&name.to_lowercase()))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found.into_iter().map(|index| self.fonts[index]).collect()
    }

    fn request_family(&self, name: &str) -> Option<Request> {
        let name = CString::new(name).ok()?;
        // SAFETY: the pattern is live and keeps a copy of the string.
        self.request(|pattern| unsafe {
            FcPatternAddString(pattern, c"family".as_ptr(), name.as_ptr());
        })
    }

    /// The request that `fill` puts in an empty pattern, with the user's rules
    /// applied to it.
    fn request(&self, fill: impl FnOnce(*mut Pattern)) -> Option<Request> {
        // SAFETY: the configuration is live, and so is the pattern, which is
        // not null.
        unsafe {
            let pattern = Owned::new(FcPatternCreate(), FcPatternDestroy)?;
            fill(pattern.0);
            FcConfigSubstitute(self.config, pattern.0, MATCH_PATTERN);
            FcDefaultSubstitute(pattern.0);
            Some(Request(pattern))
        }
    }

    /// `fonts` with the best one for the request first.
    fn sort(&self, request: &Request, fonts: &[Font]) -> Vec<Font> {
        let mut patterns_of_fonts: Vec<*mut Pattern> = fonts.iter().map(|font| font.0).collect();
        let Ok(count) = c_int::try_from(fonts.len()) else {
            return fonts.to_vec();
        };
        let mut set = FontSet {
            count,
            capacity: count,
            fonts: patterns_of_fonts.as_mut_ptr(),
        };
        let mut result = -1;
        // SAFETY: the configuration, the request and the fonts are live, and
        // the set is only read. The answer is a new set of the same fonts, and
        // those outlive it.
        unsafe {
            let sorted = Owned::new(
                FcFontSetSort(
                    self.config,
                    &mut ptr::from_mut(&mut set),
                    1,
                    (request.0).0,
                    0,
                    ptr::null_mut(),
                    &raw mut result,
                ),
                FcFontSetDestroy,
            );
            sorted.map_or_else(|| fonts.to_vec(), |sorted| patterns(sorted.0))
        }
    }
}

/// # Safety
/// `set` is null or live, and its fonts are never destroyed.
unsafe fn patterns(set: *const FontSet) -> Vec<Font> {
    if set.is_null() || (*set).fonts.is_null() {
        return Vec::new();
    }
    let count = usize::try_from((*set).count).unwrap_or(0);
    let fonts = std::slice::from_raw_parts((*set).fonts, count);
    fonts.iter().copied().map(Font).collect()
}

struct Request(Owned<Pattern>);

impl Request {
    /// The names that count as the family asked for, the preferred one first.
    /// Fontconfig ends each request with families that suit any name. They are
    /// weak, and come after the last strong one. The font manager draws the
    /// same line.
    fn families(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut strong = 0;
        for index in 0.. {
            let mut value = Value {
                kind: 0,
                data: ValueData { number: 0.0 },
            };
            let mut binding = WEAK;
            // SAFETY: the pattern is live, and it owns the string.
            let name = unsafe {
                let result = FcPatternGetWithBinding(
                    (self.0).0,
                    c"family".as_ptr(),
                    index,
                    &raw mut value,
                    &raw mut binding,
                );
                if result != RESULT_MATCH {
                    break;
                }
                if value.kind != STRING || value.data.string.is_null() {
                    continue;
                }
                CStr::from_ptr(value.data.string)
            };
            names.push(name.to_string_lossy().into_owned());
            if binding != WEAK {
                strong = names.len();
            }
        }
        if strong != 0 {
            names.truncate(strong);
        }
        names
    }
}

/// An installed font: a pattern of [`Installed`], which is never destroyed.
#[derive(Clone, Copy)]
struct Font(*mut Pattern);

impl Font {
    /// All names of its family: other languages, and older naming schemes.
    fn names(&self) -> impl Iterator<Item = &str> {
        (0..)
            .map_while(|index| self.string(c"family", index))
            .filter_map(|name| name.to_str().ok())
    }

    fn string(&self, object: &CStr, index: c_int) -> Option<&CStr> {
        let mut value = ptr::null();
        // SAFETY: the pattern is live, and it owns the string it returns.
        unsafe {
            let result = FcPatternGetString(self.0, object.as_ptr(), index, &raw mut value);
            (result == RESULT_MATCH && !value.is_null()).then(|| CStr::from_ptr(value))
        }
    }

    fn has_character(&self, character: char) -> bool {
        let mut set = ptr::null();
        // SAFETY: the pattern is live, and it owns the set it returns.
        unsafe {
            FcPatternGetCharSet(self.0, c"charset".as_ptr(), 0, &raw mut set) == RESULT_MATCH
                && !set.is_null()
                && FcCharSetHasChar(set, character.into()) != 0
        }
    }

    /// Whether it has a format that Chrome draws text with. Bitmap and Type 1
    /// fonts have others.
    fn is_usable(&self) -> bool {
        self.string(c"fontformat", 0)
            .is_some_and(|format| format == c"TrueType" || format == c"CFF")
    }
}

/// Something of Fontconfig's, given back when dropped.
struct Owned<T>(*mut T, unsafe extern "C" fn(*mut T));

impl<T> Owned<T> {
    fn new(pointer: *mut T, destroy: unsafe extern "C" fn(*mut T)) -> Option<Self> {
        (!pointer.is_null()).then_some(Self(pointer, destroy))
    }
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        // SAFETY: the pointer is not null, came from the call that belongs to
        // this function, and is given back only here.
        unsafe { (self.1)(self.0) }
    }
}
